//! The dotted line, which marks what can be chosen.

use iced::{
    Color, Element, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border,
};

pub(crate) const DOT: f32 = 2.0;
/// From the middle of one dot to the middle of the next
pub(crate) const STEP: f32 = 6.0;

/// Draws a bar with round ends, or a dot, around the middle of the line.
pub(crate) fn pill(renderer: &mut Renderer, line: Rectangle, x: f32, size: Size, color: Color) {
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

/// A piece of a line: solid when it is chosen, dotted when it isn't.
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
    fn short_lines_have_their_dots_in_the_middle() {
        assert_eq!(
            centered_dots(24.0).collect::<Vec<_>>(),
            [3.0, 9.0, 15.0, 21.0]
        );
    }
}
