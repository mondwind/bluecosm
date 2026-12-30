//! How the dock is set up. COSMIC's panel program shows one, and Bluecosm's own takes its place. Both
//! follow the same files right away.

use std::{io, path::PathBuf};

use cosmic_settings_config::shortcuts::{SystemActions, action::System as Does};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

use crate::config::{self, user_folder};
use crate::desktop::panel::{Appearance, Panel, Shape};

/// The list of COSMIC's panels, and the one that is the dock
const PANELS: &str = "com.system76.CosmicPanel";
const DOCK: &str = "com.system76.CosmicPanel.Dock";
const NAME: &str = "Dock";
/// The applet with the apps, and where it keeps those that are pinned
pub const APP_TRAY: &str = "com.system76.CosmicAppList";
/// The gap that COSMIC gives the dock if it has one
const GAP: u32 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    /// Whether the dock goes up and down there
    pub fn is_side(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Hide {
    Never,
    OnOverlap,
    Always,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Background {
    ThemeDefault,
    Light,
    Dark,
    Color([f32; 3]),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Output {
    All,
    Active,
    Name(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Size {
    XS,
    S,
    M,
    L,
    XL,
    Custom(u32),
}

impl Size {
    pub const ALL: [Self; 5] = [Self::XS, Self::S, Self::M, Self::L, Self::XL];

    pub fn label(self) -> &'static str {
        match self {
            Self::XS => "Extra small",
            Self::S => "Small",
            Self::M => "Medium",
            Self::L => "Large",
            Self::XL => "Extra large",
            Self::Custom(_) => "Custom",
        }
    }

    /// Its place on the line of all sizes
    pub fn step(self) -> usize {
        let step = Self::ALL.iter().position(|size| *size == self);
        step.unwrap_or(2)
    }
}

/// The three parts of the dock
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Segment {
    Start,
    Center,
    End,
}

impl Segment {
    pub const ALL: [Self; 3] = [Self::Start, Self::Center, Self::End];
}

/// How the dock is set up. The names of the fields are those of COSMIC's files.
#[derive(Debug, Clone, PartialEq)]
pub struct Dock {
    pub anchor: Edge,
    pub anchor_gap: bool,
    pub margin: u32,
    pub autohide: Hide,
    pub exclusive_zone: bool,
    pub expand_to_edges: bool,
    pub background: Background,
    pub size: Size,
    pub size_center: Option<Size>,
    pub size_wings: Option<Size>,
    pub opacity: f32,
    pub output: Output,
    pub plugins_wings: Option<(Vec<String>, Vec<String>)>,
    pub plugins_center: Option<Vec<String>>,
}

impl Default for Dock {
    fn default() -> Self {
        let center = [
            "com.system76.CosmicPanelLauncherButton",
            "com.system76.CosmicPanelWorkspacesButton",
            "com.system76.CosmicPanelAppButton",
            APP_TRAY,
            "com.system76.CosmicAppletMinimize",
        ];
        Self {
            anchor: Edge::Bottom,
            anchor_gap: true,
            margin: GAP,
            autohide: Hide::Never,
            exclusive_zone: true,
            expand_to_edges: false,
            background: Background::ThemeDefault,
            size: Size::M,
            size_center: None,
            size_wings: None,
            opacity: 1.0,
            output: Output::All,
            plugins_wings: None,
            plugins_center: Some(center.map(str::to_owned).into()),
        }
    }
}

/// Finds the value of one of COSMIC's files
trait Source {
    fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T>;
}

struct Set;
struct System;

impl Source for Set {
    fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        config::read(DOCK, name)
    }
}

impl Source for System {
    fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        config::read_system(DOCK, name)
    }
}

impl Dock {
    /// How it is set up now. None if COSMIC has no settings for it.
    pub fn read() -> Option<Self> {
        let name: Option<String> = config::read(DOCK, "name");
        (name.as_deref() == Some(NAME)).then(|| Self::from(&Set))
    }

    /// How the system sets it up
    pub fn usual() -> Self {
        Self::from(&System)
    }

    fn from(source: &impl Source) -> Self {
        let usual = Self::default();
        let get = |name| source.get(name);
        Self {
            anchor: source.get("anchor").unwrap_or(usual.anchor),
            anchor_gap: get("anchor_gap").unwrap_or(usual.anchor_gap),
            margin: source.get("margin").unwrap_or(usual.margin),
            autohide: source.get("autohide").unwrap_or(usual.autohide),
            exclusive_zone: get("exclusive_zone").unwrap_or(usual.exclusive_zone),
            expand_to_edges: get("expand_to_edges").unwrap_or(usual.expand_to_edges),
            background: source.get("background").unwrap_or(usual.background),
            size: source.get("size").unwrap_or(usual.size),
            size_center: source.get("size_center").unwrap_or(usual.size_center),
            size_wings: source.get("size_wings").unwrap_or(usual.size_wings),
            opacity: source.get("opacity").unwrap_or(usual.opacity),
            output: source.get("output").unwrap_or(usual.output),
            plugins_wings: source.get("plugins_wings").unwrap_or(usual.plugins_wings),
            plugins_center: source.get("plugins_center").unwrap_or(usual.plugins_center),
        }
    }

    /// Saves what isn't as it was `before`. Without that, it saves all of it.
    pub fn write(&self, before: Option<&Self>) -> io::Result<()> {
        macro_rules! save {
            ($($name:ident)*) => {
                $(if before.is_none_or(|before| before.$name != self.$name) {
                    config::write(DOCK, stringify!($name), &self.$name)?;
                })*
            };
        }
        save!(anchor anchor_gap margin exclusive_zone autohide expand_to_edges background);
        save!(size size_center size_wings opacity output plugins_wings plugins_center);
        if before.is_none() {
            config::write(DOCK, "name", &NAME)?;
        }
        Ok(())
    }

    pub fn hides(&self) -> bool {
        self.autohide != Hide::Never
    }

    pub fn set_hides(&mut self, hides: bool) {
        self.autohide = if hides { Hide::OnOverlap } else { Hide::Never };
        // Windows only leave room for one that stays
        self.exclusive_zone = !hides;
    }

    pub fn set_gap(&mut self, gap: u32) {
        self.anchor_gap = gap > 0;
        self.margin = gap;
    }

    pub fn toggle_gap(&mut self) {
        self.set_gap(if self.anchor_gap { 0 } else { GAP });
    }

    pub fn set_size(&mut self, size: Size) {
        self.size = size;
        // The size is for all of it
        self.size_center = None;
        self.size_wings = None;
    }

    /// Takes over how the panel looks
    pub fn look_like(&mut self, panel: &Panel) {
        self.background = match panel.appearance {
            Appearance::MatchDesktop => Background::ThemeDefault,
            Appearance::Light => Background::Light,
            Appearance::Dark => Background::Dark,
        };
        self.opacity = panel.opacity as f32 / 100.0;
        // Only islands are away from the edge
        self.set_gap(if panel.shape == Shape::Islands {
            panel.gap
        } else {
            0
        });
    }

    pub fn at(&self, segment: Segment) -> &[String] {
        let wings = self.plugins_wings.as_ref();
        match segment {
            Segment::Start => wings.map_or(&[], |(start, _)| start),
            Segment::Center => self.plugins_center.as_deref().unwrap_or_default(),
            Segment::End => wings.map_or(&[], |(_, end)| end),
        }
    }

    fn at_mut(&mut self, segment: Segment) -> &mut Vec<String> {
        match segment {
            Segment::Start => &mut self.plugins_wings.get_or_insert_default().0,
            Segment::Center => self.plugins_center.get_or_insert_default(),
            Segment::End => &mut self.plugins_wings.get_or_insert_default().1,
        }
    }

    /// Where an applet is
    pub fn place_of(&self, applet: &str) -> Option<(Segment, usize)> {
        Segment::ALL.into_iter().find_map(|segment| {
            let index = self.at(segment).iter().position(|it| it == applet)?;
            Some((segment, index))
        })
    }

    /// Puts an applet in front of what is at the index now, or at the end.
    pub fn put(&mut self, applet: &str, segment: Segment, index: usize) {
        let mut index = index;
        if let Some((from, was)) = self.place_of(applet) {
            self.at_mut(from).remove(was);
            // Everything after it has moved up by one
            index -= usize::from(from == segment && was < index);
        }
        let there = self.at_mut(segment);
        there.insert(index.min(there.len()), applet.to_owned());
    }

    pub fn remove(&mut self, applet: &str) {
        if let Some((segment, index)) = self.place_of(applet) {
            self.at_mut(segment).remove(index);
        }
    }

    /// Moves an applet one step on or back, through all segments as if they were one line.
    pub fn shift(&mut self, applet: &str, on: bool) {
        let mut spots = Vec::new();
        for segment in Segment::ALL {
            spots.extend((0..=self.at(segment).len()).map(|index| (segment, index)));
        }
        let place = self.place_of(applet);
        let Some(at) = spots.iter().position(|spot| Some(*spot) == place) else {
            return;
        };
        // The spot right after it is where it is already
        let to = if on { Some(at + 2) } else { at.checked_sub(1) };
        if let Some((segment, index)) = to.and_then(|to| spots.get(to)) {
            self.put(applet, *segment, *index);
        }
    }
}

fn panels() -> Vec<String> {
    let panels = config::read(PANELS, "entries");
    panels.unwrap_or_else(|| vec!["Panel".to_owned(), NAME.to_owned()])
}

pub fn is_on() -> bool {
    let own = own();
    own.replaces && !own.is_off || !own.replaces && cosmic_is_on()
}

/// Whether Bluecosm's dock is there in place of COSMIC's
pub fn is_own() -> bool {
    own().replaces
}

fn cosmic_is_on() -> bool {
    panels().iter().any(|name| name == NAME)
}

pub fn turn(on: bool) -> io::Result<()> {
    let own = own();
    if own.replaces {
        return Own { is_off: !on, ..own }.write();
    }
    turn_cosmic(on)
}

fn turn_cosmic(on: bool) -> io::Result<()> {
    let mut panels = panels();
    panels.retain(|name| name != NAME);
    if on {
        panels.push(NAME.to_owned());
    }
    config::write(PANELS, "entries", &panels)
}

/// Sets the dock up as it was at first, also if its settings are gone.
pub fn restore() -> io::Result<()> {
    Dock::usual().write(None)?;
    turn(true)
}

/// What Bluecosm keeps about the dock itself
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Own {
    looks_like_panel: bool,
    /// Whether Bluecosm's dock took the place of COSMIC's, and is turned off itself
    replaces: bool,
    is_off: bool,
}

impl Own {
    fn write(&self) -> io::Result<()> {
        let words = ron::to_string(self).map_err(io::Error::other)?;
        config::write_whole(own_file(), &words)
    }
}

fn own() -> Own {
    let words = std::fs::read_to_string(own_file()).ok();
    words
        .and_then(|words| ron::from_str(&words).ok())
        .unwrap_or_default()
}

/// Where everything is that a dock follows
pub(crate) fn folders() -> Vec<PathBuf> {
    let cosmic = user_folder().join("cosmic");
    let names = [DOCK, APP_TRAY];
    let folders = names.map(|name| cosmic.join(name).join("v1"));
    folders
        .into_iter()
        .chain([user_folder().join("bluecosm")])
        .collect()
}

/// What COSMIC runs for the key that opens the launcher
const SHORTCUTS: &str = "com.system76.CosmicSettings.Shortcuts";
const ACTIONS: &str = "system_actions";
const LAUNCHER: &str = "bluecosm-dock launcher";

/// Puts Bluecosm's dock and launcher in the place of COSMIC's. A dock that was off stays off.
pub fn take_over() -> io::Result<()> {
    let own = own();
    let was_on = cosmic_is_on();
    if was_on {
        turn_cosmic(false)?;
    }
    if was_on || !own.replaces {
        let own = Own {
            replaces: true,
            is_off: !was_on,
            ..own
        };
        own.write()?;
    }
    // The rest stays what the system says
    let mut actions: SystemActions = config::read_own(SHORTCUTS, ACTIONS)?.unwrap_or_default();
    // Someone who chose another launcher keeps it
    let is_usual = |launcher: &String| launcher == "cosmic-launcher";
    if actions.get(&Does::Launcher).is_none_or(is_usual) {
        actions.insert(Does::Launcher, LAUNCHER.to_owned());
        config::write(SHORTCUTS, ACTIONS, &actions)?;
    }
    Ok(())
}

/// Brings COSMIC's own back.
pub fn give_back() -> io::Result<()> {
    let own = own();
    if own.replaces {
        turn_cosmic(!own.is_off)?;
        let own = Own {
            replaces: false,
            is_off: false,
            ..own
        };
        own.write()?;
    }
    let mut actions: SystemActions = config::read_own(SHORTCUTS, ACTIONS)?.unwrap_or_default();
    if actions
        .get(&Does::Launcher)
        .is_some_and(|it| it == LAUNCHER)
    {
        actions.remove(&Does::Launcher);
        config::write(SHORTCUTS, ACTIONS, &actions)?;
    }
    Ok(())
}

fn own_file() -> PathBuf {
    user_folder().join("bluecosm/dock.ron")
}

/// Whether the dock looks as the panel does, also when that changes
pub fn follows_panel() -> bool {
    own().looks_like_panel
}

pub fn follow_panel(on: bool) -> io::Result<()> {
    let own = Own {
        looks_like_panel: on,
        ..own()
    };
    own.write()?;
    follow(&Panel::read())
}

/// The panel looks like this from now on, and so does the dock if it follows.
pub fn follow(panel: &Panel) -> io::Result<()> {
    let Some(before) = Dock::read().filter(|_| follows_panel()) else {
        return Ok(());
    };
    let mut dock = before.clone();
    dock.look_like(panel);
    dock.write(Some(&before))
}

/// The apps that are always in the app tray, by the names of their files
pub fn pinned() -> Vec<String> {
    config::read(APP_TRAY, "favorites").unwrap_or_default()
}

pub fn pin(apps: &[String]) -> io::Result<()> {
    config::write(APP_TRAY, "favorites", &apps)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    struct Files(HashMap<&'static str, &'static str>);

    impl Source for Files {
        fn get<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
            Some(ron::from_str(self.0.get(name)?).unwrap())
        }
    }

    #[test]
    fn reads_what_cosmic_writes() {
        let files = Files(HashMap::from([
            ("anchor", "Left"),
            ("autohide", "OnOverlap"),
            ("exclusive_zone", "false"),
            ("background", "Color((0.5, 0.25, 0.0))"),
            ("size", "Custom(50)"),
            ("size_center", "Some(L)"),
            ("output", "Name(\"DP-2\")"),
            ("plugins_wings", "Some(([\"a\"], []))"),
            ("plugins_center", "None"),
        ]));
        let dock = Dock::from(&files);
        assert_eq!(dock.anchor, Edge::Left);
        assert!(dock.hides());
        assert_eq!(dock.background, Background::Color([0.5, 0.25, 0.0]));
        assert_eq!(
            (dock.size, dock.size_center),
            (Size::Custom(50), Some(Size::L))
        );
        assert_eq!(dock.output, Output::Name("DP-2".to_owned()));
        assert_eq!(dock.at(Segment::Start), ["a"]);
        assert!(dock.at(Segment::Center).is_empty());
        // What isn't there is as COSMIC has it
        assert_eq!((dock.margin, dock.opacity), (4, 1.0));

        assert_eq!(ron::to_string(&dock.output).unwrap(), "Name(\"DP-2\")");
        let wings = ron::to_string(&dock.plugins_wings).unwrap();
        assert_eq!(wings, "Some(([\"a\"],[]))");
    }

    #[test]
    fn applets_go_through_all_segments() {
        let mut dock = Dock {
            plugins_wings: None,
            plugins_center: Some(vec!["a".to_owned(), "b".to_owned()]),
            ..Dock::default()
        };
        let mut step = |on| {
            dock.shift("a", on);
            dock.place_of("a").unwrap()
        };
        assert_eq!(step(false), (Segment::Start, 0));
        assert_eq!(step(false), (Segment::Start, 0));
        assert_eq!(step(true), (Segment::Center, 0));
        assert_eq!(step(true), (Segment::Center, 1));
        assert_eq!(step(true), (Segment::End, 0));
        assert_eq!(step(true), (Segment::End, 0));
        dock.put("a", Segment::Center, 0);
        dock.put("a", Segment::Center, 2);
        assert_eq!(dock.at(Segment::Center), ["b", "a"]);
        dock.remove("b");
        assert_eq!(dock.at(Segment::Center), ["a"]);
    }

    #[test]
    fn takes_over_the_look_of_the_panel() {
        let mut dock = Dock::default();
        let mut panel = Panel {
            appearance: Appearance::Dark,
            opacity: 60,
            gap: 10,
            ..Panel::default()
        };
        dock.look_like(&panel);
        assert_eq!(dock.background, Background::Dark);
        assert_eq!(
            (dock.anchor_gap, dock.margin, dock.opacity),
            (true, 10, 0.6)
        );
        panel.shape = Shape::Notches;
        dock.look_like(&panel);
        assert_eq!((dock.anchor_gap, dock.margin), (false, 0));
        dock.toggle_gap();
        assert_eq!((dock.anchor_gap, dock.margin), (true, 4));
    }
}
