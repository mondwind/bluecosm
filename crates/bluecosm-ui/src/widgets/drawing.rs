//! Small pictures made of rounded shapes, such as a window in miniature. They shrink when there is
//! less room.

use iced::{
    Background, Border, Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border::Radius,
};

pub struct Drawing {
    size: Size,
    shapes: Vec<Shape>,
}

struct Shape {
    area: Rectangle,
    radius: Radius,
    fill: Background,
    line: Option<(Color, f32)>,
}

impl Drawing {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            size: Size::new(width, height),
            shapes: Vec::new(),
        }
    }

    /// Adds a shape on top: its left and top edge, its width and height.
    pub fn shape(
        mut self,
        [x, y, width, height]: [f32; 4],
        radius: impl Into<Radius>,
        fill: impl Into<Background>,
    ) -> Self {
        self.shapes.push(Shape {
            area: Rectangle::new(Point::new(x, y), Size::new(width, height)),
            radius: radius.into(),
            fill: fill.into(),
            line: None,
        });
        self
    }

    /// Gives the last shape an outline.
    pub fn outlined(mut self, color: Color, width: f32) -> Self {
        if let Some(shape) = self.shapes.last_mut() {
            shape.line = Some((color, width));
        }
        self
    }
}

impl<M> Widget<M, Theme, Renderer> for Drawing {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let width = limits.max().width.min(self.size.width);
        layout::Node::new(self.size * (width / self.size.width))
    }

    fn draw(
        &self,
        _: &Tree,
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
        let scale = bounds.width / self.size.width;
        renderer.with_layer(visible, |renderer| {
            for shape in &self.shapes {
                let area = shape.area * scale;
                let quad = Quad {
                    bounds: Rectangle {
                        x: bounds.x + area.x,
                        y: bounds.y + area.y,
                        ..area
                    },
                    border: Border {
                        color: shape.line.map_or(Color::TRANSPARENT, |(color, _)| color),
                        width: shape.line.map_or(0.0, |(_, width)| width),
                        radius: shape.radius,
                    },
                    snap: false,
                    ..Quad::default()
                };
                renderer.fill_quad(quad, shape.fill);
            }
        });
    }
}

impl<'a, M: 'a> From<Drawing> for Element<'a, M> {
    fn from(drawing: Drawing) -> Self {
        Element::new(drawing)
    }
}
