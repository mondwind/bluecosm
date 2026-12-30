//! A dotted line around something that can be dragged.

use std::f32::consts::PI;

use iced::{
    Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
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

/// It fills what it is stacked on.
pub struct Dotted {
    pub color: Color,
    /// Of the corners. They are never larger than round ends.
    pub radius: f32,
}

/// A place on the outline, this far along it. It starts at the top left.
fn along(size: Size, radius: f32, mut way: f32) -> Point {
    let quarter = PI * radius / 2.0;
    let (across, down) = (size.width - 2.0 * radius, size.height - 2.0 * radius);
    // Each side goes on into a corner around this middle
    let sides = [
        (across, Point::new(size.width - radius, radius)),
        (down, Point::new(size.width - radius, size.height - radius)),
        (across, Point::new(radius, size.height - radius)),
        (down, Point::new(radius, radius)),
    ];
    let mut turned = 0.0_f32;
    for (straight, middle) in sides {
        // What the outline turns around, and the direction it goes in
        let out = Vector::new(turned.sin(), -turned.cos()) * radius;
        let on = Vector::new(turned.cos(), turned.sin());
        if way <= straight {
            return middle + out - on * (straight - way);
        }
        way -= straight;
        if way <= quarter {
            let angle = turned + way / radius;
            return middle + Vector::new(angle.sin(), -angle.cos()) * radius;
        }
        way -= quarter;
        turned += PI / 2.0;
    }
    Point::new(radius, 0.0)
}

/// Draws the dots around this area, with corners of this radius.
pub(crate) fn draw(renderer: &mut Renderer, bounds: Rectangle, radius: f32, color: Color) {
    let size = Size::new(bounds.width - DOT, bounds.height - DOT);
    let radius = radius.min(size.height.min(size.width) / 2.0);
    let all = 2.0 * (size.width + size.height - 4.0 * radius) + 2.0 * PI * radius;
    let count = (all / STEP).round().max(1.0);
    for index in 0..count as usize {
        let at = along(size, radius, all * index as f32 / count);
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
        draw(renderer, layout.bounds(), self.radius, self.color);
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
        let (start, end) = (along(size, 10.0, 0.0), along(size, 10.0, all));
        assert!(start.distance(end) < 0.01);
        let right = along(size, 10.0, 40.0 + PI * 5.0);
        assert!(right.distance(Point::new(60.0, 10.0)) < 0.01);
    }

    #[test]
    fn small_corners_leave_straight_sides() {
        let size = Size::new(60.0, 40.0);
        let corner = PI * 5.0;
        let right = along(size, 10.0, 40.0 + corner + 10.0);
        assert!(right.distance(Point::new(60.0, 20.0)) < 0.01);
        let left = along(size, 10.0, 80.0 + 20.0 + 3.0 * corner + 10.0);
        assert!(left.distance(Point::new(0.0, 20.0)) < 0.01);
    }
}
