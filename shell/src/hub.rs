//! The hub in the middle of the panel: which tabs it has, and the row that they are in, on both sides
//! of the clock.
//!
//! Pointing at a tab opens it, except while the pointer is on its way down to what is below. The row
//! finds that out by itself, so moving the pointer sends no messages.

use std::time::{Duration, Instant};

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::{Quad, Style},
        svg::{self, Renderer as _, Svg},
        widget::{Tree, tree},
    },
    border, touch, window,
};
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};

use crate::{
    islands,
    kit::{Colors, Icon},
    motion::{Pull, Spring, mix},
    switch::between,
    weather::Place,
};

/// From the middle to the first tab, and between two tabs
const CLOCK: f32 = 80.0;
const TAB: f32 = 36.0;
/// Beside the last tab, at both ends of the row
const REST: f32 = 12.0;
/// From the row to the side of the hub, at least
const BESIDE: f32 = 4.0;
/// Behind the symbol of the tab that is open, and behind the clock
const PILL: Size = Size::new(36.0, 28.0);
const CLOCK_PILL: f32 = 128.0;
const ICON: f32 = 16.0;
/// How the pill goes to another tab
const SLIDE: Pull = Pull {
    time: 0.38,
    hold: 0.85,
};
/// How long the pointer is on a tab before that opens, and how long if it is on its way down
const SOON: Duration = Duration::from_millis(90);
const LATER: Duration = Duration::from_millis(350);
/// The same for the clock, which is in the way between the two sides
const PASSES: Duration = Duration::from_millis(220);
/// How far the pointer moves before its direction counts
const STEP: f32 = 6.0;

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
        /// Between the two knocks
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
    fn size(self) -> Size {
        match self {
            Self::Small => Size::new(480.0, 212.0),
            Self::Medium => Size::new(540.0, 228.0),
            Self::Large => Size::new(640.0, 244.0),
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

    fn left(&self) -> impl DoubleEndedIterator<Item = Tab> {
        self.left.iter().copied()
    }

    fn right(&self) -> impl DoubleEndedIterator<Item = Tab> {
        self.right.iter().copied()
    }

    /// All tabs in the order that they stand in
    pub fn tabs(&self) -> Vec<Tab> {
        let clock = [Tab::Calendar].into_iter();
        self.left().chain(clock).chain(self.right()).collect()
    }

    pub fn has(&self, tab: Tab) -> bool {
        self.tabs().contains(&tab)
    }

    /// How wide the row is, with the clock in its middle
    pub fn row_width(&self) -> f32 {
        // On the right, there are also the settings
        let most = self.left().count().max(self.right().count() + 1);
        2.0 * (CLOCK + REST + TAB * most as f32)
    }

    pub fn width(&self) -> f32 {
        self.size.size().width.max(self.row_width() + 2.0 * BESIDE)
    }

    pub fn height(&self) -> f32 {
        self.size.size().height
    }

    /// The room for what is in a tab
    pub fn room(&self) -> Size {
        let (side, top, bottom) = self.size.insets();
        Size::new(
            self.width() - 2.0 * side,
            self.height() - islands::HEIGHT - top - bottom,
        )
    }

    /// Where a tab starts, from the middle
    fn place(&self, tab: Tab) -> f32 {
        let from_middle = |index: usize| TAB * index as f32;
        if tab == Tab::Calendar {
            return -TAB / 2.0;
        }
        if let Some(index) = self.left().rev().position(|it| it == tab) {
            return -CLOCK - from_middle(index + 1);
        }
        let index = self.right().position(|it| it == tab);
        CLOCK + from_middle(index.unwrap_or_default())
    }

    /// The tabs at one side of the clock, or those that aren't in the hub
    pub fn at(&self, side: Side) -> Vec<Tab> {
        match side {
            Side::Left => self.left.clone(),
            Side::Right => self.right.clone(),
            Side::Out => {
                let spare = Tab::ALL.into_iter();
                spare.filter(|tab| !self.has(*tab)).collect()
            }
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
        // Everything after it has moved up by one
        let index = index - usize::from(was.is_some_and(|was| was < index));
        let there = match side {
            Side::Left => &mut self.left,
            Side::Right => &mut self.right,
            Side::Out => return,
        };
        there.insert(index.min(there.len()), tab);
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

    /// Whether this tab is to the right of the other one
    pub fn is_after(&self, tab: Tab, other: Tab) -> bool {
        self.place(tab) > self.place(other)
    }

    /// The tab beside this one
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

/// What the pointer is on
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Spot {
    Tab(Tab),
    Settings,
}

impl Spot {
    pub fn name(self) -> &'static str {
        match self {
            Self::Tab(tab) => tab.name(),
            Self::Settings => "Settings",
        }
    }

    fn icon(self) -> Icon {
        match self {
            Self::Tab(tab) => tab.icon(),
            Self::Settings => Icon::Settings,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    Point(Option<Spot>),
    Open(Spot),
}

/// The row of tabs, as wide as the hub. The clock belongs to it but is drawn elsewhere, so here it only
/// has its pill.
pub struct Tabs<'a, M> {
    pub kit: Colors,
    pub setup: &'a Setup,
    pub tab: Tab,
    /// Whether the row and what is below it are one box
    pub is_whole: bool,
    /// How far the hub is open
    pub open: f32,
    pub on: fn(Action) -> M,
}

const CLOCK_SPOT: Spot = Spot::Tab(Tab::Calendar);

struct State {
    pill: Spring,
    /// How wide the pill is
    wide: Spring,
    now: Instant,
    pointed: Option<Spot>,
    pressed: Option<Spot>,
    /// When the tab under the pointer opens
    opens: Option<Instant>,
    /// Where the pointer was a few steps ago
    trail: Option<Point>,
}

/// Whether a pointer that went from one place to the other is on its way out of the row, to something
/// below it. `reach` is how far down the row ends.
fn goes_down(from: Point, to: Point, reach: f32, width: f32) -> bool {
    let (across, down) = (to.x - from.x, to.y - from.y);
    // Nobody moves quite straight to the side
    if down <= 0.0 || down < across.abs() * 0.12 {
        return false;
    }
    let lands = to.x + across / down * (reach - to.y).max(0.0);
    (0.0..=width).contains(&lands)
}

impl<M> Tabs<'_, M> {
    fn spots(&self) -> impl Iterator<Item = (Spot, f32)> {
        let tabs = self.setup.left().chain(self.setup.right());
        let tabs = tabs.map(|tab| (Spot::Tab(tab), self.setup.place(tab)));
        // In one box they are in its corner
        let end = if self.is_whole {
            self.setup.width()
        } else {
            self.setup.row_width()
        };
        let settings = end / 2.0 - TAB - 8.0;
        tabs.chain([(Spot::Settings, settings)])
    }

    /// Where everything goes. The tabs come out of the clock while the hub opens.
    fn area(&self, bounds: Rectangle, x: f32) -> Rectangle {
        Rectangle {
            x: bounds.center_x() + x * mix(0.55, 1.0, self.open),
            width: TAB,
            ..bounds
        }
    }

    fn spot_at(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Spot> {
        let clock = Rectangle {
            x: bounds.center_x() - CLOCK_PILL / 2.0,
            width: CLOCK_PILL,
            ..bounds
        };
        let mut spots = self.spots();
        let found = spots.find(|(_, x)| cursor.is_over(self.area(bounds, *x)));
        let clock = cursor.is_over(clock).then_some(Spot::Tab(Tab::Calendar));
        found.map(|(spot, _)| spot).or(clock)
    }

    /// How wide the pill is behind the open tab
    fn pill(&self) -> f32 {
        if self.tab == Tab::Calendar {
            CLOCK_PILL
        } else {
            PILL.width
        }
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Tabs<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            pill: Spring::new(self.setup.place(self.tab), SLIDE),
            wide: Spring::new(self.pill(), SLIDE),
            now: Instant::now(),
            // A pointer on the clock has only opened the hub so far
            pointed: Some(CLOCK_SPOT),
            pressed: None,
            opens: None,
            trail: None,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(islands::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, islands::HEIGHT)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let spot = self.spot_at(bounds, cursor);
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                state.pill.go(self.setup.place(self.tab), *now);
                state.wide.go(self.pill(), *now);
                if state.pill.is_moving(*now) || state.wide.is_moving(*now) {
                    shell.request_redraw();
                }
                // The tabs came to the pointer while the hub opened
                if self.open > 0.95 && spot.is_some() && state.pointed != spot {
                    self.point(state, spot, *now + SOON, shell);
                }
                if let Some(opens) = state.opens {
                    if opens > *now {
                        shell.request_redraw_at(opens);
                    } else {
                        state.opens = None;
                        if let Some(Spot::Tab(tab)) = state.pointed.filter(|_| spot.is_some()) {
                            shell.publish((self.on)(Action::Open(Spot::Tab(tab))));
                        }
                    }
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                // A click on the clock is heard there
                if spot.is_some_and(|spot| spot != CLOCK_SPOT) =>
            {
                state.pressed = spot;
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                let pressed = state.pressed.take();
                if let Some(spot) = pressed.filter(|pressed| spot == Some(*pressed)) {
                    state.opens = None;
                    shell.publish((self.on)(Action::Open(spot)));
                    shell.capture_event();
                }
            }
            _ => {}
        }
        if matches!(event, Event::Touch(_)) {
            return;
        }
        let now = Instant::now();
        let at = cursor.position();
        let is_down = state.trail.zip(at).is_some_and(|(from, to)| {
            let (from, to) = (
                from - (bounds.position() - Point::ORIGIN),
                to - (bounds.position() - Point::ORIGIN),
            );
            goes_down(from, to, bounds.height, bounds.width)
        });
        if state.pointed != spot {
            let soon = if spot == Some(CLOCK_SPOT) {
                PASSES
            } else {
                SOON
            };
            let opens = now + if is_down { LATER } else { soon };
            self.point(state, spot, opens, shell);
        } else if state.opens.is_some() && is_down {
            // It waits for as long as the pointer goes on
            state.opens = Some(now + LATER);
            shell.request_redraw();
        }
        if at.is_none()
            || state
                .trail
                .zip(at)
                .is_none_or(|(from, to)| from.distance(to) > STEP)
        {
            state.trail = at;
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        let kit = self.kit;
        // At first the island is only as wide as the clock, and what it shows is still in their way
        let shows = ((self.open - 0.45) / 0.55).clamp(0.0, 1.0);
        let pill = state.pill.at(state.now);
        let area = self.area(bounds, pill);
        let wide = state.wide.at(state.now);
        let quad = Quad {
            bounds: Rectangle {
                x: area.center_x() - wide / 2.0,
                y: area.center_y() - PILL.height / 2.0,
                width: wide,
                height: PILL.height,
            },
            border: border::rounded(PILL.height / 2.0),
            snap: false,
            ..Quad::default()
        };
        renderer.fill_quad(quad, kit.tint_color().scale_alpha(shows));
        for (spot, x) in self.spots() {
            let area = self.area(bounds, x);
            let is_pointed = state.pointed == Some(spot);
            let ink = if is_pointed {
                kit.text()
            } else {
                kit.quiet_color()
            };
            // It takes the accent colour as the pill arrives
            let near = (1.0 - (x - pill).abs() / TAB).clamp(0.0, 1.0);
            let near = if spot == Spot::Settings { 0.0 } else { near };
            self.draw_icon(
                renderer,
                spot.icon(),
                between(ink, kit.accent_color(), near).scale_alpha(shows),
                area,
                visible,
            );
        }
    }

    fn mouse_interaction(
        &self,
        _: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        match self.spot_at(layout.bounds(), cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::None,
        }
    }
}

impl<M> Tabs<'_, M> {
    /// Takes note of what the pointer is on now. A tab opens after a moment.
    fn point(
        &self,
        state: &mut State,
        spot: Option<Spot>,
        opens: Instant,
        shell: &mut Shell<'_, M>,
    ) {
        state.pointed = spot;
        let turns = self.setup.turns_by_pointing;
        let is_other = |spot| spot != Spot::Settings && spot != Spot::Tab(self.tab);
        state.opens = spot.filter(|spot| turns && is_other(*spot)).map(|_| opens);
        shell.publish((self.on)(Action::Point(spot)));
        shell.request_redraw();
    }

    fn draw_icon(
        &self,
        renderer: &mut Renderer,
        icon: Icon,
        color: Color,
        area: Rectangle,
        visible: Rectangle,
    ) {
        let place = Rectangle {
            x: area.center_x() - ICON / 2.0,
            y: area.center_y() - ICON / 2.0,
            width: ICON,
            height: ICON,
        };
        // The colour of a picture has no transparency of its own
        let icon = Svg::new(svg::Handle::from_memory(icon.bytes()))
            .color(Color { a: 1.0, ..color })
            .opacity(color.a);
        renderer.draw_svg(icon, place, visible);
    }
}

impl<'a, M: Clone + 'a> From<Tabs<'a, M>> for Element<'a, M> {
    fn from(tabs: Tabs<'a, M>) -> Self {
        Element::new(tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_grows_only_for_many_tabs() {
        let mut setup = Setup::default();
        for size in HubSize::ALL {
            setup.size = size;
            assert_eq!(setup.width(), size.size().width);
        }
        setup.size = HubSize::Small;
        setup.left = vec![Tab::Music, Tab::Timer, Tab::Todo, Tab::Shelf, Tab::Weather];
        setup.right = vec![Tab::Music];
        setup.tidy();
        assert!(setup.right.is_empty(), "it is on the left already");
        assert_eq!(setup.width(), setup.row_width() + 2.0 * BESIDE);
        assert!(setup.width() > setup.size.size().width);
    }

    #[test]
    fn the_calendar_is_behind_the_clock() {
        let mut setup = Setup {
            left: vec![Tab::Timer],
            right: vec![Tab::Calendar, Tab::Todo],
            ..Setup::default()
        };
        setup.tidy();
        assert_eq!(setup.right, [Tab::Bluetooth, Tab::Todo], "from before");
        assert!(setup.has(Tab::Calendar));
        assert!(!setup.at(Side::Out).contains(&Tab::Calendar));
        assert_eq!(setup.beside(Tab::Timer, false), Tab::Timer);
        assert_eq!(setup.beside(Tab::Timer, true), Tab::Calendar);
        assert_eq!(setup.beside(Tab::Calendar, true), Tab::Bluetooth);
        assert!(setup.is_after(Tab::Bluetooth, Tab::Calendar));
        assert!(setup.is_after(Tab::Calendar, Tab::Timer));
    }

    #[test]
    fn steps_go_past_the_clock_and_out() {
        let mut setup = Setup {
            left: vec![Tab::Music, Tab::Timer],
            right: vec![Tab::Todo],
            ..Setup::default()
        };
        let mut step = |on| {
            setup.shift(Tab::Music, on);
            let side = setup.side_of(Tab::Music);
            let index = setup.at(side).iter().position(|it| *it == Tab::Music);
            (side, index.unwrap())
        };
        assert_eq!(step(false), (Side::Left, 0));
        assert_eq!(step(true), (Side::Left, 1));
        assert_eq!(step(true), (Side::Right, 0));
        assert_eq!(step(true), (Side::Right, 1));
        assert_eq!(step(true).0, Side::Out);
        assert_eq!(step(true).0, Side::Out);
        assert_eq!(step(false), (Side::Right, 1));
        assert_eq!(step(false), (Side::Right, 0));
        assert_eq!(step(false), (Side::Left, 1));
    }

    #[test]
    fn tabs_stand_beside_the_clock() {
        let setup = Setup {
            left: vec![Tab::Music, Tab::Timer],
            right: vec![Tab::Todo, Tab::Shelf],
            ..Setup::default()
        };
        assert_eq!(setup.place(Tab::Timer), -CLOCK - TAB);
        assert_eq!(setup.place(Tab::Music), -CLOCK - 2.0 * TAB);
        assert_eq!(setup.place(Tab::Todo), CLOCK);
        assert!(setup.is_after(Tab::Todo, Tab::Timer));
    }

    #[test]
    fn a_pointer_on_its_way_down_is_left_alone() {
        let goes_down = |to| goes_down(Point::new(520.0, 17.0), to, 34.0, 640.0);
        // From Calendar on the right to the month on the left
        assert!(goes_down(Point::new(513.0, 18.5)));
        assert!(goes_down(Point::new(520.0, 24.0)));
        assert!(!goes_down(Point::new(513.0, 17.0)), "to the side");
        assert!(!goes_down(Point::new(513.0, 17.4)), "almost to the side");
        assert!(!goes_down(Point::new(513.0, 12.0)), "up");
    }
}
