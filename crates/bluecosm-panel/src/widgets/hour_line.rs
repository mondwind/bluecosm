//! The line of the next hours in the weather: how warm it gets, and strokes where it rains. Pointing at
//! an hour chooses it.

use std::{fmt::Write as _, time::Instant};

use iced::{
    Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{self, Renderer as _, Svg},
        text::{self, Renderer as _, Text},
        widget::{Tree, tree},
    },
    alignment, border, window,
};

use bluecosm_core::locale::weather::{Moment, is_rain};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, mix};
use bluecosm_ui::widgets::switch::between;

const HEIGHT: f32 = 88.0;
/// Where the line may be, from the top
const TOP: f32 = 12.0;
const BOTTOM: f32 = 54.0;
/// The most room for a degree, so that a calm day looks calm
const DEGREE: f32 = 6.0;
const WORDS: f32 = 12.0;
/// The strokes for rain stand on the words
const FLOOR: f32 = 22.0;
const STROKE: f32 = 2.0;
const MILLIMETRE: f32 = 6.0;
const TALLEST: f32 = 30.0;
const MARK: f32 = 9.0;
/// How long the mark takes to another hour, in milliseconds
const GO: u64 = 300;

pub struct HourLine<'a, M> {
    pub kit: Colors,
    pub hours: &'a [Moment],
    /// What it says below each hour
    pub names: Vec<String>,
    pub chosen: usize,
    /// What pointing at an hour does. The first is now.
    pub on: fn(usize) -> M,
}

struct State {
    now: Instant,
    /// Which hour the mark is at, and how high it is there
    x: Motion,
    y: Motion,
}

impl<M> HourLine<'_, M> {
    fn y(&self, index: usize) -> f32 {
        let degrees = || self.hours.iter().map(|hour| hour.degrees);
        let most = degrees().fold(f32::MIN, f32::max);
        let range = most - degrees().fold(f32::MAX, f32::min);
        let degree = DEGREE.min((BOTTOM - TOP) / range.max(1.0));
        let middle = (BOTTOM - TOP - range * degree) / 2.0;
        let degrees = self.hours.get(index).map_or(most, |hour| hour.degrees);
        TOP + middle + (most - degrees) * degree
    }

    fn step(&self, bounds: Rectangle) -> f32 {
        bounds.width / self.hours.len().max(1) as f32
    }

    /// A smooth line through all hours
    fn picture(&self, width: f32) -> svg::Handle {
        let step = width / self.hours.len().max(1) as f32;
        let x = |index: usize| step * (index as f32 + 0.5);
        let mut path = format!("M0 {0}L{1} {0}", self.y(0), x(0));
        for index in 1..self.hours.len() {
            let middle = (x(index - 1) + x(index)) / 2.0;
            let (from, to) = (self.y(index - 1), self.y(index));
            // Writing to words can't fail
            let _ = write!(path, "C{middle} {from} {middle} {to} {} {to}", x(index));
        }
        let _ = write!(path, "L{width} {}", self.y(self.hours.len() - 1));
        let picture = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{HEIGHT}' \
             viewBox='0 0 {width} {HEIGHT}'><path d='{path}' fill='none' stroke='#fff' \
             stroke-width='1.5' stroke-linecap='round'/></svg>"
        );
        svg::Handle::from_memory(picture.into_bytes())
    }
}

impl<M> Widget<M, Theme, Renderer> for HourLine<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            now: Instant::now(),
            x: Motion::new(self.chosen as f32, GO),
            y: Motion::new(self.y(self.chosen), GO),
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
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                state.x.go(self.chosen as f32, *now);
                state.y.go(self.y(self.chosen), *now);
                if state.x.is_moving(*now) || state.y.is_moving(*now) {
                    shell.request_redraw();
                }
            }
            Event::Mouse(_) | Event::Touch(_) => {
                // Away from it, now counts again
                let at = cursor.position_in(bounds);
                let index = at.map_or(0, |at| (at.x / self.step(bounds)) as usize);
                let index = index.min(self.hours.len().saturating_sub(1));
                if index != self.chosen {
                    shell.publish((self.on)(index));
                }
            }
            _ => {}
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
        if self.hours.is_empty() {
            return;
        }
        let state = tree.state.downcast_ref::<State>();
        let kit = self.kit;
        let step = self.step(bounds);
        let x = |index: f32| bounds.x + step * (index + 0.5);

        let line = Svg::new(self.picture(bounds.width)).color(kit.dots_color());
        renderer.draw_svg(line, bounds, visible);

        let mut round = |x: f32, y: f32, size: Size, color: Color| {
            let quad = Quad {
                bounds: Rectangle::new(Point::new(x, y), size),
                border: border::rounded(size.width / 2.0),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, color);
        };
        for (index, hour) in self.hours.iter().enumerate() {
            if is_rain(hour.rain) {
                let height = (hour.rain * MILLIMETRE).clamp(STROKE, TALLEST);
                let y = bounds.y + HEIGHT - FLOOR - height;
                let size = Size::new(STROKE, height);
                // The one that the mark is above stands out
                let near = 1.0 - (state.x.at(state.now) - index as f32).abs().min(1.0);
                let color = kit.accent_color().scale_alpha(mix(0.5, 1.0, near));
                round(x(index as f32) - STROKE / 2.0, y, size, color);
            }
        }
        let y = bounds.y + state.y.at(state.now) - MARK / 2.0;
        let mark = x(state.x.at(state.now)) - MARK / 2.0;
        round(mark, y, Size::new(MARK, MARK), kit.accent_color());

        for (index, name) in self.names.iter().enumerate() {
            let words = Text {
                content: name.clone(),
                bounds: Size::new(step, WORDS * 1.4),
                size: Pixels(WORDS),
                line_height: text::LineHeight::default(),
                font: kit.font(),
                align_x: text::Alignment::Center,
                align_y: alignment::Vertical::Bottom,
                shaping: text::Shaping::Basic,
                wrapping: text::Wrapping::None,
            };
            let near = 1.0 - (state.x.at(state.now) - index as f32).abs().min(1.0);
            let color = between(kit.quiet_color(), kit.text(), near);
            let at = Point::new(x(index as f32), bounds.y + HEIGHT);
            renderer.fill_text(words, at, color, visible);
        }
    }
}

impl<'a, M: 'a> From<HourLine<'a, M>> for Element<'a, M> {
    fn from(line: HourLine<'a, M>) -> Self {
        Element::new(line)
    }
}
