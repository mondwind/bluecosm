//! Something to do, with the ring to tick it off. The ring fills, the tick is written into it, and a line
//! goes through the words.

use bluecosm_ui::kit::IconExt as _;
use std::time::Instant;

use iced::{
    Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::{Quad, Style},
        svg::{self, Renderer as _, Svg},
        text::{self, Renderer as _, Text},
        widget::{Tree, tree},
    },
    alignment, border, window,
};

use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, part};
use bluecosm_ui::widgets::live::Link;
use bluecosm_ui::widgets::switch::between;

const HEIGHT: f32 = 20.0;
const RING: f32 = 18.0;
const TICK: f32 = 12.0;
/// How long all of it takes, in milliseconds
const WRITE: u64 = 420;

pub struct Ticked {
    pub kit: Colors,
    pub words: String,
    pub size: f32,
    /// Between the ring and the words
    pub apart: f32,
    pub is_done: bool,
    /// Knows whether the pointer is on it. The ring then shows a hint of the tick.
    pub link: Link,
}

struct State {
    done: Motion,
    now: Instant,
}

impl<M> Widget<M, Theme, Renderer> for Ticked {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            done: Motion::new(f32::from(u8::from(self.is_done)), WRITE),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, HEIGHT)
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
            state.done.go(f32::from(u8::from(self.is_done)), *now);
            if state.done.is_moving(*now) {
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
        let bounds = layout.bounds();
        let Some(visible) = bounds.intersection(viewport) else {
            return;
        };
        let state = tree.state.downcast_ref::<State>();
        let done = state.done.at(state.now);
        let kit = self.kit;
        let middle = Point::new(bounds.x + RING / 2.0, bounds.center_y());
        let area = |size: f32| {
            let corner = Point::new(middle.x - size / 2.0, middle.y - size / 2.0);
            Rectangle::new(corner, Size::new(size, size))
        };
        let mut round = |size: f32, line: f32, fill: Color, color: Color| {
            let quad = Quad {
                bounds: area(size),
                border: border::rounded(size / 2.0).color(color).width(line),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, fill);
        };
        let filled = part(done, 0.0, 0.5);
        let line = between(kit.dots_color(), kit.accent_color(), filled);
        round(RING, 1.5, Color::TRANSPARENT, line);
        if filled > 0.0 {
            let fill = kit.accent_color();
            round(RING * filled, 0.0, fill, Color::TRANSPARENT);
        }

        let hint = self.link.light() * (1.0 - filled);
        let written = part(done, 0.35, 1.0);
        let ticks = [
            (hint, 1.0, kit.quiet_color()),
            (1.0, written, kit.on_accent()),
        ];
        for (opacity, share, color) in ticks {
            let tick = area(TICK);
            let shown = Rectangle {
                width: tick.width * share,
                ..tick
            };
            let Some(shown) = shown.intersection(&visible) else {
                continue;
            };
            if opacity > 0.0 && share > 0.0 {
                let picture = Svg::new(svg::Handle::from_memory(Icon::Check.bytes()));
                let picture = picture.color(color).opacity(opacity);
                renderer.with_layer(shown, |renderer| renderer.draw_svg(picture, tick, shown));
            }
        }

        let x = bounds.x + RING + self.apart;
        let words = Text {
            content: self.words.clone(),
            bounds: Size::new(bounds.width, HEIGHT),
            size: Pixels(self.size),
            line_height: text::LineHeight::default(),
            font: kit.font(),
            align_x: text::Alignment::Left,
            align_y: alignment::Vertical::Center,
            shaping: text::Shaping::Advanced,
            wrapping: text::Wrapping::None,
        };
        let ink = between(kit.text(), kit.quiet_color(), done);
        renderer.fill_text(words, Point::new(x, middle.y), ink, visible);
        let through = Rectangle {
            x,
            y: middle.y.round(),
            width: kit.width(&self.words, self.size) * part(done, 0.2, 1.0),
            height: 1.0,
        };
        if through.width > 0.0 {
            let quad = Quad {
                bounds: through,
                ..Quad::default()
            };
            renderer.fill_quad(quad, ink);
        }
    }
}

impl<'a, M: 'a> From<Ticked> for Element<'a, M> {
    fn from(ticked: Ticked) -> Self {
        Element::new(ticked)
    }
}
