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
    collections::HashSet,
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
use bluecosm_ui::kit::{self, Colors, Icon};
use bluecosm_ui::motion::Motion;
use bluecosm_ui::services::seat;
use bluecosm_ui::themes::Mode;
use bluecosm_ui::title_bar::{Button, Buttons, Side};
use bluecosm_ui::widgets::page::{Tint, page_width};
use bluecosm_ui::widgets::reveal::{reveal, reveal_highlight, to_top};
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
/// The sidebar width when shown beside the page
const WIDE: f32 = 232.0;
/// A window from this width shows the sidebar beside the page; below it, the sidebar is either in
/// full view or hidden behind a back button
const ROOMY: f32 = 660.0;
/// With less room than this, a page has some things below each other
const TIGHT: f32 = 450.0;
/// The room needed for the full names of two displays
const ROOM_FOR_NAMES: f32 = 580.0;
/// From this height a picture stays above its page when that scrolls
const ROOMY_HEIGHT: f32 = 480.0;

/// The pages of this window, and those inside them
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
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
    /// Accessed from the Panel's Hub applet settings
    Hub,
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
            Self::ShortcutGroup(category) => category.name(),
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
            Self::Hub => crate::fl!("settings-panel-tab-hub"),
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
            Self::Power => "Power",
            Self::Keyboard => "Keyboard",
            Self::Shortcuts => "Keyboard shortcuts",
            Self::ShortcutGroup(category) => category.en_name(),
            Self::Mouse(_) => "Mouse & touchpad",
            Self::Notifications => "Notifications",
            Self::Apps => "Apps",
            Self::Time(_) => "Time & language",
            Self::Users => "Users",
            Self::Updates => "Updates",
            Self::Previous => "Previous version",
            Self::Space => "Free up space",
            Self::Extras => "Optional apps",
            Self::About => "About",
            Self::Panel(_) => "Panel & dock",
            Self::Hub => "Hub",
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
            Self::Hub => Some(Self::Panel(panel::Tab::Panel)),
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

    /// The localized name of this page's sub-menu tab, if it is a tabbed page
    fn tab_title(self) -> Option<String> {
        Some(match self {
            Self::Mouse(Tab::Mouse) => crate::fl!("settings-mouse-tab-mouse"),
            Self::Mouse(Tab::Touchpad) => crate::fl!("settings-mouse-tab-touchpad"),
            Self::Mouse(Tab::Tablet) => crate::fl!("settings-mouse-tab-tablet"),
            Self::Panel(panel::Tab::Panel) => crate::fl!("settings-panel-tab-panel"),
            Self::Panel(panel::Tab::Dock) => crate::fl!("settings-panel-tab-dock"),
            Self::Windows(windows::Tab::Workspaces) => {
                crate::fl!("settings-windows-tab-workspaces")
            }
            Self::Windows(windows::Tab::Windows) => crate::fl!("settings-windows-tab-windows"),
            Self::Windows(windows::Tab::TitleBars) => {
                crate::fl!("settings-windows-tab-title-bars")
            }
            Self::Time(time::Tab::Date) => crate::fl!("settings-time-tab-date"),
            Self::Time(time::Tab::Region) => crate::fl!("settings-time-tab-region"),
            _ => return None,
        })
    }

    /// Human-readable location breadcrumb shown under search results in the sidebar
    fn breadcrumb(self) -> String {
        if let Some(parent) = self.parent() {
            let parent_crumb = match parent.parent() {
                Some(grandparent) => format!("{} › {}", grandparent.title(), parent.title()),
                None => parent.title(),
            };
            format!("{parent_crumb} › {}", self.title())
        } else if let Some(tab) = self.tab_title() {
            format!("{} › {tab}", self.title())
        } else {
            self.title()
        }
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

/// How a search hit highlights its setting on the destination page.
#[derive(Clone, Copy)]
pub enum HighlightTarget {
    /// The rendered row or group heading matches `localized` directly.
    Same,
    /// The rendered row or group heading uses a different localized string than the search title.
    Label(fn() -> String),
    /// Header or page-level control with no body row to highlight.
    None,
}

/// A localized setting entry for bilingual search (matches both localized and canonical English).
pub struct SearchItem {
    pub page: Page,
    pub en_name: &'static str,
    pub localized: fn() -> String,
    pub highlight: HighlightTarget,
}

impl SearchItem {
    pub const fn new(page: Page, en_name: &'static str, localized: fn() -> String) -> Self {
        Self {
            page,
            en_name,
            localized,
            highlight: HighlightTarget::Same,
        }
    }

    pub const fn with_highlight(mut self, label: fn() -> String) -> Self {
        self.highlight = HighlightTarget::Label(label);
        self
    }

    pub const fn no_highlight(mut self) -> Self {
        self.highlight = HighlightTarget::None;
        self
    }

    pub(crate) fn resolved_highlight(&self, title: &str) -> Option<String> {
        match self.highlight {
            HighlightTarget::Same => Some(title.to_owned()),
            HighlightTarget::Label(label) => Some(label()),
            HighlightTarget::None => None,
        }
    }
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

fn fold_haystacks(candidates: &[&str]) -> Vec<String> {
    let mut haystacks = Vec::with_capacity(candidates.len());
    for text in candidates {
        if text.is_empty() {
            continue;
        }
        haystacks.push(plain(text));
        if text
            .chars()
            .any(|ch| matches!(ch, 'ä' | 'ö' | 'ü' | 'Ä' | 'Ö' | 'Ü'))
        {
            haystacks.push(plain(&expand_umlauts(text)));
        }
    }
    haystacks
}

fn query_tokens(query: &str) -> Vec<String> {
    plain(query.trim())
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

fn matches_folded(tokens: &[String], haystacks: &[String]) -> bool {
    !tokens.is_empty()
        && tokens
            .iter()
            .all(|tok| haystacks.iter().any(|h| h.contains(tok.as_str())))
}

fn matches_folded_combined(tokens: &[String], first: &[String], second: &[String]) -> bool {
    !tokens.is_empty()
        && tokens.iter().all(|tok| {
            first.iter().any(|h| h.contains(tok.as_str()))
                || second.iter().any(|h| h.contains(tok.as_str()))
        })
}

/// Checks whether every whitespace-separated query token matches some localized or canonical
/// English text using Unicode case-folding, diacritic folding (`ä`/`ö`/`ü`), `ae`/`oe`/`ue`
/// German umlaut expansion, and `ß` → `ss` folding.
#[cfg(test)]
fn matches_bilingual(query: &str, candidates: &[&str]) -> bool {
    let tokens = query_tokens(query);
    if tokens.is_empty() {
        return true;
    }
    matches_folded(&tokens, &fold_haystacks(candidates))
}

/// A pre-folded static entry in the settings search index for instant sidebar filtering.
struct IndexedEntry {
    icon: Icon,
    title: String,
    place: String,
    page: Page,
    /// Specific setting text to highlight inside the page, or `None` for page/sub-menu hits
    highlight: Option<String>,
    /// Pre-folded primary name haystacks (localized + canonical English)
    name_haystacks: Vec<String>,
    /// Pre-folded broader keyword haystacks (matched at a lower priority tier)
    keyword_haystacks: Vec<String>,
    /// `true` for page and sub-menu hits, `false` for individual settings
    is_section: bool,
}

/// A matched item displayed in the sidebar search list.
#[derive(Debug, Clone)]
struct SearchHit {
    icon: Icon,
    title: String,
    place: String,
    page: Page,
    highlight: Option<String>,
}

impl SearchHit {
    fn key(&self) -> (Page, String) {
        (self.page, plain(&self.title))
    }
}

fn push_section(
    index: &mut Vec<IndexedEntry>,
    icon: Icon,
    title: String,
    en_title: &str,
    place: String,
    page: Page,
    keywords: &[&str],
) {
    let name_haystacks = fold_haystacks(&[&title, en_title]);
    let keyword_haystacks = fold_haystacks(keywords);
    index.push(IndexedEntry {
        icon,
        title,
        place,
        page,
        highlight: None,
        name_haystacks,
        keyword_haystacks,
        is_section: true,
    });
}

fn push_setting(
    index: &mut Vec<IndexedEntry>,
    icon: Icon,
    title: String,
    en_name: &str,
    page: Page,
    highlight: Option<String>,
) {
    let place = page.breadcrumb();
    let mut names: Vec<&str> = vec![&title, en_name];
    let parent_title = page.parent().map(Page::title);
    if let Some(ref pt) = parent_title {
        names.push(pt.as_str());
        names.push(page.en_title());
    }
    let name_haystacks = fold_haystacks(&names);
    index.push(IndexedEntry {
        icon,
        title,
        place,
        page,
        highlight,
        name_haystacks,
        keyword_haystacks: Vec::new(),
        is_section: false,
    });
}

fn push_items(index: &mut Vec<IndexedEntry>, icon: Icon, items: &[SearchItem]) {
    for item in items {
        let title = (item.localized)();
        let highlight = item.resolved_highlight(&title);
        push_setting(index, icon, title, item.en_name, item.page, highlight);
    }
}

fn build_search_index() -> Vec<IndexedEntry> {
    let mut index = Vec::new();

    for entry in SIDEBAR.into_iter().flatten() {
        let localized_title = entry.page.title();
        let localized_kw = (entry.localized_words)();
        push_section(
            &mut index,
            entry.icon,
            localized_title.clone(),
            entry.name,
            String::new(),
            entry.page,
            &[&localized_kw, entry.words],
        );

        // Index header sub-menus and child sub-pages as first-class section hits
        let sub_sections: Vec<(String, &'static str, Page, &'static str)> = match entry.page {
            Page::Panel(_) => vec![
                (
                    crate::fl!("settings-panel-tab-panel"),
                    "Panel",
                    Page::Panel(panel::Tab::Panel),
                    "top bar applets islands notches",
                ),
                (
                    crate::fl!("settings-panel-tab-dock"),
                    "Dock",
                    Page::Panel(panel::Tab::Dock),
                    "pinned favorites launcher bar bottom",
                ),
                (
                    crate::fl!("settings-panel-tab-hub"),
                    "Hub",
                    Page::Hub,
                    "music weather timer todo shelf calendar clock",
                ),
            ],
            Page::Mouse(_) => vec![
                (
                    crate::fl!("settings-mouse-tab-mouse"),
                    "Mouse",
                    Page::Mouse(Tab::Mouse),
                    "pointer click scroll wheel",
                ),
                (
                    crate::fl!("settings-mouse-tab-touchpad"),
                    "Touchpad",
                    Page::Mouse(Tab::Touchpad),
                    "trackpad tap swipe gestures palm",
                ),
                (
                    crate::fl!("settings-mouse-tab-tablet"),
                    "Drawing tablet",
                    Page::Mouse(Tab::Tablet),
                    "stylus pen wacom graphics",
                ),
            ],
            Page::Windows(_) => vec![
                (
                    crate::fl!("settings-windows-tab-workspaces"),
                    "Workspaces",
                    Page::Windows(windows::Tab::Workspaces),
                    "virtual desktops overview orientation",
                ),
                (
                    crate::fl!("settings-windows-tab-windows"),
                    "Windows",
                    Page::Windows(windows::Tab::Windows),
                    "focus snap edges super key active hint",
                ),
                (
                    crate::fl!("settings-windows-tab-title-bars"),
                    "Title bars",
                    Page::Windows(windows::Tab::TitleBars),
                    "header buttons close minimize maximize",
                ),
            ],
            Page::Time(_) => vec![
                (
                    crate::fl!("settings-time-tab-date"),
                    "Date & time",
                    Page::Time(time::Tab::Date),
                    "clock timezone 24h calendar world",
                ),
                (
                    crate::fl!("settings-time-tab-region"),
                    "Language & region",
                    Page::Time(time::Tab::Region),
                    "locale format measurement paper",
                ),
            ],
            Page::Appearance => vec![
                (
                    Page::DarkTheme.title(),
                    Page::DarkTheme.en_title(),
                    Page::DarkTheme,
                    "accent colors font icons cursor",
                ),
                (
                    Page::LightTheme.title(),
                    Page::LightTheme.en_title(),
                    Page::LightTheme,
                    "accent colors font icons cursor",
                ),
            ],
            Page::Sound => vec![
                (
                    Page::SoundApps.title(),
                    Page::SoundApps.en_title(),
                    Page::SoundApps,
                    "mixer app volume",
                ),
                (
                    Page::SoundCards.title(),
                    Page::SoundCards.en_title(),
                    Page::SoundCards,
                    "audio profile card codec",
                ),
            ],
            Page::Keyboard => vec![(
                Page::Shortcuts.title(),
                Page::Shortcuts.en_title(),
                Page::Shortcuts,
                "keybindings hotkeys combinations",
            )],
            Page::Apps => vec![
                (
                    Page::AllApps.title(),
                    Page::AllApps.en_title(),
                    Page::AllApps,
                    "flatpak permissions installed",
                ),
                (
                    Page::X11.title(),
                    Page::X11.en_title(),
                    Page::X11,
                    "xwayland legacy scaling",
                ),
                (
                    Page::Extras.title(),
                    Page::Extras.en_title(),
                    Page::Extras,
                    "virtual machines boxes optional",
                ),
            ],
            Page::Accessibility => vec![
                (
                    Page::Magnifier.title(),
                    Page::Magnifier.en_title(),
                    Page::Magnifier,
                    "zoom screen overlay",
                ),
                (
                    Page::ScreenKeyboard.title(),
                    Page::ScreenKeyboard.en_title(),
                    Page::ScreenKeyboard,
                    "osk virtual typing",
                ),
            ],
            Page::Updates => vec![
                (
                    Page::Previous.title(),
                    Page::Previous.en_title(),
                    Page::Previous,
                    "rollback boot version",
                ),
                (
                    Page::Space.title(),
                    Page::Space.en_title(),
                    Page::Space,
                    "storage disk cleanup clean up free",
                ),
            ],
            _ => Vec::new(),
        };
        for (sub_title, sub_en, sub_page, sub_kw) in sub_sections {
            push_section(
                &mut index,
                entry.icon,
                sub_title,
                sub_en,
                localized_title.clone(),
                sub_page,
                &[sub_kw],
            );
        }

        // Index all static settings on this page
        match entry.page {
            Page::Wifi => {
                push_setting(
                    &mut index,
                    entry.icon,
                    crate::fl!("settings-wifi-search-toggle"),
                    "Wi-Fi on or off",
                    Page::Wifi,
                    None,
                );
                let add = crate::fl!("settings-wifi-add-network");
                push_setting(
                    &mut index,
                    entry.icon,
                    add.clone(),
                    "Add network",
                    Page::Wifi,
                    Some(add),
                );
            }
            Page::Bluetooth => {
                push_setting(
                    &mut index,
                    entry.icon,
                    crate::fl!("settings-bt-toggle"),
                    "Bluetooth on or off",
                    Page::Bluetooth,
                    None,
                );
            }
            Page::Network => {
                let profile = crate::fl!("settings-network-add-profile");
                push_setting(
                    &mut index,
                    entry.icon,
                    profile.clone(),
                    "Add profile",
                    Page::Network,
                    Some(profile),
                );
                let vpn = crate::fl!("settings-network-add-vpn");
                push_setting(
                    &mut index,
                    entry.icon,
                    vpn.clone(),
                    "Add VPN",
                    Page::Network,
                    Some(vpn),
                );
            }
            Page::Appearance => push_items(&mut index, entry.icon, &appearance::SETTINGS),
            Page::Wallpaper => push_items(&mut index, entry.icon, &wallpaper::SETTINGS),
            Page::Sound => push_items(&mut index, entry.icon, sound::SETTINGS),
            Page::Power => push_items(&mut index, entry.icon, power::SETTINGS),
            Page::Keyboard => {
                push_items(&mut index, entry.icon, keyboard::SETTINGS);
                for category in Category::ALL {
                    let page = Page::ShortcutGroup(category);
                    push_section(
                        &mut index,
                        entry.icon,
                        category.name(),
                        category.en_name(),
                        format!("{} › {}", localized_title, Page::Shortcuts.title()),
                        page,
                        &[],
                    );
                    for action in category.actions() {
                        let name = shortcuts::name(&action);
                        push_setting(
                            &mut index,
                            entry.icon,
                            name.clone(),
                            &shortcuts::en_name(&action),
                            page,
                            Some(name),
                        );
                    }
                }
            }
            Page::Mouse(Tab::Mouse) => {
                for item in mouse::State::all_settings() {
                    let title = (item.localized)();
                    let highlight = item.resolved_highlight(&title);
                    push_setting(
                        &mut index,
                        entry.icon,
                        title,
                        item.en_name,
                        item.page,
                        highlight,
                    );
                }
            }
            Page::Time(_) => {
                for item in time::State::settings() {
                    let title = (item.localized)();
                    let highlight = item.resolved_highlight(&title);
                    push_setting(
                        &mut index,
                        entry.icon,
                        title,
                        item.en_name,
                        item.page,
                        highlight,
                    );
                }
            }
            Page::Users => {}
            Page::Windows(_) => push_items(&mut index, entry.icon, windows::SETTINGS),
            Page::Displays => push_items(&mut index, entry.icon, displays::SETTINGS),
            Page::Panel(_) => {
                push_items(&mut index, entry.icon, panel::SETTINGS);
                push_items(&mut index, entry.icon, hub::SETTINGS);
                push_items(&mut index, entry.icon, dock::SETTINGS);
            }
            Page::Updates => push_items(&mut index, entry.icon, updates::SETTINGS),
            Page::About => push_items(&mut index, entry.icon, about::SETTINGS),
            Page::Apps => {
                for (name, en_name, page, highlight) in apps::State::settings() {
                    push_setting(&mut index, entry.icon, name, &en_name, page, highlight);
                }
                push_items(&mut index, entry.icon, extras::SETTINGS);
            }
            Page::Notifications => push_items(&mut index, entry.icon, notifications::SETTINGS),
            Page::Accessibility => push_items(&mut index, entry.icon, accessibility::SETTINGS),
            _ => {}
        }
    }

    index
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
        entry(
            Icon::Updates,
            "Updates",
            Page::Updates,
            "upgrade storage rollback previous version cleanup clean up free disk space flatpak runtimes system image",
            || crate::fl!("settings-kw-updates"),
        ),
    ],
    &[
        entry(
            Icon::Palette,
            "Appearance",
            Page::Appearance,
            "dark light mode theme accent color colour font text size icons cursor glass density",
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
            "Power",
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
    /// Hovering a search hit previews its page while keeping search open
    HoverResult(usize),
    /// Clicking a search hit selects it and exits search mode
    SelectResult(usize),
    /// Resolved click target (preserved across theme transition screenshots)
    OpenResult {
        page: Page,
        highlight: Option<String>,
    },
    /// Whether `reveal_highlight` located a matching widget in the tree for this generation
    Revealed(u64, bool),
    /// Shows the full-window sidebar in a narrow window
    ShowSidebar,
    /// Opens a page of COSMIC Settings
    Cosmic(&'static str),
    Search(String),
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

/// Animates each header sub-menu tab between unselected (0.0) and selected (1.0).
struct TabMotion {
    group: Option<Page>,
    levels: Vec<Motion>,
}

impl TabMotion {
    fn new() -> Self {
        Self {
            group: None,
            levels: Vec::new(),
        }
    }

    fn sync(&mut self, group: Page, active: usize, count: usize, now: Instant) {
        if self.group != Some(group) || self.levels.len() != count {
            self.group = Some(group);
            self.levels = (0..count)
                .map(|index| Motion::new(if index == active { 1.0 } else { 0.0 }, 220))
                .collect();
            return;
        }
        for (index, motion) in self.levels.iter_mut().enumerate() {
            motion.go(if index == active { 1.0 } else { 0.0 }, now);
        }
    }

    fn clear(&mut self) {
        self.group = None;
        self.levels.clear();
    }

    fn is_moving(&self, now: Instant) -> bool {
        self.levels.iter().any(|motion| motion.is_moving(now))
    }

    fn level(&self, group: Page, index: usize, active: bool, now: Instant) -> f32 {
        if self.group == Some(group)
            && let Some(motion) = self.levels.get(index)
        {
            return motion.at(now);
        }
        if active { 1.0 } else { 0.0 }
    }
}

struct Window {
    page: Page,
    query: String,
    search_index: Vec<IndexedEntry>,
    search_hits: Vec<SearchHit>,
    selected_hit: Option<(Page, String)>,
    highlight_target: Option<String>,
    /// True while the current page is only being hover-previewed from search results
    previewing: bool,
    /// Monotonic counter identifying each highlight reveal request
    reveal_gen: u64,
    /// Pending highlight reveal waiting for async page content to appear
    awaiting_reveal: Option<(u64, Page)>,
    /// In a narrow window, whether the full-screen sidebar is shown instead of the active page
    in_sidebar: bool,
    tab_motion: TabMotion,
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
            Some("hub") => Page::Hub,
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
            search_index: build_search_index(),
            search_hits: Vec::new(),
            selected_hit: None,
            highlight_target: None,
            previewing: false,
            reveal_gen: 0,
            awaiting_reveal: None,
            in_sidebar: false,
            tab_motion: TabMotion::new(),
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
        window.sync_tabs();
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
        let moving = self.tab_motion.is_moving(self.now)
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
        let session = if self.page.is_bluetooth() && !self.previewing {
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
            Message::SelectResult(index) => match self.search_hits.get(index) {
                Some(hit) => Message::OpenResult {
                    page: hit.page,
                    highlight: hit.highlight.clone(),
                },
                None => return Task::none(),
            },
            message => message,
        };
        let turns = match &message {
            Message::Go(page) | Message::OpenResult { page, .. } => self.appearance.turns_on(*page),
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
                self.clear_search();
                self.in_sidebar = false;
                return self.navigate_to(page, true);
            }
            Message::HoverResult(index) => {
                let Some(hit) = self.search_hits.get(index).cloned() else {
                    return Task::none();
                };
                let key = hit.key();
                if self.selected_hit.as_ref() == Some(&key) {
                    return Task::none();
                }
                self.selected_hit = Some(key);
                self.previewing = true;
                self.highlight_target = hit.highlight;
                let scroll_top = self.highlight_target.is_none();
                let nav = self.navigate_to(hit.page, scroll_top);
                let reveal = self.schedule_reveal(hit.page);
                return Task::batch([nav, reveal]);
            }
            Message::SelectResult(index) => {
                let Some(hit) = self.search_hits.get(index).cloned() else {
                    return Task::none();
                };
                return self.apply(Message::OpenResult {
                    page: hit.page,
                    highlight: hit.highlight,
                });
            }
            Message::OpenResult { page, highlight } => {
                let already_there = page == self.page;
                self.query.clear();
                self.search_hits.clear();
                self.selected_hit = None;
                self.previewing = false;
                self.highlight_target = highlight;
                self.in_sidebar = false;
                let scroll_top = !already_there && self.highlight_target.is_none();
                let nav = self.navigate_to(page, scroll_top);
                let reveal = self.schedule_reveal(page);
                return Task::batch([nav, reveal]);
            }
            Message::Revealed(generation, found) => {
                if found
                    && self
                        .awaiting_reveal
                        .is_some_and(|(pending, _)| pending == generation)
                {
                    self.awaiting_reveal = None;
                }
            }
            Message::ShowSidebar => self.in_sidebar = true,
            Message::Cosmic(page) => {
                let page = (!page.is_empty()).then(|| page.to_owned());
                return run("cosmic-settings", page.into_iter().collect());
            }
            Message::Search(query) => {
                self.query = query;
                self.selected_hit = None;
                self.highlight_target = None;
                self.awaiting_reveal = None;
                if self.query.trim().is_empty() {
                    self.search_hits.clear();
                    self.previewing = false;
                } else {
                    self.rebuild_search();
                }
            }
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
                if !self.query.trim().is_empty() {
                    self.rebuild_search();
                }
                return self.with_pending_reveal(Task::batch([ask, connect]));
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
                self.system.expect(&change);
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
                let task = self.appearance.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Wallpaper(message) => {
                let task = self.update_wallpaper(message);
                return self.with_pending_reveal(task);
            }
            Message::Sound(message) => {
                let task = self.sound.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Power(message) => {
                let task = self.power.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Keyboard(message) => {
                let task = self.update_keyboard(message);
                return self.with_pending_reveal(task);
            }
            Message::Mouse(mouse::Message::SetUp) => {
                return self.apply(Message::Go(Page::Mouse(Tab::Tablet)));
            }
            Message::Apps(message) => {
                let task = self.apps.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Time(message) => {
                let task = self.time.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Users(message) => {
                let task = self.users.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Panel(message) => {
                let task = self.panel.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Hub(message) => {
                let task = self.hub.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Dock(message) => {
                let task = self.dock.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Windows(message) => {
                let task = self.windows.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Displays(message) => {
                let task = self.displays.update(message, self.now);
                self.sync_tabs();
                return self.with_pending_reveal(task);
            }
            Message::QuickMenu => return run(QUICK_MENU, vec!["edit".to_owned()]),
            Message::Updates(message) => {
                let task = self.updates.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Extras(message) => {
                let task = self.extras.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::About(message) => {
                let task = self.about.update(message, self.now).map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Notifications(message) => {
                let task = self
                    .notifications
                    .update(message, self.now)
                    .map(Message::from);
                return self.with_pending_reveal(task);
            }
            Message::Mouse(message) => {
                let task = self.mouse.update(message, self.now).map(Message::from);
                self.sync_tabs();
                return self.with_pending_reveal(task);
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
                if !self.query.is_empty() || self.highlight_target.is_some() {
                    self.clear_search();
                } else if self.is_narrow_window() && self.in_sidebar {
                    self.in_sidebar = false;
                }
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
                self.size = size;
                if size.width >= ROOMY {
                    self.in_sidebar = false;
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

    fn clear_search(&mut self) {
        self.query.clear();
        self.search_hits.clear();
        self.selected_hit = None;
        self.highlight_target = None;
        self.previewing = false;
        self.awaiting_reveal = None;
    }

    fn schedule_reveal(&mut self, page: Page) -> Task<Message> {
        if self.highlight_target.is_none() {
            self.awaiting_reveal = None;
            return Task::none();
        }
        self.reveal_gen = self.reveal_gen.wrapping_add(1);
        let generation = self.reveal_gen;
        self.awaiting_reveal = Some((generation, page));
        self.start_reveal(generation)
    }

    fn start_reveal(&self, generation: u64) -> Task<Message> {
        reveal_highlight().map(move |found| Message::Revealed(generation, found))
    }

    fn with_pending_reveal(&self, task: Task<Message>) -> Task<Message> {
        if let Some((generation, page)) = self.awaiting_reveal
            && page == self.page
            && self.highlight_target.is_some()
            && !self.in_sidebar
        {
            return Task::batch([task, self.start_reveal(generation)]);
        }
        task
    }

    fn navigate_to(&mut self, page: Page, scroll_top: bool) -> Task<Message> {
        if page == self.page {
            return Task::none();
        }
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
        self.sync_tabs();
        let read = self.read_system();
        let top = if scroll_top { to_top() } else { Task::none() };
        Task::batch([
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
            top,
        ])
    }

    fn rebuild_search(&mut self) {
        let tokens = query_tokens(&self.query);
        self.search_hits.clear();
        if tokens.is_empty() {
            return;
        }
        let has_touchpad = self.mouse.has_touchpad();
        let mut ranked: Vec<(u8, SearchHit)> = Vec::new();
        let mut seen: HashSet<(Page, String)> = HashSet::new();
        let mut push_unique = |tier: u8, hit: SearchHit| {
            let key = (hit.page, plain(&hit.title));
            if seen.insert(key) {
                ranked.push((tier, hit));
            }
        };

        for entry in &self.search_index {
            if entry.page == Page::Mouse(Tab::Touchpad) && !has_touchpad {
                continue;
            }
            if matches_folded(&tokens, &entry.name_haystacks) {
                let tier = if entry.is_section { 0 } else { 1 };
                push_unique(
                    tier,
                    SearchHit {
                        icon: entry.icon,
                        title: entry.title.clone(),
                        place: entry.place.clone(),
                        page: entry.page,
                        highlight: entry.highlight.clone(),
                    },
                );
            } else if entry.is_section
                && matches_folded_combined(&tokens, &entry.name_haystacks, &entry.keyword_haystacks)
            {
                push_unique(
                    2,
                    SearchHit {
                        icon: entry.icon,
                        title: entry.title.clone(),
                        place: entry.place.clone(),
                        page: entry.page,
                        highlight: None,
                    },
                );
            }
        }

        // Dynamic user settings (includes Automatic login when available)
        for item in self.users.settings() {
            let title = (item.localized)();
            let haystacks = fold_haystacks(&[&title, item.en_name]);
            if matches_folded(&tokens, &haystacks) {
                let highlight = item.resolved_highlight(&title);
                push_unique(
                    1,
                    SearchHit {
                        icon: Icon::User,
                        title,
                        place: item.page.breadcrumb(),
                        page: item.page,
                        highlight,
                    },
                );
            }
        }

        // Dynamic items (Wi-Fi networks, Bluetooth devices, wired/VPN connections)
        let dynamic_groups: [(Icon, Page, Vec<String>); 3] = [
            (
                Icon::Wifi,
                Page::Wifi,
                self.wifi.names().map(str::to_owned).collect(),
            ),
            (
                Icon::Bluetooth,
                Page::Bluetooth,
                self.bluetooth.names().map(str::to_owned).collect(),
            ),
            (
                Icon::Globe,
                Page::Network,
                self.network.names().map(str::to_owned).collect(),
            ),
        ];
        for (icon, page, names) in dynamic_groups {
            let place = page.title();
            for name in names {
                let haystacks = fold_haystacks(&[&name]);
                if matches_folded(&tokens, &haystacks) {
                    push_unique(
                        1,
                        SearchHit {
                            icon,
                            title: name.clone(),
                            place: place.clone(),
                            page,
                            highlight: Some(name),
                        },
                    );
                }
            }
        }

        ranked.sort_by_key(|(tier, _)| *tier);
        self.search_hits = ranked.into_iter().map(|(_, hit)| hit).collect();
        if let Some(selected) = &self.selected_hit
            && !self.search_hits.iter().any(|hit| &hit.key() == selected)
        {
            self.selected_hit = None;
            self.highlight_target = None;
            self.awaiting_reveal = None;
        }
    }

    fn tab_items(&self, room: f32) -> Option<Vec<(String, bool, Message)>> {
        match self.page {
            Page::Mouse(_) => Some(self.mouse.tabs()),
            Page::Time(_) => Some(self.time.tabs()),
            Page::Panel(tab) => Some(panel::tabs(tab)),
            Page::Windows(_) => Some(self.windows.tabs()),
            Page::Displays => self.displays.tabs(room >= ROOM_FOR_NAMES),
            _ => None,
        }
    }

    fn sync_tabs(&mut self) {
        if let Some(items) = self.tab_items(self.size.width) {
            let active = items.iter().position(|(_, on, _)| *on).unwrap_or(0);
            self.tab_motion
                .sync(self.page.root(), active, items.len(), self.now);
        } else {
            self.tab_motion.clear();
        }
    }

    fn view(&self) -> Element<'_, Message> {
        let kit = self.appearance.look(self.now);
        let content: Element<'_, Message> = if self.is_narrow_window() {
            if self.in_sidebar {
                kit.side(self.sidebar(kit, true), self.maximized, true)
                    .width(Length::Fill)
                    .clip(true)
                    .into()
            } else {
                self.content(kit)
            }
        } else {
            let sidebar = kit
                .side(self.sidebar(kit, false), self.maximized, false)
                .width(WIDE)
                .clip(true);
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

    /// Whether the window is too narrow to show the sidebar and the page side by side
    fn is_narrow_window(&self) -> bool {
        self.size.width < ROOMY
    }

    fn window_buttons(&self, kit: Colors) -> (Buttons<Message>, Side) {
        let bar = self.windows.title_bar();
        let buttons = Buttons::new(bar, kit, |button| match button {
            Button::Minimize => Message::Minimize,
            Button::Maximize | Button::Restore => Message::Maximize,
            Button::Close => Message::Close,
        })
        .maximized(self.maximized);
        (buttons, bar.side)
    }

    fn sidebar(&self, kit: Colors, full_window: bool) -> Element<'_, Message> {
        let placeholder = crate::fl!("settings-search-placeholder");
        let search = kit.search(&placeholder, &self.query, Message::Search);
        let searching = !self.query.trim().is_empty();
        let rows: Element<'_, Message> = if searching {
            if self.search_hits.is_empty() {
                kit.centered(None, crate::fl!("settings-search-empty"))
            } else {
                let hits = self.search_hits.iter().enumerate().map(|(index, hit)| {
                    kit.search_hit(
                        hit.icon,
                        hit.title.as_str(),
                        hit.place.as_str(),
                        self.selected_hit.as_ref() == Some(&hit.key()),
                        (!full_window).then_some(Message::HoverResult(index)),
                        Message::SelectResult(index),
                    )
                });
                column(hits).spacing(2).into()
            }
        } else {
            let mut rows = column![].spacing(2);
            for (index, group) in SIDEBAR.into_iter().enumerate() {
                if index > 0 {
                    rows = rows.push(kit.side_line());
                }
                rows = rows.extend(group.iter().map(|entry| {
                    let page = self.page.root();
                    let look = (entry.icon, entry.page.title());
                    kit.side_row(look, entry.page == page, Message::Go(entry.page))
                }));
            }
            rows.into()
        };
        if full_window {
            let (buttons, side) = self.window_buttons(kit);
            let title = kit.title(crate::fl!("settings-window-title"));
            let top = kit.page_top(
                self.size.width,
                self.size.width - 24.0,
                title,
                (buttons, side),
            );
            let top = mouse_area(top)
                .on_press(Message::Move)
                .on_double_click(Message::Maximize);
            let search = container(search).padding(padding::horizontal(16));
            let rows =
                kit.scroll_with_bar(container(rows).padding(padding::horizontal(12).bottom(12)));
            column![top, search, rows].spacing(8).into()
        } else {
            let margin = padding::right(8);
            let rows = kit.scroll_with_bar(container(rows).padding(margin));
            column![container(search).padding(margin), rows]
                .spacing(8)
                .padding(padding::vertical(10).left(8))
                .into()
        }
    }

    fn content(&self, kit: Colors) -> Element<'_, Message> {
        let narrow_window = self.is_narrow_window();
        let searching = !self.query.trim().is_empty();
        let parent = self.page.parent();
        let back_target = parent
            .map(Message::Go)
            .or_else(|| narrow_window.then_some(Message::ShowSidebar));
        let room = if narrow_window {
            self.size.width
        } else {
            self.size.width - WIDE - 1.0
        };
        let (buttons, side) = self.window_buttons(kit);
        let width = page_width(room);
        let side_pad = ((room - width) / 2.0).max(10.0);
        let beside_pad = side_pad.max(8.0 + buttons.whole_width() + 8.0);
        let (left_pad, right_pad) = match side {
            Side::Left => (beside_pad, side_pad),
            Side::Right => (side_pad, beside_pad),
        };
        let tab_items = self.tab_items(room);
        let available_for_tabs = (room - left_pad - right_pad - 36.0).max(0.0);
        let (title_el, below_tabs, inline_tabs): (
            Element<'_, Message>,
            Option<Element<'_, Message>>,
            bool,
        ) = match tab_items {
            Some(items) if kit.title_tabs_width(&items) <= available_for_tabs => {
                let group = self.page.root();
                let animated = items
                    .into_iter()
                    .enumerate()
                    .map(|(index, (name, on, msg))| {
                        let level = self.tab_motion.level(group, index, on, self.now);
                        (name, level, msg)
                    });
                (kit.title_tabs(animated), None, true)
            }
            Some(items) => {
                let active_label = items
                    .iter()
                    .find(|(_, on, _)| *on)
                    .map(|(name, ..)| name.clone())
                    .unwrap_or_else(|| self.page.title());
                let others: Vec<(String, Message)> = items
                    .into_iter()
                    .filter(|(_, on, _)| !*on)
                    .map(|(name, _, msg)| (name, msg))
                    .collect();
                let below = (!others.is_empty()).then(|| {
                    container(kit.sub_tabs(others))
                        .padding(padding::left(left_pad + 22.0).bottom(6))
                        .into()
                });
                (kit.title(active_label), below, false)
            }
            None => {
                let adapter = self.bluetooth.adapter();
                let named = adapter.filter(|_| self.page == Page::BluetoothAdapter);
                let title_text =
                    named.map_or_else(|| self.page.title(), |adapter| adapter.name.clone());
                (kit.title(title_text), None, false)
            }
        };
        let start: Element<_> = match back_target {
            Some(msg) => kit.round_button(Icon::Back, 30.0, Tint::Text, msg),
            // Inline title tabs have 8px left button padding; offsetting the spacer keeps their
            // text aligned with the page rows below.
            None if inline_tabs => space().width(16).into(),
            None => space().width(24).into(),
        };
        let switch = match self.page {
            Page::Wifi => self.wifi.main_switch(kit),
            Page::Bluetooth => self.bluetooth.main_switch(kit, None),
            Page::BluetoothAdapter => self.bluetooth.main_switch(kit, self.bluetooth.adapter()),
            _ => None,
        };
        let title = row![start, title_el, space().width(Length::Fill)]
            .push(switch)
            .spacing(6)
            .align_y(iced::Center);
        let kit = kit.narrow(room < TIGHT);
        let top = kit.page_top(room, width, title, (buttons, side));
        let top = mouse_area(top)
            .on_press(Message::Move)
            .on_double_click(Message::Maximize);
        let page_kit = kit.highlighting(searching || self.highlight_target.is_some());
        let page = kit::with_search_highlight(
            self.highlight_target.as_deref(),
            searching.then_some(self.query.as_str()),
            || match self.page {
                Page::Wifi => self.wifi.view(page_kit, &self.system, self.now),
                Page::Bluetooth => self.bluetooth.view(page_kit, self.now),
                Page::BluetoothAdapter => self.bluetooth.view_adapter(page_kit, self.now),
                Page::Network => self.network.view(page_kit, self.now),
                Page::Appearance | Page::DarkTheme | Page::LightTheme => {
                    let mode = Mode::from_is_dark(self.page != Page::LightTheme);
                    let wallpaper = self.wallpaper.thumb(mode, self.now);
                    let page = self.appearance.view(page_kit, wallpaper, self.now);
                    page.map(Message::from)
                }
                Page::Wallpaper => self.wallpaper.view(page_kit, self.now).map(Message::from),
                Page::Sound => self.sound.view(page_kit, self.now),
                Page::SoundApps => self.sound.view_apps(page_kit, self.now),
                Page::SoundCards => self.sound.view_cards(page_kit, self.now),
                Page::Power => self.power.view(page_kit, self.now),
                Page::Keyboard | Page::Shortcuts | Page::ShortcutGroup(_) => {
                    self.keyboard.view(page_kit, self.now)
                }
                Page::Mouse(_) => self.mouse.view(page_kit, self.now),
                Page::Notifications => self.notifications.view(page_kit, self.now),
                Page::Apps => self.apps.view(page_kit, self.now),
                Page::Time(_) => self.time.view(page_kit, self.now),
                Page::Users => self.users.view(page_kit, self.now),
                Page::Updates => self.updates.view(page_kit, self.now),
                Page::Previous => self.updates.view_previous(page_kit, self.now),
                Page::Space => self.updates.view_space(page_kit, self.now),
                Page::Extras => self.extras.view(page_kit, self.now),
                Page::About => self.about.view(page_kit),
                Page::Panel(panel::Tab::Panel) => self.panel.view(page_kit, self.now),
                Page::Panel(panel::Tab::Dock) => self.dock.view(page_kit, self.now),
                Page::Hub => self.hub.view(page_kit, self.now),
                Page::Windows(_) => self.windows.view(page_kit, self.now),
                Page::Displays => self.displays.view(page_kit, &self.system, self.now),
                Page::AllApps => self.apps.view_all(page_kit, self.now),
                Page::X11 => self.apps.view_x11(page_kit, self.now),
                Page::Accessibility => self.accessibility.view(page_kit),
                Page::Magnifier => self.accessibility.magnifier(page_kit),
                Page::ScreenKeyboard => self.accessibility.screen_keyboard(page_kit),
            },
        );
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
        column![top]
            .push(below_tabs)
            .push(above)
            .push(stack![kit.page(width, page)].push(offer))
            .into()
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

    #[test]
    fn search_index_finds_submenus_and_settings() {
        crate::i18n::init();
        let index = super::build_search_index();
        let find = |q: &str| -> Vec<(&str, super::Page, Option<&str>)> {
            let tokens = super::query_tokens(q);
            index
                .iter()
                .filter(|e| {
                    super::matches_folded(&tokens, &e.name_haystacks)
                        || (e.is_section
                            && super::matches_folded_combined(
                                &tokens,
                                &e.name_haystacks,
                                &e.keyword_haystacks,
                            ))
                })
                .map(|e| (e.title.as_str(), e.page, e.highlight.as_deref()))
                .collect()
        };
        let mouse_hits = find("mouse");
        assert!(
            mouse_hits
                .iter()
                .any(|(_, p, _)| *p == super::Page::Mouse(super::Tab::Mouse))
        );
        assert!(mouse_hits.iter().any(|(_, p, _)| *p == super::Page::X11));
        assert!(
            find("dock")
                .iter()
                .any(|(_, p, _)| *p == super::Page::Panel(super::panel::Tab::Dock))
        );
        assert!(find("hub").iter().any(|(_, p, _)| *p == super::Page::Hub));
        assert!(
            find("text size")
                .iter()
                .any(|(_, p, _)| *p == super::Page::Appearance)
        );
        // Multi-token search spans section name and keywords
        assert!(
            find("bluetooth headphones")
                .iter()
                .any(|(_, p, _)| *p == super::Page::Bluetooth)
        );
        // Descriptive search titles target the actual rendered row label
        assert!(
            find("Position of the dock on screen")
                .iter()
                .any(|(_, _, target)| *target == Some("Position on screen"))
        );
        assert!(
            find("Size of the dock")
                .iter()
                .any(|(_, _, target)| *target == Some("Size"))
        );
        assert!(
            find("Buttons of windows")
                .iter()
                .any(|(_, _, target)| *target == Some("Buttons"))
        );
        assert!(
            find("Mouse acceleration")
                .iter()
                .any(|(_, _, target)| *target == Some("Enable mouse acceleration"))
        );
    }
}
