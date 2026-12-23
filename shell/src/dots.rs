//! The dotted line. As a slider it is a solid bar for what is on, and dots for the rest.
//! As a meter its dots swell with the level. As a mark it is solid or dotted, for on or off.

use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::{Tree, tree},
    },
    border, touch,
};

const HEIGHT: f32 = 32.0;
const BAR: f32 = 5.0;
/// While the pointer is on it
const BAR_ACTIVE: f32 = 8.0;
const DOT: f32 = 2.0;
/// From the middle of one dot to the middle of the next
const STEP: f32 = 6.0;
/// Between the end of the bar and the first dot
const GAP: f32 = 4.0;
/// The handle, which shows only while dragging
const HANDLE: Size = Size::new(3.0, 18.0);
/// Up to this many values, each gets a piece of the line of its own
const MOST_PIECES: u32 = 10;
/// Between two pieces
const PIECE_GAP: f32 = 6.0;
/// A dot of the meter where there is sound
const DOT_LOUD: f32 = 4.0;

pub struct Dots<'a, M> {
    value: u32,
    max: u32,
    bar: Color,
    dots: Color,
    handle: Color,
    on_change: Box<dyn Fn(u32) -> M + 'a>,
}

#[derive(Default)]
struct State {
    dragging: bool,
    hovered: bool,
    /// Parts of a scroll step, which touchpads send
    scrolled: f32,
}

impl<'a, M> Dots<'a, M> {
    pub fn new(
        value: u32,
        max: u32,
        bar: Color,
        dots: Color,
        handle: Color,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Self {
        Self {
            value: value.min(max),
            max: max.max(1),
            bar,
            dots,
            handle,
            on_change: Box::new(on_change),
        }
    }

    fn change(&mut self, value: u32, shell: &mut Shell<'_, M>) {
        if value != self.value {
            self.value = value;
            shell.publish((self.on_change)(value));
            shell.request_redraw();
        }
    }
}

/// The value at this distance from the start of the line
fn value_at(x: f32, width: f32, max: u32) -> u32 {
    let value = (x / width).clamp(0.0, 1.0) * max as f32;
    if max > MOST_PIECES {
        value.round() as u32
    } else if value < 0.25 {
        // The start of the first piece switches it off
        0
    } else {
        // Pressing a piece fills it
        value.ceil() as u32
    }
}

/// Draws a bar with round ends, or a dot, around the middle of the line.
fn pill(renderer: &mut Renderer, line: Rectangle, x: f32, size: Size, color: Color) {
    renderer.fill_quad(
        Quad {
            bounds: Rectangle {
                x: line.x + x,
                y: line.center_y() - size.height / 2.0,
                ..Rectangle::with_size(size)
            },
            border: border::rounded(size.width.min(size.height) / 2.0),
            snap: false,
            ..Quad::default()
        },
        color,
    );
}

/// Where the dots go. They count from the far end, so they stay put while the bar moves.
fn dots(bar: f32, width: f32) -> impl Iterator<Item = f32> {
    let first = if bar > 0.0 { bar + GAP } else { DOT / 2.0 };
    (0..)
        .map(move |index| width - DOT / 2.0 - index as f32 * STEP)
        .take_while(move |x| *x >= first)
}

impl<M> Widget<M, Theme, Renderer> for Dots<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, HEIGHT)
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
        let over = cursor.is_over(bounds);
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if over =>
            {
                state.dragging = true;
                shell.capture_event();
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. })
                if state.dragging =>
            {
                state.dragging = false;
                shell.request_redraw();
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. })
                if state.dragging => {}
            Event::Mouse(mouse::Event::WheelScrolled { delta }) if over => {
                state.scrolled += match delta {
                    mouse::ScrollDelta::Lines { y, .. } => *y,
                    mouse::ScrollDelta::Pixels { y, .. } => y / 20.0,
                };
                let steps = state.scrolled.trunc();
                state.scrolled -= steps;
                let step = (self.max / 20).max(1) as f32;
                let value = (self.value as f32 + steps * step).clamp(0.0, self.max as f32);
                self.change(value as u32, shell);
                shell.capture_event();
                return;
            }
            _ => {
                if state.hovered != over {
                    state.hovered = over;
                    shell.request_redraw();
                }
                return;
            }
        }
        if state.dragging
            && let Some(position) = cursor.land().position()
        {
            let value = value_at(position.x - bounds.x, bounds.width, self.max);
            self.change(value, shell);
            shell.capture_event();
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
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let height = if state.dragging || state.hovered {
            BAR_ACTIVE
        } else {
            BAR
        };
        if self.max <= MOST_PIECES {
            let gaps = PIECE_GAP * (self.max - 1) as f32;
            let width = (bounds.width - gaps) / self.max as f32;
            for piece in 0..self.max {
                let x = piece as f32 * (width + PIECE_GAP);
                if piece < self.value {
                    pill(renderer, bounds, x, Size::new(width, height), self.bar);
                } else {
                    for dot in dots(0.0, width) {
                        let x = x + dot - DOT / 2.0;
                        pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
                    }
                }
            }
            return;
        }
        let bar = if self.value == 0 {
            0.0
        } else {
            (bounds.width * self.value as f32 / self.max as f32).max(height)
        };
        for x in dots(bar, bounds.width) {
            let x = x - DOT / 2.0;
            pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
        }
        if bar > 0.0 {
            pill(renderer, bounds, 0.0, Size::new(bar, height), self.bar);
        }
        if state.dragging {
            let x = (bar - HANDLE.width / 2.0).clamp(0.0, bounds.width - HANDLE.width);
            pill(renderer, bounds, x, HANDLE, self.handle);
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        if tree.state.downcast_ref::<State>().dragging {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, M: 'a> From<Dots<'a, M>> for Element<'a, M> {
    fn from(dots: Dots<'a, M>) -> Self {
        Element::new(dots)
    }
}

/// A line of dots that swell from the start of the line up to the level, from 0 to 1.
pub struct Meter {
    pub level: f32,
    pub loud: Color,
    pub quiet: Color,
}

/// How far a dot has swollen, from 0 to 1. The last few before the level taper off.
fn swell(x: f32, width: f32, level: f32) -> f32 {
    const TAPER: f32 = 4.0 * STEP;
    ((level * (width + TAPER) - x) / TAPER).clamp(0.0, 1.0)
}

impl<M> Widget<M, Theme, Renderer> for Meter {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, HEIGHT)
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        for x in dots(0.0, bounds.width) {
            let swell = swell(x, bounds.width, self.level);
            let size = DOT + (DOT_LOUD - DOT) * swell;
            let color = if swell > 0.0 { self.loud } else { self.quiet };
            pill(
                renderer,
                bounds,
                x - size / 2.0,
                Size::new(size, size),
                color,
            );
        }
    }
}

impl<'a, M: 'a> From<Meter> for Element<'a, M> {
    fn from(meter: Meter) -> Self {
        Element::new(meter)
    }
}

/// A short line under a setting: solid when it is on, dotted when it is off.
pub struct Mark {
    pub width: Length,
    pub height: f32,
    pub on: bool,
    pub bar: Color,
    pub dots: Color,
}

/// Dots for a short line, with the same space left at both ends
fn centered_dots(width: f32) -> impl Iterator<Item = f32> {
    let steps = ((width - DOT) / STEP).floor().max(0.0);
    let start = (width - steps * STEP) / 2.0;
    (0..=steps as u32).map(move |index| start + index as f32 * STEP)
}

impl<M> Widget<M, Theme, Renderer> for Mark {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, Length::Fixed(self.height))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.width, self.height)
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let bounds = layout.bounds();
        if self.on {
            pill(renderer, bounds, 0.0, bounds.size(), self.bar);
            return;
        }
        for x in centered_dots(bounds.width) {
            let x = x - DOT / 2.0;
            pill(renderer, bounds, x, Size::new(DOT, DOT), self.dots);
        }
    }
}

impl<'a, M: 'a> From<Mark> for Element<'a, M> {
    fn from(mark: Mark) -> Self {
        Element::new(mark)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_value_under_the_pointer() {
        assert_eq!(value_at(-5.0, 200.0, 100), 0);
        assert_eq!(value_at(100.0, 200.0, 100), 50);
    }

    #[test]
    fn pressing_a_piece_fills_it() {
        assert_eq!(value_at(5.0, 300.0, 3), 0);
        assert_eq!(value_at(50.0, 300.0, 3), 1);
        assert_eq!(value_at(120.0, 300.0, 3), 2);
        assert_eq!(value_at(210.0, 300.0, 3), 3);
        assert_eq!(value_at(400.0, 300.0, 3), 3);
    }

    #[test]
    fn dots_swell_up_to_the_level() {
        assert_eq!(swell(1.0, 200.0, 0.0), 0.0);
        assert_eq!(swell(199.0, 200.0, 1.0), 1.0);
        assert_eq!(swell(20.0, 200.0, 0.5), 1.0);
        assert_eq!(swell(150.0, 200.0, 0.5), 0.0);
    }

    #[test]
    fn dots_fill_only_the_rest_and_stay_put() {
        let short: Vec<f32> = dots(50.0, 200.0).collect();
        let long: Vec<f32> = dots(100.0, 200.0).collect();
        assert!(short.iter().all(|x| *x >= 54.0));
        assert_eq!(long, short[..long.len()]);
        assert_eq!(dots(200.0, 200.0).count(), 0);
    }

    #[test]
    fn short_lines_have_their_dots_in_the_middle() {
        assert_eq!(
            centered_dots(24.0).collect::<Vec<_>>(),
            [3.0, 9.0, 15.0, 21.0]
        );
    }
}
