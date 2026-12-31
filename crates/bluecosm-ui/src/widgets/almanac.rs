//! The controls of the Time & language page: a clock, a month, the hours of the day in other places,
//! and lists that are too long to draw all of them.

use iced::{
    Alignment, Color, Element, Font, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border,
    font::Weight,
    widget::{button, column, container, row, scrollable, space, stack, text},
};

use crate::kit::{Colors, Icon};
use crate::widgets::dots::pill;
use crate::widgets::drawing::Drawing;
use crate::widgets::page::{EDGE, MEDIUM, Pill, SMALL, START, TEXT, Tint};
use crate::widgets::short::Short;
use crate::widgets::switch::between;
use bluecosm_core::locale::region::Words;

/// How high both pictures are
const SCENE: f32 = 124.0;
/// How high a row of a long list is, and how much of the list shows
const LINE: f32 = 32.0;
/// The name of a long list, for scrolling it
pub const LIST: &str = "long-list";

const ROOM: f32 = 192.0;

/// The colour of daylight
const SUN: Color = iced::color!(0xe0a040);

/// One row of a long list
pub struct Entry<'a, M> {
    pub name: std::borrow::Cow<'a, str>,
    pub note: String,
    pub on: bool,
    pub press: M,
}

/// A list of which only the rows that show are made
pub struct LongList<'a, 'b, M> {
    pub count: usize,
    /// How far it is scrolled, and what says that it is
    pub scrolled: f32,
    pub scroll: fn(f32) -> M,
    /// Whether its rows can be added, and not chosen
    pub adds: bool,
    /// What it says if there are none
    pub empty: std::borrow::Cow<'a, str>,
    pub entry: &'b dyn Fn(usize) -> Entry<'a, M>,
}

/// A month to choose a day from
pub struct Month<M> {
    pub name: String,
    /// The names of the days, from the first one of the week on
    pub days: [String; 7],
    /// How many days of the first week belong to the month before
    pub before: usize,
    pub length: usize,
    pub chosen: Option<usize>,
    pub earlier: M,
    pub later: M,
    pub pick: fn(i8) -> M,
}

/// What time it is somewhere else
pub struct Elsewhere<M> {
    pub name: String,
    pub time: String,
    pub difference: String,
    /// When it is light, and what time it is, in parts of the day
    pub light: (f32, f32),
    pub now: f32,
    pub remove: M,
}

/// A language in the list of those to use
pub struct LanguageRow<'a, M> {
    pub number: usize,
    pub name: &'a str,
    pub value: std::borrow::Cow<'a, str>,
    /// How far what can be done with it is open, and what opens it. None if there is nothing.
    pub open: Option<(f32, M)>,
}

impl Colors {
    /// Digits that stay in their places while they change
    fn digits_in_place<'a, M: 'a>(self, time: &str, size: f32, font: Font) -> Element<'a, M> {
        let signs = time.chars().map(|sign| {
            let ink = text(sign.to_string())
                .size(size)
                .font(font)
                .color(self.text);
            let width = if sign.is_ascii_digit() {
                Length::Fixed((size * 0.64).round())
            } else {
                Length::Shrink
            };
            container(ink).center_x(width).into()
        });
        row(signs).into()
    }

    /// The time, and the clock in the panel
    pub fn big_clock<'a, M: 'a>(
        self,
        time: &str,
        day: String,
        bar: String,
        width: f32,
    ) -> Element<'a, M> {
        let light = Font {
            weight: Weight::Light,
            ..self.font
        };
        let panel = if self.is_narrow { 240.0 } else { 340.0 };
        let marks = Drawing::new(panel, 28.0)
            .shape([0.0, 0.0, panel, 28.0], 9, self.off)
            .shape([10.0, 10.5, 7.0, 7.0], 3.5, self.dots)
            .shape([21.0, 10.5, 18.0, 7.0], 3.5, self.dots)
            .shape([panel - 17.0, 10.5, 7.0, 7.0], 3.5, self.dots)
            .shape([panel - 28.0, 10.5, 7.0, 7.0], 3.5, self.dots)
            .shape([panel - 39.0, 10.5, 7.0, 7.0], 3.5, self.dots);
        let bar = text(bar).size(12).font(self.strong()).color(self.text);
        let panel = iced::widget::stack![
            Element::from(marks),
            container(bar).center_x(panel).center_y(28)
        ];
        let picture = column![
            self.digits_in_place(time, 36.0, light),
            self.words(day, MEDIUM, self.quiet),
            space().height(6),
            panel
        ]
        .spacing(4)
        .align_x(Alignment::Center);
        self.above((picture, SCENE), width)
    }

    /// The same question that apps ask, in a language and with the dates and numbers of a region
    pub fn sample<'a, M: 'a>(self, words: &Words, saved: String, width: f32) -> Element<'a, M> {
        let tight = if self.is_narrow { 4.0 } else { 0.0 };
        let chip = |words: &'static str, color: Color, ink: Color, font: Font, side: f32| {
            let words = text(words).size(11.5).font(font).color(ink);
            container(words)
                .padding([4.0, side - tight])
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(color)
                        .border(border::rounded(12))
                })
        };
        let buttons = row![
            chip(
                words.discard,
                Color::TRANSPARENT,
                self.quiet,
                self.font,
                10.0
            ),
            space().width(Length::Fill),
            chip(words.cancel, self.off, self.text, self.font, 12.0),
            chip(words.save, self.track, self.text, self.strong(), 14.0),
        ]
        .spacing(6);
        let content = column![
            text(words.ask)
                .size(13)
                .font(self.strong())
                .color(self.text),
            Short::new(saved, 11.5, self.font, self.quiet),
            space().height(4),
            buttons
        ]
        .spacing(4);
        let dialog = container(content)
            .width(if self.is_narrow { 270 } else { 360 })
            .padding(iced::padding::horizontal(14).top(12).bottom(10))
            .style(move |_: &Theme| {
                let edge = border::rounded(12).color(self.line).width(1);
                container::Style::default().border(edge)
            });
        self.above((dialog, SCENE), width)
    }

    /// A picture that stays above the settings, and needs no words
    pub(crate) fn above<'a, M: 'a>(
        self,
        (picture, height): (impl Into<Element<'a, M>>, f32),
        width: f32,
    ) -> Element<'a, M> {
        let content = column![
            container(picture).center_x(Length::Fill).center_y(height),
            self.hairline(Length::Fill, 1),
        ]
        .spacing(10)
        .max_width(width);
        container(content).center_x(Length::Fill).into()
    }

    /// A list under a row, with a field to search it
    pub fn long_rows<'a, M: Clone + 'a>(
        self,
        field: impl Into<Element<'a, M>>,
        list: LongList<'a, '_, M>,
    ) -> Element<'a, M> {
        let rows: Element<'a, M> = if list.count == 0 {
            container(self.words(list.empty, MEDIUM, self.quiet))
                .padding([6.0, EDGE])
                .into()
        } else {
            let height = ROOM.min(LINE * list.count as f32);
            // A few more, so that a fast scroll doesn't show where they end
            let first = ((list.scrolled / LINE) as usize).saturating_sub(6);
            let first = first.min(list.count - 1);
            let last = (first + 6 + 12 + (ROOM / LINE) as usize).min(list.count);
            let shown = (first..last).map(|index| self.entry((list.entry)(index), list.adds));
            let rows = column![space().height(first as f32 * LINE)]
                .extend(shown)
                .push(space().height((list.count - last) as f32 * LINE));
            // The bar runs in the margin
            let rows = container(rows).padding(iced::padding::right(8));
            let scroll = list.scroll;
            let hidden = scrollable::Scrollbar::hidden();
            let rows = scrollable(rows)
                .id(LIST)
                .direction(scrollable::Direction::Vertical(hidden))
                .width(Length::Fill)
                .height(Length::Fill)
                .on_scroll(move |at| scroll(at.absolute_offset().y));
            // The usual one would be a dot next to this many
            let whole = LINE * list.count as f32;
            let length = (height * height / whole).max(24.0);
            let from = list.scrolled / (whole - height).max(1.0) * (height - length);
            let bar = container(space().width(5).height(length))
                .style(move |_| container::background(self.line).border(border::rounded(2.5)));
            let bar = container(bar)
                .padding(iced::padding::top(from.max(0.0)))
                .align_right(Length::Fill);
            let bar = (whole > height).then_some(bar);
            stack![rows].push(bar).height(height).into()
        };
        let field = container(field).padding(iced::padding::left(EDGE));
        container(column![field, rows].spacing(4))
            .padding(
                iced::padding::vertical(4)
                    .bottom(10)
                    .left(START - EDGE)
                    .right(EDGE),
            )
            .into()
    }

    fn entry<'a, M: Clone + 'a>(self, entry: Entry<'a, M>, adds: bool) -> Element<'a, M> {
        let check: Option<Element<'a, M>> = match (adds, entry.on) {
            (true, _) => None,
            (false, true) => Some(self.sized(Icon::Check, self.accent, 15.0)),
            (false, false) => Some(space().width(15).into()),
        };
        let name = Short::new(entry.name, 13.0, self.font, self.text);
        let content = row![].push(check).push(name).spacing(10);
        let end = row![self.words(entry.note, SMALL, self.quiet)]
            .push(adds.then(|| self.words(crate::fl!("common-add"), SMALL, self.accent)))
            .spacing(10);
        let content = content.align_y(Alignment::Center);
        self.small_row(content, Some(end.into()), Some(entry.press))
    }

    pub fn month<'a, M: Clone + 'a>(self, month: Month<M>) -> Element<'a, M> {
        const DAY: f32 = 34.0;
        let turn = |angle: f32, message: M| {
            let arrow = self.arrow(Icon::ChevronRight, 14.0, angle);
            button(container(arrow).center(Length::Fill))
                .on_press(message)
                .padding(0)
                .width(26)
                .height(26)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        button::Status::Active => None,
                        _ => Some(self.hover.into()),
                    },
                    border: border::rounded(13.0_f32.min(self.round)),
                    ..button::Style::default()
                })
        };
        let name = text(month.name).size(MEDIUM).font(self.strong());
        let name = container(name.color(self.text)).center_x(Length::Fill);
        let top = row![
            turn(std::f32::consts::PI, month.earlier),
            name,
            turn(0.0, month.later)
        ]
        .align_y(Alignment::Center);
        let names = month.days.iter().map(|day| {
            container(self.words(day.clone(), 11.0, self.quiet))
                .center_x(DAY)
                .height(18)
                .into()
        });
        let mut weeks = column![row(names)].spacing(1);
        let weeks_of_month = (month.before + month.length).div_ceil(7);
        for week in 0..weeks_of_month {
            let days = (0..7).map(|place| {
                let day = (week * 7 + place + 1).checked_sub(month.before);
                let day = day.filter(|day| (1..=month.length).contains(day));
                let Some(day) = day else {
                    return space().width(DAY).into();
                };
                self.day_of_month(day, month.chosen == Some(day), (month.pick)(day as i8))
            });
            weeks = weeks.push(row(days));
        }
        let all = column![top, weeks].spacing(4).width(DAY * 7.0);
        container(all)
            .center_x(Length::Fill)
            .padding(iced::padding::top(4).bottom(10).left(START).right(EDGE))
            .into()
    }

    fn day_of_month<'a, M: Clone + 'a>(self, day: usize, on: bool, press: M) -> Element<'a, M> {
        let ink = if on { self.accent } else { self.text };
        let words = self.words(day.to_string(), 11.5, ink);
        let day = button(container(words).center(Length::Fill))
            .on_press(press)
            .padding(0)
            .width(26)
            .height(24)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    _ if on => Some(self.track.into()),
                    button::Status::Active => None,
                    _ => Some(self.hover.into()),
                },
                border: border::rounded(12.0_f32.min(self.round)),
                ..button::Style::default()
            });
        container(day).center_x(34).into()
    }

    /// A few short choices that stand together
    pub(crate) fn short_choices<'a, M: Clone + 'a, const N: usize>(
        self,
        choices: [(impl iced::widget::text::IntoFragment<'a>, bool, M); N],
    ) -> Element<'a, M> {
        let choices = choices.map(|(name, on, message)| {
            let ink = if on { self.text } else { self.quiet };
            let name = container(self.words(name, SMALL, ink)).center_y(Length::Fill);
            button(name)
                .on_press(message)
                .padding([0, 10])
                .height(26)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        _ if on => Some(self.track.into()),
                        button::Status::Active => None,
                        _ => Some(self.hover.into()),
                    },
                    border: border::rounded(self.round.min(13.0)),
                    ..button::Style::default()
                })
                .into()
        });
        container(row(choices).spacing(2))
            .padding(2)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(self.off)
                    .border(border::rounded(self.round.min(15.0)))
            })
            .into()
    }

    /// A few short choices behind a name, all of which show
    pub fn segments<'a, M: Clone + 'a, const N: usize>(
        self,
        name: &'a str,
        choices: [(&'a str, bool, M); N],
    ) -> Element<'a, M> {
        let choices = self.short_choices(choices);
        let name = self.words(name, TEXT, self.text);
        let content: Element<'a, M> = if self.is_narrow {
            column![name, choices].spacing(6).into()
        } else {
            row![container(name).width(Length::Fill), choices]
                .align_y(Alignment::Center)
                .into()
        };
        container(content)
            .padding(iced::padding::vertical(7).left(START).right(EDGE))
            .into()
    }

    /// The days of a week in their order. Each says whether it is today and whether it is free.
    pub fn week<'a, M: 'a>(self, days: [(String, bool, bool); 7]) -> Element<'a, M> {
        let days = days.map(|(name, is_today, is_free)| {
            let (color, ink, font) = match (is_today, is_free) {
                (true, _) => (self.track, self.accent, self.strong()),
                (_, true) => (Color::TRANSPARENT, self.quiet, self.font),
                _ => (self.off, self.text, self.font),
            };
            container(text(name).size(11.5).font(font).color(ink))
                .center_x(Length::Fill)
                .center_y(24)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(color)
                        .border(border::rounded(self.round.min(7.0)))
                })
                .into()
        });
        container(row(days).spacing(4))
            .padding(iced::padding::bottom(10).left(START).right(EDGE))
            .into()
    }

    pub fn elsewhere_now<'a, M: Clone + 'a>(self, place: Elsewhere<M>) -> Element<'a, M> {
        let line = Sky {
            light: place.light,
            now: place.now,
            night: self.dots,
            knob: self.quiet,
            edge: self.surface,
        };
        let is_narrow = self.is_narrow;
        let time = container(self.words(place.time, MEDIUM, self.text)).align_right(62);
        let difference = container(self.words(place.difference, 11.5, self.quiet)).align_right(50);
        let remove = self.round_button(Icon::Close, 28.0, Tint::Quiet, place.remove);
        let name = Short::new(place.name, TEXT, self.font, self.text);
        let content: Element<'a, M> = if is_narrow {
            let top = row![
                container(name).width(Length::Fill),
                time,
                difference,
                remove
            ];
            let line = container(Element::from(line)).padding(iced::padding::right(4));
            let top = top.align_y(Alignment::Center);
            column![top, line].padding(iced::padding::bottom(4)).into()
        } else {
            let name = container(name).width(108);
            let all = row![name, Element::from(line), time, difference, remove];
            let all = all.spacing(8).align_y(Alignment::Center);
            container(all).center_y(40).into()
        };
        container(content)
            .padding(iced::padding::left(START).right(4))
            .into()
    }

    pub fn language<'a, M: Clone + 'a>(self, language: LanguageRow<'a, M>) -> Element<'a, M> {
        let color = if language.number == 1 {
            self.track
        } else {
            self.off
        };
        let number = text(language.number.to_string())
            .size(11)
            .font(self.strong())
            .color(self.text);
        let number = container(number)
            .center_x(20)
            .center_y(20)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(color)
                    .border(border::rounded(10))
            });
        let name = Short::new(language.name, TEXT, self.font, self.text);
        let content = row![number, name].spacing(10).align_y(Alignment::Center);
        let value = self.words(language.value, MEDIUM, self.quiet);
        let Some((open, press)) = language.open else {
            let content = row![container(content).width(Length::Fill), value];
            return container(content.align_y(Alignment::Center))
                .center_y(self.row)
                .padding(iced::padding::left(START).right(EDGE))
                .into();
        };
        let arrow = self.arrow(Icon::ChevronDown, 14.0, open * std::f32::consts::PI);
        let end = row![value, arrow].spacing(10).align_y(Alignment::Center);
        self.page_row(content, end, self.row, press)
    }

    /// What can be done with a language. The last thing may take it away.
    pub fn language_actions<'a, M: Clone + 'a>(
        self,
        actions: impl IntoIterator<Item = (std::borrow::Cow<'a, str>, bool, M)>,
    ) -> Element<'a, M> {
        let actions = actions.into_iter().map(|(name, is_danger, message)| {
            let (words, fill) = if is_danger {
                let (ink, fill) = self.danger_paint();
                (self.danger_words(name, MEDIUM, ink), fill)
            } else {
                (self.words(name, MEDIUM, self.text), None)
            };
            let fill = fill.unwrap_or(self.off);
            button(container(words).center_y(Length::Fill))
                .on_press(message)
                .padding([0, 13])
                .height(28)
                .style(move |_: &Theme, status| button::Style {
                    background: Some(match status {
                        button::Status::Active => fill.into(),
                        _ => between(fill, self.text, 0.08).into(),
                    }),
                    border: border::rounded(14.0_f32.min(self.round)),
                    ..button::Style::default()
                })
                .into()
        });
        container(row(actions).spacing(4).wrap().vertical_spacing(4))
            .padding(
                iced::padding::top(2)
                    .right(EDGE)
                    .bottom(8)
                    .left(START + 30.0),
            )
            .into()
    }

    /// Switches that open under a row
    pub fn small_switches<'a, M: Clone + 'a>(
        self,
        switches: impl IntoIterator<Item = (std::borrow::Cow<'a, str>, bool, M)>,
    ) -> Element<'a, M> {
        let rows = switches.into_iter().map(|(name, on, message)| {
            let name = self.words(name, 13.0, self.text);
            self.small_row(name, Some(self.switch(on)), Some(message))
        });
        container(column(rows).spacing(2))
            .padding(iced::padding::bottom(8).left(START + 14.0 - EDGE))
            .into()
    }

    /// Something to know about, with what to do about it
    pub fn news<'a, M: Clone + 'a>(
        self,
        words: String,
        (name, message): (std::borrow::Cow<'a, str>, M),
    ) -> Element<'a, M> {
        let words = text(words).size(MEDIUM).font(self.font).color(self.text);
        let name = text(name).size(MEDIUM).font(self.strong()).color(self.text);
        let press = button(container(name).center_y(Length::Fill))
            .on_press(message)
            .padding([0, 12])
            .height(28)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    button::Status::Active => None,
                    _ => Some(self.hover.into()),
                },
                border: border::rounded(14.0_f32.min(self.round)),
                ..button::Style::default()
            });
        let content = row![container(words).width(Length::Fill), press]
            .spacing(10)
            .align_y(Alignment::Center);
        let content = container(content)
            .padding(iced::padding::vertical(6).left(12).right(4))
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(self.tint)
                    .border(border::rounded(self.round.min(8.0)))
            });
        container(content)
            .padding(iced::padding::vertical(2).left(START - 2.0).right(EDGE))
            .into()
    }

    /// The question before the session ends
    pub fn ask_to_leave<'a, M: Clone + 'a>(self, stay: M, leave: M) -> Element<'a, M> {
        let answers = self.answers(vec![
            self.pill(crate::fl!("common-not-yet"), Pill::Plain, Some(stay)),
            self.pill(crate::fl!("common-log-out"), Pill::Main, Some(leave)),
        ]);
        let words = crate::fl!("common-leave-body");
        let asked = column![
            self.question(crate::fl!("common-leave-title")),
            self.explain(words),
            answers
        ];
        container(self.under(asked.spacing(6)))
            .padding(iced::padding::top(6))
            .into()
    }
}

/// A day somewhere as a dashed line that is light while the sun is up, and what time it is now
struct Sky {
    light: (f32, f32),
    now: f32,
    night: Color,
    knob: Color,
    edge: Color,
}

impl Sky {
    const DASH: f32 = 8.0;
    const GAP: f32 = 3.0;
    const HIGH: f32 = 4.0;
    const KNOB: f32 = 12.0;
}

impl<M> Widget<M, Theme, Renderer> for Sky {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(24.0))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, 24)
    }

    fn draw(
        &self,
        _: &Tree,
        renderer: &mut Renderer,
        _: &Theme,
        _: &Style,
        layout: Layout<'_>,
        _: mouse::Cursor,
        _: &Rectangle,
    ) {
        let line = layout.bounds();
        let step = Self::DASH + Self::GAP;
        let count = ((line.width + Self::GAP) / step).round().max(1.0);
        let dash = (line.width + Self::GAP) / count - Self::GAP;
        let is_light = |part: f32| part >= self.light.0 && part < self.light.1;
        for index in 0..count as u32 {
            let x = index as f32 * (dash + Self::GAP);
            let color = if is_light((x + dash / 2.0) / line.width) {
                SUN
            } else {
                self.night
            };
            pill(renderer, line, x, Size::new(dash, Self::HIGH), color);
        }
        let now = self.now.clamp(0.0, 1.0);
        let around = Self::KNOB + 4.0;
        let at = line.x + now * line.width;
        for (size, color) in [
            (around, self.edge),
            (Self::KNOB, if is_light(now) { SUN } else { self.knob }),
        ] {
            let bounds = Rectangle {
                x: at - size / 2.0,
                y: line.center_y() - size / 2.0,
                width: size,
                height: size,
            };
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: border::rounded(size / 2.0),
                    snap: false,
                    ..Quad::default()
                },
                color,
            );
        }
    }
}

impl<'a, M: 'a> From<Sky> for Element<'a, M> {
    fn from(sky: Sky) -> Self {
        Self::new(sky)
    }
}
