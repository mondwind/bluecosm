//! An on/off switch. It only shows the state: the row around it takes the click.

use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::{Tree, tree},
    },
    border, window,
};

use crate::motion::{Motion, mix};

const SIZE: Size = Size::new(38.0, 22.0);
const KNOB: f32 = 16.0;
const EDGE: f32 = 3.0;

pub struct Switch {
    pub on: bool,
    /// Its colours when it is off and when it is on
    pub track: (Color, Color),
    pub knob: (Color, Color),
}

struct State {
    motion: Motion,
    now: Instant,
}

impl<M> Widget<M, Theme, Renderer> for Switch {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            motion: Motion::new(f32::from(u8::from(self.on)), 200),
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
        _: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<State>();
            state.motion.go(f32::from(u8::from(self.on)), *now);
            state.now = *now;
            if state.motion.is_moving(*now) {
                shell.request_redraw();
            }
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
        let progress = state.motion.at(state.now);
        let bounds = layout.bounds();
        let mut pill = |bounds: Rectangle, (off, on): (Color, Color)| {
            let quad = Quad {
                bounds,
                border: border::rounded(bounds.height / 2.0),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, between(off, on, progress));
        };
        pill(bounds, self.track);
        let knob = Rectangle {
            x: bounds.x + mix(EDGE, SIZE.width - KNOB - EDGE, progress),
            y: bounds.y + EDGE,
            width: KNOB,
            height: KNOB,
        };
        pill(knob, self.knob);
    }
}

/// A colour on the way from one to another
pub fn between(from: Color, to: Color, progress: f32) -> Color {
    Color {
        r: mix(from.r, to.r, progress),
        g: mix(from.g, to.g, progress),
        b: mix(from.b, to.b, progress),
        a: mix(from.a, to.a, progress),
    }
}

impl<'a, M: 'a> From<Switch> for Element<'a, M> {
    fn from(switch: Switch) -> Self {
        Self::new(switch)
    }
}
