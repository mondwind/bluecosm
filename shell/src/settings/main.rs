//! Bluecosm's settings: one window with a quiet sidebar. Pages that it doesn't have yet open in
//! COSMIC Settings.
//!
//! It can start on a page: `bluecosm-settings wifi`, `bluetooth`, `network` or `accessibility`. With
//! the name of a network after `wifi`, it asks for that network's password.

mod accessibility;
mod bluetooth;
mod network;
mod wifi;

use std::{
    env,
    time::{Duration, Instant},
};

use bluecosm_shell::{
    config::DARK_MODE,
    kit::{self, Colors, Icon, SymbolEvents, colors},
    motion::{Motion, mix},
    page::{Group, Tint},
    reveal::reveal,
    single,
    symbol::Symbol,
    system::{self, Change, Details, System},
};
use iced::{
    Color, Element, Length, Size, Subscription, Task, Theme, keyboard, mouse, padding,
    widget::{column, container, mouse_area, operation, row, space, stack},
    window::{self, Direction},
};

const NAME: &str = "bluecosm-settings";
const SIZE: Size = Size::new(900.0, 684.0);
const SMALLEST: Size = Size::new(560.0, 360.0);
/// The sidebar with the names of the pages, and without
const WIDE: f32 = 232.0;
const NARROW: f32 = 53.0;
/// A window from this width has room for the names
const ROOMY: f32 = 660.0;

/// The pages of this window, and those inside them
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Wifi,
    Bluetooth,
    /// One of several Bluetooth adapters
    BluetoothAdapter,
    Network,
    Accessibility,
    Magnifier,
    ScreenKeyboard,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            // An adapter has a name of its own, which the page shows instead
            Self::Bluetooth | Self::BluetoothAdapter => "Bluetooth",
            Self::Network => "Network",
            Self::Accessibility => "Accessibility",
            Self::Magnifier => "Magnifier",
            Self::ScreenKeyboard => "On-screen keyboard",
        }
    }

    /// The page that this one is inside
    fn parent(self) -> Option<Self> {
        match self {
            Self::Magnifier | Self::ScreenKeyboard => Some(Self::Accessibility),
            Self::BluetoothAdapter => Some(Self::Bluetooth),
            Self::Wifi | Self::Bluetooth | Self::Network | Self::Accessibility => None,
        }
    }

    fn is_bluetooth(self) -> bool {
        matches!(self, Self::Bluetooth | Self::BluetoothAdapter)
    }
}

/// A setting that the search can find, and the page it is on
pub struct Found(pub Page, pub &'static str);

/// Where a row of the sidebar leads
#[derive(Debug, Clone, Copy, PartialEq)]
enum Place {
    Here(Page),
    /// This page of COSMIC Settings
    Cosmic(&'static str),
}

struct Entry {
    icon: Icon,
    name: &'static str,
    place: Place,
    /// Other words that the search finds it by
    words: &'static str,
}

const fn entry(icon: Icon, name: &'static str, place: Place, words: &'static str) -> Entry {
    Entry {
        icon,
        name,
        place,
        words,
    }
}

/// Everything in the sidebar, in its groups
const SIDEBAR: [&[Entry]; 4] = [
    &[
        entry(
            Icon::Wifi,
            "Wi-Fi",
            Place::Here(Page::Wifi),
            "network internet wireless password",
        ),
        entry(
            Icon::Bluetooth,
            "Bluetooth",
            Place::Here(Page::Bluetooth),
            "devices pair headphones mouse",
        ),
        entry(
            Icon::Globe,
            "Network",
            Place::Here(Page::Network),
            "wired vpn ethernet cable internet address wireguard openvpn",
        ),
    ],
    &[
        entry(
            Icon::Palette,
            "Appearance",
            Place::Cosmic("appearance"),
            "dark light mode theme accent color text size",
        ),
        entry(
            Icon::Picture,
            "Wallpaper",
            Place::Cosmic("wallpaper"),
            "background picture",
        ),
        entry(
            Icon::Desktop,
            "Panel & dock",
            Place::Cosmic("desktop"),
            "workspaces top bar dock",
        ),
    ],
    &[
        entry(
            Icon::Display,
            "Displays",
            Place::Cosmic("displays"),
            "screen brightness scale resolution",
        ),
        entry(
            Icon::Volume,
            "Sound",
            Place::Cosmic("sound"),
            "volume output input microphone speakers alerts",
        ),
        entry(
            Icon::Battery,
            "Power & battery",
            Place::Cosmic("power"),
            "battery saver sleep charge",
        ),
        entry(
            Icon::Keyboard,
            "Keyboard",
            Place::Cosmic("keyboard"),
            "layout shortcuts typing",
        ),
        entry(
            Icon::Mouse,
            "Mouse & touchpad",
            Place::Cosmic("input"),
            "pointer speed scroll tap",
        ),
    ],
    &[
        entry(
            Icon::Bell,
            "Notifications",
            // COSMIC Settings has no page for them, so this opens its first page
            Place::Cosmic(""),
            "quiet do not disturb",
        ),
        entry(
            Icon::Apps,
            "Apps",
            Place::Cosmic("applications"),
            "default startup",
        ),
        entry(
            Icon::Accessibility,
            "Accessibility",
            Place::Here(Page::Accessibility),
            "zoom contrast reader",
        ),
        entry(
            Icon::Clock,
            "Time & language",
            Place::Cosmic("time"),
            "date zone region format",
        ),
        entry(
            Icon::User,
            "Users",
            Place::Cosmic("users"),
            "account password",
        ),
        entry(
            Icon::Info,
            "About",
            Place::Cosmic("about"),
            "device name version updates",
        ),
    ],
];

#[derive(Debug, Clone)]
pub enum Message {
    Go(Page),
    /// Opens a page of COSMIC Settings
    Cosmic(&'static str),
    Search(String),
    /// The pointer is on this row of the sidebar, or on none
    Point(Option<&'static str>),
    /// The menu symbol: the pointer is on it, or holds it down, and lets go
    PointAtSymbol(bool),
    Hold,
    Release,
    /// Time to draw the next step of a movement
    Frame,
    Refresh,
    /// Something is done, so what was read before is out of date
    Changed,
    System(u64, Box<System>),
    Change(Change),
    Wifi(wifi::Message),
    Bluetooth(bluetooth::Message),
    Network(network::Message),
    Accessibility(accessibility::Message),
    NextField,
    Escape,
    Ignore,
    Move,
    Resize(Direction),
    Maximize,
    Maximized(bool),
    Resized(f32),
    Close,
}

impl From<wifi::Message> for Message {
    fn from(message: wifi::Message) -> Self {
        Self::Wifi(message)
    }
}

impl From<bluetooth::Message> for Message {
    fn from(message: bluetooth::Message) -> Self {
        Self::Bluetooth(message)
    }
}

impl From<network::Message> for Message {
    fn from(message: network::Message) -> Self {
        Self::Network(message)
    }
}

impl From<accessibility::Message> for Message {
    fn from(message: accessibility::Message) -> Self {
        Self::Accessibility(message)
    }
}

struct Window {
    dark: bool,
    page: Page,
    query: String,
    pointed: Option<&'static str>,
    symbol: Symbol,
    /// 1 when the sidebar shows names
    names: Motion,
    wide: bool,
    maximized: bool,
    width: f32,
    /// The moment that movements are drawn for
    now: Instant,
    system: System,
    /// Counts changes, so that an answer from before the last one can't undo it on screen
    changes: u64,
    wifi: wifi::State,
    bluetooth: bluetooth::State,
    network: network::State,
    accessibility: accessibility::State,
}

fn main() -> iced::Result {
    // The new window takes over, because only a new one may come to the front
    single::close_running(NAME);
    iced::application(Window::new, Window::update, Window::view)
        .title("Settings")
        .subscription(Window::subscription)
        .theme(|window: &Window| {
            if window.dark {
                Theme::Dark
            } else {
                Theme::Light
            }
        })
        .style(|window, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: colors(window.dark).text(),
        })
        .default_font(kit::FONT)
        .window(window::Settings {
            size: SIZE,
            min_size: Some(SMALLEST),
            decorations: false,
            // Closing takes a moment, see Message::Close
            exit_on_close_request: false,
            transparent: true,
            platform_specific: window::settings::PlatformSpecific {
                application_id: NAME.to_owned(),
                ..window::settings::PlatformSpecific::default()
            },
            ..window::Settings::default()
        })
        .run()
}

/// Starts another program, and waits for it so that it doesn't linger once it has ended.
pub fn run(program: &'static str, arguments: Vec<String>) -> Task<Message> {
    let work = async move {
        let ended = tokio::process::Command::new(program)
            .args(arguments)
            .status();
        if let Err(why) = ended.await {
            eprintln!("{program} didn't start: {why}");
        }
    };
    Task::perform(work, |()| Message::Refresh)
}

impl Window {
    fn new() -> (Self, Task<Message>) {
        let mut arguments = env::args().skip(1);
        let page = match arguments.next().as_deref() {
            Some("bluetooth") => Page::Bluetooth,
            Some("network") => Page::Network,
            Some("accessibility") => Page::Accessibility,
            _ => Page::Wifi,
        };
        let window = Self {
            dark: DARK_MODE.read(),
            page,
            query: String::new(),
            pointed: None,
            symbol: Symbol::default(),
            names: Motion::new(1.0, 240),
            wide: true,
            maximized: false,
            width: SIZE.width,
            now: Instant::now(),
            system: System::default(),
            changes: 0,
            wifi: wifi::State::new(arguments.next()),
            bluetooth: bluetooth::State::new(),
            network: network::State::new(),
            accessibility: accessibility::State::read(),
        };
        let read = window.read_system();
        (window, read)
    }

    fn subscription(&self) -> Subscription<Message> {
        // Asks about the moment on screen, so the end of a movement gets drawn too
        let moving = self.symbol.is_moving(self.now)
            || self.names.is_moving(self.now)
            || self.wifi.is_moving(self.now)
            || self.bluetooth.is_moving(self.now)
            || self.network.is_moving(self.now);
        let frames = if moving {
            window::frames().map(|_| Message::Frame)
        } else {
            Subscription::none()
        };
        let session = if self.page.is_bluetooth() {
            self.bluetooth.session()
        } else {
            Subscription::none()
        };
        Subscription::batch([
            frames,
            session,
            window::close_requests().map(|_| Message::Close),
            Subscription::run(asked_to_close),
            iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh),
            window::resize_events().map(|(_, size)| Message::Resized(size.width)),
            keyboard::listen().map(|event| match event {
                keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(key),
                    ..
                } => match key {
                    keyboard::key::Named::Tab => Message::NextField,
                    keyboard::key::Named::Escape => Message::Escape,
                    _ => Message::Ignore,
                },
                _ => Message::Ignore,
            }),
        ])
    }

    fn read_system(&self) -> Task<Message> {
        let changes = self.changes;
        let details = Details {
            adapter: self.wifi.adapter(),
            networks: self.page == Page::Wifi,
            connections: self.page == Page::Network,
        };
        Task::perform(system::read(details), move |system| {
            Message::System(changes, Box::new(system))
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let before = self.now;
        if !matches!(message, Message::Ignore) {
            self.now = Instant::now();
        }
        match message {
            Message::Go(page) => {
                self.query.clear();
                if page != self.page {
                    let left = if self.page.is_bluetooth() && !page.is_bluetooth() {
                        self.bluetooth.leave(self.now)
                    } else {
                        Task::none()
                    };
                    self.page = page;
                    self.wifi.leave(self.now);
                    self.network.leave(self.now);
                    return Task::batch([left, self.read_system()]);
                }
            }
            Message::Cosmic(page) => {
                let page = (!page.is_empty()).then(|| page.to_owned());
                return run("cosmic-settings", page.into_iter().collect());
            }
            Message::Search(query) => self.query = query,
            Message::Point(name) => self.pointed = name,
            Message::PointAtSymbol(on) => self.symbol.hover(on, self.now),
            Message::Hold => self.symbol.press(true, self.now),
            Message::Release if self.symbol.pressed => {
                self.symbol.press(false, self.now);
                self.show_names(!self.wide);
            }
            Message::Refresh => {
                self.dark = DARK_MODE.read();
                self.accessibility = accessibility::State::read();
                return self.read_system();
            }
            Message::System(changes, mut system) if changes == self.changes => {
                let wifi = system.wifi.take();
                self.system = *system;
                self.wifi.refresh(wifi, self.now);
                let bluetooth = self.system.bluetooth.clone();
                let ask = self.bluetooth.refresh(bluetooth, self.now);
                if self.page == Page::BluetoothAdapter && self.bluetooth.adapter().is_none() {
                    self.page = Page::Bluetooth;
                }
                let connections = self.system.connections.take();
                let connect = self.network.refresh(connections, self.now);
                return Task::batch([ask, connect]);
            }
            Message::Changed => {
                self.changes += 1;
                return self.read_system();
            }
            Message::Frame => {
                let fields = [
                    self.wifi.focus_new_field(),
                    self.bluetooth.focus_new_field(),
                    self.network.focus_new_field(),
                ];
                let opening = self.wifi.is_opening(before)
                    || self.bluetooth.is_opening(before)
                    || self.network.is_opening(before);
                let reveal = if opening { reveal() } else { Task::none() };
                return Task::batch(fields).chain(reveal);
            }
            Message::Change(change) => {
                self.changes += 1;
                self.wifi.expect(&change, self.now);
                self.bluetooth.expect(&change, self.now);
                return Task::perform(system::change(change), |()| Message::Refresh);
            }
            Message::Wifi(message) => return self.wifi.update(message, self.now),
            Message::Bluetooth(message) => return self.bluetooth.update(message, self.now),
            Message::Network(message) => return self.network.update(message, self.now),
            Message::Accessibility(message) => self.accessibility.update(message),
            Message::NextField => return operation::focus_next(),
            Message::Escape => {
                self.query.clear();
                self.wifi.reset(self.now);
                self.network.reset(self.now);
                return self.bluetooth.reset(self.now);
            }
            Message::Move => return window::latest().and_then(window::drag),
            Message::Resize(direction) => {
                return window::latest().and_then(move |id| window::drag_resize(id, direction));
            }
            Message::Maximize => return window::latest().and_then(window::toggle_maximize),
            Message::Resized(width) => {
                // In a small window the page needs the room of the sidebar's names
                let had_room = self.width >= ROOMY;
                let has_room = width >= ROOMY;
                self.width = width;
                if has_room != had_room {
                    self.show_names(has_room);
                }
                return window::latest()
                    .and_then(window::is_maximized)
                    .map(Message::Maximized);
            }
            Message::Maximized(maximized) => self.maximized = maximized,
            // Others shouldn't see this computer any more once the window is gone
            Message::Close => return self.bluetooth.leave(self.now).chain(iced::exit()),
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let kit = colors(self.dark);
        let names = self.names.at(self.now);
        let sidebar = container(self.sidebar(kit, names > 0.0))
            .width(mix(NARROW, WIDE, names))
            .clip(true);
        let content = row![sidebar, kit.divider(), self.content(kit)];
        let window = kit.window(content, self.maximized);
        if self.maximized {
            window
        } else {
            stack![window, edges()].into()
        }
    }

    fn show_names(&mut self, wide: bool) {
        self.wide = wide;
        self.query.clear();
        self.names.go(f32::from(u8::from(wide)), self.now);
    }

    fn sidebar(&self, kit: Colors, names: bool) -> Element<'_, Message> {
        let events = SymbolEvents {
            enter: Message::PointAtSymbol(true),
            exit: Message::PointAtSymbol(false),
            press: Message::Hold,
            release: Message::Release,
        };
        let symbol = kit.symbol(&self.symbol, self.now, (false, false), events);
        let mut top = row![symbol].spacing(6).align_y(iced::Center);
        if names {
            top = top.push(kit.search("Search settings", &self.query, Message::Search));
        }
        let mut rows = column![];
        for (index, group) in SIDEBAR.into_iter().enumerate() {
            if index > 0 {
                rows = rows.push(kit.side_line());
            }
            rows = rows.extend(group.iter().map(|entry| {
                let page = self.page.parent().unwrap_or(self.page);
                let elsewhere = self.pointed == Some(entry.name) && !entry.place.is_here();
                let here = entry.place == Place::Here(page);
                let look = (entry.icon, entry.name);
                let row = kit.side_row(look, here, names, elsewhere, entry.place.open());
                mouse_area(row)
                    .on_enter(Message::Point(Some(entry.name)))
                    .on_exit(Message::Point(None))
                    .into()
            }));
        }
        // The bar runs in the margin. Without names there is no room for it.
        let margin = padding::right(8);
        let rows = container(rows).padding(margin);
        let rows = if names {
            kit.scroll_with_bar(rows)
        } else {
            kit.scroll(rows)
        };
        column![container(top).padding(margin), rows]
            .spacing(8)
            .padding(padding::vertical(10).left(8))
            .into()
    }

    fn content(&self, kit: Colors) -> Element<'_, Message> {
        let searching = !self.query.trim().is_empty();
        let parent = self.page.parent().filter(|_| !searching);
        let start: Element<_> = match parent {
            Some(page) => kit.round_button(Icon::Back, 30.0, Tint::Text, Message::Go(page)),
            None => space().width(30).into(),
        };
        let title = kit.title(if searching {
            "Results"
        } else {
            let adapter = self.bluetooth.adapter();
            let named = adapter.filter(|_| self.page == Page::BluetoothAdapter);
            named.map_or(self.page.title(), |adapter| adapter.name.as_str())
        });
        let switch = match self.page {
            _ if searching => None,
            Page::Wifi => self.wifi.main_switch(kit),
            Page::Bluetooth => self.bluetooth.main_switch(kit, None),
            Page::BluetoothAdapter => self.bluetooth.main_switch(kit, self.bluetooth.adapter()),
            _ => None,
        };
        let title = row![start, title, space().width(Length::Fill)]
            .push(switch)
            .spacing(6)
            .align_y(iced::Center);
        let room = self.width - mix(NARROW, WIDE, self.names.at(self.now)) - 1.0;
        let top = kit.page_top(room, title, Message::Close);
        let top = mouse_area(top)
            .on_press(Message::Move)
            .on_double_click(Message::Maximize);
        let page = if searching {
            self.results(kit)
        } else {
            match self.page {
                Page::Wifi => self.wifi.view(kit, &self.system, self.now),
                Page::Bluetooth => self.bluetooth.view(kit, self.now),
                Page::BluetoothAdapter => self.bluetooth.view_adapter(kit, self.now),
                Page::Network => self.network.view(kit, self.now),
                Page::Accessibility => self.accessibility.view(kit),
                Page::Magnifier => self.accessibility.magnifier(kit),
                Page::ScreenKeyboard => self.accessibility.screen_keyboard(kit),
            }
        };
        column![top, kit.page(page)].into()
    }

    /// The settings that match the search, and the pages that do if no setting on them does
    fn results(&self, kit: Colors) -> Element<'_, Message> {
        let query = self.query.trim().to_lowercase();
        let matches = |words: &str| words.to_lowercase().contains(&query);
        let mut rows = Vec::new();
        for entry in SIDEBAR.into_iter().flatten() {
            let mut names: Vec<(String, Page)> = Vec::new();
            match entry.place {
                Place::Here(Page::Wifi) => {
                    let settings = ["Wi-Fi on or off", "Add network"].map(str::to_owned);
                    let networks = self.wifi.names().map(str::to_owned);
                    let all = settings.into_iter().chain(networks);
                    names.extend(all.map(|name| (name, Page::Wifi)));
                }
                Place::Here(Page::Bluetooth) => {
                    let devices = self.bluetooth.names().map(str::to_owned);
                    let all = std::iter::once("Bluetooth on or off".to_owned()).chain(devices);
                    names.extend(all.map(|name| (name, Page::Bluetooth)));
                }
                Place::Here(Page::Network) => {
                    let settings = ["Add profile", "Add VPN"].map(str::to_owned);
                    let connections = self.network.names().map(str::to_owned);
                    let all = settings.into_iter().chain(connections);
                    names.extend(all.map(|name| (name, Page::Network)));
                }
                Place::Here(Page::Accessibility) => {
                    let settings = accessibility::SETTINGS.iter();
                    names.extend(settings.map(|Found(page, name)| ((*name).to_owned(), *page)));
                }
                _ => {}
            }
            names.retain(|(name, page)| {
                matches(name) || (page.parent().is_some() && matches(page.title()))
            });
            if names.is_empty() && (matches(entry.name) || matches(entry.words)) {
                let elsewhere = !entry.place.is_here();
                let name = entry.name.to_owned();
                rows.push(kit.result(entry.icon, name, "", elsewhere, entry.place.open()));
            }
            rows.extend(names.into_iter().map(|(name, page)| {
                kit.result(entry.icon, name, page.title(), false, Message::Go(page))
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, "No setting matches that."));
        }
        kit.groups([Group { title: None, rows }])
    }
}

impl Place {
    fn is_here(self) -> bool {
        matches!(self, Self::Here(_))
    }

    fn open(self) -> Message {
        match self {
            Self::Here(page) => Message::Go(page),
            Self::Cosmic(page) => Message::Cosmic(page),
        }
    }
}

/// Thin strips along the edges of the window that resize it
fn edges<'a>() -> Element<'a, Message> {
    const EDGE: f32 = 5.0;
    const CORNER: f32 = 14.0;
    let strip = |width: Length, height: Length, direction| {
        let look = match direction {
            Direction::North | Direction::South => mouse::Interaction::ResizingVertically,
            Direction::East | Direction::West => mouse::Interaction::ResizingHorizontally,
            Direction::NorthWest | Direction::SouthEast => {
                mouse::Interaction::ResizingDiagonallyDown
            }
            Direction::NorthEast | Direction::SouthWest => mouse::Interaction::ResizingDiagonallyUp,
        };
        mouse_area(space().width(width).height(height))
            .on_press(Message::Resize(direction))
            .interaction(look)
    };
    let line = |left, middle, right| {
        row![
            strip(CORNER.into(), EDGE.into(), left),
            strip(Length::Fill, EDGE.into(), middle),
            strip(CORNER.into(), EDGE.into(), right)
        ]
    };
    column![
        line(Direction::NorthWest, Direction::North, Direction::NorthEast),
        row![
            strip(EDGE.into(), Length::Fill, Direction::West),
            space().width(Length::Fill),
            strip(EDGE.into(), Length::Fill, Direction::East)
        ],
        line(Direction::SouthWest, Direction::South, Direction::SouthEast)
    ]
    .into()
}

/// Closes this window when another one starts.
fn asked_to_close() -> impl futures::Stream<Item = Message> {
    futures::StreamExt::filter_map(
        futures::stream::once(single::asked_to_close(NAME)),
        async |asked| match asked {
            Ok(()) => Some(Message::Close),
            Err(why) => {
                eprintln!("Starting this again won't close this window: {why}");
                None
            }
        },
    )
}
