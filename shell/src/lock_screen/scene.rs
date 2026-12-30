//! The wallpaper with the big clock on it, and how both turn into the desktop. Two or three finished
//! pictures are all that is drawn, so every step of it is as cheap as the one before.

use std::cell::RefCell;

use bluecosm_shell::motion::part;
use iced::{
    Color, Element, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Renderer as _, Widget,
        image::{Allocation, Image, Renderer as _},
        layout, mouse,
        renderer::{Quad, Style},
        widget::{Tree, tree},
    },
};

use crate::{
    Message,
    drawn::{CLOCK, Clock, Paint, Paper},
};

/// How small the clock gets, which is as large as the one in the panel
const SMALL: f32 = 0.08;

pub struct Scene<'a> {
    pub paper: Paper,
    pub clock: Option<&'a Clock>,
    /// The top of the clock, and the middle of where it goes
    pub top: f32,
    pub to: f32,
    /// How much of the clock shows at first
    pub seen: f32,
    /// How long it has been on the way to the desktop, in seconds
    pub way: f32,
}

/// The pictures that the graphics card holds for this window
#[derive(Default)]
struct Held(RefCell<Vec<Allocation>>);

impl Held {
    /// Iced loads large pictures in the background and draws without them until then. The desktop
    /// would show through that, so this waits for them once, before anything moves.
    fn keep(&self, scene: &Scene<'_>, renderer: &Renderer) {
        let paper = match &scene.paper.paint {
            Paint::Picture(picture) => Some(picture),
            Paint::Fill(_) => None,
        };
        let clock = scene.clock.into_iter().flat_map(Clock::pictures);
        let all: Vec<_> = paper.into_iter().chain(clock).collect();
        let mut held = self.0.borrow_mut();
        let known = held.iter().map(|it| it.handle().id());
        if known.eq(all.iter().map(|it| it.id())) {
            return;
        }
        let load = |picture| {
            let picture = renderer.load_image(picture);
            picture.inspect_err(|why| eprintln!("A picture can't be shown: {why}"))
        };
        // What stays is only let go after it is held again
        *held = all.into_iter().flat_map(load).collect();
    }
}

impl Widget<Message, Theme, Renderer> for Scene<'_> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Held>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Held::default())
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Length::Fill)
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
        tree.state.downcast_ref::<Held>().keep(self, renderer);
        let area = layout.bounds();
        let gone = part(self.way, 0.3, 0.65);
        let shown = 1.0 - gone * gone * (3.0 - 2.0 * gone);
        let whole = Quad {
            bounds: area,
            ..Quad::default()
        };
        match &self.paper.paint {
            Paint::Picture(picture) => {
                let picture = Image::new(picture).opacity(shown);
                renderer.draw_image(picture, area, area);
            }
            Paint::Fill(fill) => renderer.fill_quad(whole, fill.scale_alpha(shown)),
        }
        if self.paper.dim > 0.0 {
            let dim = Color::BLACK.scale_alpha(self.paper.dim * shown);
            renderer.with_layer(area, |renderer| renderer.fill_quad(whole, dim));
        }
        let Some(clock) = self.clock else {
            return;
        };
        let shown = self.seen * (1.0 - part(self.way, 0.3, 0.55));
        let go = glide(part(self.way, 0.0, 0.6));
        let size = 1.0 + (SMALL - 1.0) * go;
        let from = self.top + CLOCK.height / 2.0;
        let middle = from + (self.to - from) * go;
        let bounds = Rectangle {
            x: area.center_x() - CLOCK.width * size / 2.0,
            y: area.y + middle - CLOCK.height * size / 2.0,
            width: CLOCK.width * size,
            height: CLOCK.height * size,
        };
        if shown > 0.0 {
            // Between two pixels if it has to be, so that it doesn't jump from one to the next
            let picture = Image::new(clock.at(size)).opacity(shown).snap(go == 0.0);
            renderer.with_layer(area, |renderer| renderer.draw_image(picture, bounds, area));
        }
    }
}

impl<'a> From<Scene<'a>> for Element<'a, Message> {
    fn from(scene: Scene<'a>) -> Self {
        Self::new(scene)
    }
}

/// Starts fast and arrives slowly: `cubic-bezier(.3, .7, .2, 1)`
fn glide(way: f32) -> f32 {
    let curve = |one: f32, two: f32, at: f32| {
        let left = 1.0 - at;
        3.0 * left * left * at * one + 3.0 * left * at * at * two + at * at * at
    };
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..18 {
        let middle = f32::midpoint(low, high);
        if curve(0.3, 0.2, middle) < way {
            low = middle;
        } else {
            high = middle;
        }
    }
    if way >= 1.0 {
        1.0
    } else if way <= 0.0 {
        0.0
    } else {
        curve(0.7, 1.0, low)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glides_from_start_to_end() {
        assert_eq!((glide(0.0), glide(1.0)), (0.0, 1.0));
        let steps: Vec<f32> = (0..=20).map(|step| glide(step as f32 / 20.0)).collect();
        assert!(steps.is_sorted());
        assert!(steps[5] > 0.55, "it is fast at first: {}", steps[5]);
    }
}
