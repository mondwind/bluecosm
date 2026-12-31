//! The parts of the Sound page: volumes, the balance, what a microphone hears and who plays.

use std::{
    f32::consts::PI,
    time::{Duration, Instant},
};

use iced::{
    Alignment, Color, Element, Event, Length, Rectangle, Renderer, Size, Theme, Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout,
        mouse::{self, Cursor},
        renderer::{Quad, Renderer as _, Style},
        widget::{Tree, tree},
    },
    border,
    widget::{button, column, container, image, mouse_area, row, space, svg},
    window,
};

use crate::apps::Picture;
use crate::kit::{Colors, Icon};
use crate::motion::{Motion, mix};
use crate::services::listen::Side;
use crate::widgets::dots::{Dots, Progress};
use crate::widgets::page::{EDGE, MEDIUM, SMALL, START, TEXT};
use crate::widgets::switch::between;
use bluecosm_core::attempt::Line;

/// The words in front of a line
const NAME: f32 = 125.0;
/// The number after a line, or what stands there instead
const NUMBER: f32 = 44.0;
const GAP: f32 = 10.0;
/// The symbol that mutes
const MUTE: f32 = 26.0;
const APP_NAME: f32 = 134.0;
/// Louder than what was recorded, which may sound worse
const LOUD: Color = iced::color!(0xe59a45);
/// From here a microphone hears too much
const TOO_MUCH: f32 = 0.86;

/// A volume that can be set
pub struct Volume<'a, M> {
    pub name: std::borrow::Cow<'a, str>,
    pub is_microphone: bool,
    pub value: u32,
    /// 150 if it is amplified
    pub max: u32,
    pub muted: bool,
    /// How much the pointer shows the number, from 0 to 1
    pub pointed: f32,
    pub set: Box<dyn Fn(u32) -> M + 'a>,
    pub mute: M,
    pub point: (M, M),
}

/// The volume of an app, and how far what else there is about it has slid open
pub struct AppVolume<'a, M> {
    pub volume: Volume<'a, M>,
    pub icon: Option<&'a Picture>,
    /// What it plays
    pub note: String,
    /// Whether nobody hears it
    pub still: bool,
    pub open: f32,
    pub more: M,
}

/// The balance, and the test of both sides
pub struct Balance<'a, M> {
    pub value: u32,
    pub set: Box<dyn Fn(u32) -> M + 'a>,
    /// The side that plays now, since this moment
    pub playing: Option<(Side, Instant)>,
    /// None stands for one side after the other
    pub test: Box<dyn Fn(Option<Side>) -> M + 'a>,
}

impl Colors {
    pub fn volume<'a, M: Clone + 'a>(self, volume: Volume<'a, M>) -> Element<'a, M> {
        let point = volume.point.clone();
        let before = START - 5.0;
        let mute = container(self.mute(&volume)).width(before).into();
        let name = (volume.name.clone(), NAME);
        let line = row(self.volume_line(volume));
        let content = self.line_row(Some((mute, before)), name, line, self.row);
        mouse_area(content)
            .on_enter(point.0)
            .on_exit(point.1)
            .into()
    }

    /// The symbol, which mutes
    fn mute<'a, M: Clone + 'a>(self, volume: &Volume<'a, M>) -> Element<'a, M> {
        let icon = match (volume.is_microphone, volume.muted, volume.value) {
            (true, true, _) => Icon::MicrophoneOff,
            (true, false, _) => Icon::Microphone,
            (false, muted, value) => Icon::of_volume(value, muted),
        };
        let ink = if volume.muted { self.quiet } else { self.text };
        self.press(
            container(self.sized(icon, ink, 18.0)).center(MUTE),
            volume.mute.clone(),
        )
        .padding(0)
        .style(move |_: &Theme, status| button::Style {
            background: (status != button::Status::Active).then(|| self.hover.into()),
            border: border::rounded(MUTE / 2.0),
            ..button::Style::default()
        })
        .into()
    }

    /// The line and its number
    fn volume_line<'a, M: Clone + 'a>(self, volume: Volume<'a, M>) -> [Element<'a, M>; 2] {
        let value = volume.value.min(volume.max);
        let high = value > 100 && !volume.muted;
        let (bar, loud) = if volume.muted {
            (self.dots, self.dots)
        } else {
            (self.accent, LOUD)
        };
        let line = Dots::new(value, volume.max, bar, self.dots, self.text, volume.set).on_page();
        let line = if volume.max > 100 {
            line.marked(100, loud)
        } else {
            line
        };
        let number = if volume.muted {
            crate::fl!("common-muted")
        } else {
            format!("{value}%")
        };
        let shown = if volume.muted || high {
            1.0
        } else {
            volume.pointed
        };
        let ink = if high { LOUD } else { self.quiet };
        let number = self.words(number, SMALL, ink.scale_alpha(shown));
        [line.into(), container(number).align_right(NUMBER).into()]
    }

    pub fn app_volume<'a, M: Clone + 'a>(self, app: AppVolume<'a, M>) -> Element<'a, M> {
        let point = app.volume.point.clone();
        let name = self.fit(&app.volume.name, TEXT, APP_NAME);
        let note = if app.volume.muted {
            crate::fl!("common-muted")
        } else {
            self.fit(&app.note, 11.5, APP_NAME - 15.0)
        };
        let note = row![
            self.playing(app.still || app.volume.muted),
            self.words(note, 11.5, self.quiet)
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        let words = column![self.words(name, TEXT, self.text), note]
            .spacing(2)
            .width(APP_NAME);
        let turn = self.arrow(Icon::ChevronDown, 15.0, app.open * PI);
        let more = self
            .press(container(turn).center(28), app.more)
            .padding(0)
            .style(move |_: &Theme, status| button::Style {
                background: (status != button::Status::Active).then(|| self.hover.into()),
                border: border::rounded(14),
                ..button::Style::default()
            });
        let start = row![self.mute(&app.volume), self.app_icon(app.icon, 22.0)]
            .spacing(GAP)
            .align_y(Alignment::Center);
        let line = row(self.volume_line(app.volume))
            .spacing(GAP)
            .align_y(Alignment::Center);
        let (content, height): (Element<'a, M>, f32) = if self.is_narrow {
            let top = row![start, words.width(Length::Fill), more]
                .spacing(GAP)
                .align_y(Alignment::Center);
            let line = container(line).padding(iced::padding::left(START - 5.0));
            (column![top, line].spacing(2).into(), 28.0)
        } else {
            let content = row![start, words, line, more]
                .spacing(GAP)
                .align_y(Alignment::Center);
            (content.into(), 4.0)
        };
        let content = container(content)
            .center_y(self.row + height)
            .padding(iced::padding::left(5).right(6));
        mouse_area(content)
            .on_enter(point.0)
            .on_exit(point.1)
            .into()
    }

    /// The icon of an app, or a plain one if it has none
    pub fn app_icon<'a, M: 'a>(self, icon: Option<&Picture>, size: f32) -> Element<'a, M> {
        match icon {
            Some(Picture::Svg(icon)) => svg(icon.clone()).width(size).height(size).into(),
            Some(Picture::Image(icon)) => image(icon.clone()).width(size).height(size).into(),
            None => container(self.sized(Icon::Apps, self.quiet, size * 0.6))
                .center(size)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(self.hover)
                        .border(border::rounded(size * 0.3))
                })
                .into(),
        }
    }

    /// Small bars that move while something plays
    pub fn playing<'a, M: 'a>(self, still: bool) -> Element<'a, M> {
        Element::new(Playing {
            still,
            color: self.accent,
        })
    }

    pub fn balance<'a, M: Clone + 'a>(self, balance: Balance<'a, M>) -> Element<'a, M> {
        let side = |side, name| {
            let on = balance.playing.is_some_and(|(playing, _)| playing == side);
            let ink = if on { self.accent } else { self.quiet };
            button(self.words(name, 11.5, ink))
                .on_press((balance.test)(Some(side)))
                .padding(0)
                .style(|_: &Theme, _| button::Style::default())
        };
        let (left, right) = (
            side(Side::Left, crate::fl!("common-left")),
            side(Side::Right, crate::fl!("common-right")),
        );
        let test = self.ink_button(crate::fl!("common-test"), self.accent, (balance.test)(None));
        let line = self
            .balance_line(balance.value, balance.set)
            .ringing(balance.playing);
        let line = row![
            container(left).width(30),
            line,
            container(right).align_right(30),
            container(test).align_right(NUMBER)
        ];
        self.line_row(None, (crate::fl!("common-balance"), NAME), line, self.row)
    }

    fn balance_line<'a, M: 'a>(self, value: u32, set: impl Fn(u32) -> M + 'a) -> Dots<'a, M> {
        /// How close to the middle counts as the middle
        const CLOSE: u32 = 5;
        let set = move |value: u32| {
            set(if value.abs_diff(100) <= CLOSE {
                100
            } else {
                value
            })
        };
        Dots::new(value, 200, self.accent, self.dots, self.text, set)
            .on_page()
            .balance()
    }

    /// The balance in what opens under an app
    pub fn small_balance<'a, M: 'a>(
        self,
        value: u32,
        set: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let content = row![
            container(self.words(crate::fl!("common-balance"), 13.0, self.text)).width(62),
            self.words(crate::fl!("common-left"), 11.5, self.quiet),
            self.balance_line(value, set),
            self.words(crate::fl!("common-right"), 11.5, self.quiet)
        ]
        .spacing(GAP)
        .align_y(Alignment::Center);
        container(content)
            .center_y(36)
            .padding(iced::padding::left(START).right(EDGE))
            .into()
    }

    /// What a microphone hears, from 0 to 1
    pub fn level<'a, M: 'a>(self, level: f32) -> Element<'a, M> {
        let line = Progress {
            line: Line {
                filled: level,
                shown: 1.0,
                failed: false,
            },
            full: self.accent,
            empty: self.track,
            high: Some((TOO_MUCH, LOUD)),
        };
        let line = row![line, space().width(NUMBER)];
        self.line_row(
            None,
            (crate::fl!("common-sound-input-level"), NAME),
            line,
            30.0,
        )
    }

    /// The way to the volumes of apps, with those that play now
    pub fn who_plays<'a, M: Clone + 'a>(
        self,
        apps: Vec<(Option<&Picture>, bool)>,
        message: M,
    ) -> Element<'a, M> {
        let quiet = apps.is_empty().then(|| {
            self.words(
                crate::fl!("common-sound-nothing-playing"),
                MEDIUM,
                self.quiet,
            )
        });
        let apps = apps.into_iter().map(|(icon, still)| {
            row![self.app_icon(icon, 20.0), self.playing(still)]
                .spacing(5)
                .align_y(Alignment::Center)
                .into()
        });
        let end = row(apps)
            .push(quiet)
            .push(self.sized(Icon::ChevronRight, self.quiet, 14.0))
            .spacing(GAP)
            .align_y(Alignment::Center);
        self.page_row(
            self.words(crate::fl!("common-sound-applications"), TEXT, self.text),
            end,
            self.row,
            message,
        )
    }
}

/// Three bars that move like music
struct Playing {
    still: bool,
    color: Color,
}

struct Dance {
    /// 1 while it moves
    moves: Motion,
    now: Instant,
    start: Instant,
}

impl Playing {
    const BAR: Size = Size::new(2.0, 11.0);
    const GAP: f32 = 2.0;
    /// How long one round takes in seconds, and where in it each bar is
    const ROUND: f32 = 1.1;
    const AHEAD: [f32; 3] = [0.0, 0.55, 0.25];
    /// How high the bars are when nothing plays
    const LOW: f32 = 0.22;
    /// It doesn't need every frame of the screen
    const STEP: Duration = Duration::from_millis(33);

    /// How high a bar is at this part of the round
    fn height(part: f32) -> f32 {
        const STOPS: [(f32, f32); 4] = [(0.0, 0.3), (0.35, 1.0), (0.7, 0.55), (1.0, 0.3)];
        let next = STOPS.iter().position(|(stop, _)| *stop > part);
        let next = next.unwrap_or(STOPS.len() - 1).max(1);
        let ((start, from), (end, to)) = (STOPS[next - 1], STOPS[next]);
        let way = (part - start) / (end - start);
        mix(from, to, (1.0 - (way * PI).cos()) / 2.0)
    }
}

impl<M> Widget<M, Theme, Renderer> for Playing {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Dance>()
    }

    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(Dance {
            moves: Motion::new(f32::from(u8::from(!self.still)), 200),
            now,
            start: now,
        })
    }

    fn size(&self) -> Size<Length> {
        let width = 3.0 * Self::BAR.width + 2.0 * Self::GAP;
        Size::new(Length::Fixed(width), Length::Fixed(Self::BAR.height))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        let Size { width, height } = Widget::<M, Theme, Renderer>::size(self);
        layout::atomic(limits, width, height)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        _: Layout<'_>,
        _: Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        _: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let dance = tree.state.downcast_mut::<Dance>();
            dance.moves.go(f32::from(u8::from(!self.still)), *now);
            dance.now = *now;
            if !self.still || dance.moves.is_moving(*now) {
                shell.request_redraw_at(*now + Self::STEP);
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
        let dance = tree.state.downcast_ref::<Dance>();
        let moves = dance.moves.at(dance.now);
        let passed = (dance.now - dance.start).as_secs_f32();
        let color = between(self.color.scale_alpha(0.5), self.color, moves);
        let area = Rectangle {
            width: Self::BAR.width,
            ..layout.bounds()
        };
        for (index, ahead) in Self::AHEAD.into_iter().enumerate() {
            let part = ((passed + ahead) / Self::ROUND).fract();
            let height = Self::BAR.height * mix(Self::LOW, Self::height(part), moves);
            let x = index as f32 * (Self::BAR.width + Self::GAP);
            let bounds = Rectangle {
                height,
                ..area + Vector::new(x, Self::BAR.height - height)
            };
            let quad = Quad {
                bounds,
                border: border::rounded(1),
                snap: false,
                ..Quad::default()
            };
            renderer.fill_quad(quad, color);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bars_come_back_to_where_they_start() {
        assert!((Playing::height(0.0) - 0.3).abs() < 0.001);
        assert!((Playing::height(0.35) - 1.0).abs() < 0.001);
        assert!((Playing::height(0.999) - 0.3).abs() < 0.01);
    }
}
