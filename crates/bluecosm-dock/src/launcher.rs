//! The launcher: one field that finds apps, windows, files and settings, and works out sums.

use std::{collections::HashMap, path::PathBuf, sync::Arc, time::Instant};

use bluecosm_core::config::{DARK_MODE, DO_NOT_DISTURB};
use bluecosm_core::desktop::finder::{self, Found, Habits, fit, plain};
use bluecosm_core::desktop::sums;
use bluecosm_core::hardware::system::{Change, System};
use bluecosm_core::locale::region::Formats;
use bluecosm_shell::fl;
use bluecosm_ui::apps::{self, App, Picture};
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, Pull, Spring};
use bluecosm_ui::services::desk::{Desk, Window};
use bluecosm_ui::widgets::blur::BlurFrame;
use iced::{
    Alignment, Color, Element, Font, Length, Theme, border,
    font::Weight,
    widget::{
        Column, button, column, container, image, mouse_area, operation, row, space, svg, text,
        text_input,
    },
};
use wayland_client::backend::ObjectId;

const WIDTH: f32 = 640.0;
const FIELD: f32 = 62.0;
const ROW: f32 = 52.0;
/// Around the rows
const ROOM: f32 = 8.0;
const USUAL: f32 = 112.0;
const SUM: f32 = 108.0;
/// How many rows there are at most, and of each kind but apps
const MOST: usize = 8;
const MOST_OF_A_KIND: usize = 3;
pub const INPUT: &str = "launcher";

struct PageEntry {
    en_name: &'static str,
    en_keywords: &'static str,
    page: &'static str,
    icon: Icon,
    localized: fn() -> (String, String),
}

/// The pages of the settings, with canonical English and localized names/keywords.
const PAGES: [PageEntry; 17] = [
    PageEntry {
        en_name: "Wi-Fi settings",
        en_keywords: "wlan network internet",
        page: "wifi",
        icon: Icon::Wifi,
        localized: || {
            (
                fl!("dock-launcher-page-wifi-name"),
                fl!("dock-launcher-page-wifi-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Bluetooth settings",
        en_keywords: "devices headphones",
        page: "bluetooth",
        icon: Icon::Bluetooth,
        localized: || {
            (
                fl!("dock-launcher-page-bluetooth-name"),
                fl!("dock-launcher-page-bluetooth-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Network settings",
        en_keywords: "vpn cable ethernet",
        page: "network",
        icon: Icon::Globe,
        localized: || {
            (
                fl!("dock-launcher-page-network-name"),
                fl!("dock-launcher-page-network-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Appearance",
        en_keywords: "theme colors fonts icons look",
        page: "appearance",
        icon: Icon::Palette,
        localized: || {
            (
                fl!("dock-launcher-page-appearance-name"),
                fl!("dock-launcher-page-appearance-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Wallpaper",
        en_keywords: "background picture",
        page: "wallpaper",
        icon: Icon::Picture,
        localized: || {
            (
                fl!("dock-launcher-page-wallpaper-name"),
                fl!("dock-launcher-page-wallpaper-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Panel settings",
        en_keywords: "bar islands clock",
        page: "panel",
        icon: Icon::Panel,
        localized: || {
            (
                fl!("dock-launcher-page-panel-name"),
                fl!("dock-launcher-page-panel-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Dock settings",
        en_keywords: "pinned apps",
        page: "dock",
        icon: Icon::AppList,
        localized: || {
            (
                fl!("dock-launcher-page-dock-name"),
                fl!("dock-launcher-page-dock-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Displays",
        en_keywords: "screen monitor resolution scale",
        page: "displays",
        icon: Icon::Display,
        localized: || {
            (
                fl!("dock-launcher-page-displays-name"),
                fl!("dock-launcher-page-displays-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Sound settings",
        en_keywords: "volume microphone speakers audio",
        page: "sound",
        icon: Icon::Volume,
        localized: || {
            (
                fl!("dock-launcher-page-sound-name"),
                fl!("dock-launcher-page-sound-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Notification settings",
        en_keywords: "do not disturb",
        page: "notifications",
        icon: Icon::Bell,
        localized: || {
            (
                fl!("dock-launcher-page-notifications-name"),
                fl!("dock-launcher-page-notifications-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Power settings",
        en_keywords: "battery saver energy",
        page: "power",
        icon: Icon::Battery,
        localized: || {
            (
                fl!("dock-launcher-page-power-name"),
                fl!("dock-launcher-page-power-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Keyboard settings",
        en_keywords: "layout input language",
        page: "keyboard",
        icon: Icon::Keyboard,
        localized: || {
            (
                fl!("dock-launcher-page-keyboard-name"),
                fl!("dock-launcher-page-keyboard-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Keyboard shortcuts",
        en_keywords: "keys",
        page: "shortcuts",
        icon: Icon::Keyboard,
        localized: || {
            (
                fl!("dock-launcher-page-shortcuts-name"),
                fl!("dock-launcher-page-shortcuts-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Mouse & touchpad",
        en_keywords: "pointer scrolling tap",
        page: "mouse",
        icon: Icon::Mouse,
        localized: || {
            (
                fl!("dock-launcher-page-mouse-name"),
                fl!("dock-launcher-page-mouse-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Time & language",
        en_keywords: "date region zone",
        page: "time",
        icon: Icon::Clock,
        localized: || {
            (
                fl!("dock-launcher-page-time-name"),
                fl!("dock-launcher-page-time-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "Users",
        en_keywords: "account password login",
        page: "users",
        icon: Icon::User,
        localized: || {
            (
                fl!("dock-launcher-page-users-name"),
                fl!("dock-launcher-page-users-keywords"),
            )
        },
    },
    PageEntry {
        en_name: "About this computer",
        en_keywords: "system updates version",
        page: "about",
        icon: Icon::Info,
        localized: || {
            (
                fl!("dock-launcher-page-about-name"),
                fl!("dock-launcher-page-about-keywords"),
            )
        },
    },
];

struct ActionEntry {
    en_name: &'static str,
    en_keywords: &'static str,
    icon: Icon,
    run: &'static [&'static str],
    localized: fn() -> (String, String, String),
}

/// What the computer can do itself, with canonical English and localized names/keywords.
const DOES: [ActionEntry; 5] = [
    ActionEntry {
        en_name: "Lock",
        en_keywords: "lock screen",
        icon: Icon::Lock,
        run: &["loginctl", "lock-session"],
        localized: || {
            (
                fl!("dock-launcher-action-lock-name"),
                fl!("dock-launcher-action-lock-keywords"),
                fl!("dock-launcher-verb-lock"),
            )
        },
    },
    ActionEntry {
        en_name: "Suspend",
        en_keywords: "sleep standby",
        icon: Icon::Dark,
        run: &["systemctl", "suspend"],
        localized: || {
            (
                fl!("dock-launcher-action-suspend-name"),
                fl!("dock-launcher-action-suspend-keywords"),
                fl!("dock-launcher-verb-suspend"),
            )
        },
    },
    ActionEntry {
        en_name: "Log out",
        en_keywords: "sign off leave",
        icon: Icon::LogOut,
        run: &["cosmic-osd", "log-out"],
        localized: || {
            (
                fl!("dock-launcher-action-logout-name"),
                fl!("dock-launcher-action-logout-keywords"),
                fl!("dock-launcher-verb-logout"),
            )
        },
    },
    ActionEntry {
        en_name: "Restart",
        en_keywords: "reboot",
        icon: Icon::Restart,
        run: &["cosmic-osd", "restart"],
        localized: || {
            (
                fl!("dock-launcher-action-restart-name"),
                fl!("dock-launcher-action-restart-keywords"),
                fl!("dock-launcher-verb-restart"),
            )
        },
    },
    ActionEntry {
        en_name: "Shut down",
        en_keywords: "power off turn off",
        icon: Icon::Power,
        run: &["cosmic-osd", "shutdown"],
        localized: || {
            (
                fl!("dock-launcher-action-shutdown-name"),
                fl!("dock-launcher-action-shutdown-keywords"),
                fl!("dock-launcher-verb-shutdown"),
            )
        },
    },
];

#[derive(Debug, Clone)]
pub enum Message {
    Type(String),
    /// Up or down
    Move(i32),
    Point(usize),
    /// What is chosen, or the row that was clicked
    Do(Option<usize>),
    Files(Arc<Vec<Found>>),
    System(Box<System>),
}

/// What a row does
#[derive(Debug, Clone)]
pub enum Does {
    Start(String),
    Go(ObjectId),
    Open(PathBuf),
    Change(Change),
    Dark(bool),
    Quiet(bool),
    Settings(&'static str),
    Run(&'static [&'static str]),
    Search(String),
    Copy(String),
}

#[derive(Debug, Clone)]
enum Sign {
    App(Option<Picture>),
    Icon(Icon),
    /// The windows of a workspace, and whether this one is it
    Windows(Vec<bool>),
}

#[derive(Debug, Clone)]
struct Row {
    sign: Sign,
    name: String,
    about: String,
    verb: String,
    does: Does,
}

/// What it looks through
pub struct Sources<'a> {
    pub apps: &'a [App],
    pub desk: &'a Desk,
    pub pinned: &'a [String],
    pub formats: &'a Formats,
}

pub struct Launcher {
    typed: String,
    rows: Vec<Row>,
    sum: Option<String>,
    /// The apps that show until something is typed
    usual: Vec<(String, String, Option<Picture>)>,
    chosen: usize,
    pub habits: Habits,
    /// None until they are asked for
    files: Option<Arc<Vec<Found>>>,
    asked_for_files: bool,
    system: System,
    height: Spring,
    shown: Motion,
}

impl Default for Launcher {
    fn default() -> Self {
        Self {
            typed: String::new(),
            rows: Vec::new(),
            sum: None,
            usual: Vec::new(),
            chosen: 0,
            habits: Habits::read(),
            files: None,
            asked_for_files: false,
            system: System::default(),
            height: Spring::new(FIELD, Pull::firm(0.3)),
            shown: Motion::new(0.0, 160),
        }
    }
}

impl Launcher {
    pub fn open(&mut self, sources: &Sources<'_>, now: Instant) {
        self.typed.clear();
        self.files = None;
        self.asked_for_files = false;
        self.shown.restart(0.0, 1.0, now);
        self.find(sources, now);
        self.height.jump(self.size());
    }

    /// Files are only looked for once something is typed. True the first time that they are needed.
    pub fn wants_files(&mut self) -> bool {
        let wants = !self.asked_for_files && self.typed.trim().chars().count() > 1;
        self.asked_for_files |= wants;
        wants
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.height.is_moving(now) || self.shown.is_moving(now)
    }

    /// What to do now, if anything
    pub fn update(
        &mut self,
        message: Message,
        sources: &Sources<'_>,
        now: Instant,
    ) -> Option<Does> {
        match message {
            Message::Type(words) => {
                self.typed = words;
                self.chosen = 0;
                self.find(sources, now);
            }
            Message::Move(by) => {
                let count = self.rows.len().max(1) as i32;
                self.chosen = (self.chosen as i32 + by).rem_euclid(count) as usize;
            }
            Message::Point(row) => self.chosen = row,
            Message::Do(row) => return self.choose(row.unwrap_or(self.chosen)),
            Message::Files(files) => {
                self.files = Some(files);
                self.find(sources, now);
            }
            Message::System(system) => {
                self.system = *system;
                self.find(sources, now);
            }
        }
        None
    }

    fn choose(&self, row: usize) -> Option<Does> {
        if let Some(sum) = &self.sum {
            return Some(Does::Copy(sum.clone()));
        }
        if self.typed.trim().is_empty() {
            let (id, ..) = self.usual.get(row)?;
            return Some(Does::Start(id.clone()));
        }
        Some(self.rows.get(row)?.does.clone())
    }

    /// Looks again, because something else is typed or something else is there.
    pub fn find(&mut self, sources: &Sources<'_>, now: Instant) {
        let typed = plain(self.typed.trim());
        self.sum = sums::work_out(&self.typed).map(|sum| sums::words(sum, '.'));
        if typed.is_empty() {
            self.rows.clear();
            self.usual = self.usual(sources);
        } else {
            self.rows = self.rows(&typed, sources);
        }
        self.chosen = self.chosen.min(self.rows.len().saturating_sub(1));
        self.height.go(self.size(), now);
    }

    fn size(&self) -> f32 {
        let below = if self.sum.is_some() {
            SUM
        } else if self.typed.trim().is_empty() {
            if self.usual.is_empty() { 0.0 } else { USUAL }
        } else {
            self.rows.len() as f32 * ROW + 2.0 * ROOM
        };
        FIELD + below
    }

    /// The apps that someone opens most, and then those in the dock
    fn usual(&self, sources: &Sources<'_>) -> Vec<(String, String, Option<Picture>)> {
        let habits = self.habits.usual().into_iter();
        let names = habits.chain(sources.pinned.iter().map(String::as_str));
        let mut usual: Vec<(String, String, Option<Picture>)> = Vec::new();
        for name in names {
            let app = apps::of_window(sources.apps, name);
            if let Some(app) = app.filter(|app| !usual.iter().any(|(id, ..)| *id == app.id)) {
                usual.push((app.id.clone(), app.name.clone(), app.icon.clone()));
            }
            if usual.len() == 6 {
                break;
            }
        }
        usual
    }

    fn rows(&self, typed: &str, sources: &Sources<'_>) -> Vec<Row> {
        // How well it fits, then its kind, then how often it is used
        let mut all: Vec<((u32, u32, i64), Row)> = Vec::new();
        let mut windows: HashMap<&str, Vec<&Window>> = HashMap::new();
        for window in &sources.desk.windows {
            if let Some(app) = apps::of_window(sources.apps, &window.app) {
                windows.entry(app.id.as_str()).or_default().push(window);
            }
        }
        for app in sources.apps.iter().filter(|app| !app.is_hidden) {
            let also = || {
                let also = app.also.iter();
                let fits = also.filter_map(|words| fit(&plain(words), typed));
                // One that only knows the word comes after those that are called so
                fits.filter(|fit| *fit < 3).min().map(|fit| fit + 2)
            };
            let Some(fits) = fit(&plain(&app.name), typed).or_else(also) else {
                continue;
            };
            let own = windows.get(app.id.as_str());
            let (about, verb) = match own.map(Vec::len) {
                None | Some(0) => (fl!("dock-launcher-app"), fl!("dock-launcher-verb-open")),
                Some(count) => {
                    let shown = sources.formats.number(count as i64, 0);
                    (
                        fl!(
                            "dock-launcher-app-windows",
                            count = count,
                            shown = shown.as_str()
                        ),
                        fl!("dock-launcher-verb-switch"),
                    )
                }
            };
            let row = Row {
                sign: Sign::App(app.icon.clone()),
                name: app.name.clone(),
                about,
                verb,
                does: Does::Start(app.id.clone()),
            };
            let habit = (self.habits.of(&app.id) * 1000.0) as i64;
            // What someone opens a lot comes before other apps that fit a little better
            let fits = if habit > 0 && fits > 1 {
                fits - 1
            } else {
                fits
            };
            all.push(((fits, 0, -habit), row));
        }
        all.extend(self.windows(typed, sources));
        all.extend(self.files(typed, sources.formats));
        all.extend(self.settings(typed));
        for (index, action) in DOES.iter().enumerate() {
            let (name, also, verb) = (action.localized)();
            if let Some(fits) =
                named_bilingual(&name, &also, action.en_name, action.en_keywords, typed)
            {
                let row = Row {
                    sign: Sign::Icon(action.icon),
                    name,
                    about: fl!("dock-launcher-system"),
                    verb,
                    does: Does::Run(action.run),
                };
                all.push(((fits, 5, index as i64), row));
            }
        }
        all.sort_by_key(|(order, _)| *order);
        let rows = all.into_iter().map(|(_, row)| row);
        let mut rows: Vec<Row> = rows.take(MOST - 1).collect();
        let words = self.typed.trim().to_owned();
        rows.push(Row {
            sign: Sign::Icon(Icon::Search),
            name: fl!("dock-launcher-web-search"),
            about: fl!("dock-launcher-web-search-for", query = words.as_str()),
            verb: fl!("dock-launcher-verb-search"),
            does: Does::Search(words),
        });
        rows
    }

    fn windows(&self, typed: &str, sources: &Sources<'_>) -> Vec<((u32, u32, i64), Row)> {
        let desk = sources.desk;
        let mut found = Vec::new();
        for (index, window) in desk.windows.iter().enumerate() {
            let Some(fits) = fit(&plain(&window.title), typed) else {
                continue;
            };
            let app = apps::of_window(sources.apps, &window.app);
            let app = app.map_or(window.app.as_str(), |app| app.name.as_str());
            // An app with one window that has its name is there already
            if plain(app) == plain(&window.title) {
                continue;
            }
            let space = window.workspaces.first();
            let workspace_name = space.and_then(|id| {
                let space = desk.workspaces.iter().find(|space| space.id == *id)?;
                Some(space.name.as_str())
            });
            let about = match workspace_name {
                Some(workspace) => {
                    fl!(
                        "dock-launcher-window-workspace",
                        app = app,
                        workspace = workspace
                    )
                }
                None => fl!("dock-launcher-window", app = app),
            };
            let there = space.map_or(vec![true], |space| {
                let windows = desk.windows_on(space).take(4);
                windows.map(|other| other.id == window.id).collect()
            });
            let row = Row {
                sign: Sign::Windows(there),
                name: window.title.clone(),
                about,
                verb: fl!("dock-launcher-verb-switch"),
                does: Does::Go(window.id.clone()),
            };
            found.push(((fits, 1, index as i64), row));
        }
        found.sort_by_key(|(order, _)| *order);
        found.truncate(MOST_OF_A_KIND);
        found
    }

    fn files(&self, typed: &str, formats: &Formats) -> Vec<((u32, u32, i64), Row)> {
        let files = self
            .files
            .iter()
            .flat_map(|files| finder::best(files, typed, MOST_OF_A_KIND));
        let rows = files.enumerate().map(|(index, (fits, file))| {
            let row = Row {
                sign: Sign::Icon(icon_of(file)),
                name: file.name.clone(),
                about: about(file, formats),
                verb: fl!("dock-launcher-verb-open"),
                does: Does::Open(file.path.clone()),
            };
            ((fits, 2, index as i64), row)
        });
        rows.collect()
    }

    fn settings(&self, typed: &str) -> Vec<((u32, u32, i64), Row)> {
        let mut found = Vec::new();
        let switch = |is_on| {
            if is_on {
                fl!("dock-launcher-verb-turn-off")
            } else {
                fl!("dock-launcher-verb-turn-on")
            }
        };
        let on_off = |is_on| {
            if is_on {
                fl!("dock-launcher-on")
            } else {
                fl!("dock-launcher-off")
            }
        };
        let mut add = |name: String,
                       also: String,
                       en_name: &str,
                       en_also: &str,
                       icon,
                       about: String,
                       verb: String,
                       does| {
            if let Some(fits) = named_bilingual(&name, &also, en_name, en_also, typed) {
                let row = Row {
                    sign: Sign::Icon(icon),
                    name,
                    about,
                    verb,
                    does,
                };
                found.push(((fits, 3, found.len() as i64), row));
            }
        };
        if let Some(wifi) = &self.system.wifi {
            let about = match (&wifi.connected, wifi.on) {
                (Some(network), true) => {
                    fl!("dock-launcher-wifi-connected", network = network.as_str())
                }
                (None, true) => fl!("dock-launcher-wifi-not-connected"),
                (_, false) => fl!("dock-launcher-off"),
            };
            let does = Does::Change(Change::Wifi(!wifi.on));
            add(
                fl!("dock-launcher-toggle-wifi-name"),
                fl!("dock-launcher-toggle-wifi-keywords"),
                "Wi-Fi",
                "wifi wlan network internet",
                wifi.icon(),
                about,
                switch(wifi.on),
                does,
            );
        }
        if let Some(bluetooth) = &self.system.bluetooth {
            let on = bluetooth.is_on();
            let icon = if on {
                Icon::Bluetooth
            } else {
                Icon::BluetoothOff
            };
            let does = Does::Change(Change::Bluetooth(!on));
            add(
                fl!("dock-launcher-toggle-bluetooth-name"),
                fl!("dock-launcher-toggle-bluetooth-keywords"),
                "Bluetooth",
                "headphones",
                icon,
                on_off(on),
                switch(on),
                does,
            );
        }
        if let Some(on) = self.system.airplane() {
            let does = Does::Change(Change::Airplane(!on));
            add(
                fl!("dock-launcher-toggle-airplane-name"),
                fl!("dock-launcher-toggle-airplane-keywords"),
                "Airplane mode",
                "flight radio",
                Icon::Airplane,
                on_off(on),
                switch(on),
                does,
            );
        }
        let dark = DARK_MODE.read();
        add(
            fl!("dock-launcher-toggle-dark-name"),
            fl!("dock-launcher-toggle-dark-keywords"),
            "Dark mode",
            "light mode night theme",
            Icon::Dark,
            on_off(dark),
            fl!("dock-launcher-verb-toggle"),
            Does::Dark(!dark),
        );
        let quiet = DO_NOT_DISTURB.read();
        let does = Does::Quiet(!quiet);
        add(
            fl!("dock-launcher-toggle-dnd-name"),
            fl!("dock-launcher-toggle-dnd-keywords"),
            "Do Not Disturb",
            "dnd quiet silent notifications",
            Icon::DoNotDisturb,
            on_off(quiet),
            switch(quiet),
            does,
        );
        let settings_label = fl!("dock-launcher-settings");
        let open_verb = fl!("dock-launcher-verb-open");
        for entry in &PAGES {
            let (name, also) = (entry.localized)();
            add(
                name,
                also,
                entry.en_name,
                entry.en_keywords,
                entry.icon,
                settings_label.clone(),
                open_verb.clone(),
                Does::Settings(entry.page),
            );
        }
        found.sort_by_key(|(order, _)| *order);
        found.truncate(MOST_OF_A_KIND);
        found
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, Message> {
        let placeholder = fl!("dock-launcher-placeholder");
        let field = text_input(&placeholder, &self.typed)
            .id(INPUT)
            .on_input(Message::Type)
            .size(19)
            .font(kit.font())
            .padding(0)
            .style(move |_: &Theme, _| text_input::Style {
                background: Color::TRANSPARENT.into(),
                border: iced::Border::default(),
                icon: kit.quiet_color(),
                placeholder: kit.quiet_color(),
                value: kit.text(),
                selection: kit.tint_color(),
            });
        let field = row![kit.sized(Icon::Search, kit.quiet_color(), 20.0), field]
            .spacing(14)
            .align_y(Alignment::Center);
        let field = container(field).center_y(FIELD).padding([0, 20]);
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(kit.line_color()));
        let line = container(line).padding([0, 16]);
        let below = if let Some(sum) = &self.sum {
            view_sum(kit, sum)
        } else if self.typed.trim().is_empty() {
            self.view_usual(kit)
        } else {
            let rows = self.rows.iter().enumerate();
            let rows = rows.map(|(index, row)| view_row(kit, row, index, index == self.chosen));
            container(Column::from_iter(rows)).padding(ROOM).into()
        };
        let height = self.height.at(now);
        let mut content = column![field];
        if height > FIELD + 1.0 {
            content = content.push(line).push(below);
        }
        let radius = if kit.window_radius() >= 14.0 {
            20.0
        } else {
            kit.window_radius()
        };
        // It comes a little from above
        let from = 10.0 * (1.0 - self.shown.at(now));
        let content = BlurFrame::new(
            kit.surface(content, radius).width(WIDTH).height(height),
            radius,
            kit.is_glass(),
        );
        container(content)
            .padding(iced::padding::bottom(from))
            .into()
    }

    fn view_usual(&self, kit: Colors) -> Element<'_, Message> {
        let apps = self
            .usual
            .iter()
            .enumerate()
            .map(|(index, (_, name, icon))| {
                let name = kit.fit_in(name, 12.5, 88.0, kit.font());
                let content = column![
                    picture(kit, icon.as_ref(), 48.0),
                    kit.words(name, 12.5, kit.text())
                ]
                .spacing(8)
                .width(Length::Fill)
                .align_x(Alignment::Center);
                kit.press(content, Message::Do(Some(index)))
                    .width(96)
                    .padding([12, 4])
                    .into()
            });
        let apps = iced::widget::Row::from_iter(apps).spacing(7);
        container(apps).padding([10, 14]).into()
    }

    /// Lets someone type at once.
    pub fn focus<M: Send + 'static>() -> iced::Task<M> {
        operation::focus(INPUT)
    }
}

/// How well something matches against either its localized or canonical English name/keywords.
/// Generic "settings" suffixes are stripped so typing "settings" does not match every page.
fn named_bilingual(
    localized_name: &str,
    localized_also: &str,
    en_name: &str,
    en_also: &str,
    typed: &str,
) -> Option<u32> {
    let strip_suffix = |name: &str| {
        let folded = plain(name);
        for suffix in [" settings", "-einstellungen", "einstellungen"] {
            if let Some(trimmed) = folded.strip_suffix(suffix) {
                let trimmed = trimmed.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_owned();
                }
            }
        }
        folded
    };
    let stripped_fit = [strip_suffix(localized_name), strip_suffix(en_name)]
        .into_iter()
        .filter_map(|name| fit(&name, typed).filter(|f| *f < 4))
        .min();
    let full_fit = [plain(localized_name), plain(en_name)]
        .into_iter()
        .filter_map(|name| {
            if typed.is_empty() {
                None
            } else if name == typed {
                Some(0)
            } else if name.starts_with(typed) {
                Some(1)
            } else {
                None
            }
        })
        .min();
    let name_fit = match (stripped_fit, full_fit) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    };
    let keyword_fit = [plain(localized_also), plain(en_also)]
        .into_iter()
        .filter_map(|also| {
            let fits = fit(&also, typed).filter(|f| *f < 4)?;
            Some(fits.max(1) + 1)
        })
        .min();
    match (name_fit, keyword_fit) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (Some(a), None) => Some(a),
        (None, Some(b)) => Some(b),
        (None, None) => None,
    }
}

pub fn picture<'a, M: 'a>(kit: Colors, icon: Option<&Picture>, size: f32) -> Element<'a, M> {
    match icon {
        Some(Picture::Svg(handle)) => svg(handle.clone()).width(size).height(size).into(),
        Some(Picture::Image(handle)) => image(handle.clone()).width(size).height(size).into(),
        None => tile(
            kit,
            kit.sized(Icon::Window, kit.quiet_color(), size / 2.0),
            size,
        ),
    }
}

/// A square in the place of an icon
fn tile<'a, M: 'a>(kit: Colors, content: Element<'a, M>, size: f32) -> Element<'a, M> {
    container(content)
        .center(size)
        .style(move |_: &Theme| container::Style {
            background: Some(kit.control_color().into()),
            border: border::rounded(size * 0.29),
            ..container::Style::default()
        })
        .into()
}

fn view_row<'a>(kit: Colors, it: &'a Row, index: usize, is_chosen: bool) -> Element<'a, Message> {
    const SIGN: f32 = 34.0;
    let sign = match &it.sign {
        Sign::App(icon) => picture(kit, icon.as_ref(), SIGN),
        Sign::Icon(icon) => tile(kit, kit.sized(*icon, kit.text(), 17.0), SIGN),
        Sign::Windows(windows) => {
            let lines = windows.iter().map(|is_it| {
                let (width, color) = if *is_it {
                    (11, kit.accent_color())
                } else {
                    (6, kit.dots_color())
                };
                container(space().width(width).height(3))
                    .style(move |_: &Theme| container::Style {
                        background: Some(color.into()),
                        border: border::rounded(1.5),
                        ..container::Style::default()
                    })
                    .into()
            });
            let lines = iced::widget::Row::from_iter(lines).spacing(2);
            tile(kit, lines.into(), SIGN)
        }
    };
    let room = WIDTH - 2.0 * ROOM - SIGN - 150.0;
    let name = text(kit.fit_in(&it.name, 14.5, room, kit.strong()))
        .size(14.5)
        .font(kit.strong())
        .color(kit.text())
        .wrapping(text::Wrapping::None);
    let about = kit.fit_in(&it.about, 12.5, room, kit.font());
    let names = column![name, kit.words(about, 12.5, kit.quiet_color())].spacing(1);
    let mut content = row![sign, names.width(Length::Fill)]
        .spacing(13)
        .align_y(Alignment::Center);
    if is_chosen {
        let verb = text(&it.verb)
            .size(13)
            .font(kit.strong())
            .color(kit.accent_color());
        content = content
            .push(verb)
            .push(kit.sized(Icon::Enter, kit.accent_color(), 15.0));
    }
    let content = container(content).center_y(Length::Fill);
    let button = button(content)
        .on_press(Message::Do(Some(index)))
        .padding(iced::padding::left(10).right(13))
        .width(Length::Fill)
        .height(ROW)
        .style(move |_: &Theme, _| button::Style {
            background: is_chosen.then(|| kit.tint_color().into()),
            border: border::rounded(13.0_f32.min(kit.window_radius())),
            ..button::Style::default()
        });
    // Only a pointer that moves chooses, so that it doesn't take over from the keyboard
    mouse_area(button)
        .on_move(move |_| Message::Point(index))
        .into()
}

fn view_sum<'a>(kit: Colors, sum: &'a str) -> Element<'a, Message> {
    let font = Font {
        weight: Weight::Light,
        ..kit.font()
    };
    let size = if sum.len() > 18 { 34.0 } else { 52.0 };
    let result = text(sum)
        .size(size)
        .font(font)
        .color(kit.text())
        .wrapping(text::Wrapping::None);
    let result = container(result).center_y(66);
    let hint = kit.words(fl!("dock-launcher-copy-hint"), 13.0, kit.quiet_color());
    container(column![result, hint]).padding([8, 22]).into()
}

fn icon_of(file: &Found) -> Icon {
    if file.is_folder {
        return Icon::Folder;
    }
    let ending = file.path.extension().and_then(|ending| ending.to_str());
    match ending.unwrap_or_default().to_lowercase().as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "svg" | "avif" | "heic" | "jxl" => Icon::Picture,
        "mp3" | "flac" | "ogg" | "opus" | "wav" | "m4a" => Icon::Music,
        "md" | "txt" | "pdf" | "odt" | "doc" | "docx" | "rtf" | "tex" => Icon::Document,
        _ => Icon::File,
    }
}

/// Where a file is, and when it changed
fn about(file: &Found, formats: &Formats) -> String {
    let folder = file.path.parent();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let folder = match folder {
        Some(folder) if Some(folder) == home.as_deref() => fl!("dock-launcher-home"),
        Some(folder) => folder
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default(),
        None => String::new(),
    };
    let Ok(changed) = jiff::ZonedDateTime::try_from(file.changed) else {
        return folder;
    };
    let day = changed.date();
    let today = jiff::ZonedDateTime::now().date();
    let when = if day == today {
        fl!("dock-launcher-changed-today")
    } else if day == today.yesterday().unwrap_or(today) {
        fl!("dock-launcher-changed-yesterday")
    } else if day.year() == today.year() {
        formats.long_month_day(day)
    } else {
        formats.long_day(day.at(0, 0, 0, 0))
    };
    fl!(
        "dock-launcher-modified",
        folder = folder.as_str(),
        when = when.as_str()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, also: &[&str]) -> App {
        App {
            id: id.to_owned(),
            name: name.to_owned(),
            icon: None,
            file: PathBuf::new(),
            command: None,
            opens: Vec::new(),
            is_terminal: false,
            is_hidden: false,
            flatpak: None,
            also: also.iter().map(|word| (*word).to_owned()).collect(),
            class: None,
        }
    }

    fn names(launcher: &mut Launcher, apps: &[App], typed: &str) -> Vec<String> {
        let desk = Desk::default();
        let formats = Formats::of("en_US", None);
        let sources = Sources {
            apps,
            desk: &desk,
            pinned: &[],
            formats: &formats,
        };
        launcher.typed = typed.to_owned();
        launcher.find(&sources, Instant::now());
        launcher.rows.iter().map(|row| row.name.clone()).collect()
    }

    #[test]
    fn finds_apps_settings_and_the_web() {
        let apps = [
            app("org.a.Calendar", "Calendar", &[]),
            app("org.a.Calculator", "Calculator", &["math"]),
            app("org.a.Firefox", "Firefox", &["Web Browser"]),
        ];
        let mut launcher = Launcher {
            habits: Habits::default(),
            ..Launcher::default()
        };
        let found = names(&mut launcher, &apps, "cal");
        assert_eq!(found[..2], ["Calendar", "Calculator"]);
        assert_eq!(found.last().unwrap(), &fl!("dock-launcher-web-search"));
        assert_eq!(names(&mut launcher, &apps, "browser")[0], "Firefox");
        assert_eq!(
            names(&mut launcher, &apps, "dark")[0],
            fl!("dock-launcher-toggle-dark-name")
        );
        assert_eq!(
            names(&mut launcher, &apps, "wallp")[0],
            fl!("dock-launcher-page-wallpaper-name")
        );
        assert_eq!(
            names(&mut launcher, &apps, "reboot")[0],
            fl!("dock-launcher-action-restart-name")
        );
        // Nothing dangerous comes first by chance
        assert_ne!(
            names(&mut launcher, &apps, "s")[0],
            fl!("dock-launcher-action-shutdown-name")
        );
        assert!(matches!(launcher.choose(0), Some(Does::Settings(_))));
    }

    #[test]
    fn copies_sums() {
        let mut launcher = Launcher::default();
        names(&mut launcher, &[], "2*21");
        assert!(matches!(launcher.choose(0), Some(Does::Copy(sum)) if sum == "42"));
    }

    #[test]
    fn bilingual_search_matches_both_german_and_english() {
        assert!(
            named_bilingual(
                "Erscheinungsbild",
                "design farben",
                "Appearance",
                "theme colors",
                "erscheinungsbild"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Erscheinungsbild",
                "design farben",
                "Appearance",
                "theme colors",
                "appearance"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Erscheinungsbild",
                "design farben",
                "Appearance",
                "theme colors",
                "farben"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Erscheinungsbild",
                "design farben",
                "Appearance",
                "theme colors",
                "theme"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Dunkler Modus",
                "nacht design",
                "Dark mode",
                "night theme",
                "dunkel"
            )
            .is_none()
        );
        assert!(
            named_bilingual(
                "Dunkler Modus",
                "nacht design dunkel",
                "Dark mode",
                "night theme",
                "dunkel"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Dunkler Modus",
                "nacht design dunkel",
                "Dark mode",
                "night theme",
                "dark"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Netzwerkeinstellungen",
                "lan vpn",
                "Network settings",
                "wired vpn",
                "netzwerke"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Netzwerkeinstellungen",
                "lan vpn",
                "Network settings",
                "wired vpn",
                "netzwerkeinstellungen"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Netzwerkeinstellungen",
                "lan vpn",
                "Network settings",
                "wired vpn",
                "network settings"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Netzwerkeinstellungen",
                "lan vpn",
                "Network settings",
                "wired vpn",
                "settings"
            )
            .is_none()
        );
        assert!(
            named_bilingual(
                "Netzwerkeinstellungen",
                "lan vpn",
                "Network settings",
                "wired vpn",
                "einstellungen"
            )
            .is_none()
        );
        assert!(
            named_bilingual(
                "Hintergrundbild",
                "hintergrund bild",
                "Wallpaper",
                "background picture",
                "hintergrundbild"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Hintergrundbild",
                "hintergrund bild",
                "Wallpaper",
                "background picture",
                "wallpaper"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Neu starten",
                "neustart reboot",
                "Restart",
                "reboot",
                "neustart"
            )
            .is_some()
        );
        assert!(
            named_bilingual(
                "Neu starten",
                "neustart reboot",
                "Restart",
                "reboot",
                "reboot"
            )
            .is_some()
        );
        assert_eq!(
            named_bilingual("Schließen", "", "Close", "", "schliessen"),
            Some(0)
        );
        // Generic settings suffix must not match every page
        assert!(
            named_bilingual(
                "Leisten-Einstellungen",
                "leiste inseln",
                "Panel settings",
                "bar islands",
                "settings"
            )
            .is_none()
        );
        assert!(
            named_bilingual(
                "Leisten-Einstellungen",
                "leiste inseln",
                "Panel settings",
                "bar islands",
                "einstellungen"
            )
            .is_none()
        );
    }
}
