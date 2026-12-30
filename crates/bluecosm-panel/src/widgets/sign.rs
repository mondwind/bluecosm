//! The symbol of something that can be on, on a small shape: round while it is off, and a leaf while it is
//! on. A new one starts round, so that it can be seen to turn into a leaf.

use bluecosm_ui::kit::IconExt as _;
use std::time::Instant;

use iced::{
    Element, Event, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::{Quad, Style},
        svg::{self, Renderer as _, Svg},
        widget::{Tree, tree},
    },
    border,
    border::Radius,
    window,
};

use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, mix};
use bluecosm_ui::widgets::switch::between;

const SHARP: f32 = 5.0;
/// How long it takes to turn, in milliseconds
const TURN: u64 = 420;

pub struct Sign {
    pub kit: Colors,
    pub icon: Icon,
    pub is_on: bool,
    pub size: f32,
    /// Of the symbol
    pub symbol: f32,
}

struct State {
    on: Motion,
    now: Instant,
}

impl<M> Widget<M, Theme, Renderer> for Sign {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            on: Motion::new(0.0, TURN),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.size), Length::Fixed(self.size))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, self.size, self.size)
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
            state.now = *now;
            state.on.go(f32::from(u8::from(self.is_on)), *now);
            if state.on.is_moving(*now) {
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
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_ref::<State>();
        let on = state.on.at(state.now);
        let (kit, bounds) = (self.kit, layout.bounds());
        let round = self.size / 2.0;
        let turning = mix(round, SHARP, on);
        let corners = Radius {
            top_left: round,
            top_right: turning,
            bottom_right: round,
            bottom_left: turning,
        };
        let quad = Quad {
            bounds,
            border: border::rounded(corners),
            ..Quad::default()
        };
        renderer.fill_quad(quad, between(kit.hover_color(), kit.tint_color(), on));
        let ink = between(kit.quiet_color(), kit.accent_color(), on);
        let icon = Svg::new(svg::Handle::from_memory(self.icon.bytes())).color(ink);
        let area = bounds.shrink((self.size - self.symbol) / 2.0);
        renderer.draw_svg(icon, area, *viewport);
    }
}

impl<'a, M: 'a> From<Sign> for Element<'a, M> {
    fn from(sign: Sign) -> Self {
        Element::new(sign)
    }
}
