//! The line of a song: a wave up to where it is, and dots for the rest, between how far it is and how
//! long it is. The wave runs while the song plays and lies flat while it doesn't.
//!
//! It draws itself for as long as it is on screen and the song plays, without any messages.

use std::{
    fmt::Write as _,
    sync::LazyLock,
    time::{Duration, Instant},
};

use iced::{
    Color, Element, Event, Length, Pixels, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Clipboard, Layout, Renderer as _, Shell, Widget, layout, mouse,
        renderer::Style,
        svg::{self, Renderer as _, Svg},
        text::{self, Renderer as _, Text},
        widget::{Tree, tree},
    },
    alignment, touch, window,
};

use bluecosm_core::locale::timer::clock;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, mix};
use bluecosm_ui::services::players::Song;
use bluecosm_ui::widgets::dots::pill;
use bluecosm_ui::widgets::switch::between;

const HEIGHT: f32 = 28.0;
/// The room for a time at each end
const TIME: f32 = 40.0;
const WORDS: f32 = 12.0;
/// One wave, how many are in the picture, and how long one takes to pass, in seconds
const WAVE: f32 = 24.0;
const WAVES: usize = 56;
const PASS: f32 = 1.5;
/// It moves half a pixel in this time, so it looks smooth without being drawn for every frame
const FRAME: Duration = Duration::from_millis(33);
/// How long the wave takes to lie down, in milliseconds
const LIE: u64 = 450;
/// How high the line is when it is flat, and the dots after it
const FLAT: f32 = 3.0;
const DOT: f32 = 2.0;
/// How thick the wave is
const THICK: f32 = 2.5;
/// The same under the pointer, up to which the dots show where a click goes
const FLAT_LIT: f32 = 5.0;
const DOT_LIT: f32 = 4.0;
/// How long that takes, in milliseconds
const LIGHT: u64 = 150;
const STEP: f32 = 6.0;
const HANDLE: Size = Size::new(3.0, 18.0);

static PICTURE: LazyLock<svg::Handle> = LazyLock::new(|| {
    let width = WAVE * WAVES as f32;
    let mut path = String::from("M0 14");
    for _ in 0..WAVES {
        // Writing to words can't fail
        let _ = write!(path, "q6 -5 12 0q6 5 12 0");
    }
    let picture = format!(
        "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='28' \
         viewBox='0 0 {width} 28'><path d='{path}' fill='none' stroke='#fff' \
         stroke-width='{THICK}'/></svg>"
    );
    svg::Handle::from_memory(picture.into_bytes())
});

pub struct SongLine<'a, M> {
    pub kit: Colors,
    pub song: &'a Song,
    /// What going to another place does
    pub go: fn(Duration) -> M,
}

struct State {
    now: Instant,
    wave: Motion,
    /// Where it is dragged to, from 0 to 1
    drag: Option<f32>,
    light: Motion,
    /// Where the pointer is on the line, or was last
    pointer: f32,
    is_pointed: bool,
}

impl<M> SongLine<'_, M> {
    fn line(bounds: Rectangle) -> Rectangle {
        Rectangle {
            x: bounds.x + TIME,
            width: (bounds.width - 2.0 * TIME).max(1.0),
            ..bounds
        }
    }
}

impl<M> Widget<M, Theme, Renderer> for SongLine<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State {
            now: Instant::now(),
            wave: Motion::new(f32::from(u8::from(self.song.is_playing)), LIE),
            drag: None,
            light: Motion::new(0.0, LIGHT),
            pointer: 0.0,
            is_pointed: false,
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
        let line = Self::line(layout.bounds());
        let Some(length) = self.song.length else {
            return;
        };
        let can_go = self.song.track.is_some();
        if matches!(event, Event::Mouse(_)) {
            let at = cursor.position_over(line).filter(|_| can_go);
            if let Some(at) = at {
                state.pointer = at.x - line.x;
            }
            if at.is_some() || state.is_pointed {
                shell.request_redraw();
            }
            state.is_pointed = at.is_some();
        }
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                let is_playing = f32::from(u8::from(self.song.is_playing));
                state.wave.go(is_playing, *now);
                state.light.go(f32::from(u8::from(state.is_pointed)), *now);
                if state.wave.is_moving(*now) || state.light.is_moving(*now) {
                    shell.request_redraw();
                } else if self.song.is_playing {
                    shell.request_redraw_at(*now + FRAME);
                }
                return;
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. })
                if can_go && cursor.is_over(line) =>
            {
                state.drag = Some(0.0);
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. })
                if state.drag.is_some() => {}
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. }) => {
                if let Some(share) = state.drag.take() {
                    shell.publish((self.go)(length.mul_f32(share)));
                    shell.capture_event();
                    shell.request_redraw();
                }
                return;
            }
            _ => return,
        }
        if let Some(at) = cursor.land().position() {
            state.drag = Some(((at.x - line.x) / line.width).clamp(0.0, 1.0));
        }
        shell.capture_event();
        shell.request_redraw();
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
        let kit = self.kit;
        let line = Self::line(bounds);
        let place = self.song.place(state.now);
        let share = self.song.length.map_or(0.0, |length| {
            state
                .drag
                .unwrap_or(place.as_secs_f32() / length.as_secs_f32())
        });
        let place = match (state.drag, self.song.length) {
            (Some(share), Some(length)) => length.mul_f32(share),
            _ => place,
        };
        let width = line.width * share;

        let mut write = |time: Duration, align_x, x| {
            let words = Text {
                content: clock(time, false),
                bounds: Size::new(TIME, HEIGHT),
                size: Pixels(WORDS),
                line_height: text::LineHeight::default(),
                font: kit.font(),
                align_x,
                align_y: alignment::Vertical::Center,
                shaping: text::Shaping::Basic,
                wrapping: text::Wrapping::None,
            };
            let at = Point::new(x, bounds.center_y());
            renderer.fill_text(words, at, kit.quiet_color(), visible);
        };
        write(place, text::Alignment::Left, bounds.x);
        if let Some(length) = self.song.length {
            write(length, text::Alignment::Right, bounds.x + bounds.width);
        }

        // From the far end, so that they stay where they are
        let mut x = line.width - DOT;
        let light = state.light.at(state.now);
        while x > width + STEP {
            // The last of them grows while the pointer comes
            let near = ((state.pointer - x) / STEP + 0.5).clamp(0.0, 1.0) * light;
            let size = mix(DOT, DOT_LIT, near);
            let color = between(kit.dots_color(), kit.accent_color(), near);
            pill(
                renderer,
                line,
                x - (size - DOT) / 2.0,
                Size::new(size, size),
                color,
            );
            x -= STEP;
        }
        let height = state.wave.at(state.now);
        if height < 0.1 {
            pill(
                renderer,
                line,
                0.0,
                Size::new(width, mix(FLAT, FLAT_LIT, light)),
                kit.accent_color(),
            );
        } else {
            let played = Rectangle { width, ..line };
            self.draw_wave(renderer, played, height, place, visible);
        }
        if state.drag.is_some() {
            let x = (width - HANDLE.width / 2.0).clamp(0.0, line.width - HANDLE.width);
            pill(renderer, line, x, HANDLE, kit.text());
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _: &Rectangle,
        _: &Renderer,
    ) -> mouse::Interaction {
        let can_go = self.song.track.is_some() && self.song.length.is_some();
        if tree.state.downcast_ref::<State>().drag.is_some() {
            mouse::Interaction::Grabbing
        } else if can_go && cursor.is_over(Self::line(layout.bounds())) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::None
        }
    }
}

/// How high the wave of the picture is after this many waves
fn curve(waves: f32) -> f32 {
    let half = waves.fract() * 2.0;
    let way = half.fract();
    let up = 10.0 * way * (1.0 - way);
    if half < 1.0 { up } else { -up }
}

impl<M> SongLine<'_, M> {
    fn draw_wave(
        &self,
        renderer: &mut Renderer,
        area: Rectangle,
        height: f32,
        place: Duration,
        visible: Rectangle,
    ) {
        let Some(area) = area.intersection(&visible) else {
            return;
        };
        let phase = (place.as_secs_f32() / PASS).fract();
        let color: Color = self.kit.accent_color();
        if height < 1.0 {
            // A picture only gets lower as a whole, so on its way the wave is made of dots
            let thick = mix(FLAT, THICK, height);
            for step in 0..area.width as usize {
                let x = step as f32;
                let up = curve(x / WAVE + phase) * height;
                let line = Rectangle {
                    y: area.y - up,
                    ..area
                };
                pill(renderer, line, x, Size::new(thick, thick), color);
            }
            return;
        }
        let picture = Rectangle {
            x: area.x - WAVE * phase,
            y: area.center_y() - HEIGHT / 2.0,
            width: WAVE * WAVES as f32,
            height: HEIGHT,
        };
        renderer.with_layer(area, |renderer| {
            renderer.draw_svg(Svg::new(PICTURE.clone()).color(color), picture, area);
        });
    }
}

impl<'a, M: 'a> From<SongLine<'a, M>> for Element<'a, M> {
    fn from(line: SongLine<'a, M>) -> Self {
        Element::new(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dots_lie_where_the_wave_is() {
        assert_eq!(curve(0.0), 0.0);
        assert_eq!(curve(0.25), 2.5);
        assert_eq!(curve(0.75), -2.5);
        assert!(curve(3.99).abs() < 0.3);
    }
}
