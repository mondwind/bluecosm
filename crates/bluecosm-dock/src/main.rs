//! The dock and the launcher.
//!
//! It runs for as long as the session. `bluecosm-dock launcher` opens the launcher of the one that
//! runs, or closes it.

mod bar;
mod glimpse;
mod launcher;
mod peek;

use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    process::Command,
    sync::Arc,
    time::{Duration, Instant},
};

use bluecosm_core::config::DARK_MODE;
use bluecosm_core::desktop::dock::{self, Background, Dock, Edge, Hide, Output, Size as DockSize};
use bluecosm_core::desktop::entries::{self, Entry};
use bluecosm_core::desktop::finder;
use bluecosm_core::hardware::system::{self, Details, System};
use bluecosm_core::locale::quiet;
use bluecosm_core::locale::region::Formats;
use bluecosm_core::single;
use bluecosm_core::watch::{self, Part};
use bluecosm_shell::fl;
use bluecosm_ui::apps::{self, App, Picture};
use bluecosm_ui::defaults::Defaults;
use bluecosm_ui::kit::{self, Colors, GlassTarget, Icon};
use bluecosm_ui::motion::{Motion, Pull, Slide, Spring};
use bluecosm_ui::services::desk::{self, Asking, Desk, Window, Wish};
use bluecosm_ui::services::drops::{self, Event as Held};
use bluecosm_ui::services::inbox::{self, Update as News};
use bluecosm_ui::services::quick_menu::open_settings;
use bluecosm_ui::themes;
use bluecosm_ui::widgets::blur::BlurFrame;
use iced::{
    Alignment, Color, Element, Length, Point, Size, Subscription, Task, Theme, keyboard as keys,
    widget::{Column, column, container, mouse_area, opaque, pin, row, space, stack},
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
use wayland_client::backend::ObjectId;

use bar::{Action, Bar, Button, Cell, Plan, Setting, Target};
use launcher::{Does, Launcher, Sources};
use peek::Peek;

const NAME: &str = "bluecosm-dock";
/// What a second start can ask for
const LAUNCHER: &str = "launcher";
/// The room beside the dock for what it shows next to an app
const BESIDE: f32 = 232.0;
/// How long the pointer rests on an app before its windows show, and how long it may be gone
const OPENS: Duration = Duration::from_millis(280);
const CLOSES: Duration = Duration::from_millis(220);
/// How long the pointer is gone before the dock hides again
const LEAVES: Duration = Duration::from_millis(500);
/// How long an app may take to show a window. After this it probably never does.
const STARTS: Duration = Duration::from_secs(12);
const MENU: f32 = 236.0;

/// An app in the dock
struct Item {
    /// The name of its desktop file, or what its windows call themselves
    key: String,
    name: String,
    picture: Option<Picture>,
    is_pinned: bool,
    /// The one in use last comes first
    windows: Vec<Window>,
    shown: Spring,
    started: Option<Instant>,
}

/// The dock on one display
struct Screen {
    window: window::Id,
    display: String,
    size: Size,
    hidden: Spring,
    pointed: Option<Target>,
    /// When the pointer left
    left: Instant,
    peek: Option<Peek>,
    /// The space that windows keep clear of, and how the surface is
    zone: i32,
    layout: (Edge, u32),
}

/// What a right click opened
struct Menu {
    window: window::Id,
    display: String,
    /// The app that it is about, or the dock itself
    app: Option<String>,
    /// The middle of it, along the dock
    at: f32,
    open: Motion,
}

struct Program {
    receiver: ShellReceiver,
    now: Instant,
    /// Palette for dock applet popups (right-click menu and window previews; respects `frosted_applets`)
    kit: Colors,
    /// Palette for the launcher (respects `frosted_system_interface`)
    launcher_kit: Colors,
    /// For the dock bar itself (respects `frosted_panel`, dock appearance, and dock opacity)
    dock_kit: Colors,
    dock: Dock,
    is_on: bool,
    pinned: Vec<String>,
    apps: Vec<App>,
    has_apps: bool,
    /// Icons of windows whose app isn't installed
    pictures: HashMap<String, Option<Picture>>,
    desk: Desk,
    asking: Option<Asking>,
    /// The windows in the order in which they were used, the last one first
    recent: Vec<ObjectId>,
    items: Vec<Item>,
    displays: Vec<(String, Size)>,
    screens: Vec<Screen>,
    /// New notifications by app, with their numbers
    news: HashMap<String, HashSet<u32>>,
    entries: HashMap<String, Entry>,
    menu: Option<Menu>,
    /// Which apps can open the files that are held over the dock. None if there are none.
    held: Option<Option<HashSet<String>>>,
    held_at: Option<Point>,
    launcher: Launcher,
    launcher_window: Option<window::Id>,
    formats: Formats,
    /// Counts what it waits for, so that only the last one happens
    waits: u32,
    looks_at: Option<Instant>,
    draws: bool,
}

#[to_layer_message(multi)]
#[derive(Debug, Clone)]
enum Message {
    Display(String, Size),
    DisplayGone(String),
    Desk(desk::Update),
    /// The dock or a theme was set up in another way
    Setup,
    Apps(Arc<Vec<App>>),
    Pictures(Vec<(String, Option<Picture>)>),
    Dock(window::Id, Action),
    /// The pointer has rested for long enough, or was gone for long enough
    Rested(u32, window::Id),
    Glimpses(window::Id, Vec<(String, iced::widget::image::Handle)>),
    Show(ObjectId),
    News(News),
    Entry(String, Entry),
    Held(Held),
    CanOpen(HashSet<String>),
    Menu(Choice),
    CloseMenu,
    Launcher(launcher::Message),
    ToggleLauncher,
    CloseLauncher,
    /// What someone types comes here now
    Ready,
    Escape,
    Frame,
    /// Something that can be seen has changed
    Draw,
    /// Time to see whether something has to go
    Look,
    Nothing,
    Quit,
}

/// What a right click offers
#[derive(Debug, Clone)]
enum Choice {
    New,
    Pin(bool),
    Close,
    Settings,
}

fn main() -> Result<(), iced_exwlshell::Error> {
    match std::env::args().nth(1).as_deref() {
        // For a shortcut on the keyboard
        Some(LAUNCHER) => {
            if !single::ask(NAME, LAUNCHER) {
                eprintln!("The dock doesn't run, so there is no launcher to open.");
                std::process::exit(1);
            }
            return Ok(());
        }
        Some(_) => {
            eprintln!("`{NAME} {LAUNCHER}` opens the launcher.");
            return Ok(());
        }
        None => {}
    }
    if single::close_running(NAME) {
        return Ok(());
    }
    let (sender, receiver) = shell::channel();
    daemon(
        move || Program::new(receiver.clone()),
        || NAME.to_owned(),
        Program::update,
        Program::view,
    )
    .redraw_scope(|message: &Message| {
        if is_quiet(message) {
            Scope::None
        } else {
            Scope::All
        }
    })
    .subscription(Program::subscription)
    .style(|_, _: &Theme| iced::theme::Style {
        background_color: Color::TRANSPARENT,
        text_color: Color::BLACK,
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

/// Most news can't be seen, so it asks for a new picture itself if it can. See PERFORMANCE.md.
fn is_quiet(message: &Message) -> bool {
    matches!(
        message,
        Message::Desk(_)
            | Message::Setup
            | Message::Apps(_)
            | Message::Pictures(_)
            | Message::Rested(..)
            | Message::News(_)
            | Message::Entry(..)
            | Message::Look
            | Message::Nothing
    )
}

impl Program {
    fn new(receiver: ShellReceiver) -> (Self, Task<Message>) {
        bluecosm_shell::i18n::init();
        let mut program = Self {
            receiver,
            now: Instant::now(),
            kit: kit::colors(true),
            launcher_kit: kit::colors(true),
            dock_kit: kit::colors(true),
            dock: Dock::default(),
            is_on: false,
            pinned: Vec::new(),
            apps: Vec::new(),
            has_apps: false,
            pictures: HashMap::new(),
            desk: Desk::default(),
            asking: None,
            recent: Vec::new(),
            items: Vec::new(),
            displays: Vec::new(),
            screens: Vec::new(),
            news: HashMap::new(),
            entries: HashMap::new(),
            menu: None,
            held: None,
            held_at: None,
            launcher: Launcher::default(),
            launcher_window: None,
            formats: Formats::of_env(),
            waits: 0,
            looks_at: None,
            draws: false,
        };
        program.read();
        (program, find_apps())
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
        // The field for words would take some of these for itself
        let keys = iced::event::listen_with(|event, _, _| {
            // The field is only there once its window has been drawn
            if let iced::Event::Window(window::Event::Opened { .. } | window::Event::Focused) =
                event
            {
                return Some(Message::Ready);
            }
            let iced::Event::Keyboard(keys::Event::KeyPressed { key, modifiers, .. }) = event
            else {
                return None;
            };
            let keys::Key::Named(key) = key else {
                return None;
            };
            use keys::key::Named;
            let message = match key {
                Named::ArrowDown => launcher::Message::Move(1),
                Named::ArrowUp => launcher::Message::Move(-1),
                Named::Tab if modifiers.shift() => launcher::Message::Move(-1),
                Named::Tab => launcher::Message::Move(1),
                Named::Enter => launcher::Message::Do(None),
                Named::Escape => return Some(Message::Escape),
                _ => return None,
            };
            Some(Message::Launcher(message))
        });
        let keys = if self.launcher_window.is_some() || self.menu.is_some() {
            keys
        } else {
            Subscription::none()
        };
        let docks = if self.is_on {
            let follow = || drops::follow_closely(iced_exwlshell::get_wlconnection());
            Subscription::batch([
                Subscription::run(follow).map(Message::Held),
                Subscription::run(inbox::follow).map(Message::News),
                Subscription::run(entries::follow).map(|(app, entry)| Message::Entry(app, entry)),
            ])
        } else {
            Subscription::none()
        };
        Subscription::batch([
            frames,
            shell,
            keys,
            docks,
            Subscription::run_with(&[Part::Look, Part::Dock][..], watch::follow)
                .map(|_| Message::Setup),
            Subscription::run(desk::follow).map(Message::Desk),
            Subscription::run(asked),
        ])
    }

    fn read(&mut self) {
        self.dock = Dock::read().unwrap_or_else(Dock::usual);
        self.is_on = dock::is_on();
        self.pinned = dock::pinned();
        let dark = DARK_MODE.read();
        let base = themes::look(dark);
        self.kit = base.for_glass(GlassTarget::Applets);
        self.launcher_kit = base.for_glass(GlassTarget::System);
        let dock_base = match self.dock.background {
            Background::Light => themes::look(false),
            Background::Dark => themes::look(true),
            Background::ThemeDefault | Background::Color(_) => base,
        };
        self.dock_kit = dock_base.for_panel(self.dock.opacity);
    }

    fn is_moving(&self) -> bool {
        let now = self.now;
        self.items
            .iter()
            .any(|item| item.shown.is_moving(now) || item.started.is_some())
            || self.launcher_window.is_some() && self.launcher.is_moving(now)
            || self
                .menu
                .as_ref()
                .is_some_and(|menu| menu.open.is_moving(now))
            || self.screens.iter().any(|screen| {
                let peek = screen.peek.as_ref();
                screen.hidden.is_moving(now) || peek.is_some_and(|peek| peek.is_moving(now))
            })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        self.now = Instant::now();
        self.draws = false;
        let is_drawn = !is_quiet(&message);
        let was_moving = self.is_moving();
        let task = self.act(message);
        let settle = self.settle();
        let draw = if !is_drawn && (self.draws || !was_moving && self.is_moving()) {
            Task::done(Message::Draw)
        } else {
            Task::none()
        };
        Task::batch([task, settle, draw, self.look_later()])
    }

    fn act(&mut self, message: Message) -> Task<Message> {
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
            Message::Desk(desk::Update::Desk(desk)) => return self.take_desk(desk),
            Message::Setup => {
                let before = (self.dock.clone(), self.is_on);
                self.read();
                self.arrange();
                self.draws = true;
                if before != (self.dock.clone(), self.is_on) {
                    return self.fit_displays();
                }
            }
            Message::Apps(apps) => {
                self.apps = Arc::unwrap_or_clone(apps);
                self.has_apps = true;
                self.arrange();
                self.draws = true;
                self.find_again();
                return self.find_pictures();
            }
            Message::Pictures(pictures) => {
                self.pictures.extend(pictures);
                self.arrange();
                self.draws = true;
            }
            Message::Dock(window, action) => return self.on_dock(window, action),
            Message::Rested(wait, window) if wait == self.waits => return self.rested(window),
            Message::Glimpses(window, pictures) => {
                if let Some(peek) = self.screen(window).and_then(|screen| screen.peek.as_mut()) {
                    peek.pictures.extend(pictures);
                }
            }
            Message::Show(id) => {
                self.ask(&Wish::Show(id));
                self.close_peeks();
            }
            Message::News(news) => self.take_news(news),
            Message::Entry(app, entry) => {
                let key = apps::of_window(&self.apps, &app).map_or(app, |app| app.id.clone());
                if entry == Entry::default() {
                    self.draws = self.entries.remove(&key).is_some();
                } else {
                    self.draws = self.entries.insert(key, entry.clone()) != Some(entry);
                }
            }
            Message::Held(held) => return self.take_held(held),
            Message::CanOpen(apps) => {
                if let Some(held) = &mut self.held {
                    *held = Some(apps);
                }
            }
            Message::Menu(choice) => return self.choose(&choice),
            Message::CloseMenu => return self.close_menu(),
            Message::Launcher(message) => return self.on_launcher(message),
            Message::ToggleLauncher => {
                return if self.launcher_window.is_some() {
                    self.close_launcher()
                } else {
                    self.open_launcher()
                };
            }
            Message::CloseLauncher => return self.close_launcher(),
            Message::Escape => {
                return if self.menu.is_some() {
                    self.close_menu()
                } else {
                    self.close_launcher()
                };
            }
            Message::Ready if self.launcher_window.is_some() => return Launcher::focus(),
            Message::Look => self.looks_at = None,
            Message::Quit => return iced::exit(),
            _ => {}
        }
        Task::none()
    }

    // What there is

    fn take_desk(&mut self, desk: Desk) -> Task<Message> {
        let used = desk.windows.iter().find(|window| window.is_active);
        if let Some(used) = used {
            self.recent.retain(|id| *id != used.id);
            self.recent.insert(0, used.id.clone());
            // Whoever looks at an app has seen its news
            let key = self.key_of(&used.app);
            self.draws |= self.news.remove(&key).is_some();
        }
        self.recent
            .retain(|id| desk.windows.iter().any(|window| window.id == *id));
        let peeks = self.screens.iter().any(|screen| screen.peek.is_some());
        // Titles only show next to an app, or in the launcher
        self.draws |= !desk.looks_like(&self.desk, peeks, self.dock.autohide == Hide::OnOverlap);
        self.desk = desk;
        self.arrange();
        self.find_again();
        self.find_pictures()
    }

    fn key_of(&self, says: &str) -> String {
        apps::of_window(&self.apps, says).map_or_else(|| says.to_owned(), |app| app.id.clone())
    }

    /// Icons for windows of apps that aren't installed
    fn find_pictures(&mut self) -> Task<Message> {
        if !self.has_apps {
            return Task::none();
        }
        let mut new = Vec::new();
        for item in &self.items {
            if item.picture.is_none() && !self.pictures.contains_key(&item.key) {
                new.push(item.key.clone());
            }
        }
        if new.is_empty() {
            return Task::none();
        }
        self.pictures
            .extend(new.iter().map(|name| (name.clone(), None)));
        let find = tokio::task::spawn_blocking(move || {
            let find = |name: String| {
                let picture = apps::icon(std::slice::from_ref(&name));
                (name, picture)
            };
            new.into_iter().map(find).collect()
        });
        // One that was installed since could have come with a new window
        let again = find_apps();
        let find = Task::perform(find, |found| Message::Pictures(found.unwrap_or_default()));
        Task::batch([find, again])
    }

    /// Brings the apps in the dock up to date. New ones grow, and those that are gone shrink.
    fn arrange(&mut self) {
        let now = self.now;
        let mut wanted: Vec<(String, bool)> = Vec::new();
        for name in &self.pinned {
            let app = apps::of_window(&self.apps, name);
            // One that isn't installed has nothing to show
            if let Some(app) = app
                && !wanted.iter().any(|(key, _)| *key == app.id)
            {
                wanted.push((app.id.clone(), true));
            }
        }
        let mut windows: HashMap<String, Vec<Window>> = HashMap::new();
        for window in &self.desk.windows {
            let key = self.key_of(&window.app);
            if !wanted.iter().any(|(known, _)| *known == key) {
                wanted.push((key.clone(), false));
            }
            windows.entry(key).or_default().push(window.clone());
        }
        // An app that starts is there before its window
        for item in &self.items {
            let starts = item.started.is_some_and(|started| now - started < STARTS);
            if starts && !wanted.iter().any(|(key, _)| *key == item.key) {
                wanted.push((item.key.clone(), false));
            }
        }
        // Until the apps are known, nothing is
        if !self.has_apps {
            return;
        }
        let is_first = self.items.is_empty();
        let mut before = std::mem::take(&mut self.items);
        for (key, is_pinned) in wanted {
            let mut own = windows.remove(&key).unwrap_or_default();
            let place = |window: &Window| {
                let place = self.recent.iter().position(|id| *id == window.id);
                place.unwrap_or(usize::MAX)
            };
            own.sort_by_key(place);
            let old = before.iter().position(|item| item.key == key);
            let old = old.map(|at| before.remove(at));
            let app = self.apps.iter().find(|app| app.id == key);
            let had = old.as_ref().map_or(0, |item| item.windows.len());
            let mut shown = old.as_ref().map_or_else(
                || Spring::new(f32::from(u8::from(is_first)), Pull::firm(0.36)),
                |item| item.shown,
            );
            shown.go(1.0, now);
            let started = old.as_ref().and_then(|item| item.started);
            let started = started.filter(|at| own.len() <= had && now - *at < STARTS);
            let picture = app.and_then(|app| app.icon.clone());
            self.items.push(Item {
                name: app.map_or_else(
                    || own.first().map_or(key.clone(), |window| window.app.clone()),
                    |app| app.name.clone(),
                ),
                picture: picture.or_else(|| self.pictures.get(&key).cloned().flatten()),
                is_pinned,
                windows: own,
                shown,
                started,
                key,
            });
        }
        // The rest leaves where it was, near the end
        for mut item in before {
            item.shown.go(0.0, now);
            item.windows.clear();
            item.started = None;
            if item.shown.is_moving(now) {
                self.items.push(item);
            }
        }
    }

    fn take_news(&mut self, news: News) {
        match news {
            News::Arrived(note) => {
                let name = note.desktop.as_deref().unwrap_or(&note.app);
                let key = self.key_of(name);
                let active = self.desk.windows.iter().find(|window| window.is_active);
                if active.is_some_and(|window| self.key_of(&window.app) == key) {
                    return;
                }
                self.news.entry(key).or_default().insert(note.id);
                self.draws = true;
            }
            News::Gone(id) => {
                for ids in self.news.values_mut() {
                    self.draws |= ids.remove(&id);
                }
                self.news.retain(|_, ids| !ids.is_empty());
            }
        }
    }

    // The displays

    /// Gives every display that is to have the dock one, and takes it from others.
    fn fit_displays(&mut self) -> Task<Message> {
        let mut displays = self.displays.clone();
        displays.sort_by(|(one, _), (other, _)| one.cmp(other));
        let named = match &self.dock.output {
            Output::Name(name) => displays.iter().any(|(it, _)| it == name).then_some(name),
            Output::All | Output::Active => None,
        };
        let wanted: Vec<_> = displays
            .iter()
            .filter(|(name, _)| self.is_on && named.is_none_or(|it| it == name))
            .cloned()
            .collect();
        let mut tasks = Vec::new();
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
            let (zone, layout) = (self.zone(), (self.dock.anchor, self.thickness()));
            let (window, open) = Message::layershell_open(NewLayerShellSettings {
                size: layer_size(layout),
                layer: Layer::Top,
                anchor: anchor(layout.0),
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
                hidden: Spring::new(0.0, Pull::firm(0.38)),
                pointed: None,
                left: self.now,
                peek: None,
                zone,
                layout,
            });
        }
        Task::batch(tasks)
    }

    fn setting(&self, hidden: f32) -> Setting {
        let icon = match self.dock.size {
            DockSize::XS => 28.0,
            DockSize::S => 36.0,
            DockSize::M => 44.0,
            DockSize::L => 56.0,
            DockSize::XL => 72.0,
            DockSize::Custom(size) => size.clamp(16, 128) as f32,
        };
        Setting {
            edge: self.dock.anchor,
            icon,
            gap: if self.dock.anchor_gap {
                // COSMIC's own number is meant for something smaller
                (self.dock.margin as f32).max(8.0)
            } else {
                0.0
            },
            extends: self.dock.expand_to_edges,
            hidden,
        }
    }

    /// How much of the screen the dock itself takes, with its gap
    fn reach(&self) -> f32 {
        Plan::new(&[], self.setting(0.0), f32::MAX).reach()
    }

    /// The space that windows keep clear of
    fn zone(&self) -> i32 {
        if self.dock.hides() {
            0
        } else {
            self.reach().ceil() as i32
        }
    }

    /// How thick the surface is, with the room for what the dock shows next to an app
    fn thickness(&self) -> u32 {
        (self.reach() + BESIDE).ceil() as u32
    }

    fn screen(&mut self, window: window::Id) -> Option<&mut Screen> {
        self.screens.iter_mut().find(|it| it.window == window)
    }

    /// Whether a window is where the dock would be
    fn is_covered(&self, screen: &Screen) -> bool {
        let Some(space) = self.desk.active_on(&screen.display) else {
            return false;
        };
        let reach = self.reach();
        let cells = self.cells();
        let edge = self.dock.anchor;
        let long = if edge.is_side() {
            screen.size.height
        } else {
            screen.size.width
        };
        let plan = Plan::new(&cells, self.setting(0.0), long);
        let area = plan.on_screen(screen.size, reach);
        let mut windows = self.desk.windows_on(&space.id);
        windows.any(|window| {
            let place = window.areas.get(&screen.display);
            window.is_maximized || place.is_some_and(|place| place.intersects(&area))
        })
    }

    /// Brings everything on its way to where it belongs, and the surfaces to their sizes.
    fn settle(&mut self) -> Task<Message> {
        let now = self.now;
        let before = self.items.len();
        let has_ended = |item: &Item| item.shown.to() == 0.0 && !item.shown.is_moving(now);
        self.items.retain(|item| !has_ended(item));
        self.draws |= before != self.items.len();
        let is_late = |item: &Item| item.started.is_some_and(|at| now - at >= STARTS);
        if self.items.iter().any(is_late) {
            self.arrange();
        }
        let mut tasks = Vec::new();
        let (zone, layout) = (self.zone(), (self.dock.anchor, self.thickness()));
        for index in 0..self.screens.len() {
            let screen = &self.screens[index];
            let stays = screen.pointed.is_some()
                || screen.peek.is_some()
                || self.held.is_some()
                || self
                    .menu
                    .as_ref()
                    .is_some_and(|menu| menu.display == screen.display)
                || now - screen.left < LEAVES;
            let hides = match self.dock.autohide {
                Hide::Never => false,
                Hide::Always => !stays,
                Hide::OnOverlap => !stays && self.is_covered(screen),
            };
            let screen = &mut self.screens[index];
            screen.hidden.go(f32::from(u8::from(hides)), now);
            if screen.peek.as_ref().is_some_and(|peek| peek.is_gone(now)) {
                screen.peek = None;
                self.draws = true;
            }
            if screen.zone != zone {
                screen.zone = zone;
                tasks.push(Task::done(Message::ExclusiveZoneChange {
                    id: screen.window,
                    zone_size: zone,
                }));
            }
            if screen.layout != layout {
                screen.layout = layout;
                tasks.push(Task::done(Message::LayoutChange {
                    id: screen.window,
                    anchor: anchor(layout.0),
                    size: layer_size(layout),
                }));
            }
        }
        Task::batch(tasks)
    }

    /// Comes back when the pointer has been gone for long enough, for a dock that hides.
    fn look_later(&mut self) -> Task<Message> {
        if !self.dock.hides() {
            return Task::none();
        }
        let now = self.now;
        let leaves = self.screens.iter();
        let leaves = leaves.filter(|it| it.pointed.is_none() && now - it.left < LEAVES);
        let Some(next) = leaves.map(|screen| screen.left + LEAVES).min() else {
            return Task::none();
        };
        if self.looks_at.is_some_and(|planned| planned <= next) {
            return Task::none();
        }
        self.looks_at = Some(next);
        Task::perform(tokio::time::sleep_until(next.into()), |()| Message::Look)
    }

    // What the pointer does

    fn on_dock(&mut self, window: window::Id, action: Action) -> Task<Message> {
        let now = self.now;
        match action {
            Action::Point(target) => {
                let Some(screen) = self.screen(window) else {
                    return Task::none();
                };
                screen.pointed = target;
                screen.left = now;
                self.waits += 1;
                let wait = self.waits;
                let is_open = self
                    .screens
                    .iter()
                    .any(|it| it.window == window && it.peek.is_some());
                let time = match target {
                    Some(Target::Beside) => return Task::none(),
                    // From one app to the next it follows at once
                    Some(Target::App(_) | Target::All) if is_open => return self.rested(window),
                    Some(Target::App(_) | Target::All) => OPENS,
                    _ => CLOSES,
                };
                Task::perform(tokio::time::sleep(time), move |()| {
                    Message::Rested(wait, window)
                })
            }
            Action::Press(target, button, at) => {
                self.waits += 1;
                self.close_peeks();
                if self.menu.is_some() {
                    return self.close_menu();
                }
                match (target, button) {
                    (Target::App(app), Button::Left) => self.press(app),
                    (Target::App(app), Button::Middle) => {
                        let key = self.items.get(app).map(|item| item.key.clone());
                        key.map_or_else(Task::none, |key| self.start(&key, Vec::new()))
                    }
                    (Target::All, Button::Left) => {
                        run(&["cosmic-app-library"]);
                        Task::none()
                    }
                    (Target::App(_) | Target::All | Target::Back, Button::Right) => {
                        let app = match target {
                            Target::App(app) => self.items.get(app).map(|item| item.key.clone()),
                            _ => None,
                        };
                        self.open_menu(window, app, at)
                    }
                    _ => Task::none(),
                }
            }
        }
    }

    /// Goes to the window of an app, or to its next one, or starts it.
    fn press(&mut self, app: usize) -> Task<Message> {
        let Some(item) = self.items.get(app) else {
            return Task::none();
        };
        let wish = match item.windows.as_slice() {
            [] => {
                let key = item.key.clone();
                return self.start(&key, Vec::new());
            }
            [only] if only.is_active => Wish::Hide(only.id.clone()),
            [last, .., oldest] if last.is_active => Wish::Show(oldest.id.clone()),
            [last, ..] => Wish::Show(last.id.clone()),
        };
        self.ask(&wish);
        Task::none()
    }

    fn ask(&self, wish: &Wish) {
        if let Some(asking) = &self.asking {
            asking.ask(wish);
        }
    }

    /// Starts an app, and shows in the dock that it does.
    fn start(&mut self, key: &str, files: Vec<PathBuf>) -> Task<Message> {
        let Some(app) = self.apps.iter().find(|app| app.id == key).cloned() else {
            return Task::none();
        };
        let now = self.now;
        match self.items.iter_mut().find(|item| item.key == key) {
            Some(item) => item.started = Some(now),
            None => {
                let mut shown = Spring::new(0.0, Pull::firm(0.36));
                shown.go(1.0, now);
                self.items.push(Item {
                    key: key.to_owned(),
                    name: app.name.clone(),
                    picture: app.icon.clone(),
                    is_pinned: false,
                    windows: Vec::new(),
                    shown,
                    started: Some(now),
                });
            }
        }
        if let Err(why) = self.launcher.habits.opened(key) {
            eprintln!("The launcher won't remember this: {why}");
        }
        let start = tokio::task::spawn_blocking(move || {
            if let Err(why) = apps::launch(&app, &files) {
                eprintln!("{} can't be opened: {why}", app.name);
            }
        });
        Task::perform(start, |_| Message::Nothing)
    }

    fn close_peeks(&mut self) {
        for screen in &mut self.screens {
            if let Some(peek) = &mut screen.peek {
                peek.close(self.now);
            }
        }
    }

    /// The pointer stays on something, or is gone.
    fn rested(&mut self, window: window::Id) -> Task<Message> {
        let now = self.now;
        let kit = self.kit;
        let cells = self.cells();
        let Some(index) = self.screens.iter().position(|it| it.window == window) else {
            return Task::none();
        };
        let screen = &self.screens[index];
        let long = long_side(self.dock.anchor, screen.size);
        let plan = Plan::new(&cells, self.setting(0.0), long);
        let is_quiet = self.menu.is_some() || self.held.is_some();
        let (name, windows, middle) = match screen.pointed.filter(|_| !is_quiet) {
            Some(Target::App(app)) => {
                let Some((item, middle)) = self.items.get(app).zip(plan.middle(app)) else {
                    return Task::none();
                };
                let name = if item.started.is_some() {
                    fl!("dock-opening-app", app = item.name.as_str())
                } else {
                    item.name.clone()
                };
                (name, item.windows.clone(), middle)
            }
            Some(Target::All) => {
                let middle = plan.middle_of_all();
                (fl!("dock-all-apps"), Vec::new(), middle)
            }
            Some(Target::Beside) => return Task::none(),
            _ => {
                self.close_peeks();
                self.draws = true;
                return Task::none();
            }
        };
        let is_side = self.dock.anchor.is_side();
        let peek = Peek::new(kit, name, windows, is_side, long);
        let names = peek.windows_without_picture();
        let screen = &mut self.screens[index];
        let peek = peek.after(screen.peek.take(), middle, long, now);
        screen.peek = Some(peek);
        self.draws = true;
        if names.is_empty() {
            return Task::none();
        }
        let take = tokio::task::spawn_blocking(move || {
            // For screens with two pixels to a point too
            let size = (
                peek::PICTURE.width as u32 * 2,
                peek::PICTURE.height as u32 * 2,
            );
            crate::glimpse::take(&names, size)
        });
        Task::perform(take, move |pictures| {
            Message::Glimpses(window, pictures.unwrap_or_default())
        })
    }

    // What is held over the dock

    fn take_held(&mut self, held: Held) -> Task<Message> {
        match held {
            Held::Over(at) => {
                self.held.get_or_insert(None);
                self.held_at = Some(at);
                self.close_peeks();
            }
            Held::Files(files) => {
                let apps = self.apps.clone();
                let find = tokio::task::spawn_blocking(move || able(&apps, &files));
                return Task::perform(find, |apps| Message::CanOpen(apps.unwrap_or_default()));
            }
            Held::Away => {
                self.held = None;
                self.held_at = None;
            }
            Held::Dropped(files) => {
                let key = self.held_app().and_then(|app| self.items.get(app));
                let key = key.map(|item| item.key.clone());
                self.held = None;
                self.held_at = None;
                if let Some(key) = key.filter(|_| !files.is_empty()) {
                    return self.start(&key, files);
                }
            }
            // Nothing is dragged out of the dock to other windows
            Held::Ready(_) | Held::Carries(_) | Held::Carried(_) => {}
        }
        Task::none()
    }

    /// The app that files are held over, if it can open them
    fn held_app(&self) -> Option<usize> {
        let at = self.held_at?;
        let screen = self.screens.first()?;
        let plan = Plan::new(
            &self.cells(),
            self.setting(0.0),
            long_side(self.dock.anchor, screen.size),
        );
        let surface = surface_size(self.dock.anchor, screen.size, self.thickness());
        let Some(Target::App(app)) = plan.under(surface, at) else {
            return None;
        };
        let item = self.items.get(app)?;
        self.can_open(&item.key).then_some(app)
    }

    fn can_open(&self, key: &str) -> bool {
        match &self.held {
            Some(Some(able)) => able.contains(key),
            _ => true,
        }
    }

    // The menu

    fn open_menu(&mut self, dock: window::Id, app: Option<String>, at: f32) -> Task<Message> {
        let Some(display) = self.screen(dock).map(|screen| screen.display.clone()) else {
            return Task::none();
        };
        let (window, open) = Message::layershell_open(NewLayerShellSettings {
            size: LayerSize::FILL,
            layer: Layer::Overlay,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            // Beside the dock, which keeps its clicks
            exclusive_zone: Some(0),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            output_option: OutputOption::OutputName(display.clone()),
            namespace: Some(NAME.to_owned()),
            ..NewLayerShellSettings::default()
        });
        let mut shown = Motion::new(0.0, 200);
        shown.go(1.0, self.now);
        self.menu = Some(Menu {
            window,
            display,
            app,
            at,
            open: shown,
        });
        open
    }

    fn close_menu(&mut self) -> Task<Message> {
        for screen in &mut self.screens {
            screen.left = self.now;
        }
        match self.menu.take() {
            Some(menu) => Task::done(Message::RemoveWindow(menu.window)),
            None => Task::none(),
        }
    }

    fn choose(&mut self, choice: &Choice) -> Task<Message> {
        let key = self.menu.as_ref().and_then(|menu| menu.app.clone());
        let close = self.close_menu();
        let does = match (choice, key) {
            (Choice::New, Some(key)) => self.start(&key, Vec::new()),
            (Choice::Pin(on), Some(key)) => {
                let mut pinned = dock::pinned();
                pinned.retain(|name| self.key_of(name) != key);
                if *on {
                    pinned.push(key);
                }
                if let Err(why) = dock::pin(&pinned) {
                    eprintln!("The dock wasn't saved: {why}");
                }
                Task::none()
            }
            (Choice::Close, Some(key)) => {
                let item = self.items.iter().find(|item| item.key == key);
                for window in item.iter().flat_map(|item| &item.windows) {
                    self.ask(&Wish::Close(window.id.clone()));
                }
                Task::none()
            }
            (Choice::Settings, _) => {
                settings("dock");
                Task::none()
            }
            _ => Task::none(),
        };
        Task::batch([close, does])
    }

    // The launcher

    fn open_launcher(&mut self) -> Task<Message> {
        let close = self.close_menu();
        self.close_peeks();
        let (window, open) = Message::layershell_open(NewLayerShellSettings {
            size: LayerSize::FILL,
            layer: Layer::Overlay,
            anchor: Anchor::Top | Anchor::Bottom | Anchor::Left | Anchor::Right,
            // It covers the screen, so that a click anywhere else reaches it and closes it
            exclusive_zone: Some(-1),
            keyboard_interactivity: KeyboardInteractivity::Exclusive,
            // The display that is in use
            output_option: OutputOption::Active,
            namespace: Some("bluecosm-launcher".to_owned()),
            ..NewLayerShellSettings::default()
        });
        self.launcher_window = Some(window);
        let sources = Sources {
            apps: &self.apps,
            desk: &self.desk,
            pinned: &self.pinned,
            formats: &self.formats,
        };
        self.launcher.open(&sources, self.now);
        // Something may have been installed since
        Task::batch([close, open, find_apps(), read_system()])
    }

    fn close_launcher(&mut self) -> Task<Message> {
        match self.launcher_window.take() {
            Some(window) => Task::done(Message::RemoveWindow(window)),
            None => Task::none(),
        }
    }

    fn find_again(&mut self) {
        if self.launcher_window.is_some() {
            let sources = Sources {
                apps: &self.apps,
                desk: &self.desk,
                pinned: &self.pinned,
                formats: &self.formats,
            };
            self.launcher.find(&sources, self.now);
            self.draws = true;
        }
    }

    fn on_launcher(&mut self, message: launcher::Message) -> Task<Message> {
        if self.launcher_window.is_none() {
            return Task::none();
        }
        let sources = Sources {
            apps: &self.apps,
            desk: &self.desk,
            pinned: &self.pinned,
            formats: &self.formats,
        };
        let Some(does) = self.launcher.update(message, &sources, self.now) else {
            if self.launcher.wants_files() {
                let find = tokio::task::spawn_blocking(|| {
                    let home = std::env::var_os("HOME").map(PathBuf::from);
                    home.map(|home| finder::files(&home)).unwrap_or_default()
                });
                return Task::perform(find, |files| {
                    let files = Arc::new(files.unwrap_or_default());
                    Message::Launcher(launcher::Message::Files(files))
                });
            }
            return Task::none();
        };
        let done = self.do_it(does);
        Task::batch([done, self.close_launcher()])
    }

    fn do_it(&mut self, does: Does) -> Task<Message> {
        match does {
            Does::Start(key) => {
                let window = self
                    .items
                    .iter()
                    .find(|item| item.key == key)
                    .and_then(|item| item.windows.first());
                match window.map(|window| window.id.clone()) {
                    Some(window) => self.ask(&Wish::Show(window)),
                    None => return self.start(&key, Vec::new()),
                }
            }
            Does::Go(window) => self.ask(&Wish::Show(window)),
            Does::Open(path) => {
                let path = path.to_string_lossy().into_owned();
                run(&["gio", "open", &path]);
            }
            Does::Change(change) => {
                return Task::perform(system::change(change), |()| Message::Nothing);
            }
            Does::Dark(on) => {
                if let Err(why) = DARK_MODE.write(on) {
                    eprintln!("Dark mode wasn't changed: {why}");
                }
            }
            Does::Quiet(on) => {
                if let Err(why) = quiet::turn(on.then_some(quiet::Length::Open)) {
                    eprintln!("Do Not Disturb wasn't changed: {why}");
                }
            }
            Does::Settings(page) => settings(page),
            Does::Run(command) => run(command),
            Does::Search(words) => {
                let address = format!("https://duckduckgo.com/?q={}", in_address(&words));
                run(&["xdg-open", &address]);
            }
            Does::Copy(words) => return iced::clipboard::write(words),
        }
        Task::none()
    }

    // What shows

    fn cells(&self) -> Vec<Cell> {
        let now = self.now;
        let cell = |item: &Item| {
            let entry = self.entries.get(&item.key);
            let count = entry.and_then(|entry| entry.count);
            let news = self.news.get(&item.key).map_or(0, HashSet::len) as u32;
            let starts = item.started.map(|at| {
                // Nobody knows how long it takes, so it gets slower and never arrives
                0.92 * (1.0 - (-(now - at).as_secs_f32() / 1.4).exp())
            });
            Cell {
                key: item.key.clone(),
                shown: item.shown.at(now).clamp(0.0, 1.0),
                picture: item.picture.clone(),
                windows: item.windows.iter().map(|window| window.is_active).collect(),
                progress: starts.or_else(|| entry.and_then(|entry| entry.progress)),
                count: count.unwrap_or(news),
                is_faded: self.held.is_some() && !self.can_open(&item.key),
            }
        };
        self.items.iter().map(cell).collect()
    }

    fn view(&self, window: window::Id) -> Element<'_, Message> {
        if self.launcher_window == Some(window) {
            return self.view_launcher();
        }
        if let Some(menu) = self.menu.as_ref().filter(|menu| menu.window == window) {
            return self.view_menu(menu);
        }
        let Some(screen) = self.screens.iter().find(|it| it.window == window) else {
            return space().into();
        };
        let now = self.now;
        let hidden = screen.hidden.at(now).clamp(0.0, 1.0);
        let setting = self.setting(hidden);
        let surface = surface_size(self.dock.anchor, screen.size, self.thickness());
        let beside = screen.peek.as_ref().map(|peek| {
            let far = self.reach() + 14.0;
            (peek, peek.area(surface, setting.edge, far, now))
        });
        let bar = Bar {
            cells: self.cells(),
            setting,
            kit: self.dock_kit,
            color: match self.dock.background {
                Background::Color([red, green, blue]) => Color::from_rgb(red, green, blue),
                _ => self.dock_kit.surface_color(),
            },
            opacity: self.dock.opacity.clamp(0.0, 1.0),
            held: self.held_app(),
            beside: beside.as_ref().map(|(_, area)| *area),
            on: Box::new(move |action| Message::Dock(window, action)),
        };
        let mut content = stack![bar];
        if let Some((peek, area)) = beside {
            let peek = peek.view(self.kit, now);
            content = content.push(pin(peek).x(area.x).y(area.y));
        }
        content.into()
    }

    fn view_launcher(&self) -> Element<'_, Message> {
        let content = self.launcher.view(self.launcher_kit, self.now);
        let content = opaque(content.map(Message::Launcher));
        let above = space().height(Length::FillPortion(17));
        let below = container(content)
            .center_x(Length::Fill)
            .height(Length::FillPortion(83));
        mouse_area(column![above, below])
            .on_press(Message::CloseLauncher)
            .into()
    }

    fn view_menu(&self, menu: &Menu) -> Element<'_, Message> {
        let kit = self.kit;
        let item = menu.app.as_ref();
        let item = item.and_then(|key| self.items.iter().find(|item| item.key == *key));
        let mut rows: Vec<(Icon, String, Choice)> = Vec::new();
        if let Some(item) = item {
            let count = item.windows.len();
            let is_app = self.apps.iter().any(|app| app.id == item.key);
            if is_app {
                let words = if count > 0 {
                    fl!("dock-new-window")
                } else {
                    fl!("dock-open")
                };
                rows.push((Icon::Plus, words, Choice::New));
                rows.push(if item.is_pinned {
                    (Icon::PinOff, fl!("dock-unpin"), Choice::Pin(false))
                } else {
                    (Icon::Pin, fl!("dock-pin"), Choice::Pin(true))
                });
            }
            let words = (count > 0).then(|| {
                let shown = self.formats.number(count as i64, 0);
                fl!("dock-close-windows", count = count, shown = shown.as_str())
            });
            rows.extend(words.map(|words| (Icon::Close, words, Choice::Close)));
        } else {
            rows.push((Icon::Settings, fl!("dock-settings"), Choice::Settings));
        }
        let height = rows.len() as f32 * 38.0 + 12.0;
        let rows = rows.into_iter().map(|(icon, words, choice)| {
            let content = row![
                kit.sized(icon, kit.quiet_color(), 17.0),
                kit.words(words, 13.5, kit.text())
            ]
            .spacing(12)
            .align_y(Alignment::Center);
            kit.press(
                container(content).center_y(Length::Fill),
                Message::Menu(choice),
            )
            .padding([0, 12])
            .width(Length::Fill)
            .height(38)
            .into()
        });
        let rows = container(Column::from_iter(rows)).padding(6).width(MENU);
        let radius = 16.0_f32.min(kit.window_radius() + 2.0);
        let progress = menu.open.at(self.now);
        let shown = Slide::new(rows, progress, kit.glass_surface());
        let content = BlurFrame::new(
            kit.surface(shown, radius).width(MENU),
            radius,
            kit.is_glass(),
        );
        let screen = self.screens.iter().find(|it| it.display == menu.display);
        let size = screen.map_or(Size::ZERO, |screen| screen.size);
        // It is at the side of the dock, as far from it as from the edge of the screen
        let from_dock = if self.dock.hides() {
            self.reach() + 8.0
        } else {
            8.0
        };
        let is_side = self.dock.anchor.is_side();
        let long = long_side(self.dock.anchor, size);
        let own = if is_side { height } else { MENU };
        let along = (menu.at - own / 2.0).clamp(8.0, (long - own - 8.0).max(8.0));
        let place = container(opaque(content))
            .width(Length::Fill)
            .height(Length::Fill);
        let padding = iced::padding::all(0);
        let place = match self.dock.anchor {
            Edge::Bottom => place
                .align_bottom(Length::Fill)
                .padding(padding.left(along).bottom(from_dock)),
            Edge::Top => place.padding(padding.left(along).top(from_dock)),
            Edge::Left => place.padding(padding.top(along).left(from_dock)),
            Edge::Right => place
                .align_right(Length::Fill)
                .padding(padding.top(along).right(from_dock)),
        };
        mouse_area(place)
            .on_press(Message::CloseMenu)
            .on_right_press(Message::CloseMenu)
            .into()
    }
}

/// Every app that is installed
fn find_apps() -> Task<Message> {
    let find = tokio::task::spawn_blocking(apps::all);
    Task::perform(find, |apps| {
        Message::Apps(Arc::new(apps.unwrap_or_default()))
    })
}

fn read_system() -> Task<Message> {
    let read = async {
        // Most of it needs only a moment, and what is missing doesn't show
        let read = system::read(Details::default());
        let system = tokio::time::timeout(Duration::from_secs(2), read).await;
        system.unwrap_or_else(|_| System::default())
    };
    Task::perform(read, |system| {
        Message::Launcher(launcher::Message::System(Box::new(system)))
    })
}

/// The apps that can open all of these files
fn able(apps: &[App], files: &[PathBuf]) -> HashSet<String> {
    let defaults = Defaults::read();
    let mut all: Option<HashSet<String>> = None;
    let mut seen = HashSet::new();
    for file in files {
        let ending = if file.is_dir() {
            String::new()
        } else {
            let ending = file.extension().and_then(|ending| ending.to_str());
            ending.unwrap_or("txt").to_lowercase()
        };
        if !seen.insert(ending.clone()) {
            continue;
        }
        let own: HashSet<String> = if ending.is_empty() {
            let folders = |app: &&App| app.opens.iter().any(|kind| kind == "inode/directory");
            let apps = apps.iter().filter(folders);
            apps.map(|app| app.id.clone()).collect()
        } else {
            let found = defaults.for_type(apps, &ending);
            let found = found.into_iter().flat_map(|(_, apps, _)| apps);
            found.map(|app| app.id.clone()).collect()
        };
        all = Some(match all {
            Some(all) => all.intersection(&own).cloned().collect(),
            None => own,
        });
    }
    all.unwrap_or_default()
}

fn long_side(edge: Edge, size: Size) -> f32 {
    if edge.is_side() {
        size.height
    } else {
        size.width
    }
}

fn surface_size(edge: Edge, screen: Size, thickness: u32) -> Size {
    if edge.is_side() {
        Size::new(thickness as f32, screen.height)
    } else {
        Size::new(screen.width, thickness as f32)
    }
}

fn layer_size((edge, thickness): (Edge, u32)) -> LayerSize {
    if edge.is_side() {
        LayerSize::fill_height(thickness)
    } else {
        LayerSize::fill_width(thickness)
    }
}

fn anchor(edge: Edge) -> Anchor {
    match edge {
        Edge::Top => Anchor::Top | Anchor::Left | Anchor::Right,
        Edge::Bottom => Anchor::Bottom | Anchor::Left | Anchor::Right,
        Edge::Left => Anchor::Left | Anchor::Top | Anchor::Bottom,
        Edge::Right => Anchor::Right | Anchor::Top | Anchor::Bottom,
    }
}

fn settings(page: &str) {
    if let Err(why) = open_settings(&[page.to_owned()]) {
        eprintln!("The settings can't be opened: {why}");
    }
}

/// Runs something and doesn't wait for it.
fn run(command: &[&str]) {
    let Some((program, arguments)) = command.split_first() else {
        return;
    };
    let start = Command::new(program).args(arguments).spawn();
    match start {
        // Somebody has to hear how it ended, or it stays around
        Ok(mut child) => {
            std::thread::spawn(move || child.wait());
        }
        Err(why) => eprintln!("{program} can't be started: {why}"),
    }
}

/// Words as they are in an address
fn in_address(words: &str) -> String {
    let mut address = String::new();
    for byte in words.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            address.push(byte as char);
        } else {
            address.push_str(&format!("%{byte:02X}"));
        }
    }
    address
}

/// A second start closes the dock, or opens the launcher.
fn asked() -> impl futures::Stream<Item = Message> {
    futures::StreamExt::filter_map(single::wishes(NAME), async |wish| match wish.as_deref() {
        Ok("") => Some(Message::Quit),
        Ok(LAUNCHER) => Some(Message::ToggleLauncher),
        Ok(wish) => {
            eprintln!("Something asked for {wish}, which isn't there");
            None
        }
        Err(why) => {
            eprintln!("Starting this again won't close the dock: {why}");
            None
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_go_into_addresses() {
        assert_eq!(in_address("café & co"), "caf%C3%A9%20%26%20co");
    }
}
