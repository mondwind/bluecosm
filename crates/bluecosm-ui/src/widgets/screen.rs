//! Pictures on a page: displays with their wallpaper, tiles to choose from, and one that flies
//! from its tile to the display.

use crate::kit::IconExt as _;
use std::cell::Cell;

use iced::{
    Background, Border, Color, Element, Event, Length, Point, Rectangle, Renderer, Shadow, Size,
    Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, image,
        image::Renderer as _,
        layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{Renderer as _, Svg},
        widget::{Tree, tree},
    },
    border::Radius,
    widget::svg,
};

use crate::kit::{Colors, Icon};
use crate::motion::mix;

/// Over a picture, so that a symbol shows on any
const SHADE: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.45);
const PANEL: Color = Color::from_rgba(0.08, 0.08, 0.086, 0.55);
/// Between a picture and the line around the one that is chosen, with that line
const ROOM: f32 = 5.0;

/// What is on a display or a tile
#[derive(Debug, Clone, Default)]
pub enum Paint {
    /// Not there yet
    #[default]
    Nothing,
    Picture(image::Handle),
    Fill(Background),
}

/// The same with how much of it shows
#[derive(Debug, Clone)]
pub struct Layer {
    pub paint: Paint,
    pub shown: f32,
}

/// Draws a picture into an area. `fits` goes from 0, where it covers all of it, to 1, where all
/// of the picture shows.
fn draw_paint(
    renderer: &mut Renderer,
    paint: &Paint,
    area: Rectangle,
    radius: f32,
    shown: f32,
    fits: f32,
) {
    match paint {
        Paint::Nothing => {}
        Paint::Fill(background) => {
            let quad = Quad {
                bounds: area,
                border: Border::default().rounded(radius),
                ..Quad::default()
            };
            renderer.fill_quad(quad, background.scale_alpha(shown));
        }
        Paint::Picture(handle) => {
            let size = match handle {
                image::Handle::Rgba { width, height, .. } => {
                    Size::new(*width as f32, *height as f32)
                }
                _ => area.size(),
            };
            let sides = [area.width / size.width, area.height / size.height];
            let covering = sides[0].max(sides[1]);
            let fitting = sides[0].min(sides[1]);
            let size = size * mix(covering, fitting, fits);
            let corner = area.center() - Vector::new(size.width / 2.0, size.height / 2.0);
            let picture = image::Image {
                handle: handle.clone(),
                filter_method: image::FilterMethod::Linear,
                rotation: 0.0.into(),
                border_radius: radius.into(),
                opacity: shown,
                snap: false,
            };
            renderer.draw_image(picture, Rectangle::new(corner, size), area);
        }
    }
}

fn draw_ring(renderer: &mut Renderer, area: Rectangle, radius: f32, color: Color) {
    let quad = Quad {
        bounds: area,
        border: Border {
            color,
            width: 2.0,
            radius: radius.into(),
        },
        ..Quad::default()
    };
    renderer.fill_quad(quad, Color::TRANSPARENT);
}

/// A white symbol on a round background
fn draw_badge(renderer: &mut Renderer, area: Rectangle, back: Color, icon: Icon, size: f32) {
    let quad = Quad {
        bounds: area,
        border: Border::default().rounded(area.width / 2.0),
        ..Quad::default()
    };
    renderer.fill_quad(quad, back);
    let icon = Svg::new(svg::Handle::from_memory(icon.bytes())).color(Color::WHITE);
    let area = area.shrink((area.width - size) / 2.0);
    renderer.draw_svg(icon, area, area);
}

/// A display with its wallpaper, a panel and a dock
pub struct Screen<'a, M> {
    /// Its width divided by its height
    pub shape: f32,
    /// From the bottom to the top
    pub layers: Vec<Layer>,
    /// The right part, for dark mode
    pub nights: Vec<Layer>,
    /// How much of the way from covering to fitting the pictures are
    pub fits: f32,
    pub is_pair: bool,
    /// The line around it if it is the one that is chosen
    pub ring: Option<Color>,
    pub press: Option<M>,
    /// Where it is on the page, for a picture that flies here
    pub place: Option<&'a Cell<Rectangle>>,
}

impl<M> Screen<'_, M> {
    const RADIUS: f32 = 9.0;

    fn draw_front(&self, renderer: &mut Renderer, area: Rectangle) {
        let bar = Quad {
            bounds: Rectangle {
                height: 9.0,
                ..area
            },
            border: Border::default().rounded(Radius::default().top(Self::RADIUS)),
            ..Quad::default()
        };
        renderer.fill_quad(bar, PANEL);
        let dock = Quad {
            bounds: Rectangle {
                x: area.x + area.width * 0.34,
                y: area.y + area.height - 16.0,
                width: area.width * 0.32,
                height: 11.0,
            },
            border: Border::default().rounded(5.5),
            ..Quad::default()
        };
        renderer.fill_quad(dock, PANEL);
        if self.is_pair {
            const BADGE: Size = Size::new(20.0, 20.0);
            let y = area.y + area.height - 40.0;
            let left = Rectangle::new(Point::new(area.x + 10.0, y), BADGE);
            let right = Rectangle::new(Point::new(area.x + area.width - 30.0, y), BADGE);
            draw_badge(renderer, left, SHADE, Icon::Brightness, 12.0);
            draw_badge(renderer, right, SHADE, Icon::Dark, 12.0);
        }
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Screen<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let width = limits.max().width;
        let height = (width - 2.0 * ROOM) / self.shape + 2.0 * ROOM;
        layout::Node::new(Size::new(width, height.max(0.0)))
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
        let area = bounds.shrink(ROOM);
        if let Some(place) = self.place {
            place.set(area);
        }
        // What is drawn in layers doesn't stay inside a page that scrolls by itself
        let Some(visible) = area.intersection(viewport) else {
            return;
        };
        if let Some(color) = self.ring {
            draw_ring(renderer, bounds, Self::RADIUS + ROOM, color);
        }
        let back = Paint::Fill(Color::BLACK.into());
        draw_paint(renderer, &back, area, Self::RADIUS, 1.0, 0.0);
        // Each in a layer of its own, because pictures would otherwise all be on top of colours
        for layer in &self.layers {
            renderer.with_layer(visible, |renderer| {
                let Layer { paint, shown } = layer;
                draw_paint(renderer, paint, area, Self::RADIUS, *shown, self.fits);
            });
        }
        for Layer { paint, shown } in &self.nights {
            renderer.with_layer(visible, |renderer| {
                draw_paint(renderer, paint, area, Self::RADIUS, *shown, 0.0);
            });
        }
        renderer.with_layer(visible, |renderer| self.draw_front(renderer, area));
    }

    fn update(
        &mut self,
        _: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        if let (Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)), Some(press)) =
            (event, &self.press)
            && cursor.is_over(layout.bounds())
        {
            shell.publish(press.clone());
            shell.capture_event();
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
            mouse::Interaction::default()
        }
    }
}

impl<'a, M: Clone + 'a> From<Screen<'a, M>> for Element<'a, M> {
    fn from(screen: Screen<'a, M>) -> Self {
        Element::new(screen)
    }
}

/// A wallpaper to choose
pub struct Tile<'a, M> {
    pub look: Colors,
    pub layer: Layer,
    /// The symbol on the one in use
    pub mark: Option<Icon>,
    /// Takes it away again, for those that someone added
    pub remove: Option<M>,
    /// Says where the picture is, so that it can fly from there
    pub press: Box<dyn Fn(Rectangle) -> M + 'a>,
    /// When the pointer comes and goes
    pub point: (M, M),
}

/// The part of a tile that the pointer is on
#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Part {
    #[default]
    Outside,
    Picture,
    Remove,
}

impl<M> Tile<'_, M> {
    const HEIGHT: f32 = 88.0;

    /// The button that removes it, in the corner
    fn corner(area: Rectangle) -> Rectangle {
        const SIZE: f32 = 24.0;
        Rectangle {
            x: area.x + area.width - SIZE - 4.0,
            y: area.y + 4.0,
            width: SIZE,
            height: SIZE,
        }
    }

    fn part(&self, bounds: Rectangle, cursor: mouse::Cursor) -> Part {
        if self.remove.is_some() && cursor.is_over(Self::corner(bounds.shrink(ROOM))) {
            Part::Remove
        } else if cursor.is_over(bounds) {
            Part::Picture
        } else {
            Part::Outside
        }
    }
}

impl<M: Clone> Widget<M, Theme, Renderer> for Tile<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Part>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Part::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT + 2.0 * ROOM))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT + 2.0 * ROOM)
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
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let part = *tree.state.downcast_ref::<Part>();
        let area = bounds.shrink(ROOM);
        let radius = self.look.radius;
        if self.mark.is_some() {
            draw_ring(renderer, bounds, radius + ROOM, self.look.accent);
        }
        let Layer { paint, shown } = &self.layer;
        if *shown < 1.0 {
            let place = Paint::Fill(self.look.hover.into());
            draw_paint(renderer, &place, area, radius, 1.0, 0.0);
        }
        draw_paint(renderer, paint, area, radius, *shown, 0.0);
        let removes = self.remove.is_some() && part != Part::Outside;
        if self.mark.is_none() && !removes {
            return;
        }
        renderer.with_layer(visible, |renderer| {
            if let Some(icon) = self.mark {
                let corner = Point::new(area.x + 6.0, area.y + area.height - 26.0);
                let badge = Rectangle::new(corner, Size::new(20.0, 20.0));
                draw_badge(renderer, badge, self.look.accent, icon, 12.0);
            }
            if removes {
                let darker = if part == Part::Remove { 0.8 } else { 0.55 };
                let back = Color::BLACK.scale_alpha(darker);
                draw_badge(renderer, Self::corner(area), back, Icon::Close, 13.0);
            }
        });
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
        let bounds = layout.bounds();
        let part = self.part(bounds, cursor);
        let before = tree.state.downcast_mut::<Part>();
        if part != *before {
            // On the button it isn't about the picture any more
            let (enter, leave) = &self.point;
            if part == Part::Picture {
                shell.publish(enter.clone());
            } else if *before == Part::Picture {
                shell.publish(leave.clone());
            }
            *before = part;
            shell.request_redraw();
        }
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
        ) {
            let message = match part {
                Part::Outside => return,
                Part::Remove => self.remove.clone(),
                Part::Picture => Some((self.press)(bounds.shrink(ROOM))),
            };
            if let Some(message) = message {
                shell.publish(message);
            }
            shell.capture_event();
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
        if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Pointer
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, M: Clone + 'a> From<Tile<'a, M>> for Element<'a, M> {
    fn from(tile: Tile<'a, M>) -> Self {
        Element::new(tile)
    }
}

/// A small picture to look at
pub struct Thumb {
    pub layer: Layer,
    pub radius: f32,
    /// While there is no picture yet
    pub back: Color,
}

impl<M> Widget<M, Theme, Renderer> for Thumb {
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
        let area = layout.bounds();
        let Layer { paint, shown } = &self.layer;
        if *shown < 1.0 {
            let back = Paint::Fill(self.back.into());
            draw_paint(renderer, &back, area, self.radius, 1.0, 0.0);
        }
        draw_paint(renderer, paint, area, self.radius, *shown, 0.0);
    }
}

impl<'a, M: 'a> From<Thumb> for Element<'a, M> {
    fn from(thumb: Thumb) -> Self {
        Element::new(thumb)
    }
}

/// A picture on its way from a tile to a display, on top of a page
pub struct Flight<'a> {
    pub paint: Paint,
    pub from: Rectangle,
    pub to: &'a Cell<Rectangle>,
    /// From 0 to 1
    pub progress: f32,
}

impl Flight<'_> {
    /// From here on it is there and fades
    const THERE: f32 = 0.82;

    fn place(&self, viewport: &Rectangle) -> Rectangle {
        let mut to = self.to.get();
        // It leaves over the top edge if the display has scrolled out of sight
        if to.y + to.height < viewport.y + 40.0 {
            to.y = viewport.y - 0.6 * to.height;
        }
        let progress = (self.progress / Self::THERE).min(1.0);
        Rectangle {
            x: mix(self.from.x, to.x, progress),
            y: mix(self.from.y, to.y, progress),
            width: mix(self.from.width, to.width, progress),
            height: mix(self.from.height, to.height, progress),
        }
    }
}

impl<M> Widget<M, Theme, Renderer> for Flight<'_> {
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
        _: Layout<'_>,
        _: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        const RADIUS: f32 = 9.0;
        let shown = ((1.0 - self.progress) / (1.0 - Self::THERE)).clamp(0.0, 1.0);
        let area = self.place(viewport);
        renderer.with_layer(*viewport, |renderer| {
            let quad = Quad {
                bounds: area,
                border: Border::default().rounded(RADIUS),
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.35 * shown),
                    offset: Vector::new(0.0, 14.0),
                    blur_radius: 30.0,
                },
                ..Quad::default()
            };
            renderer.fill_quad(quad, Color::TRANSPARENT);
            draw_paint(renderer, &self.paint, area, RADIUS, shown, 0.0);
        });
    }
}

impl<'a, M: 'a> From<Flight<'a>> for Element<'a, M> {
    fn from(flight: Flight<'a>) -> Self {
        Element::new(flight)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flies_to_the_display_or_out_of_sight() {
        let display = Rectangle::new(Point::new(100.0, 20.0), Size::new(320.0, 180.0));
        let to = Cell::new(display);
        let mut flight = Flight {
            paint: Paint::Nothing,
            from: Rectangle::new(Point::new(40.0, 600.0), Size::new(150.0, 88.0)),
            to: &to,
            progress: 0.0,
        };
        let top = Rectangle::new(Point::ORIGIN, Size::new(600.0, 500.0));
        assert_eq!(flight.place(&top), flight.from);
        flight.progress = 0.9;
        assert_eq!(flight.place(&top), display);
        let further_down = Rectangle::new(Point::new(0.0, 400.0), Size::new(600.0, 500.0));
        assert_eq!(flight.place(&further_down).y, 400.0 - 108.0);
    }
}
