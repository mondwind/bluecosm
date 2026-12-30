//! How the panel is set up: what is in it and where, and how it looks. The settings write this, and
//! the panel follows the file.

use std::{fs, io, path::PathBuf, time::SystemTime};

use serde::{Deserialize, Serialize};

use crate::config;
use crate::desktop::dock;
use crate::desktop::hub_config;
use crate::icon::Icon;

/// Something in the panel
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Applet {
    Workspaces,
    Centre,
    QuickMenu,
    Applications,
    Launcher,
    Overview,
    AppList,
    Minimized,
    Tiling,
    StatusArea,
    InputSource,
    ScreenKeyboard,
    Accessibility,
    DateTime,
    Notifications,
    Network,
    Bluetooth,
    Sound,
    Battery,
    Power,
    WindowName,
    SystemLoad,
    Clipboard,
    StayAwake,
}

impl Applet {
    /// In the order in which "Add applet" lists them
    pub const ALL: [Self; 24] = [
        Self::Workspaces,
        Self::Centre,
        Self::QuickMenu,
        Self::Applications,
        Self::Launcher,
        Self::Overview,
        Self::AppList,
        Self::Minimized,
        Self::Tiling,
        Self::StatusArea,
        Self::InputSource,
        Self::ScreenKeyboard,
        Self::Accessibility,
        Self::DateTime,
        Self::Notifications,
        Self::Network,
        Self::Bluetooth,
        Self::Sound,
        Self::Battery,
        Self::Power,
        Self::WindowName,
        Self::SystemLoad,
        Self::Clipboard,
        Self::StayAwake,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Workspaces => "Workspaces",
            Self::Centre => "Hub",
            Self::QuickMenu => "Quick menu",
            Self::Applications => "Applications",
            Self::Launcher => "Launcher",
            Self::Overview => "Overview",
            Self::AppList => "App list",
            Self::Minimized => "Minimized windows",
            Self::Tiling => "Tiling",
            Self::StatusArea => "Status area",
            Self::InputSource => "Input source",
            Self::ScreenKeyboard => "On-screen keyboard",
            Self::Accessibility => "Accessibility",
            Self::DateTime => "Date and time",
            Self::Notifications => "Notifications",
            Self::Network => "Network",
            Self::Bluetooth => "Bluetooth",
            Self::Sound => "Sound",
            Self::Battery => "Battery",
            Self::Power => "Power",
            Self::WindowName => "Window name",
            Self::SystemLoad => "System load",
            Self::Clipboard => "Clipboard",
            Self::StayAwake => "Stay awake",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Workspaces => Icon::Layers,
            Self::Overview => Icon::Desktop,
            Self::Centre => Icon::House,
            Self::QuickMenu => Icon::Sliders,
            Self::Applications => Icon::Apps,
            Self::Launcher => Icon::Search,
            Self::AppList => Icon::AppList,
            Self::Minimized => Icon::Minimize,
            Self::Tiling => Icon::Tiled,
            Self::StatusArea => Icon::Tray,
            Self::InputSource => Icon::Languages,
            Self::ScreenKeyboard => Icon::Keyboard,
            Self::Accessibility => Icon::Accessibility,
            Self::DateTime => Icon::Calendar,
            Self::Notifications => Icon::Bell,
            Self::Network => Icon::Wifi,
            Self::Bluetooth => Icon::Bluetooth,
            Self::Sound => Icon::Volume,
            Self::Battery => Icon::Battery,
            Self::Power => Icon::Power,
            Self::WindowName => Icon::Window,
            Self::SystemLoad => Icon::Activity,
            Self::Clipboard => Icon::Clipboard,
            Self::StayAwake => Icon::Coffee,
        }
    }

    /// Whether it stays where it is and can't be removed
    pub fn is_fixed(self) -> bool {
        matches!(self, Self::Workspaces | Self::Centre)
    }

    /// Whether it can show words next to its symbol
    pub fn has_text(self) -> bool {
        matches!(
            self,
            Self::Tiling
                | Self::DateTime
                | Self::Notifications
                | Self::Network
                | Self::Bluetooth
                | Self::Sound
                | Self::Battery
                | Self::SystemLoad
                | Self::StayAwake
        )
    }
}

/// Where in the panel something is
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    FarLeft,
    LeftOfCentre,
    Middle,
    RightOfCentre,
    FarRight,
    /// Next to the symbols of a menu, only while one is open
    WithMenu,
}

impl Place {
    pub const ALL: [Self; 6] = [
        Self::FarLeft,
        Self::LeftOfCentre,
        Self::Middle,
        Self::RightOfCentre,
        Self::FarRight,
        Self::WithMenu,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::FarLeft => "Far left",
            Self::LeftOfCentre => "Left of the hub",
            Self::Middle => "Middle",
            Self::RightOfCentre => "Right of the hub",
            Self::FarRight => "Far right",
            Self::WithMenu => "When a menu opens",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Shape {
    Islands,
    Notches,
    OneLine,
}

/// How a menu belongs to the island that it opens from
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Menus {
    /// Both are one box
    #[serde(alias = "Tab")]
    Whole,
    /// There is room between them
    Pieces,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Edge {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Appearance {
    MatchDesktop,
    Light,
    Dark,
}

/// The sizes that COSMIC offers for its panel
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum PanelSize {
    ExtraSmall,
    Small,
    Medium,
    Large,
    ExtraLarge,
}

impl PanelSize {
    pub const ALL: [Self; 5] = [
        Self::ExtraSmall,
        Self::Small,
        Self::Medium,
        Self::Large,
        Self::ExtraLarge,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::ExtraSmall => "Extra small",
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
            Self::ExtraLarge => "Extra large",
        }
    }

    /// How much larger than in the design everything is
    pub fn scale(self) -> f32 {
        match self {
            Self::ExtraSmall => 0.86,
            Self::Small => 0.93,
            Self::Medium => 1.0,
            Self::Large => 1.12,
            Self::ExtraLarge => 1.25,
        }
    }
}

/// The most room between the panel and the edge of the screen
pub const MOST_GAP: u32 = 16;
/// The longest that pointing takes to open a menu, in milliseconds
pub const MOST_DELAY: u32 = 1000;

/// All settings of the panel
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Panel {
    pub far_left: Vec<Applet>,
    pub left_of_centre: Vec<Applet>,
    pub middle: Vec<Applet>,
    pub right_of_centre: Vec<Applet>,
    pub far_right: Vec<Applet>,
    pub with_menu: Vec<Applet>,
    /// Those that show words
    pub with_text: Vec<Applet>,
    /// Whether the workspace in use shows a line for each of its windows
    pub window_lines: bool,
    pub shape: Shape,
    pub menus: Menus,
    pub one_line_when_maximized: bool,
    pub edge: Edge,
    /// The name of the display that has the panel, such as `DP-1`. None is all of them.
    pub display: Option<String>,
    pub hides: bool,
    pub appearance: Appearance,
    pub size: PanelSize,
    /// In percent
    pub opacity: u32,
    /// Between the islands and the edge of the screen
    pub gap: u32,
    /// Whether a change of the volume shows in the panel, and not in the middle of the screen
    pub shows_volume: bool,
    /// Whether the applets show their keys while Super is held
    pub shows_keys: bool,
    pub hub: hub_config::Setup,
    /// Whether pointing at an applet opens its menu, and after how many milliseconds
    pub opens_on_hover: bool,
    pub hover_delay: u32,
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            far_left: vec![Applet::Workspaces, Applet::Tiling],
            left_of_centre: Vec::new(),
            middle: vec![Applet::Centre],
            right_of_centre: Vec::new(),
            far_right: vec![Applet::StatusArea, Applet::InputSource, Applet::QuickMenu],
            with_menu: vec![
                Applet::Notifications,
                Applet::Clipboard,
                Applet::StayAwake,
                Applet::Accessibility,
            ],
            with_text: vec![Applet::Battery, Applet::SystemLoad, Applet::DateTime],
            window_lines: true,
            shape: Shape::Islands,
            menus: Menus::Whole,
            one_line_when_maximized: true,
            edge: Edge::Top,
            display: None,
            hides: false,
            appearance: Appearance::MatchDesktop,
            size: PanelSize::Medium,
            opacity: 100,
            gap: 8,
            shows_volume: true,
            shows_keys: true,
            hub: hub_config::Setup::default(),
            opens_on_hover: true,
            hover_delay: 150,
        }
    }
}

impl Panel {
    /// The panel as it is set up. What can't be read is as in a new one.
    pub fn read() -> Self {
        fs::read_to_string(file()).map_or_else(|_| Self::default(), |words| Self::parse(&words))
    }

    fn parse(words: &str) -> Self {
        let mut panel: Self = ron::from_str(words).unwrap_or_else(|why| {
            eprintln!("The panel's settings can't be read: {why}");
            Self::default()
        });
        panel.tidy();
        panel
    }

    pub fn write(&self) -> io::Result<()> {
        let pretty = ron::ser::PrettyConfig::default();
        let words = ron::ser::to_string_pretty(self, pretty).map_err(io::Error::other)?;
        config::write_whole(file(), &words)?;
        dock::follow(self)
    }

    /// When the file last changed, to know whether to read it again
    pub fn changed() -> Option<SystemTime> {
        fs::metadata(file()).ok()?.modified().ok()
    }

    /// Makes sure that nothing is there twice, and that what is fixed has its place.
    fn tidy(&mut self) {
        self.hub.tidy();
        let mut seen = Vec::new();
        for place in Place::ALL {
            self.at_mut(place).retain(|applet| {
                let is_new = !applet.is_fixed() && !seen.contains(applet);
                seen.push(*applet);
                is_new
            });
        }
        self.far_left.insert(0, Applet::Workspaces);
        self.middle = vec![Applet::Centre];
        self.opacity = self.opacity.min(100);
        self.gap = self.gap.min(MOST_GAP);
        self.hover_delay = self.hover_delay.min(MOST_DELAY);
    }

    pub fn at(&self, place: Place) -> &[Applet] {
        match place {
            Place::FarLeft => &self.far_left,
            Place::LeftOfCentre => &self.left_of_centre,
            Place::Middle => &self.middle,
            Place::RightOfCentre => &self.right_of_centre,
            Place::FarRight => &self.far_right,
            Place::WithMenu => &self.with_menu,
        }
    }

    fn at_mut(&mut self, place: Place) -> &mut Vec<Applet> {
        match place {
            Place::FarLeft => &mut self.far_left,
            Place::LeftOfCentre => &mut self.left_of_centre,
            Place::Middle => &mut self.middle,
            Place::RightOfCentre => &mut self.right_of_centre,
            Place::FarRight => &mut self.far_right,
            Place::WithMenu => &mut self.with_menu,
        }
    }

    pub fn place_of(&self, applet: Applet) -> Option<Place> {
        let mut places = Place::ALL.into_iter();
        places.find(|place| self.at(*place).contains(&applet))
    }

    /// Whether it can be seen without opening a menu
    pub fn shows(&self, applet: Applet) -> bool {
        !matches!(self.place_of(applet), None | Some(Place::WithMenu))
    }

    /// Those that are nowhere in the panel, for "Add applet"
    pub fn spare(&self) -> impl Iterator<Item = Applet> {
        let missing = |applet: &Applet| self.place_of(*applet).is_none();
        Applet::ALL.into_iter().filter(missing)
    }

    /// Puts it in front of what is at `index` in a place now, wherever it was before. Workspaces stay
    /// first, and nothing but the hub goes in the middle.
    pub fn put(&mut self, applet: Applet, place: Place, index: usize) {
        if applet.is_fixed() || place == Place::Middle {
            return;
        }
        let was = self.at(place).iter().position(|other| *other == applet);
        self.remove(applet);
        let there = self.at_mut(place);
        // Everything after it has moved up by one
        let index = index - usize::from(was.is_some_and(|was| was < index));
        let first = usize::from(place == Place::FarLeft);
        there.insert(index.clamp(first, there.len().max(first)), applet);
    }

    /// Adds one that isn't there yet. On the far right, new ones go before the others.
    pub fn add(&mut self, applet: Applet) {
        self.put(applet, Place::FarRight, 0);
    }

    pub fn remove(&mut self, applet: Applet) {
        if applet.is_fixed() {
            return;
        }
        for place in Place::ALL {
            self.at_mut(place).retain(|other| *other != applet);
        }
    }

    pub fn shows_text(&self, applet: Applet) -> bool {
        applet.has_text() && self.with_text.contains(&applet)
    }

    pub fn toggle_text(&mut self, applet: Applet) {
        if self.with_text.contains(&applet) {
            self.with_text.retain(|other| *other != applet);
        } else {
            self.with_text.push(applet);
        }
    }
}

pub const FILE: &str = "panel.ron";

pub fn file() -> PathBuf {
    config::user_folder().join("bluecosm").join(FILE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn comes_back_as_it_was() {
        let mut panel = Panel::default();
        panel.put(Applet::Clipboard, Place::LeftOfCentre, 0);
        panel.remove(Applet::InputSource);
        panel.toggle_text(Applet::Tiling);
        panel.display = Some("DP-1".to_owned());
        panel.menus = Menus::Pieces;
        panel.opens_on_hover = false;
        panel.hover_delay = 400;
        let words = ron::ser::to_string_pretty(&panel, ron::ser::PrettyConfig::default());
        assert_eq!(Panel::parse(&words.unwrap()), panel);
    }

    #[test]
    fn keeps_the_rest_if_something_is_missing_or_twice() {
        let panel = Panel::parse("(hides: true, far_right: [Sound, Sound, Centre], far_left: [])");
        assert!(panel.hides);
        assert_eq!(panel.far_right, [Applet::Sound]);
        assert_eq!(panel.far_left, [Applet::Workspaces]);
        assert_eq!(panel.middle, [Applet::Centre]);
        assert_eq!(panel.gap, 8);
        // What it was called at first
        assert_eq!(Panel::parse("(menus: Tab)").menus, Menus::Whole);
        assert_eq!(Panel::parse("nonsense"), Panel::default());
    }

    #[test]
    fn moves_things_to_where_they_are_dropped() {
        let mut panel = Panel::default();
        panel.put(Applet::StatusArea, Place::FarRight, 2);
        let right = [Applet::InputSource, Applet::StatusArea, Applet::QuickMenu];
        assert_eq!(panel.far_right, right);
        panel.put(Applet::QuickMenu, Place::FarLeft, 0);
        let left = [Applet::Workspaces, Applet::QuickMenu, Applet::Tiling];
        assert_eq!(panel.far_left, left);
        panel.put(Applet::Workspaces, Place::FarRight, 0);
        panel.put(Applet::Tiling, Place::Middle, 0);
        panel.put(Applet::Sound, Place::RightOfCentre, 9);
        assert_eq!(panel.far_left, left);
        assert_eq!(panel.middle, [Applet::Centre]);
        assert_eq!(panel.right_of_centre, [Applet::Sound]);
    }

    #[test]
    fn spare_ones_are_those_that_are_nowhere() {
        let mut panel = Panel::default();
        assert!(panel.spare().all(|applet| panel.place_of(applet).is_none()));
        assert!(!panel.shows(Applet::Clipboard));
        panel.remove(Applet::Clipboard);
        assert!(panel.spare().any(|applet| applet == Applet::Clipboard));
        panel.add(Applet::Clipboard);
        assert_eq!(panel.far_right[0], Applet::Clipboard);
        assert!(panel.shows(Applet::Clipboard));
    }
}
