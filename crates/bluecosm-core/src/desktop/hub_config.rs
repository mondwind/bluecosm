// SPDX-License-Identifier: GPL-3.0-only
//! Pure configuration types for the panel hub (shared with `bluecosm-core::desktop::panel` and `kept`).

use std::time::Duration;

use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{icon::Icon, locale::weather::Place};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Tab {
    Music,
    Weather,
    Timer,
    Todo,
    Shelf,
    Bluetooth,
    /// It is behind the clock, so it is always there and has no symbol in the row
    Calendar,
}

impl Tab {
    /// Those that can be put at a side of the clock, or taken out
    pub const ALL: [Self; 6] = [
        Self::Music,
        Self::Weather,
        Self::Timer,
        Self::Todo,
        Self::Shelf,
        Self::Bluetooth,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Music => "Music",
            Self::Weather => "Weather",
            Self::Timer => "Timer",
            Self::Todo => "To-do",
            Self::Shelf => "Shelf",
            Self::Bluetooth => "Bluetooth",
            Self::Calendar => "Calendar",
        }
    }

    pub fn icon(self) -> Icon {
        match self {
            Self::Music => Icon::Music,
            Self::Weather => Icon::CloudSun,
            Self::Timer => Icon::Timer,
            Self::Todo => Icon::Tasks,
            Self::Shelf => Icon::Layers,
            Self::Bluetooth => Icon::Bluetooth,
            Self::Calendar => Icon::Calendar,
        }
    }
}

/// Where a tab can be
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
    /// Not in the hub
    Out,
}

/// The tab that the hub opens with
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum First {
    /// A timer that runs, or music that plays
    #[default]
    GoingOn,
    LastUsed,
    Always(Tab),
}

/// How it sounds when the time is up
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Bell {
    #[default]
    Soft,
    Knocks,
    None,
}

impl Bell {
    /// Rings, if the usual sounds are there.
    pub async fn ring(self) {
        const SOUNDS: &str = "/usr/share/sounds/freedesktop/stereo";
        const PAUSE: Duration = Duration::from_millis(180);
        let play = async |name| {
            let sound = format!("{SOUNDS}/{name}.oga");
            let play = tokio::process::Command::new("pw-play").arg(sound).status();
            if let Err(why) = play.await {
                eprintln!("The timer can't ring: {why}");
            }
        };
        match self {
            Self::Soft => play("complete").await,
            Self::Knocks => {
                let second = async {
                    tokio::time::sleep(PAUSE).await;
                    play("dialog-information").await;
                };
                futures::join!(play("dialog-information"), second);
            }
            Self::None => {}
        }
    }
}

/// How long things stay on the shelf
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keep {
    Hour,
    Day,
    #[default]
    Always,
}

impl Keep {
    /// Since when things may be there, if that matters
    pub fn oldest(self, now: Timestamp) -> Option<Timestamp> {
        let hours = match self {
            Self::Hour => 1,
            Self::Day => 24,
            Self::Always => return None,
        };
        now.checked_sub(SignedDuration::from_hours(hours)).ok()
    }
}

/// How large the hub is. It is the same for every tab, and gets wider only if one side has many.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HubSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl HubSize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn name(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    /// With the row
    pub fn dimensions(self) -> (f32, f32) {
        match self {
            Self::Small => (480.0, 212.0),
            Self::Medium => (540.0, 228.0),
            Self::Large => (640.0, 244.0),
        }
    }

    /// From the sides of the hub to what is in it, from the row, and from the other edge
    pub fn insets(self) -> (f32, f32, f32) {
        match self {
            Self::Small => (20.0, 10.0, 14.0),
            Self::Medium => (24.0, 12.0, 18.0),
            Self::Large => (28.0, 14.0, 22.0),
        }
    }
}

/// How the hub is set up
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Setup {
    pub size: HubSize,
    /// The tabs on both sides of the clock
    pub left: Vec<Tab>,
    pub right: Vec<Tab>,
    pub turns_by_pointing: bool,
    pub first: First,
    /// What shows while it is closed
    pub date: bool,
    pub time: bool,
    pub song: bool,
    pub timer: bool,
    /// Where the weather is from
    pub place: Option<Place>,
    /// Whether that is in Fahrenheit. The region says so if nobody has chosen.
    pub fahrenheit: Option<bool>,
    pub bell: Bell,
    pub keep: Keep,
}

/// From the middle to the first tab, and between two tabs.
pub const CLOCK: f32 = 80.0;
pub const TAB: f32 = 36.0;
/// Beside the last tab, at both ends of the row.
pub const REST: f32 = 12.0;
/// From the row to the side of the hub, at least.
pub const BESIDE: f32 = 4.0;

impl Default for Setup {
    fn default() -> Self {
        Self {
            size: HubSize::default(),
            left: vec![Tab::Music, Tab::Weather, Tab::Timer],
            right: vec![Tab::Todo, Tab::Shelf, Tab::Bluetooth],
            turns_by_pointing: true,
            first: First::default(),
            date: true,
            time: true,
            song: true,
            timer: true,
            place: None,
            fahrenheit: None,
            bell: Bell::default(),
            keep: Keep::default(),
        }
    }
}

impl Setup {
    /// Makes sure that no tab is there twice.
    pub fn tidy(&mut self) {
        // The calendar was a tab like the others at first. Bluetooth came when it went behind the clock.
        let has_new = self.has(Tab::Bluetooth);
        let mut seen = Vec::new();
        for side in [&mut self.left, &mut self.right] {
            if has_new {
                side.retain(|tab| *tab != Tab::Calendar);
            }
            for tab in side.iter_mut().filter(|tab| **tab == Tab::Calendar) {
                *tab = Tab::Bluetooth;
            }
            side.retain(|tab| {
                let is_new = !seen.contains(tab);
                seen.push(*tab);
                is_new
            });
        }
    }

    pub fn left_iter(&self) -> impl DoubleEndedIterator<Item = Tab> + '_ {
        self.left.iter().copied()
    }

    pub fn right_iter(&self) -> impl DoubleEndedIterator<Item = Tab> + '_ {
        self.right.iter().copied()
    }

    /// All tabs in the order that they stand in.
    pub fn tabs(&self) -> Vec<Tab> {
        let clock = [Tab::Calendar].into_iter();
        self.left_iter()
            .chain(clock)
            .chain(self.right_iter())
            .collect()
    }

    pub fn has(&self, tab: Tab) -> bool {
        self.tabs().contains(&tab)
    }

    /// How wide the row is, with the clock in its middle.
    pub fn row_width(&self) -> f32 {
        let most = self.left_iter().count().max(self.right_iter().count() + 1);
        2.0 * (CLOCK + REST + TAB * most as f32)
    }

    pub fn width(&self) -> f32 {
        self.size
            .dimensions()
            .0
            .max(self.row_width() + 2.0 * BESIDE)
    }

    pub fn height(&self) -> f32 {
        self.size.dimensions().1
    }

    /// Where a tab starts, from the middle.
    pub fn place(&self, tab: Tab) -> f32 {
        let from_middle = |index: usize| TAB * index as f32;
        if tab == Tab::Calendar {
            return -TAB / 2.0;
        }
        if let Some(index) = self.left_iter().rev().position(|it| it == tab) {
            return -CLOCK - from_middle(index + 1);
        }
        let index = self.right_iter().position(|it| it == tab);
        CLOCK + from_middle(index.unwrap_or_default())
    }

    /// The tabs at one side of the clock, or those that aren't in the hub.
    pub fn at(&self, side: Side) -> Vec<Tab> {
        match side {
            Side::Left => self.left.clone(),
            Side::Right => self.right.clone(),
            Side::Out => Tab::ALL.into_iter().filter(|tab| !self.has(*tab)).collect(),
        }
    }

    pub fn side_of(&self, tab: Tab) -> Side {
        if self.left.contains(&tab) {
            Side::Left
        } else if self.right.contains(&tab) {
            Side::Right
        } else {
            Side::Out
        }
    }

    /// Puts a tab in front of the one that is at the index now.
    pub fn put(&mut self, tab: Tab, side: Side, index: usize) {
        let was = self.at(side).iter().position(|it| *it == tab);
        self.left.retain(|it| *it != tab);
        self.right.retain(|it| *it != tab);
        let index = index - usize::from(was.is_some_and(|was| was < index));
        let there = match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
            Side::Out => return,
        };
        there.insert(index.min(there.len()), tab);
    }

    pub fn remove(&mut self, tab: Tab) {
        self.put(tab, Side::Out, 0);
    }

    /// Puts a tab one step on or back, through both sides as if they were one line. The last step
    /// takes it out of the hub.
    pub fn shift(&mut self, tab: Tab, on: bool) {
        let side = self.side_of(tab);
        let index = self.at(side).iter().position(|it| *it == tab);
        let index = index.unwrap_or_default();
        match (side, on) {
            (Side::Left, true) if index + 1 == self.left.len() => self.put(tab, Side::Right, 0),
            (Side::Right, true) if index + 1 == self.right.len() => self.put(tab, Side::Out, 0),
            (Side::Left | Side::Right, true) => self.put(tab, side, index + 2),
            (Side::Left, false) if index == 0 => {}
            (Side::Right, false) if index == 0 => self.put(tab, Side::Left, usize::MAX),
            (Side::Left | Side::Right, false) => self.put(tab, side, index - 1),
            (Side::Out, false) => self.put(tab, Side::Right, usize::MAX),
            (Side::Out, true) => {}
        }
    }

    /// Whether this tab is to the right of the other one.
    pub fn is_after(&self, tab: Tab, other: Tab) -> bool {
        self.place(tab) > self.place(other)
    }

    /// The tab beside this one.
    pub fn beside(&self, tab: Tab, to_right: bool) -> Tab {
        let tabs = self.tabs();
        let at = tabs.iter().position(|it| *it == tab).unwrap_or_default();
        let next = if to_right {
            at + 1
        } else {
            at.saturating_sub(1)
        };
        tabs.get(next).copied().unwrap_or(tab)
    }
}
