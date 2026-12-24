//! Bluecosm's settings: one window with a quiet sidebar. Pages that it doesn't have yet open in
//! COSMIC Settings.

mod accessibility;

use std::time::{Duration, Instant};

use bluecosm_shell::{
    frost::Frost,
    kit::{self, Colors, Icon, SymbolEvents},
    motion::{Motion, mix},
    page::{Group, Tint, page_width},
    reveal::to_top,
    single,
    symbol::Symbol,
    themes,
};
use iced::{
    Color, Element, Length, Size, Subscription, Task, Theme,
    keyboard::{Event as KeyEvent, Key, key::Named, listen},
    padding,
    widget::{column, container, mouse_area, operation, row, space, stack},
    window::{self, Direction},
};

const NAME: &str = "bluecosm-settings";
const SIZE: Size = Size::new(900.0, 684.0);
const SMALLEST: Size = Size::new(400.0, 300.0);
/// The sidebar with the names of the pages, and without
const WIDE: f32 = 232.0;
const NARROW: f32 = 53.0;
/// The same where it covers the page
const WIDE_OVER: f32 = 300.0;
/// A window from this width has room for the names
const ROOMY: f32 = 660.0;
/// With less room than this, a page has some things below each other
const TIGHT: f32 = 450.0;

/// The pages of this window, and those inside them
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Accessibility,
    Magnifier,
    ScreenKeyboard,
}

impl Page {
    fn title(self) -> &'static str {
        match self {
            Self::Accessibility => "Accessibility",
            Self::Magnifier => "Magnifier",
            Self::ScreenKeyboard => "On-screen keyboard",
        }
    }

    /// The page that this one is inside
    fn parent(self) -> Option<Self> {
        match self {
            Self::Magnifier | Self::ScreenKeyboard => Some(Self::Accessibility),
            Self::Accessibility => None,
        }
    }

    /// The page in the sidebar that this one belongs to
    fn root(self) -> Self {
        self.parent().map_or(self, Self::root)
    }

    /// Whether it is one list, which doesn't get wider with more room for columns
    fn is_list(self) -> bool {
        matches!(self, Self::Magnifier | Self::ScreenKeyboard)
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
            Place::Cosmic("wireless"),
            "network internet wireless password",
        ),
        entry(
            Icon::Bluetooth,
            "Bluetooth",
            Place::Cosmic("bluetooth"),
            "devices pair headphones mouse",
        ),
        entry(
            Icon::Globe,
            "Network",
            Place::Cosmic("network"),
            "wired vpn ethernet cable internet address wireguard openvpn",
        ),
    ],
    &[
        entry(
            Icon::Palette,
            "Appearance",
            Place::Cosmic("appearance"),
            "dark light mode theme accent color colour font icons cursor glass density",
        ),
        entry(
            Icon::Picture,
            "Wallpaper",
            Place::Cosmic("wallpaper"),
            "background picture slideshow colors colours",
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
            "volume output input microphone speakers headphones audio applications profiles",
        ),
        entry(
            Icon::Battery,
            "Power & battery",
            Place::Cosmic("power"),
            "battery saver sleep charge suspend screen mode performance led",
        ),
        entry(
            Icon::Keyboard,
            "Keyboard",
            Place::Cosmic("keyboard"),
            "layout shortcuts typing language input source compose repeat",
        ),
        entry(
            Icon::Mouse,
            "Mouse & touchpad",
            Place::Cosmic("mouse"),
            "pointer speed scroll tap click gestures drawing tablet pen",
        ),
    ],
    &[
        entry(
            Icon::Bell,
            "Notifications",
            Place::Cosmic(""),
            "quiet do not disturb banners",
        ),
        entry(
            Icon::Apps,
            "Apps",
            Place::Cosmic("applications"),
            "default startup autostart flatpak permissions x11",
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
            "date zone region format locale clock calendar world",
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
    /// Closes the sidebar where it covers the page
    Uncover,
    /// Time to draw the next step of a movement
    Frame,
    Refresh,
    Accessibility(accessibility::Message),
    NextField,
    Escape,
    Ignore,
    Move,
    Resize(Direction),
    Maximize,
    Maximized(bool),
    Resized(Size),
    Opened(window::Id),
    /// The compositor can blur what is behind the window
    Blurs(&'static Frost),
    Close,
}

impl From<accessibility::Message> for Message {
    fn from(message: accessibility::Message) -> Self {
        Self::Accessibility(message)
    }
}

struct Window {
    page: Page,
    query: String,
    pointed: Option<&'static str>,
    symbol: Symbol,
    /// 1 when the sidebar shows names
    names: Motion,
    wide: bool,
    maximized: bool,
    size: Size,
    /// The blur behind the window, and the area it has now
    frost: Option<&'static Frost>,
    frosted: Option<(Size, f32)>,
    /// The moment that movements are drawn for
    now: Instant,
    /// The colours of COSMIC's theme, whether it is dark, and when its files were last changed
    look: Colors,
    dark: bool,
    changed: themes::Changed,
    /// Whether the compositor can blur what is behind the window
    blurs: bool,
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
            text_color: window.look.text(),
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
        let dark = themes::is_dark();
        let window = Self {
            page: Page::Accessibility,
            query: String::new(),
            pointed: None,
            symbol: Symbol::default(),
            names: Motion::new(1.0, 240),
            wide: true,
            maximized: false,
            size: SIZE,
            frost: None,
            frosted: None,
            now: Instant::now(),
            look: themes::look(dark),
            dark,
            changed: themes::changed(),
            blurs: false,
            accessibility: accessibility::State::read(),
        };
        (window, Task::none())
    }

    fn subscription(&self) -> Subscription<Message> {
        // Asks about the moment on screen, so the end of a movement gets drawn too
        let moving = self.symbol.is_moving(self.now) || self.names.is_moving(self.now);
        let frames = if moving {
            window::frames().map(|_| Message::Frame)
        } else {
            Subscription::none()
        };
        Subscription::batch([
            frames,
            window::open_events().map(Message::Opened),
            window::close_requests().map(|_| Message::Close),
            Subscription::run(asked_to_close),
            iced::time::every(Duration::from_secs(2)).map(|_| Message::Refresh),
            window::resize_events().map(|(_, size)| Message::Resized(size)),
            listen().map(|event| match event {
                KeyEvent::KeyPressed {
                    key: Key::Named(key),
                    ..
                } => match key {
                    Named::Tab => Message::NextField,
                    Named::Escape => Message::Escape,
                    _ => Message::Ignore,
                },
                _ => Message::Ignore,
            }),
        ])
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.apply(message);
        self.blur();
        task
    }

    /// The colours to draw with
    fn look(&self) -> Colors {
        if self.blurs {
            self.look.on_glass()
        } else {
            self.look.opaque()
        }
    }

    /// Keeps the blur behind the window in its shape.
    fn blur(&mut self) {
        let Some(frost) = self.frost else {
            return;
        };
        let kit = self.look();
        let radius = if self.maximized {
            0.0
        } else {
            kit.window_radius()
        };
        let area = kit.is_glass().then_some((self.size, radius));
        if area == self.frosted {
            return;
        }
        self.frosted = area;
        match area {
            Some((size, radius)) => frost.cover(size, radius),
            None => frost.clear(),
        }
    }

    fn apply(&mut self, message: Message) -> Task<Message> {
        if !matches!(message, Message::Ignore) {
            self.now = Instant::now();
        }
        match message {
            Message::Go(page) => {
                self.query.clear();
                self.uncover();
                if page != self.page {
                    self.page = page;
                    return to_top();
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
            Message::Uncover => self.uncover(),
            Message::Refresh => {
                self.accessibility = accessibility::State::read();
                let changed = themes::changed();
                if changed != self.changed {
                    self.changed = changed;
                    self.dark = themes::is_dark();
                    self.look = themes::look(self.dark);
                }
            }
            Message::Accessibility(message) => self.accessibility.update(message),
            Message::NextField => return operation::focus_next(),
            Message::Escape => {
                self.query.clear();
                self.uncover();
            }
            Message::Move => return window::latest().and_then(window::drag),
            Message::Resize(direction) => {
                return window::latest().and_then(move |id| window::drag_resize(id, direction));
            }
            Message::Maximize => return window::latest().and_then(window::toggle_maximize),
            Message::Opened(id) => {
                return window::run(id, Frost::of)
                    .and_then(|frost| Task::done(Message::Blurs(frost)));
            }
            Message::Blurs(frost) => {
                self.frost = Some(frost);
                self.blurs = true;
            }
            Message::Resized(size) => {
                // In a small window the page needs the room of the sidebar's names
                let had_room = self.size.width >= ROOMY;
                let has_room = size.width >= ROOMY;
                self.size = size;
                if has_room != had_room {
                    self.show_names(has_room);
                }
                return window::latest()
                    .and_then(window::is_maximized)
                    .map(Message::Maximized);
            }
            Message::Maximized(maximized) => self.maximized = maximized,
            Message::Close => return iced::exit(),
            _ => {}
        }
        Task::none()
    }

    fn view(&self) -> Element<'_, Message> {
        let kit = self.look();
        let names = self.names.at(self.now);
        let is_over = self.has_sidebar_over() && names > 0.0;
        let widest = if is_over {
            // The page stays as it is behind it
            (self.size.width - NARROW).min(WIDE_OVER)
        } else {
            WIDE
        };
        let sidebar = kit
            .side(self.sidebar(kit, names > 0.0), self.maximized)
            .width(mix(NARROW, widest, names))
            .clip(true);
        let content: Element<'_, Message> = if is_over {
            let page = row![space().width(NARROW + 1.0), self.content(kit)];
            let sidebar = kit.over(sidebar, self.maximized, names, Message::Uncover);
            stack![page, sidebar].into()
        } else {
            row![sidebar, kit.divider(), self.content(kit)].into()
        };
        let window = kit.window(content, self.maximized);
        let edges = (!self.maximized).then(edges);
        stack![window].push(edges).into()
    }

    /// Whether the names in the sidebar go over the page, since there is no room next to it
    fn has_sidebar_over(&self) -> bool {
        self.size.width < ROOMY
    }

    /// Closes the sidebar where it covers the page.
    fn uncover(&mut self) {
        if self.has_sidebar_over() && self.wide {
            self.show_names(false);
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
        let symbol = kit.symbol(&self.symbol, self.now, events);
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
                let page = self.page.root();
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
        let rows: Element<'_, Message> = if self.has_sidebar_over() && !self.query.trim().is_empty()
        {
            self.results(kit.narrow(true))
        } else {
            rows.into()
        };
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
        let is_over = self.has_sidebar_over();
        // Then the results are in the sidebar
        let searching = !self.query.trim().is_empty() && !is_over;
        let parent = self.page.parent().filter(|_| !searching);
        let start: Element<_> = match parent {
            Some(page) => kit.round_button(Icon::Back, 30.0, Tint::Text, Message::Go(page)),
            None => space().width(30).into(),
        };
        let sidebar = if is_over {
            NARROW
        } else {
            mix(NARROW, WIDE, self.names.at(self.now))
        };
        let room = self.size.width - sidebar - 1.0;
        let title = kit.title(if searching {
            "Results"
        } else {
            self.page.title()
        });
        let title = row![start, title].spacing(6).align_y(iced::Center);
        let kit = kit.narrow(room < TIGHT);
        let width = page_width(room, searching || self.page.is_list());
        let top = kit.page_top(room, width, title, Message::Close);
        let top = mouse_area(top)
            .on_press(Message::Move)
            .on_double_click(Message::Maximize);
        let page = if searching {
            self.results(kit)
        } else {
            match self.page {
                Page::Accessibility => self.accessibility.view(kit),
                Page::Magnifier => self.accessibility.magnifier(kit),
                Page::ScreenKeyboard => self.accessibility.screen_keyboard(kit),
            }
        };
        column![top].push(kit.page(width, page)).into()
    }

    /// The settings that match the search, and the pages that do if no setting on them does
    fn results(&self, kit: Colors) -> Element<'_, Message> {
        let query = self.query.trim().to_lowercase();
        let matches = |words: &str| words.to_lowercase().contains(&query);
        let mut rows = Vec::new();
        for entry in SIDEBAR.into_iter().flatten() {
            let mut names: Vec<(String, Page)> = Vec::new();
            if let Place::Here(Page::Accessibility) = entry.place {
                let settings = accessibility::SETTINGS.iter();
                names.extend(settings.map(|Found(page, name)| ((*name).to_owned(), *page)));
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
            Direction::North | Direction::South => iced::mouse::Interaction::ResizingVertically,
            Direction::East | Direction::West => iced::mouse::Interaction::ResizingHorizontally,
            Direction::NorthWest | Direction::SouthEast => {
                iced::mouse::Interaction::ResizingDiagonallyDown
            }
            Direction::NorthEast | Direction::SouthWest => {
                iced::mouse::Interaction::ResizingDiagonallyUp
            }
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
