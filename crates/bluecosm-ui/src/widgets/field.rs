//! A line of dots that fill up: one for every letter of a password, or a bar for how much there is of
//! something.

use iced::{
    Color, Element, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border,
};

/// How many letters have a dot of their own. More than these don't show.
pub const PLACES: usize = 26;
const EMPTY: f32 = 3.0;
const FULL: f32 = 7.0;
/// The line of dots that something moves along
const STEP: f32 = 6.0;
const DOT: f32 = 2.0;
const BAR: f32 = 5.0;

pub enum Dots {
    /// This many letters, also a part of one
    Letters(f32),
    /// A line that is full up to here
    Line(f32),
}

pub struct Field {
    /// What is full, and what isn't
    pub bar: Color,
    pub empty: Color,
    pub dots: Dots,
    pub shown: f32,
}

impl<M> Widget<M, Theme, Renderer> for Field {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(10.0))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, 10.0)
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
        let area = layout.bounds();
        let mut dot = |middle: f32, size: Size, color: Color| {
            let bounds = Rectangle {
                x: area.x + middle - size.width / 2.0,
                y: area.center_y() - size.height / 2.0,
                width: size.width,
                height: size.height,
            };
            let quad = Quad {
                bounds,
                border: border::rounded(size.width.min(size.height) / 2.0),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, color.scale_alpha(self.shown));
        };
        let empty = self.empty;
        match self.dots {
            Dots::Letters(count) => {
                let step = (area.width - FULL) / (PLACES - 1) as f32;
                for place in 0..PLACES {
                    let full = (count - place as f32).clamp(0.0, 1.0);
                    let size = EMPTY + (FULL - EMPTY) * full;
                    let color = if full > 0.0 { self.bar } else { empty };
                    let middle = FULL / 2.0 + step * place as f32;
                    dot(middle, Size::new(size, size), color);
                }
            }
            Dots::Line(part) => {
                let bar = (area.width * part.clamp(0.0, 1.0)).max(BAR);
                dot(bar / 2.0, Size::new(bar, BAR), self.bar);
                let mut middle = ((bar + 4.0) / STEP).ceil() * STEP + DOT / 2.0;
                while middle < area.width {
                    dot(middle, Size::new(DOT, DOT), empty);
                    middle += STEP;
                }
            }
        }
    }
}

impl<'a, M: 'a> From<Field> for Element<'a, M> {
    fn from(field: Field) -> Self {
        Self::new(field)
    }
}
