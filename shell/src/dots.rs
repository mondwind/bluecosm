//! The slider: a solid bar for what is on, and a dotted line for the rest.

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

pub struct Dots<'a, M> {
    value: u32,
    max: u32,
    bar: Color,
    dots: Color,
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
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Self {
        Self {
            value: value.min(max),
            max: max.max(1),
            bar,
            dots,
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
    ((x / width).clamp(0.0, 1.0) * max as f32).round() as u32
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
        let middle = bounds.center_y();
        let mut pill = |x: f32, width: f32, height: f32, color: Color| {
            renderer.fill_quad(
                Quad {
                    bounds: Rectangle {
                        x: bounds.x + x,
                        y: middle - height / 2.0,
                        width,
                        height,
                    },
                    border: border::rounded(height / 2.0),
                    snap: false,
                    ..Quad::default()
                },
                color,
            );
        };
        let height = if state.dragging || state.hovered {
            BAR_ACTIVE
        } else {
            BAR
        };
        let bar = if self.value == 0 {
            0.0
        } else {
            (bounds.width * self.value as f32 / self.max as f32).max(height)
        };
        for x in dots(bar, bounds.width) {
            pill(x - DOT / 2.0, DOT, DOT, self.dots);
        }
        if bar > 0.0 {
            pill(0.0, bar, height, self.bar);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_value_under_the_pointer() {
        assert_eq!(value_at(-5.0, 200.0, 100), 0);
        assert_eq!(value_at(100.0, 200.0, 100), 50);
        assert_eq!(value_at(300.0, 200.0, 3), 3);
        assert_eq!(value_at(120.0, 200.0, 3), 2);
    }

    #[test]
    fn dots_fill_only_the_rest_and_stay_put() {
        let short: Vec<f32> = dots(50.0, 200.0).collect();
        let long: Vec<f32> = dots(100.0, 200.0).collect();
        assert!(short.iter().all(|x| *x >= 54.0));
        assert_eq!(long, short[..long.len()]);
        assert_eq!(dots(200.0, 200.0).count(), 0);
    }
}
