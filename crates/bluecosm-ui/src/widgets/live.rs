//! Buttons that answer to the pointer: their background fades in, and their icon gets brighter and moves a
//! little, in a way that fits what it shows. An icon that changes fades into the new one.
//!
//! What the pointer does stays in here, so moving it sends no messages, and nothing is drawn at rest.

use crate::kit::IconExt as _;
use std::{cell::Cell, f32::consts::PI, rc::Rc, time::Instant};

use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Style},
        svg::{Renderer as _, Svg},
        widget::{Operation, Tree, tree},
    },
    border, touch, window,
};

use crate::kit::{Colors, Icon};
use crate::motion::{Motion, mix};

/// How long the pointer takes to show, in milliseconds. The same as in the tiles.
const FADE: u64 = 150;
const MOVE: u64 = 280;
const SWING: u64 = 700;

/// What a button tells the icon in it
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Beat {
    /// How bright it is, and how far it has moved
    pub light: f32,
    pub moved: f32,
    /// Where a swing is, which starts again each time the pointer comes. None at rest.
    pub swing: Option<f32>,
}

/// Connects the icon to the button that it is in
#[derive(Debug, Clone, Default)]
pub struct Link(Rc<Cell<Beat>>);

impl Link {
    pub(crate) fn set(&self, beat: Beat) {
        self.0.set(beat);
    }

    /// How far the pointer shows, from 0 to 1
    #[allow(dead_code)]
    pub fn light(&self) -> f32 {
        self.0.get().light
    }
}

/// How an icon moves under the pointer
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    Still,
    /// Turns by this many degrees, and stays there
    Turn(f32),
    /// Goes this far, in points
    Go(f32, f32),
    /// Swings by this many degrees, and comes to rest
    Swing(f32),
}

impl Way {
    fn of(icon: Icon) -> Self {
        match icon {
            // It has six teeth, so it looks the same after this
            Icon::Settings => Self::Turn(60.0),
            Icon::Restart => Self::Turn(-60.0),
            Icon::Close | Icon::Plus => Self::Turn(90.0),
            Icon::Brightness => Self::Turn(45.0),
            Icon::Dark => Self::Turn(-15.0),
            Icon::Bell | Icon::DoNotDisturb => Self::Swing(14.0),
            Icon::Bin | Icon::Coffee => Self::Swing(8.0),
            Icon::Back | Icon::ChevronLeft | Icon::Previous | Icon::Undo => Self::Go(-2.0, 0.0),
            Icon::ChevronRight | Icon::Next | Icon::LogOut => Self::Go(2.0, 0.0),
            Icon::Elsewhere => Self::Go(1.0, -1.0),
            _ => Self::Still,
        }
    }

    /// Its turn in degrees, and how far it is from its place
    fn at(self, beat: Beat) -> (f32, Vector) {
        match self {
            Self::Still => (0.0, Vector::ZERO),
            Self::Turn(degrees) => (degrees * beat.moved, Vector::ZERO),
            Self::Go(x, y) => (0.0, Vector::new(x, y) * beat.moved),
            Self::Swing(degrees) => {
                let turn = beat.swing.map_or(0.0, |time| {
                    degrees * (time * 5.0 * PI).sin() * (1.0 - time).powi(2)
                });
                (turn, Vector::ZERO)
            }
        }
    }
}

/// An icon in a button
struct Glyph {
    icon: Icon,
    ink: Color,
    /// Under the pointer
    lit: Color,
    size: f32,
    link: Link,
}

struct GlyphState {
    icon: Icon,
    before: Icon,
    change: Motion,
    now: Instant,
}

impl<M> Widget<M, Theme, Renderer> for Glyph {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<GlyphState>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(GlyphState {
            icon: self.icon,
            before: self.icon,
            change: Motion::new(1.0, FADE),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size, self.size)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let Event::Window(window::Event::RedrawRequested(now)) = event else {
            return;
        };
        let state = tree.state.downcast_mut::<GlyphState>();
        state.now = *now;
        if state.icon != self.icon {
            state.before = state.icon;
            state.icon = self.icon;
            state.change.restart(0.0, 1.0, *now);
        }
        if state.change.is_moving(*now) {
            shell.request_redraw();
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
        let state = tree.state.downcast_ref::<GlyphState>();
        let beat = self.link.0.get();
        let mut draw = |icon: Icon, color: Color, part: f32| {
            // The colour of a picture has no transparency of its own
            let opacity = color.a * part;
            if opacity <= 0.0 {
                return;
            }
            let (turn, away) = Way::of(icon).at(beat);
            let picture = Svg::new(icon.turned(turn))
                .color(Color { a: 1.0, ..color })
                .opacity(opacity);
            renderer.draw_svg(picture, layout.bounds() + away, *viewport);
        };
        let shown = if state.icon == self.icon {
            state.change.at(state.now)
        } else {
            // Until the next frame, which starts the change
            0.0
        };
        let before = if state.icon == self.icon {
            state.before
        } else {
            state.icon
        };
        // Pictures of the same icon lie on each other, so no other colour has to be made on the way
        for (icon, part) in [(before, 1.0 - shown), (self.icon, shown)] {
            if self.ink == self.lit {
                draw(icon, self.ink, part);
            } else {
                draw(icon, self.ink, part * (1.0 - beat.light));
                draw(icon, self.lit, part * beat.light);
            }
        }
    }
}

/// What lies behind a button
#[derive(Debug, Clone, Copy)]
pub(crate) struct Fill {
    /// While what belongs to it is on, or open
    pub on: Option<Color>,
    pub hover: Color,
    pub pressed: Color,
    pub radius: f32,
}

/// A button with its background, and what it tells the icon inside
struct Live<'a, M> {
    content: Element<'a, M>,
    fill: Fill,
    link: Link,
}

struct State {
    is_pointed: bool,
    is_pressed: bool,
    light: Motion,
    moved: Motion,
    swing: Motion,
    on: Motion,
    /// The colour it had when it was on last, for its way out
    on_color: Color,
    now: Instant,
}

impl State {
    fn is_moving(&self, now: Instant) -> bool {
        let motions = [self.light, self.moved, self.swing, self.on];
        motions.iter().any(|motion| motion.is_moving(now))
    }

    fn beat(&self) -> Beat {
        let is_swinging = self.is_pointed && self.swing.is_moving(self.now);
        Beat {
            light: self.light.at(self.now),
            moved: self.moved.at(self.now),
            swing: is_swinging.then(|| self.swing.at(self.now)),
        }
    }
}

fn share(is: bool) -> f32 {
    f32::from(u8::from(is))
}

impl<M> Widget<M, Theme, Renderer> for Live<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            is_pointed: false,
            is_pressed: false,
            light: Motion::new(0.0, FADE),
            moved: Motion::new(0.0, MOVE),
            swing: Motion::new(0.0, SWING),
            on: Motion::new(share(self.fill.on.is_some()), FADE),
            on_color: self.fill.on.unwrap_or(Color::TRANSPARENT),
            now: Instant::now(),
        })
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.content.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let content = self.content.as_widget_mut();
        let content = content.layout(&mut tree.children[0], renderer, limits);
        layout::Node::with_children(content.size(), vec![content])
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        if let Some(content) = layout.children().next() {
            let tree = &mut tree.children[0];
            let widget = self.content.as_widget_mut();
            widget.operate(tree, content, renderer, operation);
        }
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Some(content) = layout.children().next() {
            self.content.as_widget_mut().update(
                &mut tree.children[0],
                event,
                content,
                cursor,
                renderer,
                clipboard,
                shell,
                viewport,
            );
        }
        let state = tree.state.downcast_mut::<State>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            state.now = *now;
            state.light.go(share(state.is_pointed), *now);
            state.moved.go(share(state.is_pointed), *now);
            state.on.go(share(self.fill.on.is_some()), *now);
            if let Some(color) = self.fill.on {
                state.on_color = color;
            }
            if state.is_moving(*now) {
                shell.request_redraw();
            }
            return;
        }
        let is_over = cursor.is_over(layout.bounds());
        let is_pressed = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => is_over,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                false
            }
            _ => state.is_pressed,
        };
        // A finger points at nothing once it is lifted
        let is_pointed = is_over && !matches!(event, Event::Touch(_));
        if is_pointed && !state.is_pointed {
            state.swing.restart(0.0, 1.0, Instant::now());
        }
        if (is_pointed, is_pressed) != (state.is_pointed, state.is_pressed) {
            (state.is_pointed, state.is_pressed) = (is_pointed, is_pressed);
            shell.request_redraw();
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let beat = state.beat();
        let on = state.on.at(state.now);
        let mut fill = |color: Color, part: f32| {
            if color.a * part > 0.0 {
                let quad = Quad {
                    bounds: layout.bounds(),
                    border: border::rounded(self.fill.radius),
                    ..Quad::default()
                };
                renderer.fill_quad(quad, color.scale_alpha(part));
            }
        };
        if state.is_pressed && state.is_pointed {
            fill(self.fill.pressed, mix(1.0, 0.0, on));
        } else {
            fill(self.fill.hover, beat.light * (1.0 - on));
        }
        fill(self.fill.on.unwrap_or(state.on_color), on);
        self.link.set(beat);
        if let Some(content) = layout.children().next() {
            self.content.as_widget().draw(
                &tree.children[0],
                renderer,
                theme,
                style,
                content,
                cursor,
                viewport,
            );
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        let Some(content) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        let tree = &tree.children[0];
        let widget = self.content.as_widget();
        widget.mouse_interaction(tree, content, cursor, viewport, renderer)
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let content = layout.children().next()?;
        let tree = &mut tree.children[0];
        let widget = self.content.as_widget_mut();
        widget.overlay(tree, content, renderer, viewport, translation)
    }
}

impl Colors {
    /// An icon that follows the button it is in. Under the pointer it has the colour `lit`.
    pub(crate) fn glyph<'a, M: 'a>(
        self,
        icon: Icon,
        (ink, lit): (Color, Color),
        size: f32,
        link: &Link,
    ) -> Element<'a, M> {
        Element::new(Glyph {
            icon,
            ink,
            lit,
            size,
            link: link.clone(),
        })
    }

    /// A button without a background of its own, which gets one that fades in
    pub(crate) fn live<'a, M: 'a>(
        self,
        button: impl Into<Element<'a, M>>,
        radius: f32,
        on: Option<Color>,
        link: Link,
    ) -> Element<'a, M> {
        let fill = Fill {
            on,
            hover: self.hover,
            pressed: self.line,
            radius,
        };
        Element::new(Live {
            content: button.into(),
            fill,
            link,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_rest_where_they_belong() {
        let all = [
            Icon::Settings,
            Icon::Bell,
            Icon::Bin,
            Icon::ChevronRight,
            Icon::Wifi,
        ];
        for icon in all {
            let (turn, away) = Way::of(icon).at(Beat::default());
            assert_eq!((turn, away), (0.0, Vector::ZERO), "{icon:?}");
        }
        let at = |swing| Beat {
            light: 1.0,
            moved: 1.0,
            swing,
        };
        let (turn, _) = Way::of(Icon::Bell).at(at(Some(0.1)));
        assert!(turn > 5.0);
        // The pointer can stay, but the bell doesn't swing for ever
        assert_eq!(Way::of(Icon::Bell).at(at(None)).0, 0.0);
        assert_eq!(Way::of(Icon::Settings).at(at(None)).0, 60.0);
    }
}
