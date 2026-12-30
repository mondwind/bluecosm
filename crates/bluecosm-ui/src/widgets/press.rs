//! Something to press that answers. Its colours fade when the pointer comes, it gives a little under a press
//! and springs back. It can also be dragged to other windows; `drops` does the dragging.
//!
//! What the pointer does stays in here, so moving it sends no messages, and nothing is drawn at rest.

use std::time::{Duration, Instant};

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme, Transformation, Vector,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse, overlay,
        renderer::{Quad, Style},
        widget::{Operation, Tree, tree},
    },
    border, touch, window,
};

use crate::kit::{Colors, Icon};
use crate::motion::{Motion, Pull, Spring};
use crate::widgets::live::{Beat, Link};
use crate::widgets::switch::between;

/// How far the pointer moves before it drags
const FAR: f32 = 5.0;
/// How long the colours take, in milliseconds. The same as in the tiles.
const FADE: u64 = 150;
/// How long an icon takes to move
const MOVE: u64 = 280;
/// How many points it gets narrower under a press, and the most of its size that this may be
const GIVES: f32 = 5.0;
const MOST: f32 = 0.08;
/// A quick click is seen for this long
const SEEN: Duration = Duration::from_millis(90);
const DOWN: Pull = Pull::firm(0.16);
/// It comes back a little too far, like something soft
const UP: Pull = Pull {
    time: 0.32,
    hold: 0.6,
};

pub struct Press<'a, M> {
    content: Element<'a, M>,
    press: Option<M>,
    drag: Option<M>,
    radius: f32,
    /// What lies behind it, usually and under the pointer
    back: (Color, Color),
    /// The colour of its words, if they have none of their own
    ink: Option<(Color, Color)>,
    line: Option<Color>,
    size: f32,
    /// It pops up when it is new, and again when this changes.
    pops: Option<u32>,
    link: Link,
}

impl<'a, M: 'a> Press<'a, M> {
    /// Without a message it can't be pressed.
    pub fn new(content: impl Into<Element<'a, M>>, press: impl Into<Option<M>>) -> Self {
        Self {
            content: content.into(),
            press: press.into(),
            drag: None,
            radius: 0.0,
            back: (Color::TRANSPARENT, Color::TRANSPARENT),
            ink: None,
            line: None,
            size: 1.0,
            pops: None,
            link: Link::default(),
        }
    }

    /// A round button with a symbol, which moves in a way that fits what it shows
    pub fn round(
        kit: Colors,
        icon: Icon,
        ink: (Color, Color),
        (size, symbol): (f32, f32),
        press: Option<M>,
    ) -> Self {
        let link = Link::default();
        let icon = kit.glyph(icon, ink, symbol, &link);
        let content = iced::widget::container(icon).center(size);
        let back = Self::new(content, press).back(size / 2.0, Color::TRANSPARENT);
        back.lit(kit.hover_color()).with(link)
    }

    /// What lies behind it, which has these corners
    pub fn back(mut self, radius: f32, color: Color) -> Self {
        self.radius = radius;
        self.back = (color, color);
        self
    }

    /// What lies behind it under the pointer
    pub fn lit(mut self, color: Color) -> Self {
        self.back.1 = color;
        self
    }

    /// The colour of its words, usually and under the pointer
    pub fn ink(mut self, usual: Color, lit: Color) -> Self {
        self.ink = Some((usual, lit));
        self
    }

    /// A line around it, if it is the one in use
    pub fn line(mut self, line: Option<Color>) -> Self {
        self.line = line;
        self
    }

    pub fn drag(mut self, drag: M) -> Self {
        self.drag = Some(drag);
        self
    }

    /// Shows it larger or smaller than it is. It gets there with a spring.
    pub fn sized(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    pub fn pops(mut self, key: u32) -> Self {
        self.pops = Some(key);
        self
    }

    /// Tells what is inside how far the pointer shows.
    pub fn with(mut self, link: Link) -> Self {
        self.link = link;
        self
    }
}

/// A colour on its way to another one
struct Shade {
    from: Color,
    to: Color,
    way: Motion,
}

impl Shade {
    fn new(color: Color) -> Self {
        Self {
            from: color,
            to: color,
            way: Motion::new(1.0, FADE),
        }
    }

    fn go(&mut self, to: Color, now: Instant) {
        if to != self.to {
            self.from = self.at(now);
            self.to = to;
            self.way.restart(0.0, 1.0, now);
        }
    }

    fn at(&self, now: Instant) -> Color {
        // Something clear has no colour, so it takes the one of the other
        let clear = |color: Color, other: Color| match color.a {
            0.0 => Color { a: 0.0, ..other },
            _ => color,
        };
        let from = clear(self.from, self.to);
        between(from, clear(self.to, from), self.way.at(now))
    }
}

struct State {
    now: Instant,
    is_lit: bool,
    pressed: Option<Point>,
    /// Until when a press shows even if it is over
    seen: Instant,
    back: Shade,
    ink: Shade,
    line: Shade,
    light: Motion,
    moved: Motion,
    /// How far it is pressed down, and how large it is
    down: Spring,
    size: Spring,
    pops: Option<u32>,
}

impl State {
    fn is_moving(&self, now: Instant) -> bool {
        let fades = [self.back.way, self.ink.way, self.line.way];
        let motions = [self.light, self.moved].into_iter().chain(fades);
        motions.into_iter().any(|motion| motion.is_moving(now))
            || self.down.is_moving(now)
            || self.size.is_moving(now)
            || now < self.seen
    }
}

impl<M> Press<'_, M> {
    fn colors(&self, is_lit: bool) -> [Color; 3] {
        let ink = self.ink.unwrap_or_default();
        let pick = |(usual, lit): (Color, Color)| if is_lit { lit } else { usual };
        let line = self.line.unwrap_or(Color::TRANSPARENT);
        [pick(self.back), pick(ink), line]
    }

    fn follow(&self, state: &mut State, now: Instant) {
        state.now = now;
        let lit = f32::from(u8::from(state.is_lit));
        state.light.go(lit, now);
        state.moved.go(lit, now);
        let [back, ink, line] = self.colors(state.is_lit);
        state.back.go(back, now);
        state.ink.go(ink, now);
        state.line.go(line, now);
        if state.pressed.is_some() || now < state.seen {
            state.down.pull_to(1.0, DOWN, now);
        } else {
            state.down.pull_to(0.0, UP, now);
        }
        if state.pops != self.pops {
            state.pops = self.pops;
            state.size.jump(0.6);
        }
        state.size.go(self.size, now);
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Press<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        let now = Instant::now();
        let [back, ink, line] = self.colors(false);
        let size = if self.pops.is_some() { 0.3 } else { self.size };
        tree::State::new(State {
            now,
            is_lit: false,
            pressed: None,
            seen: now,
            back: Shade::new(back),
            ink: Shade::new(ink),
            line: Shade::new(line),
            light: Motion::new(0.0, FADE),
            moved: Motion::new(0.0, MOVE),
            down: Spring::new(0.0, DOWN),
            size: Spring::new(size, UP),
            pops: self.pops,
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
        for layout in layout.children() {
            let content = self.content.as_widget_mut();
            content.operate(&mut tree.children[0], layout, renderer, operation);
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
        for layout in layout.children() {
            let content = self.content.as_widget_mut();
            let tree = &mut tree.children[0];
            content.update(
                tree, event, layout, cursor, renderer, clipboard, shell, viewport,
            );
        }
        let is_captured = shell.is_event_captured();
        let state = tree.state.downcast_mut::<State>();
        let is_over = cursor.is_over(layout.bounds());
        let was_pressed = state.pressed.is_some();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.is_lit = is_over && self.press.is_some();
                self.follow(state, *now);
                if state.is_moving(*now) {
                    shell.request_redraw();
                }
                return;
            }
            _ if self.press.is_none() => {
                state.pressed = None;
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
                if is_over && !is_captured =>
            {
                state.pressed = cursor.position();
                shell.capture_event();
            }
            Event::Touch(touch::Event::FingerPressed { .. }) if is_over && !is_captured => {
                state.pressed = cursor.position();
                // The row that it is in may want to scroll
                if self.drag.is_none() {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                let to = cursor.land().position();
                if let Some((from, to)) = state.pressed.zip(to)
                    && let Some(drag) = &self.drag
                    && from.distance(to) > FAR
                {
                    state.pressed = None;
                    let way = to - from;
                    // A finger that goes to the side scrolls
                    if matches!(event, Event::Mouse(_)) || way.y.abs() > way.x.abs() {
                        shell.publish(drag.clone());
                    }
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if state.pressed.take().is_some()
                    && is_over
                    && let Some(press) = &self.press
                {
                    shell.publish(press.clone());
                    shell.capture_event();
                }
            }
            // While something is dragged, nobody tells when it is let go
            Event::Mouse(mouse::Event::CursorLeft) if self.drag.is_some() => {
                state.pressed = None;
            }
            Event::Touch(touch::Event::FingerLost { .. }) => state.pressed = None,
            _ => {}
        }
        let is_pressed = state.pressed.is_some();
        if is_pressed && !was_pressed {
            state.seen = Instant::now() + SEEN;
        }
        let is_input = matches!(event, Event::Mouse(_) | Event::Touch(_));
        if is_input && (state.is_lit != is_over || is_pressed != was_pressed) {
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
        let now = state.now;
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        self.link.set(Beat {
            light: state.light.at(now),
            moved: state.moved.at(now),
            swing: None,
        });
        let style = Style {
            text_color: match self.ink {
                Some(_) => state.ink.at(now),
                None => style.text_color,
            },
        };
        let back = |color: Color, width: f32| Quad {
            bounds,
            border: border::rounded(self.radius).color(color).width(width),
            ..Quad::default()
        };
        let draw = |renderer: &mut Renderer| {
            let fill = state.back.at(now);
            if fill.a > 0.0 {
                renderer.fill_quad(back(Color::TRANSPARENT, 0.0), fill);
            }
            for layout in layout.children() {
                let content = self.content.as_widget();
                let tree = &tree.children[0];
                content.draw(tree, renderer, theme, &style, layout, cursor, &visible);
            }
            let line = state.line.at(now);
            if line.a > 0.0 {
                renderer.with_layer(visible, |renderer| {
                    renderer.fill_quad(back(line, 1.5), Color::TRANSPARENT);
                });
            }
        };
        let gives = (GIVES / bounds.width.max(1.0)).min(MOST);
        let size = state.size.at(now) * (1.0 - gives * state.down.at(now));
        if size < 0.01 {
            return;
        }
        if (size - 1.0).abs() < 1e-3 {
            draw(renderer);
        } else {
            renderer.with_transformation(around(bounds.center(), size), draw);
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
        if self.press.is_some() && cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::None
        }
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, M, Theme, Renderer>> {
        let layout = layout.children().next()?;
        let content = self.content.as_widget_mut();
        content.overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// Makes something larger or smaller without moving its middle.
fn around(middle: Point, size: f32) -> Transformation {
    let rest = 1.0 - size;
    Transformation::translate(middle.x * rest, middle.y * rest) * Transformation::scale(size)
}

impl<'a, M: Clone + 'a> From<Press<'a, M>> for Element<'a, M> {
    fn from(press: Press<'a, M>) -> Self {
        Element::new(press)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_stays_where_it_is() {
        let smaller = around(Point::new(100.0, 40.0), 0.9);
        let middle = Point::new(100.0, 40.0) * smaller;
        assert!(middle.distance(Point::new(100.0, 40.0)) < 1e-3);
        let corner = Point::new(0.0, 0.0) * smaller;
        assert!(corner.distance(Point::new(10.0, 4.0)) < 1e-3);
    }

    #[test]
    fn something_clear_fades_in_with_its_own_colour() {
        let now = Instant::now();
        let mut shade = Shade::new(Color::TRANSPARENT);
        shade.go(Color::WHITE, now);
        let half = shade.at(now + Duration::from_millis(FADE / 3));
        assert!(half.a > 0.0 && half.a < 1.0);
        assert_eq!((half.r, half.g, half.b), (1.0, 1.0, 1.0));
        assert_eq!(shade.at(now + Duration::from_millis(FADE)), Color::WHITE);
    }
}
