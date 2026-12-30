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

use crate::{
    kit::{Colors, Icon, IconExt},
    motion::{Pull, Spring, mix},
    widgets::{islands, switch::between},
};

use bluecosm_core::desktop::hub_config::TAB;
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

pub use bluecosm_core::desktop::hub_config::{Bell, First, HubSize, Keep, Setup, Side, Tab};

/// Iced size helper for [`HubSize`].
pub trait HubSizeExt {
    fn size(self) -> Size;
}

impl HubSizeExt for HubSize {
    fn size(self) -> Size {
        let (w, h) = self.dimensions();
        Size::new(w, h)
    }
}

/// Iced helpers for [`Setup`].
pub trait SetupExt {
    fn room(&self) -> Size;
}

impl SetupExt for Setup {
    /// The room for what is in a tab.
    fn room(&self) -> Size {
        let (side, top, bottom) = self.size.insets();
        Size::new(
            self.width() - 2.0 * side,
            self.height() - islands::HEIGHT - top - bottom,
        )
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
        let tabs = self.setup.left_iter().chain(self.setup.right_iter());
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
    use bluecosm_core::desktop::hub_config::{BESIDE, CLOCK};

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
