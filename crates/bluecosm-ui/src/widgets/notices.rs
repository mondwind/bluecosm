//! The controls of the Notifications page: a screen in miniature with its banners, and the line from
//! one noon to the next.

use crate::kit::IconExt as _;
use iced::{
    Color, Element, Event, Length, Rectangle, Renderer, Shadow, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{self, Renderer as _, Svg},
        widget::{Tree, tree},
    },
    alignment::Horizontal,
    border, touch,
    widget::{button, column, container, row, space, stack, text},
};

use crate::kit::{Colors, Icon};
use crate::widgets::dots::{BAR, DOT, Dots, GAP, HEIGHT, Progress, STEP, pill, value_at};
use crate::widgets::drawing::Drawing;
use crate::widgets::hands::at;
use crate::widgets::page::{EDGE, MEDIUM, START};
use bluecosm_core::attempt::Line;
use bluecosm_core::hardware::banners::Place;

const SCREEN: Size = Size::new(236.0, 132.0);
const BANNER: Size = Size::new(112.0, 21.0);
/// From one banner to the next
const APART: f32 = 24.0;

/// A banner in the picture
pub struct Banner {
    /// From where it is in the row: 0 is the first one, next to the edge
    pub place: f32,
    /// How much of its time is left. None if it stays.
    pub left: Option<f32>,
    pub shown: f32,
}

/// The screen in miniature
pub struct Notices<'a> {
    pub place: Place,
    pub banners: &'a [Banner],
    /// How many there can be, which shows while there are none
    pub most: u32,
    /// How far everything is quiet, and what it says then
    pub quiet: f32,
    pub held: String,
    pub caption: String,
}

/// Where the first of this many banners is, and how far it is to the next one
fn row_of(place: Place, count: usize) -> ([f32; 2], f32) {
    const TOP: f32 = 16.0;
    const MARGIN: f32 = 5.0;
    let x = f32::from(place.across) / 2.0 * (SCREEN.width - BANNER.width - 2.0 * MARGIN) + MARGIN;
    let last = SCREEN.height - BANNER.height - MARGIN;
    match place.down {
        0 => ([x, TOP], APART),
        1 => {
            let all = count as f32 * APART - (APART - BANNER.height);
            ([x, (SCREEN.height - all) / 2.0], APART)
        }
        _ => ([x, last], -APART),
    }
}

impl Colors {
    pub fn notices<'a, M: Clone + 'a>(
        self,
        notices: &Notices<'_>,
        test: M,
        width: f32,
    ) -> Element<'a, M> {
        let screen = Drawing::new(SCREEN.width, SCREEN.height)
            .shape(
                [0.0, 0.0, SCREEN.width, SCREEN.height],
                10,
                Color::TRANSPARENT,
            )
            .outlined(self.line, 1.0)
            .shape(
                [1.0, 1.0, SCREEN.width - 2.0, 8.0],
                border::radius(0).top(9),
                self.off,
            );
        let mut layers = stack![Element::from(screen)]
            .width(SCREEN.width)
            .height(SCREEN.height);
        let awake = 1.0 - notices.quiet;
        if notices.banners.is_empty() && awake > 0.0 {
            // Places where they will be
            let count = notices.most.min(4);
            let ([x, y], apart) = row_of(notices.place, count as usize);
            let mut places = Drawing::new(SCREEN.width, SCREEN.height);
            for index in 0..count {
                let y = y + index as f32 * apart;
                places = places
                    .shape([x, y, BANNER.width, BANNER.height], 6, Color::TRANSPARENT)
                    .outlined(self.dots.scale_alpha(0.45 * awake), 1.0)
                    .shape([x + 6.0, y + 6.5, 8.0, 8.0], 3, self.off.scale_alpha(awake));
            }
            layers = layers.push(places);
        }
        let ([x, y], apart) = row_of(notices.place, notices.banners.len());
        for banner in notices.banners {
            let y = y + banner.place * apart;
            layers = layers.push(at([x, y], self.small_banner(banner, awake)));
        }
        if notices.quiet > 0.0 {
            let fade = |color: Color| color.scale_alpha(notices.quiet);
            let quiet = column![
                self.sized(Icon::Dark, fade(self.accent), 22.0),
                self.words(notices.held.clone(), 11.0, fade(self.quiet)),
            ]
            .spacing(6)
            .align_x(iced::Center);
            let quiet = container(quiet).center(Length::Fill);
            layers = layers.push(quiet);
        }
        let test = button(
            container(self.words(crate::fl!("common-notices-send-test"), 13.0, self.text))
                .center_y(32),
        )
        .on_press(test)
        .padding([0, 16])
        .height(32)
        .style(move |_: &Theme, status| button::Style {
            background: Some(match status {
                button::Status::Active => self.tint.into(),
                _ => crate::widgets::switch::between(self.tint, self.text, 0.08).into(),
            }),
            border: border::rounded(16.0_f32.min(self.round)),
            ..button::Style::default()
        });
        let (picture, height): (Element<'a, M>, f32) = if self.is_narrow {
            let both = column![layers, test].spacing(10).align_x(iced::Center);
            (both.into(), SCREEN.height + 44.0)
        } else {
            let both = row![layers, test].spacing(26).align_y(iced::Center);
            (both.into(), SCREEN.height + 2.0)
        };
        self.scene((picture, height), notices.caption.clone(), width)
    }

    fn small_banner<'a, M: 'a>(self, banner: &Banner, awake: f32) -> Element<'a, M> {
        let shown = banner.shown * awake;
        let fade = |color: Color| color.scale_alpha(shown);
        let look = Drawing::new(BANNER.width, BANNER.height)
            .shape([0.0, 0.0, BANNER.width, BANNER.height], 6, fade(self.hover))
            .outlined(fade(self.line), 1.0)
            .shape([6.0, 6.5, 8.0, 8.0], 3, fade(self.accent));
        let words = self.words(
            crate::fl!("common-notices-test-title"),
            9.5,
            fade(self.text),
        );
        let left = banner.left.map(|left| {
            let line = Progress {
                line: Line {
                    filled: left,
                    shown,
                    failed: false,
                },
                full: self.accent,
                empty: Color::TRANSPARENT,
                high: None,
            };
            at(
                [5.0, 17.5],
                container(Element::from(line)).width(BANNER.width - 10.0),
            )
        });
        stack![Element::from(look), at([19.0, 4.0], words)]
            .push(left)
            .width(BANNER.width)
            .height(BANNER.height)
            .into()
    }

    /// Quiet hours, on a line from noon to noon. The places on it are half hours.
    pub fn night<'a, M: 'a>(
        self,
        words: String,
        (from, to): (u32, u32),
        on_change: impl Fn(u32, u32) -> M + 'a,
    ) -> Element<'a, M> {
        let line = Night {
            ends: [from, to],
            colors: self,
            on_change: Box::new(on_change),
        };
        let time = |words, side, portion| {
            container(self.words(words, 11.0, self.quiet))
                .width(Length::FillPortion(portion))
                .align_x(side)
        };
        let times = row![
            time(crate::fl!("common-noon"), Horizontal::Left, 1),
            time("18:00".to_owned(), Horizontal::Center, 2),
            time(crate::fl!("common-midnight"), Horizontal::Center, 2),
            time("06:00".to_owned(), Horizontal::Center, 2),
            time(crate::fl!("common-noon"), Horizontal::Right, 1),
        ];
        let line = container(Element::new(line)).padding([0, 12]);
        container(column![self.words(words, MEDIUM, self.quiet), line, times].spacing(2))
            .padding(iced::padding::left(START).right(EDGE).bottom(8))
            .into()
    }

    /// A line with what it is set to after it, and a mark at the usual place if there is one
    pub fn amount<'a, M: 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: String,
        places: [u32; 2],
        usual: Option<u32>,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        self.amount_for((name, 132.0), (value, ""), places, usual, on_change)
    }

    /// The same with this much room for the name, and enough for a value that may be longer
    pub fn amount_for<'a, M: 'a>(
        self,
        name: (impl text::IntoFragment<'a>, f32),
        (value, longest): (String, &str),
        places: [u32; 2],
        usual: Option<u32>,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        self.amount_until(name, (value, longest), places, usual, on_change, None)
    }

    /// The same for something that only changes once the line is let go
    pub fn amount_until<'a, M: 'a>(
        self,
        name: (impl text::IntoFragment<'a>, f32),
        (value, longest): (String, &str),
        [at, most]: [u32; 2],
        usual: Option<u32>,
        on_change: impl Fn(u32) -> M + 'a,
        on_release: Option<M>,
    ) -> Element<'a, M> {
        let room = self.width(longest, MEDIUM).ceil().max(54.0);
        let line = Dots::new(at, most, self.accent, self.dots, self.text, on_change).on_page();
        let line = line.released(on_release);
        let line = match usual {
            Some(usual) => line.marked(usual, self.accent),
            None => line,
        };
        let value = container(self.words(value, MEDIUM, self.quiet)).align_right(room);
        self.line_row(None, name, row![line, value], 40.0)
    }

    /// Something about the row above, which slides open with what is under it
    pub fn below<'a, M: 'a>(self, words: String, more: Option<Element<'a, M>>) -> Element<'a, M> {
        let words = text(words).size(MEDIUM).font(self.font).color(self.quiet);
        let words = container(words).padding(iced::padding::left(START).right(EDGE).bottom(6));
        column![words].push(more).push(space().height(2)).into()
    }
}

/// How many half hours there are from one noon to the next
pub const HALVES: u32 = 48;

/// The place on the line of a minute of the day. The noon at its end is for an end.
pub fn half_of(minute: u32, is_end: bool) -> u32 {
    match (minute + 12 * 60) % (24 * 60) / 30 {
        0 if is_end => HALVES,
        half => half,
    }
}

pub fn minute_of(half: u32) -> u32 {
    (12 * 60 + half * 30) % (24 * 60)
}

/// A line with a knob at both ends of what is on
struct Night<'a, M> {
    ends: [u32; 2],
    colors: Colors,
    on_change: Box<dyn Fn(u32, u32) -> M + 'a>,
}

#[derive(Default)]
struct Drag {
    /// The knob that moves
    end: Option<usize>,
}

const KNOB: f32 = 25.0;

/// The knob that is nearer to this place, and where the ends are once it is there. They stay apart.
fn moved(ends: [u32; 2], held: Option<usize>, half: u32) -> (usize, [u32; 2]) {
    let [from, to] = ends;
    let end = held.unwrap_or_else(|| usize::from(half.abs_diff(to) < half.abs_diff(from)));
    let ends = if end == 0 {
        [half.min(to - 1), to]
    } else {
        [from, half.max(from + 1)]
    };
    (end, ends)
}

impl<M> Widget<M, Theme, Renderer> for Night<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Drag>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Drag::default())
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
        let drag = tree.state.downcast_mut::<Drag>();
        let bounds = layout.bounds();
        let starts = match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                // The knobs reach past the ends
                cursor.is_over(bounds.expand(KNOB / 2.0))
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => false,
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                drag.end = None;
                return;
            }
            _ => return,
        };
        if !starts && drag.end.is_none() {
            return;
        }
        let Some(position) = cursor.land().position() else {
            return;
        };
        let half = value_at(position.x - bounds.x, bounds.width, HALVES);
        let (end, ends) = moved(self.ends, drag.end, half);
        drag.end = Some(end);
        if ends != self.ends {
            self.ends = ends;
            shell.publish((self.on_change)(ends[0], ends[1]));
        }
        shell.capture_event();
        shell.request_redraw();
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
        let Some(visible) = bounds.expand(KNOB / 2.0).intersection(viewport) else {
            return;
        };
        let place = |half: u32| bounds.width * half as f32 / HALVES as f32;
        let [from, to] = self.ends.map(place);
        let kit = self.colors;
        for index in 0..=(bounds.width / STEP) as u32 {
            let x = index as f32 * STEP;
            if x < from - KNOB / 2.0 - GAP || x > to + KNOB / 2.0 + GAP {
                pill(renderer, bounds, x, Size::new(DOT, DOT), kit.dots);
            }
        }
        pill(
            renderer,
            bounds,
            from,
            Size::new(to - from, BAR),
            kit.accent,
        );
        for (middle, icon) in [(from, Icon::Dark), (to, Icon::Brightness)] {
            let area = Rectangle {
                x: bounds.x + middle - KNOB / 2.0,
                y: bounds.center_y() - KNOB / 2.0,
                width: KNOB,
                height: KNOB,
            };
            // Each on top of what is drawn before it
            renderer.with_layer(visible, |renderer| {
                let quad = Quad {
                    bounds: area,
                    border: border::rounded(KNOB / 2.0).color(kit.line).width(1),
                    shadow: Shadow {
                        color: Color::BLACK.scale_alpha(0.25),
                        offset: Vector::new(0.0, 1.0),
                        blur_radius: 4.0,
                    },
                    snap: false,
                };
                renderer.fill_quad(quad, kit.opaque().surface);
                let icon = Svg::new(svg::Handle::from_memory(icon.bytes())).color(kit.text);
                renderer.draw_svg(icon, area.shrink((KNOB - 13.0) / 2.0), visible);
            });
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
        if tree.state.downcast_ref::<Drag>().end.is_some() {
            mouse::Interaction::Grabbing
        } else if cursor.is_over(layout.bounds()) {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_day_starts_at_noon() {
        assert_eq!((half_of(22 * 60, false), half_of(7 * 60, true)), (20, 38));
        assert_eq!((half_of(12 * 60, false), half_of(12 * 60, true)), (0, 48));
        assert!((0..HALVES).all(|half| half_of(minute_of(half), false) == half));
    }

    #[test]
    fn the_nearer_knob_moves_and_they_stay_apart() {
        assert_eq!(moved([20, 38], None, 24), (0, [24, 38]));
        assert_eq!(moved([20, 38], None, 35), (1, [20, 35]));
        assert_eq!(moved([20, 38], Some(0), 45), (0, [37, 38]));
        assert_eq!(moved([20, 38], Some(1), 3), (1, [20, 21]));
    }

    #[test]
    fn banners_grow_away_from_the_edge() {
        let place = |across, down| Place {
            across,
            down,
            by_bell: true,
        };
        let (top, apart) = row_of(place(2, 0), 3);
        assert!(top[0] + BANNER.width < SCREEN.width && apart > 0.0);
        let (bottom, apart) = row_of(place(0, 2), 3);
        assert!(bottom[1] + BANNER.height < SCREEN.height && apart < 0.0);
    }
}
