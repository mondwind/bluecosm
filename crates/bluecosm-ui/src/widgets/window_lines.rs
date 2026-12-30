//! A small map of a workspace: a line for each window, as wide as the window and at the height of
//! its middle. Lines glide when windows move.

use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::{Tree, tree},
    },
    border, window,
};

use crate::motion::{Motion, mix};

const SIZE: Size = Size::new(48.0, 26.0);
/// The part of the height between the lines of a window at the very top and one at the very bottom
const REACH: f32 = 16.0;
/// Between the lines of windows that are next to each other
const BETWEEN: f32 = 1.5;

/// A window on the map
#[derive(Debug, Clone, PartialEq)]
pub struct Line<M> {
    /// Where it is, in parts of the workspace
    pub area: Rectangle,
    pub is_active: bool,
    pub press: M,
}

pub struct WindowLines<M> {
    pub lines: Vec<Line<M>>,
    pub accent: Color,
    pub dots: Color,
}

struct State {
    from: Vec<Rectangle>,
    to: Vec<Rectangle>,
    motion: Motion,
    now: Instant,
}

impl State {
    fn at(&self, index: usize) -> Option<Rectangle> {
        let to = *self.to.get(index)?;
        // One that is new grows out of its middle
        let from = self.from.get(index).copied().unwrap_or(Rectangle {
            x: to.center_x(),
            width: 0.0,
            ..to
        });
        let progress = self.motion.at(self.now);
        Some(Rectangle {
            x: mix(from.x, to.x, progress),
            y: mix(from.y, to.y, progress),
            width: mix(from.width, to.width, progress),
            height: mix(from.height, to.height, progress),
        })
    }
}

/// How thick the lines are: thinner if two of them would touch otherwise
fn thickness(areas: &[Rectangle]) -> f32 {
    let mut nearest = 1.0_f32;
    for (index, one) in areas.iter().enumerate() {
        for other in &areas[index + 1..] {
            let overlaps =
                one.x < other.x + other.width - 0.01 && other.x < one.x + one.width - 0.01;
            if overlaps {
                nearest = nearest.min((one.center_y() - other.center_y()).abs());
            }
        }
    }
    if nearest * REACH < 6.5 { 3.0 } else { 4.0 }
}

impl<M> WindowLines<M> {
    fn areas(&self) -> Vec<Rectangle> {
        self.lines.iter().map(|line| line.area).collect()
    }

    /// Which window is under the pointer. The one in use is on top.
    fn under(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Option<usize> {
        let at = cursor.position_in(bounds)?;
        let at = Point::new(at.x / SIZE.width, at.y / SIZE.height);
        let mut found: Vec<usize> = (0..self.lines.len()).collect();
        found.retain(|index| self.lines[*index].area.contains(at));
        let distance = |index: &usize| (self.lines[*index].area.center_y() - at.y).abs();
        found
            .into_iter()
            .min_by(|one, other| distance(one).total_cmp(&distance(other)))
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for WindowLines<M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            from: self.areas(),
            to: self.areas(),
            motion: Motion::new(1.0, 300),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(SIZE.width), Length::Fixed(SIZE.height))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, SIZE.width, SIZE.height)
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
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let state = tree.state.downcast_mut::<State>();
                let areas = self.areas();
                if areas != state.to {
                    let shown = (0..state.to.len()).filter_map(|index| state.at(index));
                    state.from = shown.collect();
                    state.to = areas;
                    state.motion.restart(0.0, 1.0, *now);
                }
                state.now = *now;
                if state.motion.is_moving(*now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(index) = self.under(layout.bounds(), cursor) {
                    shell.publish(self.lines[index].press.clone());
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. }) => shell.request_redraw(),
            _ => {}
        }
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let under = self.under(bounds, cursor);
        let thickness = thickness(&state.to);
        for (index, line) in self.lines.iter().enumerate() {
            let Some(area) = state.at(index) else {
                continue;
            };
            let height = if under == Some(index) {
                thickness * 1.5
            } else {
                thickness
            };
            let middle = SIZE.height / 2.0 + (area.center_y() - 0.5) * REACH;
            let mark = Rectangle {
                x: bounds.x + area.x * SIZE.width + BETWEEN,
                y: bounds.y + middle - height / 2.0,
                width: (area.width * SIZE.width - 2.0 * BETWEEN).max(3.0),
                height,
            };
            let quad = Quad {
                bounds: mark,
                border: border::rounded(2.0),
                snap: false,
                ..Quad::default()
            };
            let color = if line.is_active {
                self.accent
            } else {
                self.dots
            };
            renderer.fill_quad(quad, color);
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
        match self.under(layout.bounds(), cursor) {
            Some(_) => mouse::Interaction::Pointer,
            None => mouse::Interaction::None,
        }
    }
}

impl<'a, M: Clone + 'a> From<WindowLines<M>> for Element<'a, M> {
    fn from(lines: WindowLines<M>) -> Self {
        Element::new(lines)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(x: f32, y: f32, width: f32, height: f32) -> Rectangle {
        Rectangle::new(Point::new(x, y), Size::new(width, height))
    }

    #[test]
    fn lines_get_thinner_when_they_are_close() {
        let half = [area(0.0, 0.0, 0.5, 1.0), area(0.5, 0.0, 0.5, 1.0)];
        assert_eq!(thickness(&half), 4.0);
        let over_each_other = [area(0.0, 0.0, 1.0, 0.5), area(0.0, 0.5, 1.0, 0.5)];
        assert_eq!(thickness(&over_each_other), 4.0);
        let three = [0.0, 1.0, 2.0].map(|part| area(0.0, part / 3.0, 1.0, 1.0 / 3.0));
        assert_eq!(thickness(&three), 3.0);
    }
}
