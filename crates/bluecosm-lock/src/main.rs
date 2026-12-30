//! The lock screen: the time, the day, and a line for the password on the wallpaper.
//!
//! It runs for as long as the session and waits for the system to lock it. `bluecosm-lock now` locks
//! at once.
//!
//! The compositor shows nothing but this program while the screen is locked, also if it crashes. So
//! it may never end by itself while it is locked: iced unlocks on the way out. After a crash, whoever
//! started it starts it again, and it locks at once.
//!
//! When the password is right, windows with the very same picture open under the lock. Only once they
//! are drawn does the lock go, so nothing flickers, and they turn into the desktop.

mod drawn;
mod pam;
mod scene;
mod sitting;

use std::{
    collections::{HashMap, HashSet},
    fs,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use crate::pam::{Prompt, Refusal, Says, Secret};
use bluecosm_core::config::DARK_MODE;
use bluecosm_core::desktop::panel::{Edge, Panel};
use bluecosm_core::hardware::keyboard::Typing;
use bluecosm_core::hardware::power::{self, Batteries};
use bluecosm_core::hardware::system::{self, Details, System};
use bluecosm_core::locale::calendars;
use bluecosm_core::locale::clock;
use bluecosm_core::locale::day::Day;
use bluecosm_core::locale::quiet;
use bluecosm_core::locale::region::{Formats, Languages};
use bluecosm_core::single;
use bluecosm_core::watch::{self, Part};
use bluecosm_ui::apps::{self, Picture};
use bluecosm_ui::kit::{self, Colors, Icon};
use bluecosm_ui::motion::{Motion, part};
use bluecosm_ui::services::inbox::{self, Update as News};
use bluecosm_ui::services::players::{self, Song};
use bluecosm_ui::services::seat;
use bluecosm_ui::themes;
use bluecosm_ui::widgets::field::{Dots, Field, PLACES};
use futures::{Stream, StreamExt, channel::mpsc as told};
use iced::{
    Alignment, Border, Color, ContentFit, Element, Length, Shadow, Size, Subscription, Task, Theme,
    Vector, border, keyboard as keys, padding,
    widget::{Row, column, container, image, mouse_area, pin, row, space, stack, svg},
    window,
};
use iced_exwlshell::{
    daemon,
    redraw::Scope,
    reexport::{
        Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings, OutputOption,
    },
    settings::{ExWlSettings, LayerShellSettings, StartMode},
    to_exwlshell_message,
};
use iced_wayland_subscriber::shell::{self, ShellEvent, ShellReceiver, ShellType};

use drawn::{Clock, Paper};

use scene::Scene;
use sitting::Wish;

const NAME: &str = "bluecosm-lock";
const NOW: &str = "now";
/// The rules for who gets in. They come with COSMIC, and hold for its own lock screen too.
const SERVICE: &str = "cosmic-greeter";

/// How long the lock waits for the wallpaper. Without it, it shows a colour first.
const PAPER_TIME: Duration = Duration::from_millis(400);
/// How long the desktop's windows may take to show the same picture as the lock
const SAME_TIME: Duration = Duration::from_millis(350);
/// How long all of the way to the desktop takes, in seconds
const WAY: f32 = 0.66;
/// How long a wrong password stays
const WRONG_TIME: Duration = Duration::from_millis(1800);
/// After this many wrong ones in a row, nobody can type for a while
const TRIES: u32 = 5;
const PAUSE: u32 = 30;
/// How often calendars on the web are asked
const CALENDARS: Duration = Duration::from_mins(30);

/// How tall the screen is in the design, and where things are on it
const DESIGN: f32 = 810.0;
const CLOCK_TOP: f32 = 128.0;
const DAY_TOP: f32 = 372.0;
const FIELD: Size = Size::new(340.0, 52.0);
const DAY_WIDTH: f32 = 440.0;

#[derive(Debug, Clone)]
struct Display {
    name: String,
    /// In points, and how many pixels one is
    size: Size,
    scale: f32,
}

/// A window with the lock's picture
struct Screen {
    window: window::Id,
    display: Option<String>,
    /// Whether it belongs to the desktop, not to the lock
    is_after: bool,
}

enum State {
    Open,
    /// The wallpapers are read
    Preparing,
    /// The compositor was asked
    Locking,
    Locked,
    /// It may open, once these windows are drawn
    Opening(HashSet<window::Id>),
    /// The lock is gone. It starts to move with the first picture after that, whenever this comes, so
    /// that nothing of the way is skipped.
    Leaving(Option<Instant>),
}

/// What the line for the password shows
#[derive(Debug, Clone, Copy, PartialEq)]
enum Look {
    Typing,
    Checking(Instant),
    Wrong(Instant),
    /// Nobody can type until then
    Closed(Instant),
}

/// The questions of PAM that are open now
struct Talk {
    number: u32,
    answers: mpsc::Sender<Secret>,
    /// What it waits for now
    asks: Option<Prompt>,
    /// Whether anybody had to do anything
    was_needed: bool,
}

struct Program {
    receiver: ShellReceiver,
    now: Instant,
    kit: Colors,
    dark: bool,
    edge: Edge,
    formats: Formats,
    region: String,
    user: Option<String>,

    displays: Vec<Display>,
    screens: Vec<Screen>,
    state: State,
    /// How much of what is on the wallpaper shows
    seen: Motion,
    /// Sleep waits for this
    hold: Option<Arc<std::os::fd::OwnedFd>>,
    /// Counts what it waits for, so that something late doesn't count
    waits: u32,

    papers: HashMap<String, Paper>,
    /// The clock for each scale in use, and the minute it shows
    clocks: HashMap<u32, Clock>,
    minute: String,
    date: String,
    day: Option<Day>,

    typed: Secret,
    count: Motion,
    look: Look,
    talk: Option<Talk>,
    talks: u32,
    /// A password that was typed before PAM asked for it
    early: Option<Secret>,
    /// PAM lets everybody in, so any key press will do
    is_free: bool,
    tells: Option<String>,
    misses: u32,
    caps: bool,

    notes: Vec<(u32, Option<Picture>)>,
    is_quiet: bool,
    song: Option<Song>,
    system: System,
    batteries: Batteries,
    layouts: Vec<String>,
    layout: usize,
    /// When something in the calendars starts
    coming: Vec<jiff::civil::DateTime>,
    asked_calendars: Option<Instant>,
}

#[to_exwlshell_message]
#[derive(Debug, Clone)]
enum Message {
    Shell(ShellEvent),
    Wish(Wish),
    Setup(Part),
    Languages(Box<Languages>),
    Paper(String, Paper),
    /// The wallpapers took too long
    Late(u32),
    LetGo,
    Drawn(window::Id),
    Frame,
    Minute,
    Second,

    Key(keys::Key, Option<String>, keys::Modifiers),
    Submit,
    Pam(u32, Says),
    Decided(u32, Result<(), Refusal>),
    Again(u32),
    Caps,

    News(News),
    Icon(u32, Option<Picture>),
    Song(Option<Box<Song>>),
    Ask(players::Wish),
    System(Box<System>),
    Batteries(Batteries),
    Layout(usize),
    Coming(Vec<jiff::civil::DateTime>),
    Sleep,
    Nothing,
}

fn main() -> Result<(), iced_exwlshell::Error> {
    match std::env::args().nth(1).as_deref() {
        // For a shortcut on the keyboard, and to try it
        Some(NOW) => {
            if !single::ask(NAME, NOW) {
                eprintln!("The lock screen doesn't run, so it can't lock.");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some(_) => {
            eprintln!("`{NAME} {NOW}` locks the screen.");
            return Ok(());
        }
        None => {}
    }
    // A picture of its memory after a crash could hold a password
    let none = rustix::process::Rlimit {
        current: Some(0),
        maximum: Some(0),
    };
    if let Err(why) = rustix::process::setrlimit(rustix::process::Resource::Core, none) {
        eprintln!("A crash could leave a password behind: {why}");
    }
    let user = pam::user();
    let (sender, receiver) = shell::channel();
    daemon(
        move || Program::new(receiver.clone(), user.clone()),
        || NAME.to_owned(),
        Program::update,
        Program::view,
    )
    .redraw_scope(|message: &Message| match message {
        Message::Nothing | Message::Late(_) | Message::LetGo | Message::Ask(_) => Scope::None,
        _ => Scope::All,
    })
    .subscription(Program::subscription)
    .style(|_, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::WHITE,
    })
    .default_font(kit::FONT)
    .wl_settings(ExWlSettings {
        layer_settings: LayerShellSettings {
            start_mode: StartMode::Background,
            ..LayerShellSettings::default()
        },
        shell_broadcast: sender,
        ..ExWlSettings::default()
    })
    .run()
}

impl Program {
    fn new(receiver: ShellReceiver, user: Option<String>) -> (Self, Task<Message>) {
        let mut program = Self {
            receiver,
            now: Instant::now(),
            kit: kit::colors(true),
            dark: true,
            edge: Edge::Top,
            formats: Formats::of("en_US", None),
            region: "en_US".to_owned(),
            user,
            displays: Vec::new(),
            screens: Vec::new(),
            state: State::Open,
            seen: Motion::new(0.0, 260),
            hold: None,
            waits: 0,
            papers: HashMap::new(),
            clocks: HashMap::new(),
            minute: String::new(),
            date: String::new(),
            day: None,
            typed: Secret::default(),
            count: Motion::new(0.0, 160),
            look: Look::Typing,
            talk: None,
            talks: 0,
            early: None,
            is_free: false,
            tells: None,
            misses: 0,
            caps: false,
            notes: Vec::new(),
            is_quiet: false,
            song: None,
            system: System::default(),
            batteries: Batteries::default(),
            layouts: Vec::new(),
            layout: 0,
            coming: Vec::new(),
            asked_calendars: None,
        };
        program.read();
        let languages = Task::perform(Languages::read(), |it| Message::Languages(Box::new(it)));
        // It crashed while the screen was locked, so it locks again before anything else
        let again = if sitting::was_locked() {
            program.lock()
        } else {
            Task::none()
        };
        (program, Task::batch([languages, again]))
    }

    fn is_locked(&self) -> bool {
        matches!(self.state, State::Locked)
    }

    fn subscription(&self) -> Subscription<Message> {
        let always = Subscription::batch([
            self.receiver.listen().map(Message::Shell),
            Subscription::run(sitting::follow).map(Message::Wish),
            Subscription::run(asked),
            Subscription::run_with(
                &[Part::Look, Part::Panel, Part::Wallpaper][..],
                watch::follow,
            )
            .map(Message::Setup),
        ]);
        let drawn = if matches!(self.state, State::Opening(_)) {
            // It is asked to draw before it draws, and the answer to this comes after
            iced::event::listen_raw(|event, _, window| {
                let is_drawn = matches!(
                    event,
                    iced::Event::Window(window::Event::RedrawRequested(_))
                );
                is_drawn.then_some(Message::Drawn(window))
            })
        } else {
            Subscription::none()
        };
        let frames = if self.is_moving() {
            window::frames().map(|_| Message::Frame)
        } else {
            Subscription::none()
        };
        if !self.is_locked() {
            return Subscription::batch([always, drawn, frames]);
        }
        let keys = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Keyboard(keys::Event::KeyPressed {
                key,
                modifiers,
                text,
                ..
            }) => Some(Message::Key(
                key,
                text.map(|text| text.to_string()),
                modifiers,
            )),
            _ => None,
        });
        // All of this ends with the lock
        Subscription::batch([
            always,
            frames,
            keys,
            Subscription::run_with(false, clock::ticks).map(|()| Message::Minute),
            Subscription::run(inbox::follow).map(Message::News),
            Subscription::run(players::follow).map(|song| Message::Song(song.map(Box::new))),
            Subscription::run(power::follow).map(Message::Batteries),
            Subscription::run(seat::layout).map(Message::Layout),
        ])
    }

    fn read(&mut self) {
        self.dark = DARK_MODE.read();
        self.kit = themes::look(self.dark).opaque();
        self.edge = Panel::read().edge;
    }

    fn is_moving(&self) -> bool {
        if matches!(self.state, State::Leaving(_)) {
            return true;
        }
        let shakes = matches!(self.look, Look::Wrong(at) if self.now - at < SHAKE);
        self.is_locked()
            && (self.seen.is_moving(self.now)
                || self.count.is_moving(self.now)
                || matches!(self.look, Look::Checking(_))
                || shakes)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        let now = self.now;
        match message {
            Message::Shell(event) => return self.take_shell(event),
            Message::Wish(wish) => return self.take_wish(wish),
            Message::Setup(part) => {
                self.read();
                if part == Part::Wallpaper && matches!(self.state, State::Open) {
                    return self.prepare_papers();
                }
            }
            Message::Languages(languages) => {
                self.region.clone_from(&languages.region);
                self.tell_time();
            }
            Message::Paper(display, paper) => {
                if matches!(self.state, State::Open) {
                    // It only had to be ready on the disk
                    return Task::none();
                }
                self.papers.insert(display, paper);
                if matches!(self.state, State::Preparing) && self.has_papers() {
                    return self.ask_to_lock();
                }
            }
            Message::Late(wait) if wait == self.waits => match self.state {
                State::Preparing => return self.ask_to_lock(),
                State::Opening(_) => return self.leave(),
                _ => {}
            },
            Message::LetGo => self.hold = None,
            Message::Drawn(window) => {
                if let State::Opening(missing) = &mut self.state {
                    missing.remove(&window);
                    if missing.is_empty() {
                        return self.leave();
                    }
                }
            }
            Message::Frame => {
                if let State::Leaving(since) = &mut self.state {
                    let since = *since.get_or_insert(now);
                    if (now - since).as_secs_f32() >= WAY {
                        return self.finish();
                    }
                }
            }
            Message::Minute => self.tell_time(),
            Message::Second => return self.count_down(),
            Message::Key(key, text, modifiers) if self.is_locked() => {
                return self.take_key(&key, text.as_deref(), modifiers);
            }
            Message::Submit if self.is_locked() => return self.submit(),
            Message::Pam(number, says) => self.hear(number, says),
            Message::Decided(number, answer) => return self.decide(number, answer),
            Message::Again(misses) => {
                let is_same = misses == self.misses;
                if is_same && matches!(self.look, Look::Wrong(_)) {
                    self.look = Look::Typing;
                    self.count.go(0.0, now);
                }
            }
            Message::Caps => self.caps = has_caps_lock(),
            Message::News(news) => return self.take_news(news),
            Message::Icon(id, picture) => {
                if let Some(note) = self.notes.iter_mut().find(|(known, _)| *known == id) {
                    note.1 = picture;
                }
            }
            Message::Song(song) => self.song = song.map(|song| *song),
            Message::Ask(wish) => {
                if let Some(song) = self.song.clone() {
                    let ask = async move {
                        if let Err(why) = players::ask(song, wish).await {
                            eprintln!("The song goes on: {why}");
                        }
                    };
                    return Task::perform(ask, |()| Message::Nothing);
                }
            }
            Message::System(system) => self.system = *system,
            Message::Batteries(batteries) => self.batteries = batteries,
            Message::Layout(layout) => self.layout = layout,
            Message::Coming(coming) => {
                self.coming = coming;
            }
            Message::Sleep => return Task::perform(sitting::sleep(), |()| Message::Nothing),
            _ => {}
        }
        Task::none()
    }

    // Locking

    fn take_shell(&mut self, event: ShellEvent) -> Task<Message> {
        match event {
            ShellEvent::OutputAdded(output) | ShellEvent::OutputUpdated(output) => {
                let (Some(name), Some((width, height))) =
                    (output.name.clone(), output.logical_size)
                else {
                    return Task::none();
                };
                let mode = output.modes.iter().find(|mode| mode.current);
                // The longer side stays the longer side however the display is turned
                let pixels = mode.map(|mode| mode.dimensions.0.max(mode.dimensions.1));
                let points = width.max(height).max(1) as f32;
                let scale = pixels.map_or(1.0, |pixels| pixels as f32 / points);
                let display = Display {
                    name: name.clone(),
                    size: Size::new(width as f32, height as f32),
                    scale: scale.clamp(1.0, 4.0),
                };
                self.displays.retain(|display| display.name != name);
                self.displays.push(display);
                self.draw_clocks();
                return self.prepare_papers();
            }
            ShellEvent::OutputRemoved(output) => {
                self.displays
                    .retain(|display| output.name.as_ref() != Some(&display.name));
            }
            ShellEvent::NewShell(info) if info.shell == ShellType::SessionLock => {
                self.screens.push(Screen {
                    window: info.window,
                    display: None,
                    is_after: false,
                });
            }
            ShellEvent::WindowOutputChanged { window, output } => {
                let name = output.and_then(|output| output.name.clone());
                let screen = self.screens.iter_mut().find(|it| it.window == window);
                if let (Some(screen), Some(name)) = (screen, name) {
                    screen.display = Some(name);
                }
            }
            ShellEvent::Closed(window) => self.screens.retain(|it| it.window != window),
            ShellEvent::Locked if matches!(self.state, State::Locking) => return self.locked(),
            ShellEvent::LockDenied => {
                eprintln!("The compositor didn't lock the screen. Something else may have.");
                self.forget();
                sitting::remember(false);
            }
            // The compositor itself ended the lock
            ShellEvent::LockedFinished => {
                self.forget();
                sitting::remember(false);
                return Task::perform(sitting::tell(false), |()| Message::Nothing);
            }
            _ => {}
        }
        Task::none()
    }

    fn take_wish(&mut self, wish: Wish) -> Task<Message> {
        match wish {
            Wish::Lock => self.lock(),
            Wish::Sleep(hold) => {
                self.hold = Some(hold);
                if self.is_locked() {
                    return self.let_go();
                }
                self.lock()
            }
            Wish::Unlock if self.is_locked() => self.open(),
            Wish::Unlock => Task::none(),
            Wish::Woke => {
                self.tell_time();
                Task::none()
            }
        }
    }

    fn lock(&mut self) -> Task<Message> {
        match &self.state {
            State::Open => {}
            State::Leaving(_) => {
                let finish = self.finish();
                return Task::batch([finish, self.lock()]);
            }
            // It never opened, so it stays as it was
            State::Opening(_) => {
                self.state = State::Locked;
                return Task::batch([self.close_after(), self.start_talk()]);
            }
            State::Preparing | State::Locking | State::Locked => return Task::none(),
        }
        self.state = State::Preparing;
        self.read();
        self.tell_time();
        self.waits += 1;
        let wait = self.waits;
        let late = Task::perform(tokio::time::sleep(PAPER_TIME), move |()| {
            Message::Late(wait)
        });
        Task::batch([self.prepare_papers(), late])
    }

    /// Reads the wallpaper of each display, or makes sure that this is quick when it is needed.
    fn prepare_papers(&self) -> Task<Message> {
        let dark = self.dark;
        Task::batch(self.displays.iter().cloned().map(|display| {
            let size = Size::new(
                (display.size.width * display.scale).round() as u32,
                (display.size.height * display.scale).round() as u32,
            );
            let name = display.name.clone();
            let open = tokio::task::spawn_blocking(move || Paper::open(&display.name, size, dark));
            Task::perform(open, move |paper| {
                Message::Paper(name, paper.unwrap_or_default())
            })
        }))
    }

    fn has_papers(&self) -> bool {
        let mut displays = self.displays.iter();
        !self.displays.is_empty() && displays.all(|it| self.papers.contains_key(&it.name))
    }

    fn ask_to_lock(&mut self) -> Task<Message> {
        self.state = State::Locking;
        self.seen.jump(0.0);
        self.screens.clear();
        // Before it is locked, so that there is no moment in which a crash opens it
        sitting::remember(true);
        Task::done(Message::Lock)
    }

    fn locked(&mut self) -> Task<Message> {
        self.state = State::Locked;
        self.seen.go(1.0, self.now);
        self.misses = 0;
        self.caps = has_caps_lock();
        self.is_quiet = quiet::look().is_ok_and(|quiet| quiet.is_on);
        self.layouts = Typing::read()
            .sources()
            .into_iter()
            .map(|source| source.layout.to_uppercase())
            .collect();
        let read = async {
            // What is missing doesn't show
            let read = system::read(Details::default());
            let system = tokio::time::timeout(Duration::from_secs(3), read).await;
            Box::new(system.unwrap_or_default())
        };
        Task::batch([
            self.start_talk(),
            self.let_go(),
            self.ask_calendars(),
            Task::perform(read, Message::System),
            Task::perform(sitting::tell(true), |()| Message::Nothing),
        ])
    }

    /// Lets the computer sleep, once the lock has been drawn.
    fn let_go(&self) -> Task<Message> {
        if self.hold.is_none() {
            return Task::none();
        }
        Task::perform(tokio::time::sleep(Duration::from_millis(150)), |()| {
            Message::LetGo
        })
    }

    /// Everything about the lock that is over
    fn forget(&mut self) {
        self.state = State::Open;
        self.hold = None;
        self.end_talk();
        self.screens.clear();
        self.papers.clear();
        self.clocks.clear();
        self.notes.clear();
        self.song = None;
    }

    // Opening

    /// Opens windows that look like the lock. It goes once they are drawn.
    fn open(&mut self) -> Task<Message> {
        self.end_talk();
        self.look = Look::Typing;
        self.count.jump(0.0);
        self.seen.jump(1.0);
        let displays: Vec<String> = self
            .screens
            .iter()
            .filter_map(|screen| screen.display.clone())
            .collect();
        let (mut missing, mut tasks) = (HashSet::new(), Vec::new());
        for display in displays {
            let (window, open) = Message::layershell_open(NewLayerShellSettings {
                size: LayerSize::FILL,
                layer: Layer::Overlay,
                anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
                exclusive_zone: Some(-1),
                // The desktop can be used at once
                keyboard_interactivity: KeyboardInteractivity::None,
                events_transparent: true,
                output_option: OutputOption::OutputName(display.clone()),
                namespace: Some(NAME.to_owned()),
                ..NewLayerShellSettings::default()
            });
            tasks.push(open);
            missing.insert(window);
            self.screens.push(Screen {
                window,
                display: Some(display),
                is_after: true,
            });
        }
        if missing.is_empty() {
            return self.leave();
        }
        self.state = State::Opening(missing);
        self.waits += 1;
        let wait = self.waits;
        let late = Task::perform(tokio::time::sleep(SAME_TIME), move |()| Message::Late(wait));
        Task::batch(tasks).chain(late)
    }

    fn leave(&mut self) -> Task<Message> {
        self.state = State::Leaving(None);
        sitting::remember(false);
        Task::batch([
            Task::done(Message::UnLock),
            Task::perform(sitting::tell(false), |()| Message::Nothing),
        ])
    }

    fn close_after(&mut self) -> Task<Message> {
        let after = self.screens.extract_if(.., |screen| screen.is_after);
        Task::batch(after.map(|screen| Task::done(Message::RemoveWindow(screen.window))))
    }

    fn finish(&mut self) -> Task<Message> {
        let close = self.close_after();
        self.forget();
        close
    }

    // The password

    fn start_talk(&mut self) -> Task<Message> {
        self.is_free = false;
        self.tells = None;
        let Some(user) = self.user.clone() else {
            eprintln!("Nobody knows who is to type a password.");
            return Task::none();
        };
        self.talks += 1;
        let number = self.talks;
        let (answers, get) = mpsc::channel();
        self.talk = Some(Talk {
            number,
            answers,
            asks: None,
            was_needed: false,
        });
        let (send, heard) = told::unbounded();
        std::thread::spawn(move || {
            // If nobody listens any more, it doesn't matter
            let says = |it| drop(send.unbounded_send(Message::Pam(number, it)));
            let answer = pam::check(SERVICE, &user, says, &get);
            drop(send.unbounded_send(Message::Decided(number, answer)));
        });
        Task::stream(heard)
    }

    fn end_talk(&mut self) {
        // PAM gets no answer any more, and gives up
        self.talk = None;
        self.typed.clear();
        self.early = None;
        self.is_free = false;
        self.tells = None;
    }

    fn talk(&mut self, number: u32) -> Option<&mut Talk> {
        self.talk.as_mut().filter(|talk| talk.number == number)
    }

    fn hear(&mut self, number: u32, says: Says) {
        if self.talk(number).is_none() {
            return;
        }
        // Only the password can have been typed before. Anything else is a new question.
        let early = match &says {
            Says::Asks(prompt) if prompt.is_password() => self.early.take(),
            _ => None,
        };
        let Some(talk) = self.talk(number) else {
            return;
        };
        match says {
            Says::Asks(prompt) => {
                if let Some(secret) = early {
                    talk.answer(secret);
                    return;
                }
                talk.asks = Some(prompt);
                // One answer wasn't enough, so somebody has to type again
                if matches!(self.look, Look::Checking(_)) {
                    self.look = Look::Typing;
                    self.count.jump(0.0);
                }
            }
            Says::Tells(words) => {
                talk.was_needed = true;
                self.tells = Some(words).filter(|words| !words.is_empty());
            }
        }
    }

    /// What PAM wants to know now, if it isn't the password
    fn question(&self) -> Option<&Prompt> {
        let prompt = self.talk.as_ref()?.asks.as_ref()?;
        (!prompt.is_password()).then_some(prompt)
    }

    fn take_key(
        &mut self,
        key: &keys::Key,
        text: Option<&str>,
        modifiers: keys::Modifiers,
    ) -> Task<Message> {
        use keys::key::Named;
        let named = match key {
            keys::Key::Named(named) => Some(*named),
            _ => None,
        };
        if named == Some(Named::CapsLock) {
            // The light on the keyboard follows a moment later
            let soon = tokio::time::sleep(Duration::from_millis(80));
            return Task::perform(soon, |()| Message::Caps);
        }
        if matches!(self.look, Look::Checking(_) | Look::Closed(_)) {
            return Task::none();
        }
        match named {
            Some(Named::Enter) => return self.submit(),
            Some(Named::Escape) => self.typed.clear(),
            Some(Named::Backspace) if modifiers.command() => self.typed.clear(),
            Some(Named::Backspace) => self.typed.pop(),
            _ => {
                let letters = text.filter(|_| !modifiers.command() && !modifiers.logo());
                let Some(letters) = letters.filter(|it| !it.chars().all(char::is_control)) else {
                    return Task::none();
                };
                self.typed.push(letters);
            }
        }
        self.look = Look::Typing;
        let count = self.typed.count().min(PLACES);
        self.count.go(count as f32, self.now);
        Task::none()
    }

    fn submit(&mut self) -> Task<Message> {
        if !matches!(self.look, Look::Typing) {
            return Task::none();
        }
        if self.is_free {
            return self.open();
        }
        // Some questions only want Enter, such as one for a key to plug in
        if self.typed.is_empty() && self.question().is_none() {
            return Task::none();
        }
        self.look = Look::Checking(self.now);
        let secret = self.typed.take();
        match &mut self.talk {
            Some(talk) if talk.asks.is_some() => {
                talk.answer(secret);
                // It was about the question before
                self.tells = None;
                Task::none()
            }
            // It is still busy, for example with a finger
            Some(_) => {
                self.early = Some(secret);
                Task::none()
            }
            None => {
                let start = self.start_talk();
                self.early = Some(secret);
                start
            }
        }
    }

    fn decide(&mut self, number: u32, answer: Result<(), Refusal>) -> Task<Message> {
        let Some(talk) = self.talk(number) else {
            return Task::none();
        };
        let was_needed = talk.was_needed;
        self.talk = None;
        let Err(why) = answer else {
            if was_needed {
                return self.open();
            }
            // No password at all, so it opens when somebody wants it to
            self.is_free = true;
            return Task::none();
        };
        self.early = None;
        self.tells = match why {
            Refusal::Wrong => None,
            Refusal::TooMany => Some("Too many tries".to_owned()),
            Refusal::Account => Some("This account can’t log in".to_owned()),
            Refusal::Broken => Some("The password can’t be checked".to_owned()),
        };
        let tells = self.tells.clone();
        // It could end like this again and again, so that waits for the next try
        let again = if was_needed {
            self.start_talk()
        } else {
            Task::none()
        };
        self.tells = tells;
        if !matches!(self.look, Look::Checking(_)) {
            return again;
        }
        self.misses += 1;
        if self.misses.is_multiple_of(TRIES) {
            self.look = Look::Closed(self.now + Duration::from_secs(PAUSE.into()));
            self.count.jump(0.0);
            return Task::batch([again, self.count_down()]);
        }
        self.look = Look::Wrong(self.now);
        let misses = self.misses;
        let wait = Task::perform(tokio::time::sleep(WRONG_TIME), move |()| {
            Message::Again(misses)
        });
        Task::batch([again, wait])
    }

    /// Goes on until somebody can type again.
    fn count_down(&mut self) -> Task<Message> {
        let Look::Closed(until) = self.look else {
            return Task::none();
        };
        if self.now >= until || !self.is_locked() {
            self.look = Look::Typing;
            self.tells = None;
            return Task::none();
        }
        let second = tokio::time::sleep(Duration::from_secs(1));
        Task::perform(second, |()| Message::Second)
    }

    // What else it shows

    fn tell_time(&mut self) {
        self.formats = Formats::of(&self.region, clock::has_24_hours());
        let now = jiff::ZonedDateTime::now().datetime();
        // The large clock has no room for "PM"
        let time = self.formats.time(now, false);
        let digits = |it: char| it.is_numeric() || ":.".contains(it);
        let time = time.trim_matches(|it| !digits(it)).to_owned();
        let date = self.formats.day_of_week(now);
        self.day = Day::today();
        if (&time, &date) != (&self.minute, &self.date) {
            (self.minute, self.date) = (time, date);
            self.clocks.clear();
        }
        self.draw_clocks();
    }

    /// Draws the clock for the displays that have none yet.
    fn draw_clocks(&mut self) {
        if matches!(self.state, State::Open) {
            self.clocks.clear();
            return;
        }
        for display in &self.displays {
            let (date, time, font) = (&self.date, &self.minute, self.kit.font());
            let key = display.scale.to_bits();
            let draw = || Clock::draw(date, time, font, display.scale);
            self.clocks.entry(key).or_insert_with(draw);
        }
    }

    fn take_news(&mut self, news: News) -> Task<Message> {
        match news {
            News::Arrived(_) if self.is_quiet => {}
            News::Arrived(note) => {
                self.notes.retain(|(id, _)| *id != note.id);
                self.notes.insert(0, (note.id, None));
                let id = note.id;
                let name = note.desktop.unwrap_or(note.app);
                let find = tokio::task::spawn_blocking(move || apps::icon(&[name]));
                return Task::perform(find, move |icon| Message::Icon(id, icon.ok().flatten()));
            }
            News::Gone(id) => self.notes.retain(|(known, _)| *known != id),
        }
        Task::none()
    }

    fn ask_calendars(&mut self) -> Task<Message> {
        let was = self.asked_calendars;
        if was.is_some_and(|at| self.now - at < CALENDARS) {
            return Task::none();
        }
        self.asked_calendars = Some(self.now);
        self.coming.clear();
        Task::perform(calendars::ask_what_comes(), |found| {
            Message::Coming(found.unwrap_or_else(|why| {
                eprintln!("The calendars don't show: {why}");
                Vec::new()
            }))
        })
    }

    /// What comes next today, as parts of the day, and the time of the first
    fn next(&self) -> (Vec<f32>, Option<String>) {
        let now = jiff::ZonedDateTime::now().datetime();
        let later = self.coming.iter();
        let later = later.filter(|start| **start > now && start.date() == now.date());
        let starts: Vec<_> = later.copied().collect();
        let first = starts.first().map(|start| self.formats.time(*start, false));
        let part = |start: &jiff::civil::DateTime| {
            (f32::from(start.hour()) * 60.0 + f32::from(start.minute())) / 1440.0
        };
        (starts.iter().map(part).collect(), first)
    }

    // The picture

    fn view(&self, window: window::Id) -> Element<'_, Message> {
        let screen = self.screens.iter().find(|it| it.window == window);
        let display = screen.and_then(|it| it.display.as_ref());
        let display = self.displays.iter().find(|it| Some(&it.name) == display);
        let Some(display) = display else {
            // Until it is known which one this is. Nothing of the desktop may show.
            let color = Color::from_rgb8(0x22, 0x36, 0x5c);
            return container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_: &Theme| color.into())
                .into();
        };
        let is_after = screen.is_some_and(|it| it.is_after);
        // The lock itself stays whole until it is gone
        let way = match self.state {
            State::Leaving(Some(since)) if is_after => (self.now - since).as_secs_f32(),
            _ => 0.0,
        };
        let size = display.size;
        let shift = ((size.height - DESIGN) * 0.4).max(-90.0);
        let paper = self.papers.get(&display.name);
        let scene = Scene {
            paper: paper.cloned().unwrap_or_default(),
            clock: self.clocks.get(&display.scale.to_bits()),
            top: CLOCK_TOP + shift,
            // It goes where the panel's own clock is
            to: if self.edge == Edge::Bottom {
                size.height - 25.0
            } else {
                25.0
            },
            seen: self.seen.at(self.now),
            way,
        };
        let shown = self.seen.at(self.now) * (1.0 - part(way, 0.0, 0.2));
        let mut all = stack![scene];
        if shown > 0.0 {
            all = all.push(self.view_middle(size, shift, shown));
            all = all.push(self.view_corner(shown));
        }
        all.into()
    }

    fn view_middle(&self, size: Size, shift: f32, shown: f32) -> Element<'_, Message> {
        let part = |content: Element<'static, Message>, height: f32| {
            container(content).center_x(Length::Fill).height(height)
        };
        let hint = self.hint();
        let white = Color::WHITE.scale_alpha(shown);
        let hint = self.kit.words(hint, 14.0, white);
        let mut below = column![].spacing(14).align_x(Alignment::Center);
        if !self.notes.is_empty() {
            below = below.push(self.view_notes(shown));
        }
        if let Some(song) = &self.song
            && size.height >= 700.0
        {
            below = below.push(self.view_song(song, shown));
        }
        column![
            space().height(DAY_TOP + shift),
            part(self.view_day(shown), 128.0),
            container(self.view_field(shown))
                .center_x(Length::Fill)
                .height(FIELD.height + 14.0),
            container(hint).center_x(Length::Fill).height(56),
            container(below).center_x(Length::Fill),
        ]
        .width(Length::Fill)
        .into()
    }

    fn hint(&self) -> String {
        match self.look {
            Look::Checking(_) => "One moment".to_owned(),
            Look::Closed(_) => "Too many wrong passwords".to_owned(),
            Look::Wrong(_) if self.tells.is_none() => "That password isn’t right".to_owned(),
            // What it says can be about the question, such as why it asks again
            Look::Typing if let Some(prompt) = self.question() => {
                let words = self.tells.as_deref().into_iter().chain([&*prompt.words]);
                words.collect::<Vec<_>>().join("  ·  ")
            }
            _ if self.tells.is_some() => self.tells.clone().unwrap_or_default(),
            Look::Wrong(_) => String::new(),
            Look::Typing if self.caps => "Caps Lock is on".to_owned(),
            Look::Typing if self.is_free => "Press Enter to unlock".to_owned(),
            Look::Typing if self.typed.is_empty() => "Type your password".to_owned(),
            Look::Typing => String::new(),
        }
    }

    /// The day from midnight to midnight, up to now, with what is still to come
    fn view_day(&self, shown: f32) -> Element<'static, Message> {
        let Some(day) = self.day else {
            return space().into();
        };
        let white = Color::WHITE.scale_alpha(shown);
        let now = day.now / 1440.0;
        let (marks, next) = self.next();
        let line = Field {
            bar: Color::WHITE,
            empty: Color::from_rgba(1.0, 1.0, 1.0, 0.75),
            dots: Dots::Line(now),
            shown,
        };
        let sky = if day.is_dark(day.now) {
            Icon::Dark
        } else {
            Icon::Brightness
        };
        let ink = Color::from_rgb8(0x22, 0x36, 0x5c).scale_alpha(shown);
        let knob = container(self.kit.sized(sky, ink, 10.0))
            .center(16)
            .style(move |_: &Theme| container::Style {
                border: border::rounded(8),
                ..container::Style::from(white)
            });
        let mut all = stack![container(line).padding(padding::top(3))];
        let gold = Color::from_rgb8(0xff, 0xd5, 0x8a).scale_alpha(shown);
        for mark in marks {
            let mark_line = container(space())
                .width(4)
                .height(12)
                .style(move |_: &Theme| container::Style {
                    border: border::rounded(2),
                    ..container::Style::from(gold)
                });
            all = all.push(pin(mark_line).x(mark * DAY_WIDTH - 2.0).y(2));
        }
        all = all.push(pin(knob).x(now * DAY_WIDTH - 8.0).y(0));
        let next = next.map_or_else(String::new, |time| format!("Next at {time}"));
        column![
            all.width(DAY_WIDTH).height(16),
            self.kit.words(next, 14.0, white)
        ]
        .spacing(12)
        .align_x(Alignment::Center)
        .into()
    }

    fn view_field(&self, shown: f32) -> Element<'_, Message> {
        let kit = self.kit;
        let now = self.now;
        let count = self.count.at(now);
        let (accent, empty) = (kit.accent_color(), kit.dots_color());
        let field = |bar, dots| Field {
            bar,
            empty,
            dots,
            shown,
        };
        let question = self.question();
        let is_ready = self.look == Look::Typing
            && (!self.typed.is_empty() || self.is_free || question.is_some());
        let content: Element<'_, Message> = match self.look {
            Look::Closed(until) => {
                let left = until.saturating_duration_since(now).as_secs_f32();
                let words = format!("Try again in {} s", left.ceil().max(1.0));
                let line = field(accent, Dots::Line(left / PAUSE as f32));
                let words = kit.words(words, 14.0, kit.quiet_color().scale_alpha(shown));
                row![words, line]
                    .spacing(18)
                    .align_y(Alignment::Center)
                    .into()
            }
            // Nobody knows how long it takes, so it gets slower and never arrives
            Look::Checking(since) => {
                let part = 1.0 - (-(now - since).as_secs_f32() / 0.9).exp();
                field(accent, Dots::Line(0.94 * part)).into()
            }
            Look::Wrong(_) => field(kit.danger_color(), Dots::Letters(count)).into(),
            Look::Typing if question.is_some_and(|prompt| !prompt.is_hidden) => {
                let ink = kit.text().scale_alpha(shown);
                container(kit.words(self.typed.letters(), 14.0, ink))
                    .width(Length::Fill)
                    .clip(true)
                    .into()
            }
            Look::Typing => field(kit.text(), Dots::Letters(count)).into(),
        };
        let mut line = Row::new().spacing(14).align_y(Alignment::Center);
        if self.caps {
            line = line.push(kit.sized(Icon::CapsLock, accent.scale_alpha(shown), 18.0));
        }
        line = line.push(content);
        if matches!(self.look, Look::Closed(_)) {
            line = line.push(space().width(6));
        } else {
            let (back, ink) = if is_ready {
                (accent, kit.on_accent())
            } else {
                (kit.control_color(), kit.quiet_color())
            };
            let arrow = container(kit.sized(Icon::Forward, ink.scale_alpha(shown), 18.0))
                .center(36)
                .style(move |_: &Theme| container::Style {
                    border: border::rounded(18),
                    ..container::Style::from(back.scale_alpha(shown))
                });
            line = line.push(mouse_area(arrow).on_press(Message::Submit));
        }
        let pill = self
            .pill(line, FIELD.height / 2.0, shown)
            .width(FIELD.width)
            .height(FIELD.height)
            .align_y(Alignment::Center)
            .padding(padding::left(20).right(8));
        let aside = match self.look {
            Look::Wrong(at) => shake((now - at).as_secs_f32() / SHAKE.as_secs_f32()),
            _ => 0.0,
        };
        // Room on both sides to move in
        container(pin(pill).x(12.0 + aside))
            .width(FIELD.width + 24.0)
            .height(FIELD.height)
            .into()
    }

    /// Something small on the wallpaper, in the colours of the panel
    fn pill<'a>(
        &self,
        content: impl Into<Element<'a, Message>>,
        radius: f32,
        shown: f32,
    ) -> container::Container<'a, Message> {
        let kit = self.kit;
        container(content).style(move |_: &Theme| container::Style {
            background: Some(kit.surface_color().scale_alpha(shown).into()),
            border: Border {
                color: kit.line_color().scale_alpha(shown),
                width: 1.0,
                radius: radius.into(),
            },
            shadow: Shadow {
                color: Color::BLACK.scale_alpha(0.3 * shown),
                offset: Vector::new(0.0, 10.0),
                blur_radius: 30.0,
            },
            ..container::Style::default()
        })
    }

    fn view_notes(&self, shown: f32) -> Element<'_, Message> {
        let kit = self.kit;
        let mut line = Row::new().spacing(8).align_y(Alignment::Center);
        let pictures = self
            .notes
            .iter()
            .filter_map(|(_, picture)| picture.as_ref());
        for picture in pictures.take(2) {
            let picture: Element<'_, Message> = match picture {
                Picture::Image(handle) => image(handle.clone())
                    .width(24)
                    .height(24)
                    .opacity(shown)
                    .into(),
                Picture::Svg(handle) => svg(handle.clone())
                    .width(24)
                    .height(24)
                    .opacity(shown)
                    .into(),
            };
            line = line.push(picture);
        }
        let words = format!("{} new, shown after you unlock", self.notes.len());
        line = line.push(kit.words(words, 13.5, kit.text().scale_alpha(shown)));
        self.pill(line, 19.0, shown)
            .height(38)
            .align_y(Alignment::Center)
            .padding([0, 14])
            .into()
    }

    fn view_song<'a>(&'a self, song: &'a Song, shown: f32) -> Element<'a, Message> {
        let kit = self.kit;
        let (text, quiet) = (
            kit.text().scale_alpha(shown),
            kit.quiet_color().scale_alpha(shown),
        );
        let cover: Element<'_, Message> = match &song.cover {
            Some(cover) => image(cover.clone())
                .width(34)
                .height(34)
                .content_fit(ContentFit::Cover)
                .border_radius(17)
                .opacity(shown)
                .into(),
            None => container(kit.sized(Icon::Music, quiet, 17.0))
                .center(34)
                .into(),
        };
        let fit = |words: &str, size| kit.fit_in(words, size, 170.0, kit.font());
        let words = column![
            kit.words(fit(&song.title, 13.5), 13.5, text),
            kit.words(fit(&song.artist, 11.5), 11.5, quiet),
        ]
        .width(Length::Fill);
        let button = |icon, wish, can: bool| {
            let ink = if can { text } else { quiet };
            let icon = container(kit.sized(icon, ink, 17.0)).center(30);
            let area = mouse_area(icon);
            if can {
                area.on_press(Message::Ask(wish))
            } else {
                area
            }
        };
        let play = if song.is_playing {
            Icon::Pause
        } else {
            Icon::Play
        };
        let line = row![
            cover,
            words,
            row![
                button(Icon::Previous, players::Wish::Previous, song.has_previous),
                button(play, players::Wish::PlayOrPause, true),
                button(Icon::Next, players::Wish::Next, song.has_next),
            ]
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        self.pill(line, 23.0, shown)
            .width(FIELD.width)
            .height(46)
            .align_y(Alignment::Center)
            .padding(padding::left(6).right(10))
            .into()
    }

    /// The layout, the network, the battery, and a button to sleep
    fn view_corner(&self, shown: f32) -> Element<'_, Message> {
        let kit = self.kit;
        let ink = kit.text().scale_alpha(shown);
        let mut line = Row::new().spacing(10).align_y(Alignment::Center);
        let mut left = 3;
        if self.layouts.len() > 1
            && let Some(layout) = self.layouts.get(self.layout)
        {
            left = 12;
            line = line.push(kit.words(layout.as_str(), 13.0, ink));
        }
        if let Some(icon) = self.system.network_icon() {
            left = 12;
            line = line.push(kit.sized(icon, ink, 16.0));
        }
        if let Some(battery) = &self.batteries.own {
            left = 12;
            line = line.push(kit.sized(battery.icon(), ink, 18.0));
            line = line.push(kit.words(format!("{:.0} %", battery.percent), 13.0, ink));
        }
        let sleep = container(kit.sized(Icon::Dark, ink, 16.0)).center(28);
        line = line.push(mouse_area(sleep).on_press(Message::Sleep));
        let pill = self
            .pill(line, 17.0, shown)
            .height(34)
            .align_y(Alignment::Center)
            .padding(padding::left(left).right(3));
        container(pill).align_right(Length::Fill).padding(8).into()
    }
}

impl Talk {
    fn answer(&mut self, secret: Secret) {
        self.asks = None;
        self.was_needed = true;
        // If it is gone, it says so itself
        let _ = self.answers.send(secret);
    }
}

const SHAKE: Duration = Duration::from_millis(360);

/// How far to the side something is that shakes, from 0 to 1 of the way
fn shake(way: f32) -> f32 {
    const PLACES: [(f32, f32); 5] = [
        (0.0, 0.0),
        (0.25, -9.0),
        (0.6, 7.0),
        (0.85, -3.0),
        (1.0, 0.0),
    ];
    let mut pairs = PLACES.windows(2);
    let pair = pairs.find_map(|pair| match pair {
        [from, to] if (from.0..=to.0).contains(&way) => Some((*from, *to)),
        _ => None,
    });
    let Some((from, to)) = pair else {
        return 0.0;
    };
    let part = (way - from.0) / (to.0 - from.0);
    from.1 + (to.1 - from.1) * (part * part * (3.0 - 2.0 * part))
}

/// Whether the light for Caps Lock is on, on any keyboard
fn has_caps_lock() -> bool {
    let lights = fs::read_dir("/sys/class/leds").into_iter().flatten();
    let mut lights = lights.flatten().map(|light| light.path());
    lights.any(|light| {
        light.to_string_lossy().ends_with("::capslock")
            && fs::read_to_string(light.join("brightness")).is_ok_and(|on| on.trim() != "0")
    })
}

/// `bluecosm-lock now` locks. A second start changes nothing, since this must not close.
fn asked() -> impl Stream<Item = Message> {
    single::wishes(NAME).filter_map(async |wish| match wish.as_deref() {
        Ok(NOW) => Some(Message::Wish(Wish::Lock)),
        Ok(_) => None,
        Err(why) => {
            eprintln!("`{NAME} {NOW}` won't lock the screen: {why}");
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_question_gets_its_own_answer() {
        let (_, receiver) = shell::channel();
        let (mut lock, _) = Program::new(receiver, None);
        let (answers, get) = mpsc::channel();
        lock.talk = Some(Talk {
            number: 1,
            answers,
            asks: None,
            was_needed: false,
        });
        let ask = |words: &str, is_hidden| {
            Says::Asks(Prompt {
                words: words.to_owned(),
                is_hidden,
            })
        };
        // Typed before the question, but it is for the password alone
        lock.typed.push("open");
        let _ = lock.submit();
        lock.hear(1, ask("Verification code:", true));
        assert!(get.try_recv().is_err());
        assert_eq!(
            (lock.look, lock.hint()),
            (Look::Typing, "Verification code:".to_owned())
        );
        lock.typed.push("123");
        let _ = lock.submit();
        assert_eq!(get.try_recv().unwrap().letters(), "123");
        assert!(matches!(lock.look, Look::Checking(_)));
        lock.hear(1, ask("Password:", true));
        assert_eq!(get.try_recv().unwrap().letters(), "open");
        // Enter alone is an answer too, but not as a password
        lock.hear(1, Says::Tells("Plug your key in".to_owned()));
        lock.hear(1, ask("Press Enter", false));
        assert_eq!(lock.hint(), "Plug your key in  ·  Press Enter");
        let _ = lock.submit();
        assert!(get.try_recv().unwrap().is_empty());
        lock.hear(1, ask("Password:", true));
        assert_eq!(lock.look, Look::Typing);
        let _ = lock.submit();
        assert!(get.try_recv().is_err());
    }

    #[test]
    fn a_shake_starts_and_ends_in_the_middle() {
        assert_eq!((shake(0.0), shake(1.0), shake(3.0)), (0.0, 0.0, 0.0));
        assert!(shake(0.25) < -8.0 && shake(0.6) > 6.0);
    }
}
