//! Bluecosm's settings: one window with a quiet sidebar. Pages that it doesn't have yet open in
//! COSMIC Settings.
//!
//! It can start on a page: `bluecosm-settings wifi`, `bluetooth`, `network`, `appearance`,
//! `wallpaper`, `sound`, `power`, `keyboard`, `mouse`, `touchpad`, `tablet`,
//! `notifications`, `apps`, `time`, `language`, `users`, `updates`, `previous-version`, `storage`,
//! `optional-apps`, `about`, `panel`, `dock`, `workspaces`, `windows`, `displays` or
//! `accessibility`. With the name of a network after `wifi`, it asks for that network's password.

mod controls;
mod i18n;

#[path = "pages/about.rs"]
mod about;
#[path = "pages/accessibility.rs"]
mod accessibility;
#[path = "pages/appearance.rs"]
mod appearance;
#[path = "pages/apps.rs"]
mod apps;
#[path = "pages/bluetooth.rs"]
mod bluetooth;
#[path = "pages/displays.rs"]
mod displays;
#[path = "pages/dock.rs"]
mod dock;
#[path = "pages/extras.rs"]
mod extras;
#[path = "pages/hub.rs"]
mod hub;
#[path = "pages/keyboard.rs"]
mod keyboard;
#[path = "pages/mouse.rs"]
mod mouse;
#[path = "pages/network.rs"]
mod network;
#[path = "pages/notifications.rs"]
mod notifications;
#[path = "pages/panel.rs"]
mod panel;
#[path = "pages/power.rs"]
mod power;
#[path = "pages/sound.rs"]
mod sound;
#[path = "pages/time.rs"]
mod time;
#[path = "pages/updates.rs"]
mod updates;
#[path = "pages/users.rs"]
mod users;
#[path = "pages/wallpaper.rs"]
mod wallpaper;
#[path = "pages/wifi.rs"]
mod wifi;
#[path = "pages/windows.rs"]
mod windows;

use std::{
    env,
    time::{Duration, Instant},
};

use mouse::Tab;

use crate::controls::frost::Frost;
use crate::controls::pen::Pens;
use crate::controls::shortcuts::{self, Category};
use crate::controls::spread::Spread;
use bluecosm_core::desktop::finder::plain;
use bluecosm_core::hardware::system::{self, Change, Details, System};
use bluecosm_core::single;
use bluecosm_ui::kit::{self, Colors, Icon, SymbolEvents};
use bluecosm_ui::motion::{Motion, mix};
use bluecosm_ui::services::seat;
use bluecosm_ui::themes::Mode;
use bluecosm_ui::title_bar::{Button, Buttons};
use bluecosm_ui::widgets::page::{Group, Tint, page_width};
use bluecosm_ui::widgets::reveal::{reveal, to_top};
use bluecosm_ui::widgets::symbol::Symbol;
use iced::{
    Color, Element, Length, Size, Subscription, Task, Theme,
    keyboard::{Event as KeyEvent, Key, key::Named, listen},
    padding,
    widget::{column, container, mouse_area, operation, row, space, stack},
    window::{self, Direction},
};

const NAME: &str = "bluecosm-settings";
const QUICK_MENU: &str = "bluecosm-quick-settings";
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
/// So much room there has to be for the long names of tabs next to the title
const ROOM_FOR_TABS: f32 = 540.0;
/// And for three of them after a long title
const ROOM_FOR_MORE_TABS: f32 = 640.0;
/// The same for the whole names of two displays
const ROOM_FOR_NAMES: f32 = 580.0;
/// From this height a picture stays above its page when that scrolls
const ROOMY_HEIGHT: f32 = 480.0;

/// The pages of this window, and those inside them
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Page {
    Wifi,
    Bluetooth,
    /// One of several Bluetooth adapters
    BluetoothAdapter,
    Network,
    Appearance,
    DarkTheme,
    LightTheme,
    Wallpaper,
    Sound,
    SoundApps,
    SoundCards,
    Power,
    Keyboard,
    Shortcuts,
    ShortcutGroup(Category),
    Mouse(Tab),
    Notifications,
    Apps,
    AllApps,
    X11,
    /// Optional apps, and virtual machines
    Extras,
    Time(time::Tab),
    Users,
    Updates,
    /// The version of the system from before
    Previous,
    /// Room on the disk that nothing needs
    Space,
    About,
    Panel(panel::Tab),
    Windows(windows::Tab),
    Displays,
    Accessibility,
    Magnifier,
    ScreenKeyboard,
}

impl Page {
    fn title(self) -> String {
        match self {
            Self::Wifi => crate::fl!("settings-page-wifi"),
            // An adapter has a name of its own, which the page shows instead
            Self::Bluetooth | Self::BluetoothAdapter => crate::fl!("settings-page-bluetooth"),
            Self::Network => crate::fl!("settings-page-network"),
            Self::Appearance => crate::fl!("settings-page-appearance"),
            Self::DarkTheme => crate::fl!("settings-page-dark-theme"),
            Self::LightTheme => crate::fl!("settings-page-light-theme"),
            Self::Wallpaper => crate::fl!("settings-page-wallpaper"),
            Self::Sound => crate::fl!("settings-page-sound"),
            Self::SoundApps => crate::fl!("settings-page-sound-apps"),
            Self::SoundCards => crate::fl!("settings-page-sound-cards"),
            Self::Power => crate::fl!("settings-page-power"),
            Self::Keyboard => crate::fl!("settings-page-keyboard"),
            Self::Shortcuts => crate::fl!("settings-page-shortcuts"),
            Self::ShortcutGroup(category) => category.name().to_owned(),
            Self::Mouse(_) => crate::fl!("settings-page-mouse"),
            Self::Notifications => crate::fl!("settings-page-notifications"),
            Self::Apps => crate::fl!("settings-page-apps"),
            Self::Time(_) => crate::fl!("settings-page-time"),
            Self::Users => crate::fl!("settings-page-users"),
            Self::Updates => crate::fl!("settings-page-updates"),
            Self::Previous => crate::fl!("settings-page-previous"),
            Self::Space => crate::fl!("settings-page-space"),
            Self::Extras => crate::fl!("settings-page-extras"),
            Self::About => crate::fl!("settings-page-about"),
            Self::Panel(_) => crate::fl!("settings-page-panel"),
            Self::Windows(_) => crate::fl!("settings-page-windows"),
            Self::Displays => crate::fl!("settings-page-displays"),
            Self::AllApps => crate::fl!("settings-page-all-apps"),
            Self::X11 => crate::fl!("settings-page-x11"),
            Self::Accessibility => crate::fl!("settings-page-accessibility"),
            Self::Magnifier => crate::fl!("settings-page-magnifier"),
            Self::ScreenKeyboard => crate::fl!("settings-page-screen-keyboard"),
        }
    }

    fn en_title(self) -> &'static str {
        match self {
            Self::Wifi => "Wi-Fi",
            Self::Bluetooth | Self::BluetoothAdapter => "Bluetooth",
            Self::Network => "Network",
            Self::Appearance => "Appearance",
            Self::DarkTheme => "Dark theme",
            Self::LightTheme => "Light theme",
            Self::Wallpaper => "Wallpaper",
            Self::Sound => "Sound",
            Self::SoundApps => "Applications",
            Self::SoundCards => "Device profiles",
            Self::Power => "Power & battery",
            Self::Keyboard => "Keyboard",
            Self::Shortcuts => "Keyboard shortcuts",
            Self::ShortcutGroup(category) => category.name(),
            Self::Mouse(_) => "Mouse & touchpad",
            Self::Notifications => "Notifications",
            Self::Apps => "Apps",
            Self::Time(_) => "Time & language",
            Self::Users => "Users",
            Self::Updates => "Updates & storage",
            Self::Previous => "Previous version",
            Self::Space => "Free up space",
            Self::Extras => "Optional apps",
            Self::About => "About",
            Self::Panel(_) => "Panel & dock",
            Self::Windows(_) => "Windows & workspaces",
            Self::Displays => "Displays",
            Self::AllApps => "All apps",
            Self::X11 => "X11 applications compatibility",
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
            Self::DarkTheme | Self::LightTheme => Some(Self::Appearance),
            Self::SoundApps | Self::SoundCards => Some(Self::Sound),
            Self::Shortcuts => Some(Self::Keyboard),
            Self::ShortcutGroup(_) => Some(Self::Shortcuts),
            Self::AllApps | Self::X11 | Self::Extras => Some(Self::Apps),
            Self::Previous | Self::Space => Some(Self::Updates),
            Self::Wifi
            | Self::Bluetooth
            | Self::Network
            | Self::Appearance
            | Self::Wallpaper
            | Self::Sound
            | Self::Power
            | Self::Keyboard
            | Self::Mouse(_)
            | Self::Notifications
            | Self::Apps
            | Self::Time(_)
            | Self::Users
            | Self::Updates
            | Self::About
            | Self::Panel(_)
            | Self::Windows(_)
            | Self::Displays
            | Self::Accessibility => None,
        }
    }

    /// The page in the sidebar that this one belongs to
    fn root(self) -> Self {
        match self {
            Self::Mouse(_) => Self::Mouse(Tab::Mouse),
            Self::Time(_) => Self::Time(time::Tab::Date),
            Self::Panel(_) => Self::Panel(panel::Tab::Panel),
            Self::Windows(_) => Self::Windows(windows::Tab::Workspaces),
            _ => self.parent().map_or(self, Self::root),
        }
    }

    /// Whether it is one list, which doesn't get wider with more room for columns
    fn is_list(self) -> bool {
        matches!(
            self,
            Self::SoundApps
                | Self::SoundCards
                | Self::ShortcutGroup(_)
                | Self::Shortcuts
                | Self::AllApps
                | Self::ScreenKeyboard
                | Self::Magnifier
                | Self::Users
                | Self::Extras
                | Self::Space
        )
    }

    fn is_bluetooth(self) -> bool {
        matches!(self, Self::Bluetooth | Self::BluetoothAdapter)
    }

    fn is_sound(self) -> bool {
        matches!(self, Self::Sound | Self::SoundApps | Self::SoundCards)
    }

    fn is_keyboard(self) -> bool {
        self.root() == Self::Keyboard
    }

    fn is_appearance(self) -> bool {
        matches!(self, Self::Appearance | Self::DarkTheme | Self::LightTheme)
    }
}

/// A setting that the search can find, and the page it is on
#[derive(Clone, Copy)]
pub struct Found(pub Page, pub &'static str);

/// A localized setting entry for bilingual search (matches both localized and canonical English).
pub struct SearchItem {
    pub page: Page,
    pub en_name: &'static str,
    pub localized: fn() -> String,
}

fn expand_umlauts(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            'ä' | 'Ä' => out.push_str("ae"),
            'ö' | 'Ö' => out.push_str("oe"),
            'ü' | 'Ü' => out.push_str("ue"),
            other => out.push(other),
        }
    }
    out
}

/// Checks whether every whitespace-separated query token matches some localized or canonical
/// English text using Unicode case-folding, diacritic folding (`ä`/`ö`/`ü`), `ae`/`oe`/`ue`
/// German umlaut expansion, and `ß` → `ss` folding.
fn matches_bilingual(query: &str, candidates: &[&str]) -> bool {
    let needle = plain(query.trim());
    let tokens: Vec<&str> = needle.split_whitespace().collect();
    if tokens.is_empty() {
        return true;
    }
    let mut haystacks = Vec::with_capacity(candidates.len());
    for text in candidates {
        haystacks.push(plain(text));
        if text
            .chars()
            .any(|ch| matches!(ch, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü'))
        {
            haystacks.push(plain(&expand_umlauts(text)));
        }
    }
    tokens
        .iter()
        .all(|tok| haystacks.iter().any(|h| h.contains(tok)))
}

struct Entry {
    icon: Icon,
    name: &'static str,
    page: Page,
    /// Other English words that the search finds it by
    words: &'static str,
    localized_words: fn() -> String,
}

const fn entry(
    icon: Icon,
    name: &'static str,
    page: Page,
    words: &'static str,
    localized_words: fn() -> String,
) -> Entry {
    Entry {
        icon,
        name,
        page,
        words,
        localized_words,
    }
}

/// Everything in the sidebar, in its groups
const SIDEBAR: [&[Entry]; 4] = [
    &[
        entry(
            Icon::Wifi,
            "Wi-Fi",
            Page::Wifi,
            "network internet wireless password",
            || crate::fl!("settings-kw-wifi"),
        ),
        entry(
            Icon::Bluetooth,
            "Bluetooth",
            Page::Bluetooth,
            "devices pair headphones mouse",
            || crate::fl!("settings-kw-bluetooth"),
        ),
        entry(
            Icon::Globe,
            "Network",
            Page::Network,
            "wired vpn ethernet cable internet address wireguard openvpn",
            || crate::fl!("settings-kw-network"),
        ),
    ],
    &[
        entry(
            Icon::Palette,
            "Appearance",
            Page::Appearance,
            "dark light mode theme accent color colour font icons cursor glass density",
            || crate::fl!("settings-kw-appearance"),
        ),
        entry(
            Icon::Picture,
            "Wallpaper",
            Page::Wallpaper,
            "background picture slideshow colors colours",
            || crate::fl!("settings-kw-wallpaper"),
        ),
        entry(
            Icon::Panel,
            "Panel & dock",
            Page::Panel(panel::Tab::Panel),
            "top bar dock applets islands notches pinned favorites",
            || crate::fl!("settings-kw-panel"),
        ),
        entry(
            Icon::Window,
            "Windows & workspaces",
            Page::Windows(windows::Tab::Workspaces),
            "window management super key focus title buttons overview snap edges",
            || crate::fl!("settings-kw-windows"),
        ),
    ],
    &[
        entry(
            Icon::Display,
            "Displays",
            Page::Displays,
            "screen monitor brightness scale resolution mirroring orientation refresh rate",
            || crate::fl!("settings-kw-displays"),
        ),
        entry(
            Icon::Volume,
            "Sound",
            Page::Sound,
            "volume output input microphone speakers headphones audio applications profiles",
            || crate::fl!("settings-kw-sound"),
        ),
        entry(
            Icon::Battery,
            "Power & battery",
            Page::Power,
            "battery saver sleep charge suspend screen mode performance led",
            || crate::fl!("settings-kw-power"),
        ),
        entry(
            Icon::Keyboard,
            "Keyboard",
            Page::Keyboard,
            "layout shortcuts typing language input source compose repeat",
            || crate::fl!("settings-kw-keyboard"),
        ),
        entry(
            Icon::Mouse,
            "Mouse & touchpad",
            Page::Mouse(Tab::Mouse),
            "pointer speed scroll tap click gestures drawing tablet pen",
            || crate::fl!("settings-kw-mouse"),
        ),
    ],
    &[
        entry(
            Icon::Bell,
            "Notifications",
            Page::Notifications,
            "quiet do not disturb banners",
            || crate::fl!("settings-kw-notifications"),
        ),
        entry(
            Icon::Apps,
            "Apps",
            Page::Apps,
            "default startup autostart flatpak permissions x11",
            || crate::fl!("settings-kw-apps"),
        ),
        entry(
            Icon::Accessibility,
            "Accessibility",
            Page::Accessibility,
            "zoom contrast reader",
            || crate::fl!("settings-kw-accessibility"),
        ),
        entry(
            Icon::Clock,
            "Time & language",
            Page::Time(time::Tab::Date),
            "date zone region format locale clock calendar world",
            || crate::fl!("settings-kw-time"),
        ),
        entry(
            Icon::User,
            "Users",
            Page::Users,
            "account password login people profile picture",
            || crate::fl!("settings-kw-users"),
        ),
        entry(
            Icon::Updates,
            "Updates & storage",
            Page::Updates,
            "upgrade rollback previous version cleanup clean up free disk space flatpak runtimes system image",
            || crate::fl!("settings-kw-updates"),
        ),
        entry(
            Icon::Info,
            "About",
            Page::About,
            "device name version hostname computer information",
            || crate::fl!("settings-kw-about"),
        ),
    ],
];

#[derive(Debug, Clone)]
pub enum Message {
    Go(Page),
    /// Opens a page of COSMIC Settings
    Cosmic(&'static str),
    Search(String),
    /// The menu symbol: the pointer is on it, or holds it down, and lets go
    PointAtSymbol(bool),
    Hold,
    Release,
    /// Closes the sidebar where it covers the page
    Uncover,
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
    Appearance(appearance::Message),
    Wallpaper(wallpaper::Message),
    Sound(sound::Message),
    Power(power::Message),
    Keyboard(keyboard::Message),
    Mouse(mouse::Message),
    Notifications(notifications::Message),
    Apps(apps::Message),
    Time(time::Message),
    Users(users::Message),
    Updates(updates::Message),
    Extras(extras::Message),
    About(about::Message),
    Panel(panel::Message),
    Hub(hub::Message),
    Dock(dock::Message),
    Windows(windows::Message),
    Displays(displays::Message),
    /// Opens the quick menu to choose what is in it
    QuickMenu,
    Accessibility(accessibility::Message),
    /// This, once there is a picture of the window from before it
    Turn(window::Screenshot, Box<Message>),
    NextField,
    Escape,
    Ignore,
    Move,
    Resize(Direction),
    Minimize,
    Maximize,
    Maximized(bool),
    Resized(Size),
    Opened(window::Id),
    /// The compositor can give the window the keys of shortcuts
    Keys(&'static seat::Shortcuts),
    /// The compositor can blur what is behind the window
    Blurs(&'static Frost),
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

impl From<appearance::Message> for Message {
    fn from(message: appearance::Message) -> Self {
        Self::Appearance(message)
    }
}

impl From<wallpaper::Message> for Message {
    fn from(message: wallpaper::Message) -> Self {
        Self::Wallpaper(message)
    }
}

impl From<accessibility::Message> for Message {
    fn from(message: accessibility::Message) -> Self {
        Self::Accessibility(message)
    }
}

struct Window {
    page: Page,
    query: String,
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
    system: System,
    /// Counts changes, so that an answer from before the last one can't undo it on screen
    changes: u64,
    wifi: wifi::State,
    bluetooth: bluetooth::State,
    network: network::State,
    appearance: appearance::State,
    wallpaper: wallpaper::State,
    sound: sound::State,
    power: power::State,
    keyboard: keyboard::State,
    mouse: mouse::State,
    notifications: notifications::State,
    apps: apps::State,
    time: time::State,
    users: users::State,
    updates: updates::State,
    extras: extras::State,
    about: about::State,
    panel: panel::State,
    hub: hub::State,
    dock: dock::State,
    windows: windows::State,
    displays: displays::State,
    /// The circle in which the window turns from light to dark, or back
    spread: Spread,
    accessibility: accessibility::State,
}

fn main() -> iced::Result {
    // The new window takes over, because only a new one may come to the front
    single::close_running(NAME);
    iced::application(Window::new, Window::update, Window::view)
        .title("Settings")
        .subscription(Window::subscription)
        .theme(|window: &Window| {
            if window.appearance.is_dark() {
                Theme::Dark
            } else {
                Theme::Light
            }
        })
        .style(|window, _| iced::theme::Style {
            background_color: Color::TRANSPARENT,
            text_color: window.appearance.look(window.now).text(),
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
        // Next to this program first, so that a version that isn't installed opens its own
        let beside = env::current_exe().map(|path| path.with_file_name(program));
        let path = beside.ok().filter(|path| path.exists());
        let ended = tokio::process::Command::new(path.unwrap_or_else(|| program.into()))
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
        crate::i18n::init();
        let mut arguments = env::args().skip(1);
        let page = match arguments.next().as_deref() {
            Some("bluetooth") => Page::Bluetooth,
            Some("network") => Page::Network,
            Some("appearance") => Page::Appearance,
            Some("wallpaper") => Page::Wallpaper,
            Some("sound") => Page::Sound,
            Some("power") => Page::Power,
            Some("keyboard") => Page::Keyboard,
            Some("shortcuts") => Page::Shortcuts,
            Some("mouse") => Page::Mouse(Tab::Mouse),
            Some("touchpad") => Page::Mouse(Tab::Touchpad),
            Some("tablet") => Page::Mouse(Tab::Tablet),
            Some("notifications") => Page::Notifications,
            Some("apps") => Page::Apps,
            Some("time") => Page::Time(time::Tab::Date),
            Some("language") => Page::Time(time::Tab::Region),
            Some("users") => Page::Users,
            Some("updates") => Page::Updates,
            Some("storage") => Page::Space,
            Some("previous-version") => Page::Previous,
            Some("optional-apps") => Page::Extras,
            Some("about") => Page::About,
            Some("panel") => Page::Panel(panel::Tab::Panel),
            Some("hub") => Page::Panel(panel::Tab::Hub),
            Some("workspaces") => Page::Windows(windows::Tab::Workspaces),
            Some("windows") => Page::Windows(windows::Tab::Windows),
            Some("title-bars") => Page::Windows(windows::Tab::TitleBars),
            Some("dock") => Page::Panel(panel::Tab::Dock),
            Some("displays") => Page::Displays,
            Some("accessibility") => Page::Accessibility,
            _ => Page::Wifi,
        };
        let mut window = Self {
            page,
            query: String::new(),
            symbol: Symbol::default(),
            names: Motion::new(1.0, 240),
            wide: true,
            maximized: false,
            size: SIZE,
            frost: None,
            frosted: None,
            now: Instant::now(),
            system: System::default(),
            changes: 0,
            wifi: wifi::State::new(arguments.next()),
            bluetooth: bluetooth::State::new(),
            network: network::State::new(),
            appearance: appearance::State::read(),
            wallpaper: wallpaper::State::new(),
            sound: sound::State::new(),
            power: power::State::new(),
            keyboard: keyboard::State::new(),
            mouse: mouse::State::new(),
            notifications: notifications::State::new(),
            apps: apps::State::new(),
            time: time::State::new(),
            users: users::State::new(),
            updates: updates::State::new(),
            extras: extras::State::new(),
            about: about::State::new(),
            panel: panel::State::new(),
            hub: hub::State::new(),
            dock: dock::State::new(),
            windows: windows::State::new(),
            displays: displays::State::new(),
            spread: Spread::default(),
            accessibility: accessibility::State::read(),
        };
        window.sound.go(page, window.now);
        let read = window.read_system();
        let appearance = window.appearance.go(page, window.now);
        let wallpaper = window.wallpaper.go(page, window.now);
        let power = window.power.go(page, window.now);
        let keyboard = window.keyboard.go(page, window.now);
        let mouse = window.mouse.go(page, window.now);
        let notifications = window.notifications.go(page, window.now);
        let apps = window.apps.go(page, window.now);
        let time = window.time.go(page, window.now);
        let users = window.users.go(page, window.now);
        let updates = window.updates.go(page, window.now);
        let extras = window.extras.go(page, window.now);
        let about = window.about.go(page, window.now);
        let panel = window.panel.go(page, window.now);
        let hub = window.hub.go(page, window.now);
        let dock = window.dock.go(page, window.now);
        let windows = window.windows.go(page, window.now);
        let displays = window.displays.go(page, window.now);
        let tasks = [
            read,
            keyboard.map(Message::from),
            mouse.map(Message::from),
            notifications.map(Message::from),
            apps.map(Message::from),
            time.map(Message::from),
            users.map(Message::from),
            updates.map(Message::from),
            extras.map(Message::from),
            about.map(Message::from),
            panel.map(Message::from),
            hub.map(Message::from),
            dock.map(Message::from),
            windows.map(Message::from),
            displays.map(Message::from),
            power.map(Message::from),
            appearance.map(Message::from),
            wallpaper.map(Message::from),
        ];
        (window, Task::batch(tasks))
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "only while the settings are open, until every page is told of changes"
    )]
    fn subscription(&self) -> Subscription<Message> {
        // Asks about the moment on screen, so the end of a movement gets drawn too
        let moving = self.symbol.is_moving(self.now)
            || self.names.is_moving(self.now)
            || self.wifi.is_moving(self.now)
            || self.bluetooth.is_moving(self.now)
            || self.network.is_moving(self.now)
            || self.appearance.is_moving(self.now)
            || self.wallpaper.is_moving(self.now)
            || self.sound.is_moving(self.now)
            || self.power.is_moving(self.now)
            || self.keyboard.is_moving(self.now)
            || self.mouse.is_moving(self.now)
            || self.notifications.is_moving(self.now)
            || self.apps.is_moving(self.now)
            || self.time.is_moving(self.now)
            || self.users.is_moving(self.now)
            || self.updates.is_moving(self.now)
            || self.extras.is_moving(self.now)
            || self.about.is_moving(self.now)
            || self.panel.is_moving(self.now)
            || self.hub.is_moving(self.now)
            || self.dock.is_moving(self.now)
            || self.windows.is_moving(self.now)
            || self.displays.is_moving(self.now)
            || self.spread.is_moving(self.now);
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
            self.wallpaper.subscription().map(Message::from),
            self.sound.subscription().map(Message::from),
            self.power.subscription().map(Message::from),
            self.keyboard.subscription().map(Message::from),
            self.notifications.subscription().map(Message::from),
            self.time.subscription().map(Message::from),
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

    fn read_system(&self) -> Task<Message> {
        let changes = self.changes;
        let details = Details {
            only: None,
            adapter: self.wifi.adapter(),
            networks: self.page == Page::Wifi,
            connections: self.page == Page::Network,
        };
        Task::perform(system::read(details), move |system| {
            Message::System(changes, Box::new(system))
        })
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        let message = match message {
            Message::Appearance(appearance::Message::Customize(Mode::Dark)) => {
                Message::Go(Page::DarkTheme)
            }
            Message::Appearance(appearance::Message::Customize(Mode::Light)) => {
                Message::Go(Page::LightTheme)
            }
            message => message,
        };
        let turns = match &message {
            Message::Go(page) => self.appearance.turns_on(*page),
            Message::Appearance(message) => self.appearance.turns(message),
            _ => false,
        };
        if turns {
            return window::latest()
                .and_then(window::screenshot)
                .map(move |before| Message::Turn(before, Box::new(message.clone())));
        }
        let task = self.apply(message);
        self.blur();
        task
    }

    /// Keeps the blur behind the window in its shape.
    fn blur(&mut self) {
        let Some(frost) = self.frost else {
            return;
        };
        let kit = self.appearance.look(self.now);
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
        let before = self.now;
        if !matches!(message, Message::Ignore) {
            self.now = Instant::now();
        }
        match message {
            Message::Go(page) => {
                self.query.clear();
                self.uncover();
                if page != self.page {
                    let left = if self.page.is_bluetooth() && !page.is_bluetooth() {
                        self.bluetooth.leave(self.now)
                    } else {
                        Task::none()
                    };
                    self.page = page;
                    self.wifi.leave(self.now);
                    self.network.leave(self.now);
                    self.sound.go(page, self.now);
                    let looks = self.appearance.go(page, self.now).map(Message::from);
                    let wallpaper = self.wallpaper.go(page, self.now).map(Message::from);
                    let power = self.power.go(page, self.now).map(Message::from);
                    let keyboard = self.keyboard.go(page, self.now).map(Message::from);
                    let mouse = self.mouse.go(page, self.now).map(Message::from);
                    let notifications = self.notifications.go(page, self.now);
                    let apps = self.apps.go(page, self.now).map(Message::from);
                    let time = self.time.go(page, self.now).map(Message::from);
                    let users = self.users.go(page, self.now).map(Message::from);
                    let updates = self.updates.go(page, self.now).map(Message::from);
                    let extras = self.extras.go(page, self.now).map(Message::from);
                    let about = self.about.go(page, self.now).map(Message::from);
                    let panel = self.panel.go(page, self.now).map(Message::from);
                    let hub = self.hub.go(page, self.now).map(Message::from);
                    let dock = self.dock.go(page, self.now).map(Message::from);
                    let windows = self.windows.go(page, self.now).map(Message::from);
                    let displays = self.displays.go(page, self.now).map(Message::from);
                    let read = self.read_system();
                    let all = [
                        left,
                        looks,
                        wallpaper,
                        power,
                        keyboard,
                        mouse,
                        notifications.map(Message::from),
                        apps,
                        time,
                        users,
                        updates,
                        extras,
                        about,
                        panel,
                        hub,
                        dock,
                        windows,
                        displays,
                        read,
                        to_top(),
                    ];
                    return Task::batch(all);
                }
            }
            Message::Cosmic(page) => {
                let page = (!page.is_empty()).then(|| page.to_owned());
                return run("cosmic-settings", page.into_iter().collect());
            }
            Message::Search(query) => self.query = query,
            Message::PointAtSymbol(on) => self.symbol.hover(on, self.now),
            Message::Hold => self.symbol.press(true, self.now),
            Message::Release if self.symbol.pressed => {
                self.symbol.press(false, self.now);
                self.show_names(!self.wide);
            }
            Message::Uncover => self.uncover(),
            Message::Refresh => {
                self.accessibility = accessibility::State::read();
                self.sound.refresh();
                self.power.refresh();
                self.keyboard.refresh(self.now);
                let looks = self.appearance.refresh().map(Message::from);
                let wallpaper = self.wallpaper.refresh().map(Message::from);
                let mouse = self.mouse.refresh(self.now).map(Message::from);
                self.apps.refresh(self.now);
                self.time.refresh();
                self.panel.refresh();
                self.hub.refresh();
                self.dock.refresh();
                self.windows.refresh();
                self.updates.refresh(self.now);
                let notifications = self.notifications.refresh(self.now);
                let notifications = notifications.map(Message::from);
                let users = self.users.refresh().map(Message::from);
                let about = self.about.refresh().map(Message::from);
                let displays = self.displays.refresh().map(Message::from);
                let system = self.read_system();
                return Task::batch([
                    looks,
                    wallpaper,
                    mouse,
                    notifications,
                    users,
                    about,
                    displays,
                    system,
                ]);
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
                self.spread.finish(self.now);
                self.wallpaper.frame(self.now);
                let fields = [
                    self.appearance.frame(self.now).map(Message::from),
                    self.wifi.focus_new_field(),
                    self.bluetooth.focus_new_field(),
                    self.network.focus_new_field(),
                ];
                let opening = self.wifi.is_opening(before)
                    || self.bluetooth.is_opening(before)
                    || self.network.is_opening(before)
                    || self.appearance.is_opening(before)
                    || self.wallpaper.is_opening(before)
                    || self.sound.is_opening(before)
                    || self.power.is_opening(before)
                    || self.keyboard.is_opening(before)
                    || self.mouse.is_opening(before)
                    || self.apps.is_opening(before)
                    || self.time.is_opening(before)
                    || self.users.is_opening(before)
                    || self.updates.is_opening(before)
                    || self.extras.is_opening(before)
                    || self.panel.is_opening(before)
                    || self.hub.is_opening(before)
                    || self.dock.is_opening(before)
                    || self.windows.is_opening(before)
                    || self.displays.is_opening(before);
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
            Message::Appearance(appearance::Message::Wallpaper) => {
                return self.apply(Message::Go(Page::Wallpaper));
            }
            Message::Appearance(message) => {
                return self.appearance.update(message, self.now).map(Message::from);
            }
            Message::Wallpaper(message) => return self.update_wallpaper(message),
            Message::Sound(message) => {
                return self.sound.update(message, self.now).map(Message::from);
            }
            Message::Power(message) => {
                return self.power.update(message, self.now).map(Message::from);
            }
            Message::Keyboard(message) => return self.update_keyboard(message),
            Message::Mouse(mouse::Message::SetUp) => {
                return self.apply(Message::Go(Page::Mouse(Tab::Tablet)));
            }
            Message::Apps(message) => {
                return self.apps.update(message, self.now).map(Message::from);
            }
            Message::Time(message) => {
                return self.time.update(message, self.now).map(Message::from);
            }
            Message::Users(message) => {
                return self.users.update(message, self.now).map(Message::from);
            }
            Message::Panel(message) => {
                return self.panel.update(message, self.now).map(Message::from);
            }
            Message::Hub(message) => {
                return self.hub.update(message, self.now).map(Message::from);
            }
            Message::Dock(message) => {
                return self.dock.update(message, self.now).map(Message::from);
            }
            Message::Windows(message) => {
                return self.windows.update(message, self.now).map(Message::from);
            }
            Message::Displays(message) => return self.displays.update(message, self.now),
            Message::QuickMenu => return run(QUICK_MENU, vec!["edit".to_owned()]),
            Message::Updates(message) => {
                return self.updates.update(message, self.now).map(Message::from);
            }
            Message::Extras(message) => {
                return self.extras.update(message, self.now).map(Message::from);
            }
            Message::About(message) => {
                return self.about.update(message, self.now).map(Message::from);
            }
            Message::Notifications(message) => {
                let task = self.notifications.update(message, self.now);
                return task.map(Message::from);
            }
            Message::Mouse(message) => {
                return self.mouse.update(message, self.now).map(Message::from);
            }
            Message::Turn(before, message) => {
                self.spread.start(before, self.now);
                return self.apply(*message);
            }
            Message::Accessibility(message) => self.accessibility.update(message),
            // They can be part of a shortcut that is typed
            Message::NextField | Message::Escape if self.keyboard.takes_keys() => {}
            Message::NextField => return operation::focus_next(),
            Message::Escape => {
                self.query.clear();
                self.uncover();
                self.wifi.reset(self.now);
                self.network.reset(self.now);
                self.appearance.reset(self.now);
                self.wallpaper.reset(self.now);
                self.sound.reset(self.now);
                self.power.reset(self.now);
                self.keyboard.reset(self.now);
                self.mouse.reset(self.now);
                self.notifications.reset(self.now);
                self.apps.reset(self.now);
                self.time.reset(self.now);
                self.users.reset(self.now);
                self.updates.reset(self.now);
                self.extras.reset(self.now);
                self.about.reset(self.now);
                self.panel.reset(self.now);
                self.hub.reset(self.now);
                self.dock.reset(self.now);
                self.windows.reset(self.now);
                let displays = self.displays.reset(self.now).map(Message::from);
                return Task::batch([displays, self.bluetooth.reset(self.now)]);
            }
            Message::Move => return window::latest().and_then(window::drag),
            Message::Resize(direction) => {
                return window::latest().and_then(move |id| window::drag_resize(id, direction));
            }
            Message::Minimize => {
                return window::latest().and_then(|id| window::minimize(id, true));
            }
            Message::Maximize => return window::latest().and_then(window::toggle_maximize),
            Message::Opened(id) => {
                let blur =
                    window::run(id, Frost::of).and_then(|frost| Task::done(Message::Blurs(frost)));
                let keys = window::run(id, seat::Shortcuts::of)
                    .and_then(|keys| Task::done(Message::Keys(keys)));
                let pens = window::run(id, Pens::of)
                    .and_then(|pens| Task::done(mouse::Message::Pens(pens).into()));
                return Task::batch([blur, keys, pens]);
            }
            Message::Keys(keys) => self.keyboard.can_hold(keys),
            Message::Blurs(frost) => {
                self.frost = Some(frost);
                self.appearance.blurs = true;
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
            // Others shouldn't see this computer any more once the window is gone
            Message::Close => {
                let displays = self.displays.leave().map(Message::from);
                let leave = Task::batch([displays, self.bluetooth.leave(self.now)]);
                return leave.chain(iced::exit());
            }
            _ => {}
        }
        Task::none()
    }

    fn update_keyboard(&mut self, message: keyboard::Message) -> Task<Message> {
        // What a combination does can be changed on another page
        let go = match &message {
            keyboard::Message::Shortcut(keyboard::ShortcutMessage::Open(category, _)) => {
                self.apply(Message::Go(Page::ShortcutGroup(*category)))
            }
            _ => Task::none(),
        };
        let task = self.keyboard.update(message, self.now);
        Task::batch([go, task.map(Message::from)])
    }

    fn update_wallpaper(&mut self, message: wallpaper::Message) -> Task<Message> {
        let accent = match &message {
            wallpaper::Message::UseAccent(index, both) => {
                let accent = appearance::Edit::KnownAccent(*index, *both);
                let set = appearance::Message::Set(accent);
                self.appearance.update(set, self.now).map(Message::from)
            }
            _ => Task::none(),
        };
        let task = self.wallpaper.update(message, self.now);
        // A picture may go well with another accent colour
        if let Some((hue, both)) = self.wallpaper.picked.take()
            && let Some(accent) = self.appearance.accent_near(hue)
        {
            self.wallpaper.offer_accent(accent, both, self.now);
        }
        Task::batch([accent, task.map(Message::from)])
    }

    fn view(&self) -> Element<'_, Message> {
        let kit = self.appearance.look(self.now);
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
        let question = self.displays.question(kit, self.maximized, self.now);
        stack![window, self.spread.view(self.now)]
            .push(question)
            .push(edges)
            .into()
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
        let symbol = kit.symbol(&self.symbol, self.now, (false, false), events);
        let mut top = row![symbol].spacing(6).align_y(iced::Center);
        if names {
            let placeholder = crate::fl!("settings-search-placeholder");
            top = top.push(kit.search(&placeholder, &self.query, Message::Search));
        }
        let mut rows = column![];
        for (index, group) in SIDEBAR.into_iter().enumerate() {
            if index > 0 {
                rows = rows.push(kit.side_line());
            }
            rows = rows.extend(group.iter().map(|entry| {
                let page = self.page.root();
                let look = (entry.icon, entry.page.title());
                kit.side_row(look, entry.page == page, names, Message::Go(entry.page))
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
        let bar = self.windows.title_bar();
        let buttons = Buttons::new(bar, kit, |button| match button {
            Button::Minimize => Message::Minimize,
            Button::Maximize | Button::Restore => Message::Maximize,
            Button::Close => Message::Close,
        });
        let buttons = buttons.maximized(self.maximized);
        // What is next to the title has this much
        let beside = room - buttons.whole_width();
        let title = kit.title(if searching {
            crate::fl!("settings-search-results")
        } else {
            let adapter = self.bluetooth.adapter();
            let named = adapter.filter(|_| self.page == Page::BluetoothAdapter);
            named.map_or_else(|| self.page.title(), |adapter| adapter.name.clone())
        });
        let switch = match self.page {
            _ if searching => None,
            Page::Wifi => self.wifi.main_switch(kit),
            Page::Bluetooth => self.bluetooth.main_switch(kit, None),
            Page::BluetoothAdapter => self.bluetooth.main_switch(kit, self.bluetooth.adapter()),
            Page::Mouse(_) if room >= TIGHT => Some(self.mouse.tabs(kit)),
            Page::Time(_) if room >= ROOM_FOR_TABS => Some(self.time.tabs(kit)),
            Page::Panel(tab) if room >= TIGHT => Some(panel::tabs(kit, tab)),
            Page::Windows(_) if beside >= ROOM_FOR_MORE_TABS => Some(self.windows.tabs(kit)),
            Page::Displays if room >= TIGHT => self.displays.tabs(kit, room >= ROOM_FOR_NAMES),
            _ => None,
        };
        let title = row![start, title, space().width(Length::Fill)]
            .push(switch)
            .spacing(6)
            .align_y(iced::Center);
        let kit = kit.narrow(room < TIGHT);
        let width = page_width(room, searching || self.page.is_list());
        let top = kit.page_top(room, width, title, (buttons, bar.side));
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
                Page::Appearance | Page::DarkTheme | Page::LightTheme => {
                    let mode = Mode::from_is_dark(self.page != Page::LightTheme);
                    let wallpaper = self.wallpaper.thumb(mode, self.now);
                    let page = self.appearance.view(kit, wallpaper, self.now);
                    page.map(Message::from)
                }
                Page::Wallpaper => self.wallpaper.view(kit, self.now).map(Message::from),
                Page::Sound => self.sound.view(kit, self.now),
                Page::SoundApps => self.sound.view_apps(kit, self.now),
                Page::SoundCards => self.sound.view_cards(kit, self.now),
                Page::Power => self.power.view(kit, self.now),
                Page::Keyboard | Page::Shortcuts | Page::ShortcutGroup(_) => {
                    self.keyboard.view(kit, self.now)
                }
                Page::Mouse(_) => self.mouse.view(kit, self.now),
                Page::Notifications => self.notifications.view(kit, self.now),
                Page::Apps => self.apps.view(kit, self.now),
                Page::Time(_) => self.time.view(kit, self.now),
                Page::Users => self.users.view(kit, self.now),
                Page::Updates => self.updates.view(kit, self.now),
                Page::Previous => self.updates.view_previous(kit, self.now),
                Page::Space => self.updates.view_space(kit, self.now),
                Page::Extras => self.extras.view(kit, self.now),
                Page::About => self.about.view(kit),
                Page::Panel(panel::Tab::Panel) => self.panel.view(kit, self.now),
                Page::Panel(panel::Tab::Hub) => self.hub.view(kit, self.now),
                Page::Panel(panel::Tab::Dock) => self.dock.view(kit, self.now),
                Page::Windows(_) => self.windows.view(kit, self.now),
                Page::Displays => self.displays.view(kit, &self.system, self.now),
                Page::AllApps => self.apps.view_all(kit, self.now),
                Page::X11 => self.apps.view_x11(kit, self.now),
                Page::Accessibility => self.accessibility.view(kit),
                Page::Magnifier => self.accessibility.magnifier(kit),
                Page::ScreenKeyboard => self.accessibility.screen_keyboard(kit),
            }
        };
        let offer = self.appearance.offer_view(kit, self.now);
        let offer = offer.map(|offer| offer.map(Message::from));
        let own = self.wallpaper.offer_view(kit, self.now);
        let offer = own.map(|own| own.map(Message::from)).or(offer);
        let offer = self.sound.offer_view(kit, self.now).or(offer);
        let offer = self.power.offer_view(kit, self.now).or(offer);
        let offer = self.keyboard.offer_view(kit, self.now).or(offer);
        let offer = self.mouse.offer_view(kit, self.now).or(offer);
        let offer = self.notifications.offer_view(kit, self.now).or(offer);
        let offer = self.apps.offer_view(kit, self.now).or(offer);
        let offer = self.time.offer_view(kit, self.now).or(offer);
        let offer = self.users.offer_view(kit, self.now).or(offer);
        let offer = self.about.offer_view(kit, self.now).or(offer);
        let offer = self.panel.offer_view(kit, self.now).or(offer);
        let offer = self.hub.offer_view(kit, self.now).or(offer);
        let offer = self.dock.offer_view(kit, self.now).or(offer);
        let offer = self.displays.offer_view(kit, self.now).or(offer);
        let picture = match self.page {
            _ if searching => None,
            Page::Mouse(_) => Some(self.mouse.picture(kit, width, self.now)),
            Page::Notifications => Some(self.notifications.picture(kit, width, self.now)),
            Page::Time(_) => Some(self.time.picture(kit, width)),
            Page::Users => Some(self.users.picture(kit, width, self.now)),
            Page::Displays => self.displays.picture(kit, width),
            Page::Windows(_) => self.windows.picture(kit, width, self.now),
            Page::Panel(panel::Tab::Dock) => self.dock.picture(kit, width),
            _ => None,
        };
        let (above, page) = if self.size.height < ROOMY_HEIGHT {
            let page = column![].push(picture).push(page).spacing(16);
            (None, page.into())
        } else {
            (picture.map(|picture| kit.over_page(picture)), page)
        };
        let tabs = match self.page {
            _ if searching => None,
            Page::Mouse(_) if room < TIGHT => Some(self.mouse.tabs(kit)),
            Page::Time(_) if room < ROOM_FOR_TABS => Some(self.time.tabs(kit)),
            Page::Panel(tab) if room < TIGHT => Some(panel::tabs(kit, tab)),
            Page::Windows(_) if beside < ROOM_FOR_MORE_TABS => Some(self.windows.tabs(kit)),
            Page::Displays if room < TIGHT => self.displays.tabs(kit, false),
            _ => None,
        };
        let tabs = tabs.map(|tabs| container(tabs).padding(padding::left(46).bottom(6)));
        column![top]
            .push(tabs)
            .push(above)
            .push(stack![kit.page(width, page)].push(offer))
            .into()
    }

    /// The settings that match the search, and the pages that do if no setting on them does
    fn results(&self, kit: Colors) -> Element<'_, Message> {
        let query = self.query.trim();
        let mut rows = Vec::new();
        for entry in SIDEBAR.into_iter().flatten() {
            // (display name, canonical English name for bilingual search, target page)
            let mut names: Vec<(String, String, Page)> = Vec::new();
            let push_items = |names: &mut Vec<(String, String, Page)>, items: &[SearchItem]| {
                names.extend(
                    items
                        .iter()
                        .map(|item| ((item.localized)(), item.en_name.to_owned(), item.page)),
                );
            };
            let push_found = |names: &mut Vec<(String, String, Page)>, items: Vec<Found>| {
                names.extend(
                    items
                        .into_iter()
                        .map(|Found(page, name)| (name.to_owned(), name.to_owned(), page)),
                );
            };
            match entry.page {
                Page::Wifi => {
                    names.push((
                        crate::fl!("settings-wifi-search-toggle"),
                        "Wi-Fi on or off".to_owned(),
                        Page::Wifi,
                    ));
                    names.push((
                        crate::fl!("settings-wifi-add-network"),
                        "Add network".to_owned(),
                        Page::Wifi,
                    ));
                    names.extend(
                        self.wifi
                            .names()
                            .map(|name| (name.to_owned(), name.to_owned(), Page::Wifi)),
                    );
                }
                Page::Bluetooth => {
                    let devices = self.bluetooth.names().map(str::to_owned);
                    let all = std::iter::once("Bluetooth on or off".to_owned()).chain(devices);
                    names.extend(all.map(|name| (name.clone(), name, Page::Bluetooth)));
                }
                Page::Network => {
                    names.push((
                        crate::fl!("settings-network-add-profile"),
                        "Add profile".to_owned(),
                        Page::Network,
                    ));
                    names.push((
                        crate::fl!("settings-network-add-vpn"),
                        "Add VPN".to_owned(),
                        Page::Network,
                    ));
                    names.extend(
                        self.network
                            .names()
                            .map(|name| (name.to_owned(), name.to_owned(), Page::Network)),
                    );
                }
                Page::Appearance => push_items(&mut names, &appearance::SETTINGS),
                Page::Wallpaper => push_items(&mut names, &wallpaper::SETTINGS),
                Page::Sound => push_found(&mut names, sound::SETTINGS.to_vec()),
                Page::Power => push_found(&mut names, power::SETTINGS.to_vec()),
                Page::Keyboard => {
                    push_found(&mut names, keyboard::SETTINGS.to_vec());
                    names.extend(Category::ALL.into_iter().flat_map(|category| {
                        let actions = category.actions();
                        let action_names = actions.iter().map(shortcuts::name).collect::<Vec<_>>();
                        let page = Page::ShortcutGroup(category);
                        action_names
                            .into_iter()
                            .map(move |name| (name.clone(), name, page))
                    }));
                }
                Page::Mouse(Tab::Mouse) => {
                    push_found(&mut names, self.mouse.settings().copied().collect());
                }
                Page::Time(_) => push_found(&mut names, time::State::settings().copied().collect()),
                Page::Users => push_found(&mut names, self.users.settings().copied().collect()),
                Page::Windows(_) => push_items(&mut names, windows::SETTINGS),
                Page::Displays => push_found(&mut names, displays::SETTINGS.to_vec()),
                Page::Panel(_) => {
                    push_items(&mut names, panel::SETTINGS);
                    push_items(&mut names, hub::SETTINGS);
                    push_items(&mut names, dock::SETTINGS);
                }
                Page::Updates => push_found(&mut names, updates::SETTINGS.to_vec()),
                Page::About => push_found(&mut names, about::SETTINGS.to_vec()),
                Page::Apps => {
                    names.extend(
                        apps::State::settings().map(|(name, page)| (name.clone(), name, page)),
                    );
                    push_found(&mut names, extras::SETTINGS.to_vec());
                }
                Page::Notifications => push_found(&mut names, notifications::SETTINGS.to_vec()),
                Page::Accessibility => push_found(&mut names, accessibility::SETTINGS.to_vec()),
                _ => {}
            }
            names.retain(|(name, en_name, page)| {
                let page_title = page.title();
                let parent_match = page.parent().is_some()
                    && matches_bilingual(query, &[&page_title, page.en_title()]);
                matches_bilingual(query, &[name, en_name]) || parent_match
            });
            let localized_entry_name = entry.page.title();
            let localized_kw = (entry.localized_words)();
            if names.is_empty()
                && matches_bilingual(
                    query,
                    &[
                        &localized_entry_name,
                        entry.name,
                        &localized_kw,
                        entry.words,
                    ],
                )
            {
                rows.push(kit.result(
                    entry.icon,
                    localized_entry_name,
                    "",
                    Message::Go(entry.page),
                ));
            }
            rows.extend(names.into_iter().map(|(name, _, page)| {
                kit.result(entry.icon, name, page.title(), Message::Go(page))
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-search-empty")));
        }
        kit.groups([Group { title: None, rows }])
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

#[cfg(test)]
mod tests {
    use super::matches_bilingual;

    #[test]
    fn bilingual_settings_search_matches_en_de_and_folds_diacritics() {
        let appearance = [
            "Erscheinungsbild",
            "Appearance",
            "dunkel hell modus design",
            "dark light mode theme",
        ];
        assert!(matches_bilingual("appearance", &appearance));
        assert!(matches_bilingual("erscheinungsbild", &appearance));
        assert!(matches_bilingual("dark mode", &appearance));
        assert!(matches_bilingual("dunkel", &appearance));
        assert!(!matches_bilingual("bluetooth", &appearance));
        assert!(!matches_bilingual("dark bluetooth", &appearance));

        let wallpaper = ["Hintergrundbild", "Wallpaper"];
        assert!(matches_bilingual("wallpaper", &wallpaper));
        assert!(matches_bilingual("hintergrund", &wallpaper));

        let workspaces = ["Fenster & Arbeitsflächen", "Windows & workspaces"];
        assert!(matches_bilingual("arbeitsflächen", &workspaces));
        assert!(matches_bilingual("arbeitsflaechen", &workspaces));
        assert!(matches_bilingual("arbeitsflachen", &workspaces));

        let eszett = ["Große Symbole", "Large icons"];
        assert!(matches_bilingual("große", &eszett));
        assert!(matches_bilingual("grosse", &eszett));
    }
}
