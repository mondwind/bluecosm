//! The panel: islands at the edge of the screen for workspaces, the hub, the quick menu and applets.
//!
//! It runs for as long as the session. A click on an applet opens its menu inside its island, and a
//! right click lets everything be arranged. Running it a second time closes it.

#[path = "bar/arrange.rs"]
mod arrange;
#[path = "bar/clips.rs"]
mod clips;
#[path = "bar/faces.rs"]
mod faces;
#[path = "bar/hub.rs"]
mod hub;
#[path = "bar/inbox.rs"]
mod inbox;
#[path = "bar/menus.rs"]
mod menus;
#[path = "bar/pointing.rs"]
mod pointing;
#[path = "bar/pops.rs"]
mod pops;
#[path = "bar/status.rs"]
mod status;
#[path = "bar/tray.rs"]
mod tray;
mod widgets;

use std::{
    collections::HashMap,
    process::Command,
    time::{Duration, Instant},
};

use bluecosm_core::config::{DARK_MODE, DO_NOT_DISTURB, SCREEN_KEYBOARD_ALWAYS};
use bluecosm_core::desktop::panel::{Appearance, Applet, Edge, Panel, Place, Shape};
use bluecosm_core::hardware::keyboard::{self, Layout, Source, Typing};
use bluecosm_core::hardware::levels;
use bluecosm_core::hardware::power::{self, Batteries, Battery};
use bluecosm_core::hardware::system::Part;
use bluecosm_core::locale::clock::{self, Extras};
use bluecosm_core::locale::quiet::{self, Quiet};
use bluecosm_core::locale::region::{Formats, Languages};
use bluecosm_core::single;
use bluecosm_core::watch::{self, Part as Setup};
use bluecosm_ui::apps::Picture;
use bluecosm_ui::kit::{self, Colors, GlassTarget};
use bluecosm_ui::motion::Motion;
use bluecosm_ui::services::desk::{self, Asking, Desk, Wish};
use bluecosm_ui::services::notify;
use bluecosm_ui::services::quick_menu::{self, Menu};
use bluecosm_ui::services::seat;
use bluecosm_ui::services::sound::Direction;
use bluecosm_ui::themes;
use bluecosm_ui::widgets::blur::BlurFrame;
use bluecosm_ui::widgets::hub::Tab;
use bluecosm_ui::widgets::islands::{self, Islands, Open, Setting, Unfold};
use iced::{
    Color, Element, Length, Size, Subscription, Task, Theme, keyboard as keys,
    widget::{container, mouse_area, space, stack},
    window,
};
use iced_exwlshell::{
    daemon,
    redraw::Scope,
    reexport::{
        Anchor, KeyboardInteractivity, Layer, LayerSize, NewLayerShellSettings, OutputOption,
    },
    settings::{ExWlSettings, LayerShellSettings, StartMode},
    to_layer_message,
};
use iced_wayland_subscriber::shell::{self, ShellEvent, ShellReceiver};
use jiff::ZonedDateTime;

use status::Load;

const NAME: &str = "bluecosm-panel";
/// What a second start can ask for
const HUB: &str = "hub";
/// Between two turns of the wheel that go to another workspace
const TURN: Duration = Duration::from_millis(220);
/// How long the panel waits before it hides
const LEAVES: Duration = Duration::from_millis(600);
/// How often it measures how busy the computer is, if that is in the panel
const MEASURE: Duration = Duration::from_secs(3);

/// The panel on one display
struct Screen {
    window: window::Id,
    display: String,
    size: Size,
    /// The menu that shows, also while it closes
    menu: Option<Opened>,
    /// How far that is open
    open: Unfold,
    /// The menu before it, which still closes in another island
    leaving: Option<(Opened, Unfold)>,
    /// How much it looks like one line, and how far it has moved out of the screen
    strip: Motion,
    hidden: Motion,
    is_pointed: bool,
    /// Whether it is above a window in full screen, for a moment
    is_raised: bool,
    /// When the pointer left
    left: Instant,
    /// Whether the surface covers the screen, for a menu
    is_grown: bool,
    /// Whether it takes the keyboard, and clicks anywhere. It doesn't if only pointing opened the
    /// menu.
    takes_all: bool,
    keyboard: KeyboardInteractivity,
    /// The space that windows keep clear of
    zone: i32,
    /// Where the surface is, and how high
    layout: (Edge, u32),
    /// When the wheel last went to another workspace
    turned: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Opened {
    place: Place,
    applet: Applet,
}

impl Screen {
    /// The menu in the island at this place, and how far that is open
    fn menu_at(&self, place: Place, now: Instant) -> Option<(Opened, Open)> {
        let menu = self.menu.map(|menu| (menu, self.open));
        let mut menus = menu.into_iter().chain(self.leaving);
        let (menu, open) = menus.find(|(menu, _)| menu.place == place)?;
        Some((menu, open.at(now)))
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.open.is_moving(now)
            || self.leaving.is_some_and(|(_, open)| open.is_moving(now))
            || self.strip.is_moving(now)
            || self.hidden.is_moving(now)
    }
}

struct Bar {
    receiver: ShellReceiver,
    panel: Panel,
    /// Palette for the panel bar itself (respects `frosted_panel` and panel opacity)
    kit: Colors,
    /// Palette for open applet menus, hub, and arranging tray (respects `frosted_applets`)
    menu_kit: Colors,
    hub: hub::Hub,
    pointing: pointing::Pointing,
    screens: Vec<Screen>,
    /// Everything that is connected, whether it has the panel or not
    displays: Vec<(String, Size)>,
    now: Instant,
    quick: Menu,
    desk: Desk,
    asking: Option<Asking>,
    /// The icons of apps by their names. None if one has none.
    pictures: HashMap<String, Option<Picture>>,
    time: ZonedDateTime,
    /// What shows next to it
    extras: Extras,
    languages: Languages,
    formats: Formats,
    first_day: usize,
    /// How many months the calendar is away from this one
    months: i32,
    sources: Vec<Source>,
    source: usize,
    /// The full names of all layouts, for the menu
    layouts: Vec<Layout>,
    batteries: Batteries,
    quiet: Quiet,
    load: Load,
    awake: Option<status::Awake>,
    /// Whether COSMIC's on-screen keyboard is to show
    has_keyboard: bool,
    tray: tray::Tray,
    notes: inbox::Notes,
    copied: clips::Copied,
    /// The size of islands, and how square they are at the edge
    gap: Motion,
    square: Motion,
    /// What takes the place of the clock for a moment
    pops: pops::Pops,
    /// When it looks again whether something has to go, if that is planned
    looks_at: Option<Instant>,
    /// Whether what is on screen has to be drawn again
    draws: bool,
    arranges: bool,
    chosen: Option<Applet>,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Display(String, Size),
    DisplayGone(String),
    Desk(desk::Update),
    Wish(Wish),
    TileAll(bool),
    /// To the next workspace of this window's display, or the one before
    Turn(window::Id, f32),
    Quick(quick_menu::Message),
    /// Opens the menu of an applet, or closes it
    Open(window::Id, Place, Applet),
    CloseMenu,
    Frame,
    /// Something that can be seen has changed
    Draw,
    /// Another minute, or another second if the clock shows them
    Tick,
    /// This was set up in another way
    Setup(Setup),
    /// Time to see whether something has to go
    Look,
    Measure,
    Languages(Languages),
    Batteries(Batteries),
    Pictures(Vec<(String, Option<Picture>)>),
    Source(usize),
    Layouts(Vec<Layout>),
    ChooseSource(usize),
    Month(i32),
    Quiet(Option<quiet::Length>),
    PowerMode(power::Mode),
    Awake,
    ScreenKeyboard,
    Tray(tray::Message),
    Inbox(inbox::Message),
    Pops(pops::Message),
    Clips(clips::Message),
    Hub(hub::Message),
    Pointing(pointing::Message),
    Volume(i32),
    Mute,
    Start(&'static [&'static str]),
    Settings(&'static str),
    LogOut,
    Point(window::Id, bool),
    Arrange(bool),
    Choose(Applet),
    Drop(Applet, Option<(Place, usize)>),
    Put(Applet, Place),
    Add(Applet),
    Text(Applet),
    Shape(Shape),
    Reset,
    Done(Result<(), String>),
    Nothing,
    Quit,
}

fn main() -> Result<(), iced_exwlshell::Error> {
    if let Some(wish) = std::env::args().nth(1) {
        // For a shortcut on the keyboard
        if wish != HUB {
            eprintln!("`{NAME} {HUB}` opens the hub. Nothing else can be asked for.");
        } else if !single::ask(NAME, HUB) {
            eprintln!("The panel doesn't run, so there is no hub to open.");
        }
        return Ok(());
    }
    if single::close_running(NAME) {
        return Ok(());
    }
    let (sender, receiver) = shell::channel();
    daemon(
        move || Bar::new(receiver.clone()),
        || NAME.to_owned(),
        Bar::update,
        Bar::view,
    )
    .redraw_scope(scope)
    .subscription(Bar::subscription)
    .style(|_, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::BLACK,
    })
    .scale_factor(|bar, _| bar.panel.size.scale())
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

/// What a message changes on screen. Most news can't be seen, so it asks for a new picture itself if
/// it can. See PERFORMANCE.md.
fn scope(message: &Message) -> Scope {
    if is_quiet(message) {
        Scope::None
    } else {
        Scope::All
    }
}

fn is_quiet(message: &Message) -> bool {
    use quick_menu::Message as Quick;
    match message {
        Message::Quick(message) => matches!(
            message,
            Quick::Sound(_)
                | Quick::News(_)
                | Quick::System(..)
                | Quick::Changed(_)
                | Quick::Setting(_)
        ),
        Message::Hub(message) => hub::is_quiet(message),
        Message::Tray(message) => matches!(
            message,
            tray::Message::Update(_)
                | tray::Message::Rows(..)
                | tray::Message::Changed
                | tray::Message::Point(..)
        ),
        Message::Desk(_)
        | Message::Setup(_)
        | Message::Look
        | Message::Measure
        | Message::Batteries(_)
        | Message::Source(_)
        | Message::Point(..)
        | Message::Pointing(_)
        | Message::Inbox(inbox::Message::Update(_))
        | Message::Pops(_)
        | Message::Clips(clips::Message::Update(_))
        | Message::Done(_)
        | Message::Nothing => true,
        _ => false,
    }
}

fn text_of(result: Result<(), impl std::fmt::Display>) -> Message {
    Message::Done(result.map_err(|why| why.to_string()))
}

impl Bar {
    fn new(receiver: ShellReceiver) -> (Self, Task<Message>) {
        bluecosm_shell::i18n::init();
        let (quick, read) = Menu::new();
        let panel = Panel::read();
        let languages = Languages::default();
        let mut bar = Self {
            receiver,
            kit: kit::colors(true),
            menu_kit: kit::colors(true),
            hub: hub::Hub::new(),
            pointing: pointing::Pointing::default(),
            screens: Vec::new(),
            displays: Vec::new(),
            now: Instant::now(),
            quick,
            desk: Desk::default(),
            asking: None,
            pictures: HashMap::new(),
            time: ZonedDateTime::now(),
            extras: Extras::default(),
            formats: Formats::of("en_US", None),
            languages,
            first_day: 0,
            months: 0,
            sources: Typing::read().sources(),
            source: 0,
            layouts: Vec::new(),
            batteries: Batteries::default(),
            quiet: Quiet::default(),
            load: Load::default(),
            awake: None,
            has_keyboard: SCREEN_KEYBOARD_ALWAYS.read(),
            tray: tray::Tray::default(),
            notes: inbox::Notes::default(),
            copied: clips::Copied::default(),
            gap: Motion::new(gap(&panel), 320),
            square: Motion::new(square(&panel), 320),
            pops: pops::Pops::new(),
            looks_at: None,
            draws: false,
            arranges: false,
            chosen: None,
            panel,
        };
        bar.read_look();
        bar.read_time();
        let first = Task::batch([
            read.map(Message::Quick),
            Task::perform(Languages::read(), Message::Languages),
        ]);
        (bar, first)
    }

    fn subscription(&self) -> Subscription<Message> {
        let frames = if self.is_moving() {
            window::frames().map(|_| Message::Frame)
        } else {
            Subscription::none()
        };
        let shell = self.receiver.listen().filter_map(|event| match event {
            ShellEvent::OutputAdded(output) | ShellEvent::OutputUpdated(output) => {
                let (width, height) = output.logical_size?;
                let size = Size::new(width as f32, height as f32);
                Some(Message::Display(output.name.clone()?, size))
            }
            ShellEvent::OutputRemoved(output) => Some(Message::DisplayGone(output.name.clone()?)),
            _ => None,
        });
        // A field that is in use takes Escape for itself, and what is open is to close at once
        let escape = iced::event::listen_with(|event, _, _| match event {
            iced::Event::Keyboard(keys::Event::KeyPressed {
                key: keys::Key::Named(keys::key::Named::Escape),
                ..
            }) => Some(Message::CloseMenu),
            _ => None,
        });
        let hub_keys = keys::listen().filter_map(|event| match event {
            keys::Event::KeyPressed { key, .. } => {
                let key = match key {
                    keys::Key::Named(keys::key::Named::ArrowLeft) => hub::Key::Left,
                    keys::Key::Named(keys::key::Named::ArrowRight) => hub::Key::Right,
                    keys::Key::Named(keys::key::Named::ArrowDown) => hub::Key::Down,
                    keys::Key::Named(keys::key::Named::Space) => hub::Key::Space,
                    _ => return None,
                };
                Some(Message::Hub(hub::Message::Key(key)))
            }
            _ => None,
        });
        let songs = if self.panel.hub.has(Tab::Music) {
            Subscription::run(bluecosm_ui::services::players::follow)
                .map(|song| Message::Hub(hub::Message::Song(song)))
        } else {
            Subscription::none()
        };
        let drops = if self.panel.hub.has(Tab::Shelf) {
            let follow =
                || bluecosm_ui::services::drops::follow(iced_exwlshell::get_wlconnection());
            Subscription::run(follow)
                .map(|event| Message::Hub(hub::Message::Shelf(hub::shelf::Do::Drag(event))))
        } else {
            Subscription::none()
        };
        let seconds = self.extras.seconds || self.hub.counts(&self.panel.hub);
        let clips = if self.keeps_clips() {
            Subscription::run(bluecosm_ui::services::clips::follow)
                .map(|update| Message::Clips(clips::Message::Update(update)))
        } else {
            Subscription::none()
        };
        let load = if self.panel.place_of(Applet::SystemLoad).is_some() {
            #[expect(clippy::disallowed_methods, reason = "nobody tells how busy it is")]
            let times = iced::time::every(MEASURE);
            times.map(|_| Message::Measure)
        } else {
            Subscription::none()
        };
        let levels = if self.panel.shows_volume {
            Subscription::run(levels::follow)
                .map(|level| Message::Pops(pops::Message::Level(level)))
        } else {
            Subscription::none()
        };
        Subscription::batch([
            frames,
            clips,
            songs,
            drops,
            shell,
            escape,
            hub_keys,
            load,
            self.follow_tray(),
            self.quick.subscription(&self.needs()).map(Message::Quick),
            Subscription::run_with(&Setup::ALL[..], watch::follow).map(Message::Setup),
            Subscription::run_with(seconds, clock::ticks).map(|()| Message::Tick),
            Subscription::run(power::follow).map(Message::Batteries),
            Subscription::run(asked),
            Subscription::run(crate::widgets::tray::follow)
                .map(|update| Message::Tray(tray::Message::Update(update))),
            Subscription::run(notify::follow).map(|news| match news {
                notify::News::Serves(service) => Message::Pops(pops::Message::Serves(service)),
                notify::News::Lost => Message::Pops(pops::Message::Lost),
                notify::News::Update(update) => Message::Inbox(inbox::Message::Update(update)),
            }),
            levels,
            Subscription::run(desk::follow).map(Message::Desk),
            Subscription::run(seat::layout).map(Message::Source),
        ])
    }

    /// The parts of the system that are on screen
    fn needs(&self) -> Vec<Part> {
        let mut needs = if self.shows(Applet::QuickMenu) {
            self.quick.needs()
        } else {
            // For the symbol of the quick menu, which is always there
            vec![Part::Network]
        };
        let others = [
            (Part::Networks, self.shows(Applet::Network)),
            (
                Part::Bluetooth,
                self.panel.place_of(Applet::Bluetooth).is_some()
                    // It may be airplane mode
                    || self.quick.system.wifi.as_ref().is_some_and(|wifi| !wifi.on)
                    || self.hub.at.is_some() && self.hub.tab == Tab::Bluetooth,
            ),
            // A battery that is low offers to save power
            (
                Part::PowerMode,
                self.shows(Applet::Battery)
                    || self.batteries.own.as_ref().is_some_and(Battery::is_low),
            ),
        ];
        for (part, is_needed) in others {
            if is_needed && !needs.contains(&part) {
                needs.push(part);
            }
        }
        needs
    }

    /// Whether the menu of an applet is open somewhere
    fn shows(&self, applet: Applet) -> bool {
        let mut menus = self.screens.iter().filter_map(|screen| screen.menu);
        menus.any(|menu| menu.applet == applet)
    }

    /// The same, or still closes
    fn is_seen(&self, applet: Applet) -> bool {
        let mut leaving = self.screens.iter().filter_map(|screen| screen.leaving);
        self.shows(applet) || leaving.any(|(menu, _)| menu.applet == applet)
    }

    fn is_moving(&self) -> bool {
        let now = self.now;
        self.gap.is_moving(now)
            || self.hub.is_moving(now)
            || self.tray.is_moving(now)
            || self.notes.is_moving(now)
            || self.pops.is_moving(now)
            || self.square.is_moving(now)
            || self.screens.iter().any(|screen| screen.is_moving(now))
    }

    fn read_look(&mut self) {
        let dark = match self.panel.appearance {
            Appearance::MatchDesktop => DARK_MODE.read(),
            Appearance::Light => false,
            Appearance::Dark => true,
        };
        let base = themes::look(dark);
        let opacity = self.panel.opacity as f32 / 100.0;
        self.kit = base.for_panel(opacity);
        self.menu_kit = base.for_glass(GlassTarget::Applets);
    }

    fn read_time(&mut self) {
        self.formats = Formats::of(&self.languages.region, clock::has_24_hours());
        let usual = || self.formats.usual_first_day();
        self.first_day = clock::first_day().unwrap_or_else(usual);
        self.extras = Extras::read();
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        self.draws = false;
        let is_drawn = !is_quiet(&message);
        let task = self.act(message);
        let settle = self.settle();
        self.forget_clips();
        let draw = if !is_drawn && (self.draws || self.is_moving()) {
            Task::done(Message::Draw)
        } else {
            Task::none()
        };
        let look = [
            self.look_later(),
            self.look_outside(),
            self.look_at_calendars(),
            self.look_at_files(),
            self.forget_cleared(),
        ];
        Task::batch([task, settle, draw].into_iter().chain(look))
    }

    /// Comes back when something has been on screen for long enough.
    fn look_later(&mut self) -> Task<Message> {
        let now = self.now;
        let leaves = self
            .screens
            .iter()
            .filter(|screen| self.panel.hides && !screen.is_pointed && now - screen.left < LEAVES);
        let leaves = leaves.map(|screen| screen.left + LEAVES);
        let Some(next) = leaves.chain(self.pops.until()).min() else {
            return Task::none();
        };
        if self.looks_at.is_some_and(|planned| planned <= next) {
            return Task::none();
        }
        self.looks_at = Some(next);
        Task::perform(tokio::time::sleep_until(next.into()), |()| Message::Look)
    }

    fn has_open_menu(&self) -> bool {
        self.screens.iter().any(|screen| screen.menu.is_some())
    }

    fn act(&mut self, message: Message) -> Task<Message> {
        let now = self.now;
        match message {
            Message::Display(name, size) => {
                self.displays.retain(|(known, _)| *known != name);
                self.displays.push((name, size));
                return self.fit_displays();
            }
            Message::DisplayGone(name) => {
                self.displays.retain(|(known, _)| *known != name);
                return self.fit_displays();
            }
            Message::Desk(desk::Update::Ready(asking)) => self.asking = Some(asking),
            Message::Desk(desk::Update::Desk(desk)) => {
                let titles = self.panel.place_of(Applet::WindowName).is_some();
                let areas = self.panel.window_lines;
                self.draws = !desk.looks_like(&self.desk, titles, areas);
                self.desk = desk;
                return self.find_pictures();
            }
            Message::Wish(wish) => {
                let keep_open = matches!(wish, Wish::Tile(..));
                if let Some(asking) = &self.asking {
                    asking.ask(&wish);
                }
                if !keep_open && self.has_open_menu() {
                    self.close();
                }
            }
            Message::TileAll(tiled) => {
                if let Some(asking) = &self.asking {
                    for space in &self.desk.workspaces {
                        asking.ask(&Wish::Tile(space.id.clone(), tiled));
                    }
                }
            }
            Message::Turn(window, by) => self.turn(window, by),
            Message::Quick(quick_menu::Message::Close) => self.close(),
            Message::Quick(message) => {
                let (before, glance) = (self.quick.system.clone(), self.quick.glance());
                let is_sound = matches!(message, quick_menu::Message::Sound(_));
                if matches!(message, quick_menu::Message::Changed(_)) {
                    self.draws |= self.hub.busy.take().is_some();
                }
                let task = self.quick.update(message).map(Message::Quick);
                self.look_at_sound();
                self.look_at_radios();
                let in_menu = self.has_open_menu() && (is_sound || before != self.quick.system);
                self.draws |= in_menu || glance != self.quick.glance();
                return task;
            }
            Message::Pointing(message) => return self.update_pointing(message),
            Message::Hub(message) => return self.update_hub(message),
            Message::Open(window, place, applet) => return self.open(window, place, applet),
            Message::CloseMenu if self.arranges => return self.act(Message::Arrange(false)),
            Message::CloseMenu => self.close(),
            Message::Frame | Message::Draw | Message::Nothing => {}
            Message::Quit => return iced::exit(),
            Message::Tick => {
                self.time = ZonedDateTime::now();
                let task = self.look_at_timer();
                self.tidy_shelf();
                // Without the service that turns it off, this does
                if self.quiet.until.is_some() || quiet::HOURS.read() {
                    self.read_quiet();
                }
                return task;
            }
            Message::Setup(part) => return self.set_up(part),
            Message::Look => self.looks_at = None,
            Message::Measure => {
                let glance = |load: &Load| (load.processor * 100.0).round();
                let before = glance(&self.load);
                self.load.measure();
                self.draws = self.shows(Applet::SystemLoad) || glance(&self.load) != before;
            }
            Message::Languages(languages) => {
                self.languages = languages;
                self.read_time();
            }
            Message::Batteries(batteries) => {
                let glance = |batteries: &Batteries| {
                    let own = batteries.own.as_ref();
                    own.map(|own| (own.percent.round(), own.is_plugged_in()))
                };
                self.draws = if self.shows(Applet::Battery) {
                    batteries != self.batteries
                } else {
                    glance(&batteries) != glance(&self.batteries)
                };
                self.batteries = batteries;
                self.look_at_charge();
            }
            Message::Pictures(pictures) => self.pictures.extend(pictures),
            Message::Source(source) => {
                self.draws = self.source != source;
                self.source = source;
                return self.look_at_layout(source);
            }
            Message::Layouts(layouts) => {
                self.layouts = layouts;
                self.name_layout();
            }
            Message::ChooseSource(source) => {
                let choose = tokio::task::spawn_blocking(move || {
                    seat::choose(source).map_err(|why| why.to_string())
                });
                return Task::perform(choose, |done| {
                    text_of(done.unwrap_or_else(|why| Err(why.to_string())))
                });
            }
            Message::Month(by) => self.months = if by == 0 { 0 } else { self.months + by },
            Message::Quiet(length) => match quiet::turn(length) {
                Ok(quiet) => {
                    self.quiet = quiet;
                    self.quick.do_not_disturb = quiet.is_on;
                    self.look_at_quiet();
                }
                Err(why) => return Task::done(text_of(Err(why))),
            },
            Message::PowerMode(mode) => {
                let change = bluecosm_core::hardware::system::Change::PowerMode(mode);
                return self.act(Message::Quick(quick_menu::Message::Change(change)));
            }
            Message::Awake => {
                if self.awake.take().is_none() {
                    match status::Awake::start() {
                        Ok(awake) => self.awake = Some(awake),
                        Err(why) => return Task::done(text_of(Err(why))),
                    }
                }
            }
            Message::ScreenKeyboard => {
                let shows = !self.has_keyboard;
                if let Err(why) = status::show_keyboard(shows) {
                    return Task::done(text_of(Err(why)));
                }
                self.has_keyboard = shows;
                // An open menu would take the keys
                self.close();
            }
            Message::Tray(message) => return self.update_tray(message),
            Message::Inbox(message) => {
                self.draws = self.panel.place_of(Applet::Notifications).is_some();
                return self.update_inbox(message);
            }
            Message::Pops(message) => return self.update_pops(message),
            Message::Clips(message) => {
                self.draws = self.shows(Applet::Clipboard);
                self.update_clips(message);
            }
            Message::Volume(by) => {
                if let Some(volume) = self.quick.sound.volume() {
                    let volume = volume.saturating_add_signed(by).min(100);
                    return self.act(Message::Quick(quick_menu::Message::Volume(volume)));
                }
            }
            Message::Mute => {
                let mute = quick_menu::Message::Mute(Direction::Output);
                return self.act(Message::Quick(mute));
            }
            Message::Start(command) => {
                self.close();
                let start = Command::new(command[0]).args(&command[1..]).spawn();
                if let Err(why) = start {
                    eprintln!("{} didn't start: {why}", command[0]);
                }
            }
            Message::Settings(page) => {
                self.close();
                let arguments = (!page.is_empty()).then(|| page.to_owned());
                let arguments: Vec<_> = arguments.into_iter().collect();
                if let Err(why) = quick_menu::open_settings(&arguments) {
                    eprintln!("The settings didn't open: {why}");
                }
            }
            Message::LogOut => {
                self.close();
                return Task::perform(bluecosm_core::locale::region::log_out(), text_of);
            }
            Message::Point(window, on) => {
                if let Some(screen) = self.screens.iter_mut().find(|it| it.window == window) {
                    screen.is_pointed = on;
                    screen.left = now;
                }
            }
            Message::Done(done) => {
                if let Err(why) = done {
                    eprintln!("That didn't work: {why}");
                }
            }
            message => return self.arrange(message),
        }
        Task::none()
    }

    /// Reads what was set up in another way.
    fn set_up(&mut self, part: Setup) -> Task<Message> {
        match part {
            Setup::Panel => {
                let panel = Panel::read();
                if panel == self.panel {
                    return Task::none();
                }
                self.panel = panel;
                if !self.panel.opens_on_hover {
                    // It was open by pointing, which doesn't close it any more
                    self.pointing.hold();
                }
                self.read_look();
                self.read_quiet();
                self.draws = true;
                return self.fit_displays();
            }
            Setup::Look => {
                self.read_look();
                self.draws = true;
                return self.act(Message::Quick(quick_menu::Message::Setting(part)));
            }
            Setup::Quiet => self.read_quiet(),
            Setup::Clock => {
                clock::forget_zone();
                self.time = ZonedDateTime::now();
                self.read_time();
                self.draws = true;
            }
            Setup::Typing => {
                let sources = Typing::read().sources();
                self.draws = sources != self.sources;
                self.sources = sources;
            }
            Setup::Touchpad => self.look_at_touchpad(),
            Setup::ScreenKeyboard => {
                // It has a button of its own to hide it
                let shows = SCREEN_KEYBOARD_ALWAYS.read();
                self.draws = shows != self.has_keyboard;
                self.has_keyboard = shows;
            }
            Setup::Dock | Setup::Wallpaper | Setup::TitleBars | Setup::GnomeApps => {}
        }
        Task::none()
    }

    fn read_quiet(&mut self) {
        // Only the bell needs to know more than whether it is on
        let quiet = if self.panel.place_of(Applet::Notifications).is_some() {
            quiet::look()
        } else {
            Ok(Quiet {
                is_on: DO_NOT_DISTURB.read(),
                ..Quiet::default()
            })
        };
        match quiet {
            Ok(quiet) => {
                self.draws |= quiet != self.quiet;
                self.quiet = quiet;
                self.quick.do_not_disturb = quiet.is_on;
                self.look_at_quiet();
            }
            Err(why) => eprintln!("Do Not Disturb can't be read: {why}"),
        }
    }

    fn find_pictures(&mut self) -> Task<Message> {
        let mut new = Vec::new();
        for window in &self.desk.windows {
            if !self.pictures.contains_key(&window.app) {
                self.pictures.insert(window.app.clone(), None);
                new.push(window.app.clone());
            }
        }
        if new.is_empty() {
            return Task::none();
        }
        let find = tokio::task::spawn_blocking(move || {
            let find = |name: String| {
                let picture = bluecosm_ui::apps::icon(std::slice::from_ref(&name));
                (name, picture)
            };
            new.into_iter().map(find).collect()
        });
        Task::perform(find, |found| Message::Pictures(found.unwrap_or_default()))
    }

    fn turn(&mut self, window: window::Id, by: f32) {
        let Some(screen) = self.screens.iter_mut().find(|it| it.window == window) else {
            return;
        };
        if by == 0.0 || self.now - screen.turned < TURN {
            return;
        }
        let spaces: Vec<_> = self.desk.on(&screen.display).collect();
        let Some(active) = spaces.iter().position(|space| space.is_active) else {
            return;
        };
        let next = if by < 0.0 {
            active + 1
        } else {
            active.wrapping_sub(1)
        };
        if let Some((space, asking)) = spaces.get(next).zip(self.asking.as_ref()) {
            asking.ask(&Wish::Go(space.id.clone()));
            screen.turned = self.now;
        }
    }

    fn open(&mut self, window: window::Id, place: Place, applet: Applet) -> Task<Message> {
        if self.arranges {
            self.chosen = (self.chosen != Some(applet)).then_some(applet);
            return Task::none();
        }
        self.click(window, place, applet)
    }

    /// Opens a menu, and closes any other.
    fn show(&mut self, window: window::Id, opened: Opened) -> Task<Message> {
        self.hub.closed();
        self.unfold(window, opened);
        self.months = 0;
        if opened.applet == Applet::QuickMenu {
            // Not when it closes, since that can still be seen
            self.quick.tidy();
        }
        match opened.applet {
            Applet::InputSource => self.find_layouts(),
            _ => Task::none(),
        }
    }

    /// Reads the full names of all layouts, unless that happened already.
    fn find_layouts(&self) -> Task<Message> {
        if !self.layouts.is_empty() {
            return Task::none();
        }
        let find = tokio::task::spawn_blocking(keyboard::layouts);
        Task::perform(find, |found| Message::Layouts(found.unwrap_or_default()))
    }

    /// Lets an island grow for its menu.
    fn unfold(&mut self, window: window::Id, opened: Opened) {
        let now = self.now;
        self.pointing.opened(window, opened);
        // Another menu in the same island doesn't always move
        self.draws = true;
        for screen in &mut self.screens {
            if screen.window != window {
                screen.open.go(false, now);
                continue;
            }
            let was = screen.menu.filter(|_| screen.open.at(now).is_out());
            if was.is_none_or(|was| was.place != opened.place) {
                // The one in the other island closes while this one opens. If this is where the one
                // before that still closes, it turns around.
                let back = screen.leaving.take();
                let back = back.filter(|(menu, _)| menu.place == opened.place);
                screen.leaving = was.map(|was| (was, screen.open));
                if let Some((_, open)) = &mut screen.leaving {
                    open.go(false, now);
                }
                screen.open = back.map(|(_, open)| open).unwrap_or_default();
            }
            screen.menu = Some(opened);
            screen.open.go(true, now);
        }
    }

    fn close(&mut self) {
        self.hub.closed();
        self.pointing.closed();
        for screen in &mut self.screens {
            screen.open.go(false, self.now);
        }
    }

    /// Gives every display that is to have a panel one, and takes it from others.
    fn fit_displays(&mut self) -> Task<Message> {
        let wants = |name: &str| self.panel.display.as_deref().is_none_or(|it| it == name);
        // A display that isn't there now must not leave the computer without a panel
        let is_there = self.displays.iter().any(|(name, _)| wants(name));
        let wanted: Vec<_> = self
            .displays
            .iter()
            .filter(|(name, _)| !is_there || wants(name))
            .cloned()
            .collect();
        let mut tasks = Vec::new();
        let open = self.pointing.open;
        if open.is_some_and(|(window, _)| {
            let screen = self.screens.iter().find(|screen| screen.window == window);
            screen.is_some_and(|screen| wanted.iter().all(|(name, _)| *name != screen.display))
        }) {
            // It goes with its display
            self.close();
        }
        self.screens.retain(|screen| {
            let stays = wanted.iter().any(|(name, _)| *name == screen.display);
            if !stays {
                tasks.push(Task::done(Message::RemoveWindow(screen.window)));
            }
            stays
        });
        for (name, size) in wanted {
            if let Some(screen) = self.screens.iter_mut().find(|it| it.display == name) {
                screen.size = size;
                continue;
            }
            let zone = self.zone(0.0);
            let (window, open) = Message::layershell_open(NewLayerShellSettings {
                size: LayerSize::fill_width(self.height()),
                layer: Layer::Top,
                anchor: self.anchor(),
                exclusive_zone: Some(zone),
                keyboard_interactivity: KeyboardInteractivity::None,
                output_option: OutputOption::OutputName(name.clone()),
                namespace: Some(NAME.to_owned()),
                ..NewLayerShellSettings::default()
            });
            tasks.push(open);
            self.screens.push(Screen {
                window,
                display: name,
                size,
                menu: None,
                open: Unfold::default(),
                leaving: None,
                strip: Motion::new(0.0, 320),
                hidden: Motion::new(0.0, 300),
                is_pointed: false,
                is_raised: false,
                left: self.now,
                is_grown: false,
                takes_all: false,
                keyboard: KeyboardInteractivity::None,
                zone,
                layout: (self.panel.edge, self.height()),
                turned: self.now,
            });
        }
        Task::batch(tasks)
    }

    fn anchor(&self) -> Anchor {
        let edge = match self.panel.edge {
            Edge::Top => Anchor::Top,
            Edge::Bottom => Anchor::Bottom,
        };
        edge | Anchor::Left | Anchor::Right
    }

    /// How high the surface is without a menu. It has room for the panel in every shape.
    fn height(&self) -> u32 {
        let height = self.panel.gap as f32 + islands::HEIGHT;
        (height * self.panel.size.scale()).ceil() as u32
    }

    /// The space that windows keep clear of
    fn zone(&self, strip: f32) -> i32 {
        if self.panel.hides {
            return 0;
        }
        let gap = if strip > 0.5 { 0.0 } else { gap(&self.panel) };
        ((gap + islands::HEIGHT) * self.panel.size.scale()).ceil() as i32
    }

    /// Brings everything on its way to where it belongs, and the surfaces to their sizes.
    fn settle(&mut self) -> Task<Message> {
        let now = self.now;
        self.gap.go(gap(&self.panel), now);
        self.square.go(square(&self.panel), now);
        let mut tasks = vec![self.tidy_pops()];
        let is_held = self.pointing.is_held || self.arranges;
        for index in 0..self.screens.len() {
            let screen = &self.screens[index];
            let strip = f32::from(u8::from(self.is_one_line(screen)));
            // A window in full screen covers the panel, so it comes in above that when there is news
            let is_covered = self.is_covered(screen);
            let comes = is_covered && (self.pops.shows_news() || screen.menu.is_some());
            let stays = screen.is_pointed
                || screen.menu.is_some()
                || self.arranges
                || self.pops.shows()
                || now - screen.left < LEAVES;
            let hides = if is_covered {
                !comes
            } else {
                self.panel.hides && !stays
            };
            let (zone, height, window) = (self.zone(strip), self.height(), screen.window);
            let anchor = self.anchor();
            // COSMIC gives windows the new space only when the size of a panel changes with it
            let height = height + strip as u32 + 2 * u32::from(self.panel.hides);

            let screen = &mut self.screens[index];
            screen.strip.go(strip, now);
            screen.hidden.go(f32::from(u8::from(hides)), now);
            let is_raised = comes || is_covered && screen.is_raised && screen.hidden.is_moving(now);
            if screen.is_raised != is_raised {
                screen.is_raised = is_raised;
                let layer = if is_raised {
                    Layer::Overlay
                } else {
                    Layer::Top
                };
                tasks.push(Task::done(Message::LayerChange { id: window, layer }));
                self.draws = true;
            }
            if !screen.open.opens() && !screen.open.is_moving(now) {
                screen.menu = None;
            }
            screen.leaving = screen.leaving.filter(|(_, open)| open.is_moving(now));
            if screen.zone != zone {
                screen.zone = zone;
                tasks.push(Task::done(Message::ExclusiveZoneChange {
                    id: window,
                    zone_size: zone,
                }));
            }
            let grows = screen.menu.is_some() || screen.leaving.is_some() || self.arranges;
            let height = if grows {
                screen.size.height as u32
            } else {
                height
            };
            if screen.layout != (self.panel.edge, height) {
                screen.layout = (self.panel.edge, height);
                tasks.push(Task::done(Message::LayoutChange {
                    id: window,
                    anchor,
                    size: LayerSize::fill_width(height),
                }));
            }
            screen.is_grown = grows;
            let takes_all = grows && is_held;
            screen.takes_all = takes_all;
            let keyboard = match (takes_all, grows) {
                // For Escape
                (true, _) => KeyboardInteractivity::Exclusive,
                // A click in the menu is to give it the keyboard, even if there is no window
                (_, true) => KeyboardInteractivity::OnDemand,
                _ => KeyboardInteractivity::None,
            };
            if screen.keyboard != keyboard {
                screen.keyboard = keyboard;
                tasks.push(Task::done(Message::KeyboardInteractivityChange {
                    id: window,
                    keyboard_interactivity: keyboard,
                }));
            }
        }
        self.turn_pops();
        Task::batch(tasks)
    }

    /// Whether a window in full screen is in front of the panel
    fn is_covered(&self, screen: &Screen) -> bool {
        self.desk.active_on(&screen.display).is_some_and(|space| {
            let mut windows = self.desk.windows_on(&space.id);
            windows.any(|window| {
                window.is_full_screen
                    && !window.is_minimized
                    && window.areas.contains_key(&screen.display)
            })
        })
    }

    fn is_one_line(&self, screen: &Screen) -> bool {
        let is_maximized = || {
            let Some(space) = self.desk.active_on(&screen.display) else {
                return false;
            };
            self.desk
                .windows_on(&space.id)
                .any(|window| window.is_maximized)
        };
        self.panel.shape == Shape::OneLine || (self.panel.one_line_when_maximized && is_maximized())
    }

    fn view(&self, window: window::Id) -> Element<'_, Message> {
        let Some(screen) = self.screens.iter().find(|it| it.window == window) else {
            return space().into();
        };
        let strip = if screen.is_raised {
            0.0
        } else {
            screen.strip.at(self.now)
        };
        let setting = Setting {
            edge: self.panel.edge,
            menus: self.panel.menus,
            gap: self.gap.at(self.now) * (1.0 - strip),
            square: self.square.at(self.now).max(strip),
            strip,
            hidden: screen.hidden.at(self.now),
            scale: self.panel.size.scale(),
            arranges: self.arranges,
            height: screen.size.height / self.panel.size.scale(),
            is_open: screen.takes_all,
        };
        let islands = Islands::new(self.islands(screen), self.kit, setting)
            .on_outside(if self.arranges {
                Message::Nothing
            } else {
                Message::CloseMenu
            })
            .on_right(Message::Arrange(!self.arranges))
            .on_point(move |pointed| Message::Pointing(pointing::Message::Pointed(window, pointed)))
            .on_drop(Message::Drop);
        let mut content = stack![islands];
        if self.arranges {
            let below = setting.gap + islands::HEIGHT + 12.0;
            let (padding, align) = match self.panel.edge {
                Edge::Top => (iced::padding::top(below), iced::Top),
                Edge::Bottom => (iced::padding::bottom(below), iced::Bottom),
            };
            let tray = BlurFrame::new(self.arranging(), 14.0, self.menu_kit.is_glass())
                .scale(self.panel.size.scale());
            let tray = iced::widget::opaque(tray);
            let tray = container(tray).padding(padding);
            content = content.push(
                tray.center_x(Length::Fill)
                    .height(Length::Fill)
                    .align_y(align),
            );
        }
        mouse_area(content)
            .on_enter(Message::Point(window, true))
            .on_exit(Message::Point(window, false))
            .into()
    }
}

/// A second start closes the panel, or opens the hub.
fn asked() -> impl futures::Stream<Item = Message> {
    futures::StreamExt::filter_map(single::wishes(NAME), async |wish| match wish.as_deref() {
        Ok("") => Some(Message::Quit),
        Ok(HUB) => Some(Message::Hub(hub::Message::Toggle)),
        Ok(wish) => {
            eprintln!("Something asked for {wish}, which isn't there");
            None
        }
        Err(why) => {
            eprintln!("Starting this again won't close the panel: {why}");
            None
        }
    })
}

/// Between the islands and the edge of the screen
fn gap(panel: &Panel) -> f32 {
    match panel.shape {
        Shape::Islands => panel.gap as f32,
        Shape::Notches | Shape::OneLine => 0.0,
    }
}

fn square(panel: &Panel) -> f32 {
    f32::from(u8::from(panel.shape != Shape::Islands))
}
