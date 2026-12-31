//! The parts of the Power & battery page: charge now and before, how well a battery holds up, power
//! modes, and the line for when nobody uses the computer.

use crate::kit::IconExt as _;
use bluecosm_core::locale::region::Formats;
use std::time::{Duration, Instant};

use iced::{
    Alignment, Color, Element, Event, Font, Length, Rectangle, Renderer, Shadow, Size, Theme,
    Vector,
    advanced::{
        Clipboard, Layout, Shell, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        svg::{self, Renderer as _, Svg},
        widget::{Tree, tree},
    },
    border, color, font,
    keyboard::{self, key::Named},
    touch,
    widget::{button, column, container, row, space, text},
    window,
};

use crate::kit::{CHECK, Colors, Icon};
use crate::motion::{Motion, mix};
use crate::widgets::dots::Progress;
use crate::widgets::page::{EDGE, MEDIUM, SMALL, START, TEXT};
use crate::widgets::switch::between;
use bluecosm_core::attempt::Line;
use bluecosm_core::hardware::power::{Battery, Flow, Gadget, Health, MINUTE, Mode, SLOTS, Slot};

const GOOD: Color = color!(0x48a873);
pub(crate) const LOW: Color = color!(0xe09040);
const EMPTY: Color = color!(0xe0645c);
/// Between two parts of the line for the charge, or of its past
const GAP: f32 = 3.0;

/// A power mode, as the page shows it
pub struct ModeRow<'a, M> {
    pub mode: Mode,
    pub on: bool,
    /// Why it is on, if there is a reason
    pub why: Option<std::borrow::Cow<'a, str>>,
    /// How long the battery lasts in it, if that is known
    pub left: Option<Duration>,
    pub press: M,
}

/// The times until the screen turns off and until the computer sleeps, in milliseconds. None is
/// never.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Away {
    pub screen: Option<u32>,
    pub sleep: Option<u32>,
}

/// In minutes, as COSMIC offers them. None is never.
pub const SCREEN_TIMES: [Option<u32>; 6] = [Some(2), Some(5), Some(10), Some(15), Some(30), None];
pub const SLEEP_TIMES: [Option<u32>; 11] = [
    Some(15),
    Some(20),
    Some(25),
    Some(30),
    Some(45),
    Some(60),
    Some(80),
    Some(90),
    Some(100),
    Some(120),
    None,
];
/// Every time on the line for when nobody uses the computer. They are all as far apart.
const STOPS: [Option<u32>; 14] = [
    Some(2),
    Some(5),
    Some(10),
    Some(15),
    Some(20),
    Some(25),
    Some(30),
    Some(45),
    Some(60),
    Some(80),
    Some(90),
    Some(100),
    Some(120),
    None,
];

/// Power source context for away-timer summaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PowerSource {
    Always,
    Battery,
    PluggedIn,
}

impl PowerSource {
    fn key(self) -> &'static str {
        match self {
            Self::Always => "always",
            Self::Battery => "battery",
            Self::PluggedIn => "plugged",
        }
    }
}

impl Away {
    /// Whether the computer sleeps before the screen would turn off
    fn sleeps_first(self) -> bool {
        matches!((self.screen, self.sleep), (Some(screen), Some(sleep)) if sleep <= screen)
    }

    /// What happens when stepping away, localized for the given power source.
    pub fn words(self, source: PowerSource, formats: &Formats) -> String {
        let when = source.key();
        match (self.screen, self.sleep) {
            (None, None) => crate::fl!("common-charge-away-screen-and-sleep-on", when = when),
            (None, Some(sleep)) => {
                let sleep = time_name(Some(sleep), formats);
                crate::fl!(
                    "common-charge-away-sleep-screen-on",
                    when = when,
                    sleep = sleep.as_str()
                )
            }
            (Some(_), Some(sleep)) if self.sleeps_first() => {
                let sleep = time_name(Some(sleep), formats);
                crate::fl!(
                    "common-charge-away-sleep-first",
                    when = when,
                    sleep = sleep.as_str()
                )
            }
            (Some(screen), None) => {
                let screen = time_name(Some(screen), formats);
                crate::fl!(
                    "common-charge-away-screen-only",
                    when = when,
                    screen = screen.as_str()
                )
            }
            (Some(screen), Some(sleep)) => {
                let screen = time_name(Some(screen), formats);
                let sleep = time_name(Some(sleep), formats);
                crate::fl!(
                    "common-charge-away-screen-and-sleep",
                    when = when,
                    screen = screen.as_str(),
                    sleep = sleep.as_str()
                )
            }
        }
    }
}

/// The name of a time in milliseconds. None is never.
pub fn time_name(time: Option<u32>, formats: &Formats) -> String {
    let Some(time) = time else {
        return crate::fl!("common-never");
    };
    let minutes = (time + MINUTE / 2) / MINUTE;
    if minutes > 0 && minutes.is_multiple_of(60) {
        let count = u64::from(minutes / 60);
        let shown = formats.number(i64::from(minutes / 60), 0);
        crate::fl!("common-unit-hours", count = count, shown = shown.as_str())
    } else {
        let count = u64::from(minutes);
        let shown = formats.number(i64::from(minutes), 0);
        crate::fl!("common-unit-minutes", count = count, shown = shown.as_str())
    }
}

/// How long something still takes. From a day on, hours don't matter.
fn span(time: Duration, formats: &Formats) -> String {
    let minutes = (time.as_secs() + 30) / 60;
    let (hours, rest) = (minutes / 60, minutes % 60);
    match (hours, rest) {
        (24.., _) => {
            let count = (hours + 12) / 24;
            let shown = formats.number(i64::try_from(count).unwrap_or(0), 0);
            crate::fl!("common-unit-days", count = count, shown = shown.as_str())
        }
        (0, _) => {
            let shown = formats.number(i64::try_from(minutes).unwrap_or(0), 0);
            crate::fl!(
                "common-unit-minutes",
                count = minutes,
                shown = shown.as_str()
            )
        }
        (_, 0) => {
            let shown = formats.number(i64::try_from(hours).unwrap_or(0), 0);
            crate::fl!("common-unit-hours", count = hours, shown = shown.as_str())
        }
        _ => {
            let h_shown = formats.number(i64::try_from(hours).unwrap_or(0), 0);
            let m_shown = formats.number(i64::try_from(rest).unwrap_or(0), 0);
            let h = crate::fl!("common-unit-hours", count = hours, shown = h_shown.as_str());
            let m = crate::fl!(
                "common-unit-minutes",
                count = rest,
                shown = m_shown.as_str()
            );
            crate::fl!(
                "common-charge-hours-and-minutes",
                hours = h.as_str(),
                minutes = m.as_str()
            )
        }
    }
}

/// About how long something takes, in steps of ten minutes
fn about(time: Duration, formats: &Formats) -> String {
    let tens = (time.as_secs() + 300) / 600;
    match (tens / 6, tens % 6 * 10) {
        (0, 0) => {
            let minutes = formats.number(5, 0);
            crate::fl!("common-charge-about-5-min", minutes = minutes.as_str())
        }
        (0, minutes) => {
            let minutes = formats.number(i64::try_from(minutes).unwrap_or(0), 0);
            crate::fl!("common-charge-about-min", minutes = minutes.as_str())
        }
        (hours, 0) => {
            let hours = formats.number(i64::try_from(hours).unwrap_or(0), 0);
            crate::fl!("common-charge-about-h", hours = hours.as_str())
        }
        (hours, minutes) => {
            let hours = formats.number(i64::try_from(hours).unwrap_or(0), 0);
            let minutes = formats.number(i64::try_from(minutes).unwrap_or(0), 0);
            crate::fl!(
                "common-charge-about-h-min",
                hours = hours.as_str(),
                minutes = minutes.as_str()
            )
        }
    }
}

/// When a slot of the past was
fn ago(index: usize, formats: &Formats) -> String {
    match SLOTS - 1 - index {
        0 => crate::fl!("common-now"),
        1 => {
            let minutes = formats.number(30, 0);
            crate::fl!("common-charge-ago-30m", minutes = minutes.as_str())
        }
        halves if halves % 2 == 0 => {
            let hours = halves / 2;
            let count = u64::try_from(hours).unwrap_or(0);
            let shown = formats.number(i64::try_from(hours).unwrap_or(0), 0);
            crate::fl!(
                "common-charge-ago-hours",
                count = count,
                shown = shown.as_str()
            )
        }
        halves => {
            let hours = formats.number(i64::try_from(halves / 2).unwrap_or(0), 0);
            crate::fl!("common-charge-ago-half-hours", hours = hours.as_str())
        }
    }
}

impl Colors {
    fn charge(self, percent: f64, plugged_in: bool) -> Color {
        if plugged_in {
            GOOD
        } else if percent <= 10.0 {
            EMPTY
        } else if percent <= bluecosm_core::hardware::power::LOW {
            LOW
        } else {
            self.accent
        }
    }

    fn bold(self) -> Font {
        Font {
            weight: font::Weight::Semibold,
            ..self.font
        }
    }

    /// Words that take more lines in a narrow window
    fn several<'a, M: 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        size: f32,
        tint: Color,
    ) -> Element<'a, M> {
        text(words).size(size).font(self.font).color(tint).into()
    }

    /// Behind the part of a line that isn't filled
    fn unfilled(self) -> Color {
        self.dots.scale_alpha(0.35)
    }

    /// The charge of the computer
    pub fn battery<'a, M: 'a>(self, battery: &Battery, formats: &Formats) -> Element<'a, M> {
        let words = match (battery.flow, battery.left) {
            (Flow::Full, _) => crate::fl!("common-charge-full"),
            (Flow::Waiting, _) => crate::fl!("common-charge-not-charging"),
            (Flow::Charging, Some(left)) => {
                let duration = span(left, formats);
                crate::fl!("common-charge-until-full", duration = duration.as_str())
            }
            (Flow::Discharging, Some(left)) => {
                let duration = span(left, formats);
                crate::fl!("common-charge-until-empty", duration = duration.as_str())
            }
            (Flow::Charging | Flow::Discharging, None) => String::new(),
        };
        let color = self.charge(battery.percent, battery.is_plugged_in());
        let plug = battery
            .is_plugged_in()
            .then(|| self.sized(Icon::Plug, color, 13.0));
        let source = match battery.flow {
            Flow::Discharging => crate::fl!("common-charge-on-battery"),
            Flow::Charging => crate::fl!("common-charge-charging"),
            Flow::Full | Flow::Waiting => crate::fl!("common-charge-plugged-in"),
        };
        let percent = text(format!(
            "{}%",
            formats.number(battery.percent.round() as i64, 0)
        ))
        .size(30)
        .line_height(1.2)
        .font(self.bold())
        .color(self.text);
        let source = row![]
            .push(plug)
            .push(self.words(source, MEDIUM, self.quiet))
            .spacing(5)
            .align_y(Alignment::Center);
        // The smaller words stand on the same line as the number
        let words = container(self.several(words, TEXT, self.text))
            .padding(iced::padding::top(9))
            .width(Length::Fill);
        let top = row![percent, words, source]
            .spacing(12)
            .align_y(Alignment::Center);
        let line = Cells {
            filled: battery.percent as f32 / 100.0,
            full: color,
            empty: self.unfilled(),
            waves: battery.flow == Flow::Charging,
        };
        container(column![top, line].spacing(10))
            .padding(iced::padding::top(2).right(EDGE).bottom(8).left(START))
            .into()
    }

    /// The charge over the last twelve hours, right under the line for the charge now. `pointed` is
    /// the time that the pointer is on.
    pub fn past<'a, M: Clone + 'a>(
        self,
        past: [Slot; SLOTS],
        pointed: Option<usize>,
        formats: &Formats,
        on_point: impl Fn(Option<usize>) -> M + 'a,
    ) -> Element<'a, M> {
        let bars = past.map(|slot| {
            let (percent, charged) = slot?;
            Some((percent as f32 / 100.0, self.charge(percent, charged)))
        });
        let (words, tint) = match pointed.and_then(|index| Some((index, past.get(index)?))) {
            Some((index, Some((percent, _)))) => {
                let when = ago(index, formats);
                let percent = formats.number(percent.round() as i64, 0);
                (
                    crate::fl!(
                        "common-charge-past-value",
                        when = when.as_str(),
                        percent = percent.as_str()
                    ),
                    self.text,
                )
            }
            Some((index, None)) => {
                let when = ago(index, formats);
                (
                    crate::fl!("common-charge-past-unknown", when = when.as_str()),
                    self.text,
                )
            }
            None => (crate::fl!("common-charge-past-legend"), self.quiet),
        };
        let hours = formats.number(12, 0);
        let first = if self.is_narrow {
            crate::fl!("common-charge-12h-ago-short", hours = hours.as_str())
        } else {
            crate::fl!("common-charge-12h-ago", hours = hours.as_str())
        };
        let words = row![
            container(self.words(first, 11.5, self.quiet)).width(Length::Fill),
            self.words(words, 11.5, tint),
            container(self.words(crate::fl!("common-now"), 11.5, self.quiet))
                .align_right(Length::Fill),
        ];
        let bars = Bars {
            bars,
            unknown: self.unfilled(),
            pointed,
            on_point: Box::new(on_point),
        };
        container(column![bars, words].spacing(6))
            .padding(iced::padding::top(6).right(EDGE).bottom(8).left(START))
            .into()
    }

    /// How much the battery still holds of what it held when it was new
    pub fn health<'a, M: 'a>(self, health: Health, formats: &Formats) -> Element<'a, M> {
        let (status, advice, color) = match health.percent {
            80.0.. => (
                crate::fl!("common-charge-health-good"),
                crate::fl!("common-charge-health-good-note"),
                GOOD,
            ),
            60.0.. => (
                crate::fl!("common-charge-health-worn"),
                crate::fl!("common-charge-health-worn-note"),
                LOW,
            ),
            _ => (
                crate::fl!("common-charge-health-replace"),
                crate::fl!("common-charge-health-replace-note"),
                EMPTY,
            ),
        };
        let dot = container(space().width(8).height(8)).style(move |_: &Theme| {
            container::Style::default()
                .background(color)
                .border(border::rounded(4))
        });
        let percent = text(format!(
            "{}%",
            formats.number(health.percent.round() as i64, 0)
        ))
        .size(TEXT)
        .font(self.bold())
        .color(self.text);
        let top = row![
            dot,
            self.words(status, TEXT, self.text),
            container(self.words(advice, MEDIUM, self.quiet)).width(Length::Fill),
        ]
        .push(
            (!self.is_narrow)
                .then(|| self.words(crate::fl!("common-charge-capacity"), MEDIUM, self.quiet)),
        )
        .push(percent)
        .spacing(8)
        .align_y(Alignment::Center);
        let line = Cells {
            filled: health.percent as f32 / 100.0,
            full: color,
            empty: self.unfilled(),
            waves: false,
        };
        let holds_now = formats.number((health.holds * 10.0).round() as i64, 1);
        let holds_new = formats.number((health.held * 10.0).round() as i64, 1);
        let holds = crate::fl!(
            "common-charge-holds",
            holds = holds_now.as_str(),
            new = holds_new.as_str()
        );
        let cycles = health.cycles.map(|cycles| {
            let count = u64::try_from(cycles).unwrap_or(0);
            let shown = formats.number(i64::from(cycles), 0);
            self.words(
                crate::fl!(
                    "common-charge-cycles",
                    count = count,
                    shown = shown.as_str()
                ),
                SMALL,
                self.quiet,
            )
        });
        let holds = container(self.words(holds, SMALL, self.quiet)).width(Length::Fill);
        let more: Element<'a, M> = if self.is_narrow {
            column![holds].push(cycles).spacing(4).into()
        } else {
            row![holds].push(cycles).spacing(12).into()
        };
        container(column![top, line, more].spacing(8))
            .padding(iced::padding::top(2).right(EDGE).bottom(8).left(START))
            .into()
    }

    /// Something else with a battery
    pub fn gadget<'a, M: 'a>(self, gadget: &Gadget, formats: &Formats) -> Element<'a, M> {
        let left = gadget.left.map(|left| {
            let duration = span(left, formats);
            let label = if gadget.flow == Flow::Charging {
                crate::fl!("common-charge-until-full", duration = duration.as_str())
            } else {
                crate::fl!("common-charge-until-empty", duration = duration.as_str())
            };
            self.words(label, MEDIUM, self.quiet)
        });
        let plugged_in = matches!(gadget.flow, Flow::Charging | Flow::Full);
        let line = Progress {
            line: Line {
                filled: gadget.percent as f32 / 100.0,
                shown: 1.0,
                failed: false,
            },
            full: self.charge(gadget.percent, plugged_in),
            empty: self.unfilled(),
            high: None,
        };
        let name = self.words(self.fit(&gadget.name, TEXT, 190.0), TEXT, self.text);
        let content = row![
            container(self.sized(gadget.icon, self.quiet, 17.0)).center_x(CHECK),
            container(name).width(Length::Fill),
        ]
        .push(left)
        .push((!self.is_narrow).then(|| container(line).width(96)))
        .push(
            container(self.words(
                format!("{}%", formats.number(gadget.percent.round() as i64, 0)),
                MEDIUM,
                self.text,
            ))
            .align_right(40),
        )
        .spacing(10)
        .align_y(Alignment::Center);
        container(content).center_y(40).padding([0.0, EDGE]).into()
    }

    pub fn power_mode<'a, M: Clone + 'a>(
        self,
        mode: ModeRow<'a, M>,
        formats: &Formats,
    ) -> Element<'a, M> {
        let (icon, title, note) = match mode.mode {
            Mode::Saver => (
                Icon::Leaf,
                crate::fl!("common-charge-mode-name-saver"),
                crate::fl!("common-charge-mode-saver"),
            ),
            Mode::Balanced => (
                Icon::Scale,
                crate::fl!("common-charge-mode-name-balanced"),
                crate::fl!("common-charge-mode-balanced"),
            ),
            Mode::Performance => (
                Icon::Zap,
                crate::fl!("common-charge-mode-name-fast"),
                crate::fl!("common-charge-mode-fast"),
            ),
        };
        let on = mode.on;
        let ink = if on { self.accent } else { self.quiet };
        let (note, left) = match (mode.why, mode.left) {
            (Some(why), left) => (why, left),
            (None, Some(left)) if self.is_narrow => (about(left, formats).into(), None),
            (None, left) => (note.into(), left),
        };
        let left = left.map(|left| self.words(about(left, formats), MEDIUM, self.quiet));
        let check: Element<'a, M> = if on {
            self.sized(Icon::Check, self.accent, CHECK)
        } else {
            space().width(CHECK).into()
        };
        let words = column![
            self.words(title, TEXT, self.text),
            self.several(note, SMALL, self.quiet)
        ]
        .spacing(2)
        .width(Length::Fill);
        let content = row![
            container(self.sized(icon, ink, 17.0)).center_x(CHECK),
            words
        ]
        .push(left)
        .push(check)
        .spacing(10)
        .align_y(Alignment::Center);
        button(content)
            .on_press(mode.press)
            .padding([6.5, EDGE])
            .width(Length::Fill)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    _ if on => Some(self.tint.into()),
                    button::Status::Active => None,
                    _ => Some(self.hover.into()),
                },
                border: border::rounded(self.radius),
                ..button::Style::default()
            })
            .into()
    }

    /// What happens when nobody uses the computer, and a line to drag its times along
    pub fn away<'a, M: 'a>(
        self,
        words: String,
        away: Away,
        on_change: impl Fn(Away) -> M + 'a,
    ) -> Element<'a, M> {
        // Room for two lines, so that nothing below moves when the words change
        let words = text(words)
            .size(MEDIUM)
            .line_height(iced::Pixels(18.0))
            .font(self.font)
            .color(self.quiet)
            .height(36);
        let line = container(AwayLine {
            away,
            colors: self,
            on_change: Box::new(on_change),
        })
        .padding([0, 12]);
        container(column![words, line].spacing(6))
            .padding(iced::padding::top(2).right(EDGE).bottom(8).left(START))
            .into()
    }

    /// Short choices next to each other, in as many lines as they need
    pub fn chips<'a, M: Clone + 'a>(
        self,
        chips: impl IntoIterator<Item = (String, bool, M)>,
    ) -> Element<'a, M> {
        let chips = chips.into_iter().map(|(name, on, message)| {
            let (ink, color) = if on {
                (self.on_accent(), self.accent)
            } else {
                (self.text, self.off)
            };
            button(container(self.words(name, MEDIUM, ink)).center_y(Length::Fill))
                .on_press(message)
                .padding([0, 12])
                .height(28)
                .style(move |_: &Theme, status| button::Style {
                    background: Some(match status {
                        button::Status::Active => color.into(),
                        _ => between(color, self.text, 0.08).into(),
                    }),
                    border: border::rounded(14.0_f32.min(self.round)),
                    ..button::Style::default()
                })
                .into()
        });
        container(row(chips).spacing(4).wrap())
            .padding(iced::padding::top(4).right(EDGE).bottom(10).left(START))
            .into()
    }

    /// Words on the accent colour, which can be light or dark
    pub fn on_accent(self) -> Color {
        self.ink_on(self.accent)
    }

    /// For words on a strong colour
    pub(crate) fn ink_on(self, color: Color) -> Color {
        // From here on black is easier to read than white
        if color.relative_luminance() > 0.18 {
            between(Color::BLACK, color, 0.15)
        } else {
            Color::WHITE
        }
    }

    /// How bright a light is
    pub fn light<'a, M: 'a>(
        self,
        name: impl iced::widget::text::IntoFragment<'a>,
        value: u32,
        most: u32,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let line = crate::widgets::dots::Dots::new(
            value,
            most,
            self.accent,
            self.dots,
            self.text,
            on_change,
        );
        self.line_row(None, (name, 176.0), row![line.on_page()], 40.0)
    }
}

fn block(renderer: &mut Renderer, bounds: Rectangle, radius: f32, color: Color) {
    let quad = Quad {
        bounds,
        border: border::rounded(radius),
        snap: false,
        ..Quad::default()
    };
    renderer.fill_quad(quad, color);
}

/// The room for one of the parts of a line. The charge and its past have the same ones.
fn part(bounds: Rectangle, index: usize) -> Rectangle {
    let width = (bounds.width + GAP) / SLOTS as f32;
    Rectangle {
        x: bounds.x + index as f32 * width,
        width: width - GAP,
        ..bounds
    }
}

/// A line in as many parts as the past has. A wave runs through it while it charges.
struct Cells {
    filled: f32,
    full: Color,
    empty: Color,
    waves: bool,
}

struct Filling {
    filled: Motion,
    start: Instant,
    now: Instant,
}

impl Cells {
    const HEIGHT: f32 = 6.0;
    /// How long each wave takes, and how much later it gets to the next part, in seconds
    const WAVE: f32 = 1.6;
    const LATER: f32 = 0.05;

    /// How much of a part shows at a moment of the wave: it dips, and comes back.
    fn dip(&self, passed: f32, index: usize) -> f32 {
        let time = passed - index as f32 * Self::LATER;
        if !self.waves || time < 0.0 {
            return 1.0;
        }
        let place = (time % Self::WAVE) / Self::WAVE;
        let deep = 1.0 - ((place - 0.3).abs() / 0.3).min(1.0);
        let soft = deep * deep * (3.0 - 2.0 * deep);
        mix(1.0, 0.45, soft)
    }
}

impl<M> Widget<M, Theme, Renderer> for Cells {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Filling>()
    }

    fn state(&self) -> tree::State {
        let now = Instant::now();
        tree::State::new(Filling {
            filled: Motion::new(self.filled, 500),
            start: now,
            now,
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT)
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Renderer,
        _: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        if let Event::Window(window::Event::RedrawRequested(now)) = event {
            let state = tree.state.downcast_mut::<Filling>();
            state.now = *now;
            state.filled.go(self.filled, *now);
            // A wave that nobody sees would only use up the battery
            let seen = layout.bounds().intersects(viewport);
            if state.filled.is_moving(*now) || (self.waves && seen) {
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
        let state = tree.state.downcast_ref::<Filling>();
        let passed = state.now.saturating_duration_since(state.start);
        let filled = state.filled.at(state.now) * SLOTS as f32;
        for index in 0..SLOTS {
            let area = part(layout.bounds(), index);
            block(renderer, area, 1.0, self.empty);
            let full = (filled - index as f32).clamp(0.0, 1.0);
            if full > 0.0 {
                let area = Rectangle {
                    width: area.width * full,
                    ..area
                };
                let color = self.full.scale_alpha(self.dip(passed.as_secs_f32(), index));
                block(renderer, area, 1.0, color);
            }
        }
    }
}

impl<'a, M: 'a> From<Cells> for Element<'a, M> {
    fn from(cells: Cells) -> Self {
        Element::new(cells)
    }
}

/// The past as bars. The one under the pointer stands out.
struct Bars<'a, M> {
    /// How high each is, and its colour. None if nobody knows.
    bars: [Option<(f32, Color)>; SLOTS],
    unknown: Color,
    pointed: Option<usize>,
    on_point: Box<dyn Fn(Option<usize>) -> M + 'a>,
}

struct Shades {
    all: [Motion; SLOTS],
    now: Instant,
}

impl<M> Bars<'_, M> {
    const HEIGHT: f32 = 48.0;

    fn shade(&self, index: usize) -> f32 {
        match self.pointed {
            None if index == SLOTS - 1 => 1.0,
            None => 0.55,
            Some(pointed) if pointed == index => 1.0,
            Some(_) => 0.3,
        }
    }
}

impl<M> Widget<M, Theme, Renderer> for Bars<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Shades>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(Shades {
            all: std::array::from_fn(|index| Motion::new(self.shade(index), 150)),
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT)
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
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                let state = tree.state.downcast_mut::<Shades>();
                state.now = *now;
                let mut moves = false;
                for (index, shade) in state.all.iter_mut().enumerate() {
                    shade.go(self.shade(index), *now);
                    moves |= shade.is_moving(*now);
                }
                if moves {
                    shell.request_redraw();
                }
            }
            Event::Mouse(_) | Event::Touch(_) => {
                let bounds = layout.bounds();
                let pointed = cursor.position_in(bounds).map(|position| {
                    let index = position.x / bounds.width * SLOTS as f32;
                    (index as usize).min(SLOTS - 1)
                });
                if pointed != self.pointed {
                    shell.publish((self.on_point)(pointed));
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
        _: &Rectangle,
    ) {
        /// So that an empty battery still shows
        const LOWEST: f32 = 0.06;
        let state = tree.state.downcast_ref::<Shades>();
        for (index, bar) in self.bars.iter().enumerate() {
            let area = part(layout.bounds(), index);
            let (height, color) = match bar {
                Some((height, color)) => (area.height * height.max(LOWEST), *color),
                None => (2.0, self.unknown),
            };
            let area = Rectangle {
                y: area.y + area.height - height,
                height,
                ..area
            };
            let shade = state.all[index].at(state.now);
            block(
                renderer,
                area,
                height.min(4.0) / 2.0,
                color.scale_alpha(shade),
            );
        }
    }
}

impl<'a, M: 'a> From<Bars<'a, M>> for Element<'a, M> {
    fn from(bars: Bars<'a, M>) -> Self {
        Element::new(bars)
    }
}

/// The time until the screen turns off, and until the computer sleeps, on one line
struct AwayLine<'a, M> {
    away: Away,
    colors: Colors,
    on_change: Box<dyn Fn(Away) -> M + 'a>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Knob {
    Screen,
    Sleep,
}

struct Holding {
    held: Option<Knob>,
    /// The one that the arrow keys move
    chosen: Option<Knob>,
    hovered: Option<Knob>,
    /// Where both are, as a share of the line, and how far each is to the side
    screen: Motion,
    sleep: Motion,
    apart: Motion,
    /// Where the solid part of the line ends
    lit: Motion,
    /// How much the screen matters
    screen_shown: Motion,
    now: Instant,
}

/// The stop that is closest to this time
fn stop(time: Option<u32>) -> usize {
    let last = STOPS.len() - 1;
    let Some(time) = time else {
        return last;
    };
    let distance = |index: &usize| STOPS[*index].map_or(0, |stop| (stop * MINUTE).abs_diff(time));
    (0..last).min_by_key(distance).unwrap_or(last)
}

impl<M> AwayLine<'_, M> {
    const HEIGHT: f32 = 34.0;
    const KNOB: f32 = 26.0;
    const ICON: f32 = 13.0;

    fn share(knob_stop: usize) -> f32 {
        knob_stop as f32 / (STOPS.len() - 1) as f32
    }

    fn time(&self, knob: Knob) -> Option<u32> {
        match knob {
            Knob::Screen => self.away.screen,
            Knob::Sleep => self.away.sleep,
        }
    }

    /// Where everything is: the screen, sleep, how far they are apart, the end of the solid part and
    /// how much the screen matters
    fn places(&self) -> [f32; 5] {
        let (screen, sleep) = (stop(self.away.screen), stop(self.away.sleep));
        let first = self.away.sleeps_first();
        let lit = if self.away.screen.is_none() || first {
            sleep
        } else {
            screen
        };
        [
            Self::share(screen),
            Self::share(sleep),
            if screen == sleep { 1.0 } else { 0.0 },
            Self::share(lit),
            if first { 0.4 } else { 1.0 },
        ]
    }

    /// Where the middle of a knob is, from the start of the line
    fn middle(state: &Holding, knob: Knob, width: f32) -> f32 {
        let aside = state.apart.at(state.now) * Self::KNOB / 2.0;
        match knob {
            Knob::Screen => state.screen.at(state.now) * width - aside,
            Knob::Sleep => state.sleep.at(state.now) * width + aside,
        }
    }

    fn under(state: &Holding, bounds: Rectangle, cursor: mouse::Cursor) -> Option<Knob> {
        let position = cursor.position()?;
        let near = |knob| {
            let x = bounds.x + Self::middle(state, knob, bounds.width);
            (position.x - x).hypot(position.y - bounds.center_y())
        };
        // The one for sleep is on top
        let both = [Knob::Sleep, Knob::Screen].into_iter();
        both.min_by(|one, other| near(*one).total_cmp(&near(*other)))
            .filter(|knob| near(*knob) <= Self::KNOB / 2.0)
    }

    /// The times that a knob can have, as stops
    fn allowed(knob: Knob) -> impl Iterator<Item = usize> {
        let times: &[Option<u32>] = match knob {
            Knob::Screen => &SCREEN_TIMES,
            Knob::Sleep => &SLEEP_TIMES,
        };
        (0..STOPS.len()).filter(|index| times.contains(&STOPS[*index]))
    }

    fn change(&self, knob: Knob, stop: usize, shell: &mut Shell<'_, M>) {
        let time = STOPS[stop].map(|minutes| minutes * MINUTE);
        if self.time(knob) == time {
            return;
        }
        let mut away = self.away;
        match knob {
            Knob::Screen => away.screen = time,
            Knob::Sleep => away.sleep = time,
        }
        shell.publish((self.on_change)(away));
    }
}

impl<M> Widget<M, Theme, Renderer> for AwayLine<'_, M> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Holding>()
    }

    fn state(&self) -> tree::State {
        let [screen, sleep, apart, lit, screen_shown] =
            self.places().map(|place| Motion::new(place, 200));
        tree::State::new(Holding {
            held: None,
            chosen: None,
            hovered: None,
            screen,
            sleep,
            apart,
            lit,
            screen_shown,
            now: Instant::now(),
        })
    }

    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT)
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
        let state = tree.state.downcast_mut::<Holding>();
        let bounds = layout.bounds();
        match event {
            Event::Window(window::Event::RedrawRequested(now)) => {
                state.now = *now;
                let motions = [
                    &mut state.screen,
                    &mut state.sleep,
                    &mut state.apart,
                    &mut state.lit,
                    &mut state.screen_shown,
                ];
                let mut moves = false;
                for (motion, place) in motions.into_iter().zip(self.places()) {
                    motion.go(place, *now);
                    moves |= motion.is_moving(*now);
                }
                if moves {
                    shell.request_redraw();
                }
            }
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerPressed { .. }) => {
                let under = Self::under(state, bounds, cursor);
                if under != state.chosen {
                    shell.request_redraw();
                }
                (state.held, state.chosen) = (under, under);
                if under.is_some() {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
            | Event::Touch(touch::Event::FingerLifted { .. } | touch::Event::FingerLost { .. }) => {
                state.held = None;
            }
            Event::Mouse(mouse::Event::CursorMoved { .. })
            | Event::Touch(touch::Event::FingerMoved { .. }) => {
                if let (Some(knob), Some(position)) = (state.held, cursor.land().position()) {
                    let place = (position.x - bounds.x) / bounds.width * (STOPS.len() - 1) as f32;
                    let far = |index: &usize| (*index as f32 - place).abs();
                    let closest = Self::allowed(knob)
                        .min_by(|one, other| far(one).total_cmp(&far(other)))
                        .expect("there are times to choose from");
                    self.change(knob, closest, shell);
                    shell.capture_event();
                }
                let under = Self::under(state, bounds, cursor);
                if under != state.hovered {
                    state.hovered = under;
                    shell.request_redraw();
                }
            }
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(key),
                ..
            }) => {
                let Some(knob) = state.chosen else {
                    return;
                };
                let now = stop(self.time(knob));
                let next = match key {
                    Named::ArrowLeft | Named::ArrowDown => {
                        Self::allowed(knob).filter(|index| *index < now).last()
                    }
                    Named::ArrowRight | Named::ArrowUp => {
                        Self::allowed(knob).find(|index| *index > now)
                    }
                    Named::Escape | Named::Tab => {
                        state.chosen = None;
                        shell.request_redraw();
                        return;
                    }
                    _ => return,
                };
                if let Some(next) = next {
                    self.change(knob, next, shell);
                }
                shell.capture_event();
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
        const LINE: f32 = 5.0;
        const DOT: f32 = 2.0;
        const STEP: f32 = 6.0;
        let state = tree.state.downcast_ref::<Holding>();
        let bounds = layout.bounds();
        let kit = self.colors;
        let piece = |renderer: &mut Renderer, from: f32, to: f32, height: f32, color| {
            let area = Rectangle {
                x: bounds.x + from,
                y: bounds.center_y() - height / 2.0,
                width: to - from,
                height,
            };
            block(renderer, area, height / 2.0, color);
        };
        let lit = state.lit.at(state.now) * bounds.width;
        let sleep = state.sleep.at(state.now) * bounds.width;
        let dots = ((bounds.width - DOT) / STEP) as usize;
        for x in (0..=dots).map(|index| index as f32 * STEP) {
            if x > lit {
                piece(renderer, x, x + DOT, DOT, kit.dots);
            }
        }
        if sleep > lit {
            piece(renderer, lit, sleep, LINE, kit.accent.scale_alpha(0.35));
        }
        if lit > 0.0 {
            piece(renderer, 0.0, lit, LINE, kit.accent);
        }
        for (knob, icon, shown) in [
            (
                Knob::Screen,
                Icon::Display,
                state.screen_shown.at(state.now),
            ),
            (Knob::Sleep, Icon::Dark, 1.0),
        ] {
            let middle = bounds.x + Self::middle(state, knob, bounds.width);
            let square = |size: f32| Rectangle {
                x: middle - size / 2.0,
                y: bounds.center_y() - size / 2.0,
                width: size,
                height: size,
            };
            let ring = if state.chosen == Some(knob) {
                (kit.accent, 2.0)
            } else if state.hovered == Some(knob) || state.held == Some(knob) {
                (kit.dots, 1.0)
            } else {
                (kit.line, 1.0)
            };
            // With room for its shadow. Each has a layer, because the symbol of one would otherwise
            // be drawn over the other.
            let Some(area) = square(Self::KNOB + 16.0).intersection(viewport) else {
                continue;
            };
            renderer.with_layer(area, |renderer| {
                let quad = Quad {
                    bounds: square(Self::KNOB),
                    border: border::rounded(Self::KNOB / 2.0)
                        .color(ring.0)
                        .width(ring.1),
                    shadow: Shadow {
                        color: Color::BLACK.scale_alpha(0.25),
                        offset: Vector::new(0.0, 2.0),
                        blur_radius: 6.0,
                    },
                    snap: false,
                };
                renderer.fill_quad(quad, kit.surface);
                let icon = Svg::new(svg::Handle::from_memory(icon.bytes()))
                    .color(kit.text)
                    .opacity(shown);
                let place = square(Self::ICON);
                renderer.draw_svg(icon, place, place);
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
        let state = tree.state.downcast_ref::<Holding>();
        if state.held.is_some() {
            mouse::Interaction::Grabbing
        } else if Self::under(state, layout.bounds(), cursor).is_some() {
            mouse::Interaction::Grab
        } else {
            mouse::Interaction::default()
        }
    }
}

impl<'a, M: 'a> From<AwayLine<'a, M>> for Element<'a, M> {
    fn from(line: AwayLine<'a, M>) -> Self {
        Element::new(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_times() {
        let en = Formats::of("en_US", None);
        let de = Formats::of("de_DE", None);
        let minutes = |count| time_name(Some(count * MINUTE), &en);
        assert_eq!(
            minutes(1),
            crate::fl!("common-unit-minutes", count = 1u64, shown = "1")
        );
        assert_eq!(
            minutes(60),
            crate::fl!("common-unit-hours", count = 1u64, shown = "1")
        );
        assert_eq!(
            minutes(90),
            crate::fl!("common-unit-minutes", count = 90u64, shown = "90")
        );
        assert_eq!(
            minutes(120),
            crate::fl!("common-unit-hours", count = 2u64, shown = "2")
        );
        assert_eq!(time_name(None, &en), crate::fl!("common-never"));
        let left = |minutes: u64| span(Duration::from_secs(minutes * 60), &en);
        let h4 = crate::fl!("common-unit-hours", count = 4u64, shown = "4");
        let m10 = crate::fl!("common-unit-minutes", count = 10u64, shown = "10");
        assert_eq!(
            left(250),
            crate::fl!(
                "common-charge-hours-and-minutes",
                hours = h4.as_str(),
                minutes = m10.as_str()
            )
        );
        assert_eq!(
            left(60),
            crate::fl!("common-unit-hours", count = 1u64, shown = "1")
        );
        assert_eq!(
            left(25 * 60),
            crate::fl!("common-unit-days", count = 1u64, shown = "1")
        );
        assert_eq!(
            left(0),
            crate::fl!("common-unit-minutes", count = 0u64, shown = "0")
        );
        let guess = |minutes: u64| about(Duration::from_secs(minutes * 60), &en);
        assert_eq!(
            guess(251),
            crate::fl!("common-charge-about-h-min", hours = "4", minutes = "10")
        );
        assert_eq!(
            guess(2),
            crate::fl!("common-charge-about-5-min", minutes = "5")
        );
        assert_eq!(guess(118), crate::fl!("common-charge-about-h", hours = "2"));
        assert_eq!(ago(23, &en), crate::fl!("common-now"));
        assert_eq!(
            ago(18, &en),
            crate::fl!("common-charge-ago-half-hours", hours = "2")
        );
        assert_eq!(
            ago(21, &en),
            crate::fl!("common-charge-ago-hours", count = 1u64, shown = "1")
        );
        assert_eq!(en.number((45.3_f64 * 10.0).round() as i64, 1), "45.3");
        assert_eq!(de.number((45.3_f64 * 10.0).round() as i64, 1), "45,3");
    }

    #[test]
    fn says_what_happens_first() {
        let en = Formats::of("en_US", None);
        let words = |screen: Option<u32>, sleep: Option<u32>| {
            let away = Away {
                screen: screen.map(|minutes| minutes * MINUTE),
                sleep: sleep.map(|minutes| minutes * MINUTE),
            };
            away.words(PowerSource::Always, &en)
        };
        let m5 = time_name(Some(5 * MINUTE), &en);
        let m15 = time_name(Some(15 * MINUTE), &en);
        let m20 = time_name(Some(20 * MINUTE), &en);
        assert_eq!(
            words(Some(5), Some(20)),
            crate::fl!(
                "common-charge-away-screen-and-sleep",
                when = "always",
                screen = m5.as_str(),
                sleep = m20.as_str()
            )
        );
        assert_eq!(
            words(Some(30), Some(15)),
            crate::fl!(
                "common-charge-away-sleep-first",
                when = "always",
                sleep = m15.as_str()
            )
        );
        assert_eq!(
            words(None, Some(15)),
            crate::fl!(
                "common-charge-away-sleep-screen-on",
                when = "always",
                sleep = m15.as_str()
            )
        );
        assert_eq!(
            words(Some(5), None),
            crate::fl!(
                "common-charge-away-screen-only",
                when = "always",
                screen = m5.as_str()
            )
        );
    }

    #[test]
    fn puts_every_time_on_the_line() {
        for time in SCREEN_TIMES.into_iter().chain(SLEEP_TIMES) {
            assert!(STOPS.contains(&time));
            assert_eq!(STOPS[stop(time.map(|minutes| minutes * MINUTE))], time);
        }
        assert_eq!(STOPS[stop(Some(7 * MINUTE))], Some(5));
    }
}
