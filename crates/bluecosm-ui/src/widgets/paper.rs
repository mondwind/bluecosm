//! A strip of paper to try a pen on, and how hard it presses.

use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

use iced::{
    Color, Element, Length, Point, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border,
    widget::{column, container, mouse_area, row, stack},
};

use crate::kit::Colors;
use crate::motion::mix;
use crate::widgets::dots::Progress;
use crate::widgets::page::{EDGE, SMALL, START, TEXT};
use bluecosm_core::attempt::Line;

const HEIGHT: f32 = 58.0;
/// How thick a line is: for the lightest and the hardest press, and for something else than a pen
const THICK: [f32; 2] = [1.5, 9.5];
const EVEN: f32 = 2.5;
/// How many dots stay, the oldest go first
const MOST: usize = 4000;
/// After this pause a new line starts on a clean paper
const PAUSE: Duration = Duration::from_secs(3);

/// What is on the paper
#[derive(Debug, Default)]
pub struct Paper {
    ink: VecDeque<Dot>,
    last: Option<Dot>,
    is_drawing: bool,
    /// Whether a pen drew, which can press harder or less hard
    is_pen: bool,
    pressure: f32,
    lifted: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Dot {
    place: Point,
    size: f32,
}

#[derive(Debug, Clone, Copy)]
pub enum Pen {
    Move(Point),
    Down,
    Up,
}

impl Paper {
    /// Starts a line where the pen is.
    pub fn down(&mut self, now: Instant) {
        let rested = self
            .lifted
            .is_none_or(|lifted| now.saturating_duration_since(lifted) > PAUSE);
        if rested {
            self.ink.clear();
            self.is_pen = false;
        }
        self.is_drawing = true;
        self.last = None;
    }

    pub fn up(&mut self, now: Instant) {
        if self.is_drawing {
            self.is_drawing = false;
            self.pressure = 0.0;
            self.lifted = Some(now);
        }
    }

    pub fn is_drawing(&self) -> bool {
        self.is_drawing
    }

    /// The pen is here now. Its pressure is None if it isn't a pen.
    pub fn go(&mut self, place: Point, pressure: Option<f32>) {
        if !self.is_drawing {
            return;
        }
        self.is_pen |= pressure.is_some();
        self.pressure = pressure.unwrap_or(0.0).clamp(0.0, 1.0);
        let size = pressure.map_or(EVEN, |_| mix(THICK[0], THICK[1], self.pressure));
        let end = Dot { place, size };
        let start = self.last.unwrap_or(end);
        let way = place - start.place;
        // So close together that they make a line
        let steps = (way.x.hypot(way.y) / 0.8).ceil().max(1.0) as u16;
        for step in 1..=steps {
            let share = f32::from(step) / f32::from(steps);
            self.ink.push_back(Dot {
                place: start.place + way * share,
                size: mix(start.size, size, share),
            });
        }
        let old = self.ink.len().saturating_sub(MOST);
        self.ink.drain(..old);
        self.last = Some(end);
    }

    fn words(&self) -> String {
        if self.is_drawing {
            crate::fl!("common-paper-drawing")
        } else if self.is_pen {
            crate::fl!("common-paper-pressure-hint")
        } else {
            String::new()
        }
    }
}

impl Colors {
    pub fn paper<'a, M: Clone + 'a>(
        self,
        paper: &'a Paper,
        on_pen: impl Fn(Pen) -> M + 'a,
    ) -> Element<'a, M> {
        let [down, up] = [Pen::Down, Pen::Up].map(&on_pen);
        let hint = paper
            .ink
            .is_empty()
            .then(|| self.words(crate::fl!("common-paper-draw-here"), SMALL, self.quiet));
        let hint = hint.map(|hint| container(hint).center(Length::Fill));
        let sheet = Sheet {
            ink: &paper.ink,
            color: self.text,
        };
        let line = self.line;
        let sheet = container(stack![Element::from(sheet)].push(hint))
            .width(Length::Fill)
            .height(HEIGHT)
            .style(move |_: &Theme| container::Style {
                border: border::rounded(10).color(line).width(1),
                ..container::Style::default()
            });
        let sheet = mouse_area(sheet)
            .on_move(move |place| on_pen(Pen::Move(place)))
            .on_press(down)
            .on_release(up.clone())
            .on_exit(up)
            .interaction(iced::mouse::Interaction::Crosshair);
        let meter = Progress {
            line: Line {
                filled: paper.pressure,
                shown: 1.0,
                failed: false,
            },
            full: self.accent,
            empty: self.off,
            high: None,
        };
        let top = row![
            container(self.words(crate::fl!("common-paper-try-pen"), TEXT, self.text))
                .width(Length::Fill),
            self.words(paper.words(), SMALL, self.quiet)
        ]
        .align_y(iced::Center);
        let meter = row![
            container(self.words(crate::fl!("common-paper-pressure"), SMALL, self.quiet)).width(56),
            Element::from(meter)
        ]
        .spacing(10)
        .align_y(iced::Center);
        container(column![top, sheet, meter].spacing(8))
            .padding(iced::padding::top(4).right(EDGE).bottom(10).left(START))
            .into()
    }
}

struct Sheet<'a> {
    ink: &'a VecDeque<Dot>,
    color: Color,
}

impl<M> Widget<M, Theme, Renderer> for Sheet<'_> {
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
        viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let Some(visible) = bounds.shrink(1.0).intersection(viewport) else {
            return;
        };
        renderer.with_layer(visible, |renderer| {
            for dot in self.ink {
                let quad = Quad {
                    bounds: Rectangle {
                        x: bounds.x + dot.place.x - dot.size / 2.0,
                        y: bounds.y + dot.place.y - dot.size / 2.0,
                        width: dot.size,
                        height: dot.size,
                    },
                    border: border::rounded(dot.size / 2.0),
                    snap: false,
                    ..Quad::default()
                };
                renderer.fill_quad(quad, self.color);
            }
        });
    }
}

impl<'a, M: 'a> From<Sheet<'a>> for Element<'a, M> {
    fn from(sheet: Sheet<'a>) -> Self {
        Element::new(sheet)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_harder_press_is_thicker() {
        let mut paper = Paper::default();
        let now = Instant::now();
        paper.go(Point::new(5.0, 5.0), Some(0.5));
        assert!(paper.ink.is_empty(), "the pen isn't on the paper yet");
        paper.down(now);
        paper.go(Point::new(5.0, 5.0), Some(0.0));
        paper.go(Point::new(45.0, 5.0), Some(1.0));
        assert_eq!(paper.ink.len(), 51);
        assert_eq!((paper.ink[0].size, paper.ink[50].size), (1.5, 9.5));
        paper.up(now);
        assert_eq!(paper.pressure, 0.0);
        assert_eq!(paper.words(), crate::fl!("common-paper-pressure-hint"));
    }

    #[test]
    fn a_line_after_a_while_is_on_a_clean_paper() {
        let mut paper = Paper::default();
        let now = Instant::now();
        for (seconds, dots) in [(0, 1), (1, 2), (9, 1)] {
            let now = now + Duration::from_secs(seconds);
            paper.down(now);
            paper.go(Point::ORIGIN, None);
            paper.up(now);
            assert_eq!(paper.ink.len(), dots);
        }
        assert_eq!(paper.words(), "");
    }
}
