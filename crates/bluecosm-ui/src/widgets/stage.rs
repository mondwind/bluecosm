//! A small picture that acts out what a setting does. When something in it changes, the shapes glide
//! to where they are now.

use crate::kit::IconExt as _;
use std::time::Instant;

use iced::{
    Border, Color, Element, Event, Font, Length, Point, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Text, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{self, Renderer as _},
        text::{self, Renderer as _},
        widget::{Tree, tree},
    },
    alignment, touch, window,
};

use crate::kit::Icon;
use crate::motion::{Motion, mix};
use crate::widgets::switch::between;

/// How long a change takes
const GLIDE: u64 = 300;

/// What a piece is, which stays the same while the picture changes
pub type Name = (&'static str, usize);

/// A shape in the picture, or words
#[derive(Debug, Clone, PartialEq)]
pub struct Piece {
    name: Name,
    look: Look,
    words: Option<String>,
    icon: Option<Icon>,
    is_bold: bool,
    /// Nothing outside of this shows
    clip: Option<Rectangle>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Look {
    area: Rectangle,
    radius: f32,
    fill: Color,
    line: (Color, f32),
}

impl Look {
    fn towards(self, to: Self, progress: f32) -> Self {
        let mix = |from, to| mix(from, to, progress);
        Self {
            area: Rectangle {
                x: mix(self.area.x, to.area.x),
                y: mix(self.area.y, to.area.y),
                width: mix(self.area.width, to.area.width),
                height: mix(self.area.height, to.area.height),
            },
            radius: mix(self.radius, to.radius),
            fill: between(self.fill, to.fill, progress),
            line: (
                between(self.line.0, to.line.0, progress),
                mix(self.line.1, to.line.1),
            ),
        }
    }

    /// The same, where it can't be seen
    fn hidden(self) -> Self {
        Self {
            fill: self.fill.scale_alpha(0.0),
            line: (self.line.0.scale_alpha(0.0), self.line.1),
            ..self
        }
    }
}

impl Piece {
    /// A shape: its left and top edge, its width and height.
    pub fn new(
        name: &'static str,
        index: usize,
        [x, y, width, height]: [f32; 4],
        radius: f32,
        fill: Color,
    ) -> Self {
        Self {
            name: (name, index),
            look: Look {
                area: Rectangle::new(Point::new(x, y), Size::new(width, height)),
                radius,
                fill,
                line: (Color::TRANSPARENT, 0.0),
            },
            words: None,
            icon: None,
            is_bold: false,
            clip: None,
        }
    }

    /// Words in the middle of an area. They are as large as it is high.
    pub fn words(
        name: &'static str,
        index: usize,
        area: [f32; 4],
        words: impl Into<String>,
        color: Color,
    ) -> Self {
        Self {
            words: Some(words.into()),
            ..Self::new(name, index, area, 0.0, color)
        }
    }

    pub fn icon(
        name: &'static str,
        index: usize,
        area: [f32; 4],
        icon: Icon,
        color: Color,
    ) -> Self {
        Self {
            icon: Some(icon),
            ..Self::new(name, index, area, 0.0, color)
        }
    }

    pub fn bold(self, is_bold: bool) -> Self {
        Self { is_bold, ..self }
    }

    pub fn outlined(mut self, color: Color, width: f32) -> Self {
        self.look.line = (color, width);
        self
    }

    pub fn inside(self, clip: Rectangle) -> Self {
        Self {
            clip: Some(clip),
            ..self
        }
    }

    pub fn moved(mut self, by: Vector) -> Self {
        self.look.area.x += by.x;
        self.look.area.y += by.y;
        self.clip = self.clip.map(|clip| clip + by);
        self
    }
}

/// What the pointer does on the picture, and where in it
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pointer {
    At(Point),
    Press(Point),
    Release(Point),
    Away,
}

pub struct Stage<'a, M> {
    size: Size,
    pieces: Vec<Piece>,
    fonts: [Font; 2],
    glides: bool,
    on_pointer: Option<Box<dyn Fn(Pointer) -> M + 'a>>,
    /// Where something can be done with the pointer
    hands: Vec<(Rectangle, mouse::Interaction)>,
}

impl<'a, M> Stage<'a, M> {
    pub fn new(size: Size, pieces: Vec<Piece>, fonts: [Font; 2]) -> Self {
        Self {
            size,
            pieces,
            fonts,
            glides: true,
            on_pointer: None,
            hands: Vec::new(),
        }
    }

    /// Without this, everything is right away where it belongs, as something that is dragged is
    pub fn gliding(self, glides: bool) -> Self {
        Self { glides, ..self }
    }

    pub fn on_pointer(self, on_pointer: impl Fn(Pointer) -> M + 'a) -> Self {
        Self {
            on_pointer: Some(Box::new(on_pointer)),
            ..self
        }
    }

    pub fn hands(self, hands: Vec<(Rectangle, mouse::Interaction)>) -> Self {
        Self { hands, ..self }
    }

    fn scale(&self, bounds: Rectangle) -> f32 {
        bounds.width / self.size.width
    }

    fn place(&self, bounds: Rectangle, at: Point) -> Point {
        let scale = self.scale(bounds);
        Point::new((at.x - bounds.x) / scale, (at.y - bounds.y) / scale)
    }
}

/// A piece on its way
struct Flight {
    piece: Piece,
    from: Look,
    is_leaving: bool,
}

struct State {
    flights: Vec<Flight>,
    glide: Motion,
    now: Instant,
    is_over: bool,
    is_held: bool,
}

impl State {
    fn new(pieces: &[Piece]) -> Self {
        let flights = pieces.iter().map(|piece| Flight {
            piece: piece.clone(),
            from: piece.look,
            is_leaving: false,
        });
        Self {
            flights: flights.collect(),
            glide: Motion::new(1.0, GLIDE),
            now: Instant::now(),
            is_over: false,
            is_held: false,
        }
    }

    fn look(&self, flight: &Flight) -> Look {
        let progress = self.glide.at(self.now);
        flight.from.towards(flight.piece.look, progress)
    }

    /// Everything goes from where it is now to where it is in the new picture.
    fn follow(&mut self, pieces: &[Piece], glides: bool, now: Instant) {
        let staying = self.flights.iter().filter(|flight| !flight.is_leaving);
        if staying.map(|flight| &flight.piece).eq(pieces) {
            return;
        }
        if !glides {
            *self = Self {
                is_over: self.is_over,
                is_held: self.is_held,
                ..Self::new(pieces)
            };
            return;
        }
        let is_done = self.glide.at(self.now) >= 1.0;
        let mut flights = Vec::with_capacity(pieces.len());
        for piece in pieces {
            let before = self
                .flights
                .iter()
                .find(|flight| flight.piece.name == piece.name);
            flights.push(Flight {
                piece: piece.clone(),
                from: before.map_or(piece.look.hidden(), |flight| self.look(flight)),
                is_leaving: false,
            });
        }
        for flight in &self.flights {
            let is_known = pieces.iter().any(|piece| piece.name == flight.piece.name);
            if is_known || (flight.is_leaving && is_done) {
                continue;
            }
            let from = self.look(flight);
            let mut piece = flight.piece.clone();
            piece.look = from.hidden();
            flights.push(Flight {
                piece,
                from,
                is_leaving: true,
            });
        }
        self.flights = flights;
        self.now = now;
        self.glide.restart(0.0, 1.0, now);
    }
}

impl<M> Widget<M, Theme, Renderer> for Stage<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::new(&self.pieces))
    }

    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        state.follow(&self.pieces, self.glides, Instant::now());
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Shrink, Length::Shrink)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let width = limits.max().width.min(self.size.width);
        layout::Node::new(self.size * (width / self.size.width))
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
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            state.now = *now;
            if state.glide.is_moving(*now) {
                shell.request_redraw();
            }
        }
        let Some(on_pointer) = &self.on_pointer else {
            return;
        };
        let bounds = layout.bounds();
        let is_over = bounds
            .intersection(viewport)
            .is_some_and(|visible| cursor.is_over(visible));
        let at = cursor.position().map(|at| self.place(bounds, at));
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                if let Some(at) = at.filter(|_| is_over && !shell.is_event_captured()) {
                    state.is_held = true;
                    shell.publish(on_pointer(Pointer::Press(at)));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                if state.is_held {
                    state.is_held = false;
                    // The pointer can be out of reach
                    shell.publish(on_pointer(Pointer::Release(at.unwrap_or(Point::ORIGIN))));
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                if let Some(at) = at.filter(|_| is_over || state.is_held) {
                    state.is_over = true;
                    shell.publish(on_pointer(Pointer::At(at)));
                }
            }
            _ => {}
        }
        if state.is_over && !is_over && !state.is_held {
            state.is_over = false;
            shell.publish(on_pointer(Pointer::Away));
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
        let bounds = layout.bounds();
        let at = cursor.position_over(bounds);
        let at = at.map(|at| self.place(bounds, at));
        let hand = at.and_then(|at| self.hands.iter().find(|(area, _)| area.contains(at)));
        hand.map_or(mouse::Interaction::None, |(_, hand)| *hand)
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
        let state = tree.state.downcast_ref::<State>();
        let bounds = layout.bounds();
        let scale = self.scale(bounds);
        let place = |area: Rectangle| area * scale + (bounds.position() - Point::ORIGIN);
        // Each layer is on top of all before it, so the order stays
        for group in state
            .flights
            .chunk_by(|one, other| one.piece.clip == other.piece.clip)
        {
            let clip = group[0].piece.clip.map_or(bounds, place);
            let clip = clip.intersection(&bounds);
            let Some(visible) = clip.and_then(|clip| clip.intersection(viewport)) else {
                continue;
            };
            renderer.with_layer(visible, |renderer| {
                for flight in group {
                    let look = state.look(flight);
                    let area = place(look.area);
                    if let Some(words) = &flight.piece.words {
                        let font = self.fonts[usize::from(flight.piece.is_bold)];
                        let words = Text {
                            content: words.clone(),
                            bounds: Size::new(bounds.width, area.height * 1.4),
                            size: area.height.into(),
                            line_height: text::LineHeight::default(),
                            font,
                            align_x: text::Alignment::Center,
                            align_y: alignment::Vertical::Center,
                            shaping: text::Shaping::Advanced,
                            wrapping: text::Wrapping::None,
                        };
                        renderer.fill_text(words, area.center(), look.fill, visible);
                        continue;
                    }
                    if let Some(icon) = flight.piece.icon {
                        let picture = svg::Handle::from_memory(icon.bytes());
                        // The color of a picture has no say in how clear it is
                        let ink = Color {
                            a: 1.0,
                            ..look.fill
                        };
                        let picture = svg::Svg::new(picture).color(ink).opacity(look.fill.a);
                        renderer.draw_svg(picture, area, visible);
                        continue;
                    }
                    let quad = Quad {
                        bounds: area,
                        border: Border {
                            color: look.line.0,
                            width: look.line.1,
                            radius: look.radius.into(),
                        },
                        snap: false,
                        ..Quad::default()
                    };
                    renderer.fill_quad(quad, look.fill);
                }
            });
        }
    }
}

impl<'a, M: 'a> From<Stage<'a, M>> for Element<'a, M> {
    fn from(stage: Stage<'a, M>) -> Self {
        Element::new(stage)
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    #[test]
    fn pieces_glide_from_where_they_are() {
        let at = |name, x| Piece::new(name, 0, [x, 0.0, 10.0, 10.0], 0.0, Color::WHITE);
        let start = Instant::now();
        let end = start + Duration::from_secs(1);
        let mut state = State::new(&[at("window", 0.0), at("dock", 5.0)]);

        state.follow(&[at("window", 100.0), at("line", 7.0)], true, start);
        let look = |state: &State, index: usize| state.look(&state.flights[index]);
        assert_eq!(look(&state, 0).area.x, 0.0);
        // What is new comes in where it belongs, and what is gone leaves where it was
        assert_eq!((look(&state, 1).area.x, look(&state, 1).fill.a), (7.0, 0.0));
        assert_eq!((look(&state, 2).area.x, look(&state, 2).fill.a), (5.0, 1.0));
        state.now = end;
        assert_eq!(look(&state, 0).area.x, 100.0);
        assert_eq!(look(&state, 2).fill.a, 0.0);

        // The same picture changes nothing, and the next one forgets what has left
        state.follow(&[at("window", 100.0), at("line", 7.0)], true, end);
        assert_eq!(state.flights.len(), 3);
        state.follow(&[at("window", 0.0), at("line", 7.0)], true, end);
        assert_eq!(state.flights.len(), 2);
    }
}
