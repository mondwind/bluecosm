//! A dotted line around something that can be dragged.

use std::f32::consts::PI;

use iced::{
    Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border,
};

const DOT: f32 = 1.5;
/// From one dot to the next, about
const STEP: f32 = 4.0;

/// It fills what it is stacked on, and has round ends.
pub struct Dotted {
    pub color: Color,
}

/// A place on the outline of a pill, this far along it. It starts at the top left.
fn along(size: Size, mut way: f32) -> Point {
    let radius = size.height.min(size.width) / 2.0;
    let straight = size.width - 2.0 * radius;
    let half = PI * radius;
    let on_end =
        |x: f32, angle: f32| Point::new(x + radius * angle.sin(), radius - radius * angle.cos());
    if way <= straight {
        return Point::new(radius + way, 0.0);
    }
    way -= straight;
    if way <= half {
        return on_end(radius + straight, way / radius);
    }
    way -= half;
    if way <= straight {
        return Point::new(radius + straight - way, 2.0 * radius);
    }
    on_end(radius, PI + (way - straight) / radius)
}

/// Draws the dots around this area.
pub(crate) fn draw(renderer: &mut Renderer, bounds: Rectangle, color: Color) {
    let size = Size::new(bounds.width - DOT, bounds.height - DOT);
    let radius = size.height.min(size.width) / 2.0;
    let all = 2.0 * (size.width - 2.0 * radius) + 2.0 * PI * radius;
    let count = (all / STEP).round().max(1.0);
    for index in 0..count as usize {
        let at = along(size, all * index as f32 / count);
        let quad = Quad {
            bounds: Rectangle {
                x: bounds.x + at.x,
                y: bounds.y + at.y,
                width: DOT,
                height: DOT,
            },
            border: border::rounded(DOT / 2.0),
            snap: false,
            ..Quad::default()
        };
        renderer.fill_quad(quad, color);
    }
}

impl<M> Widget<M, Theme, Renderer> for Dotted {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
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
        draw(renderer, layout.bounds(), self.color);
    }
}

impl<'a, M: 'a> From<Dotted> for Element<'a, M> {
    fn from(dotted: Dotted) -> Self {
        Element::new(dotted)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_outline_comes_back_to_its_start() {
        let size = Size::new(60.0, 20.0);
        let all = 2.0 * 40.0 + 2.0 * PI * 10.0;
        let (start, end) = (along(size, 0.0), along(size, all));
        assert!(start.distance(end) < 0.01);
        let right = along(size, 40.0 + PI * 5.0);
        assert!(right.distance(Point::new(60.0, 10.0)) < 0.01);
    }
}
