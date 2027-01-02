//! The parts of pages where you choose how something looks: small pictures, colours, and lines
//! that show what they change.

use std::borrow::Cow;

use iced::{
    Alignment, Border, Color, Element, Length, Radians, Shadow, Theme, Vector, border,
    border::Radius,
    gradient::Linear,
    widget::{button, column, container, mouse_area, row, space, svg, text},
};

use crate::kit::{Colors, Icon};
use crate::widgets::dots::{Dots, SolidProgress, hsl};
use crate::widgets::drawing::Drawing;
use crate::widgets::page::{EDGE, MEDIUM, Pill, SMALL, START, TEXT, Tint};
use crate::widgets::reveal::STAYING;
use crate::widgets::screen::{Layer, Screen, Thumb, Tile};
use crate::widgets::switch::between;
use bluecosm_core::locale::day::Day;

/// A picture to choose
pub struct Choice<'a, M> {
    pub picture: Drawing,
    pub name: Cow<'a, str>,
    pub on: bool,
    pub press: M,
    /// When the pointer comes and goes, for something that can be tried
    pub point: Option<(M, M)>,
}

/// A colour to choose
pub struct Dot<M> {
    /// None for a colour that isn't chosen yet
    pub color: Option<Color>,
    pub on: bool,
    pub press: M,
    pub point: Option<(M, M)>,
}

/// What is at the end of a row for a colour
pub enum Chip {
    Color(Color),
    Auto,
}

/// What a pill at the bottom of the window says, and what to do about it
pub struct Offer<'a, M> {
    pub words: String,
    /// A colour that it is about
    pub dot: Option<Color>,
    pub action: Option<(Cow<'a, str>, M)>,
    pub close: Option<M>,
    /// How much of the time is left before it goes, as a dashed line
    pub left: Option<f32>,
}

/// One of the kinds to choose from
pub struct Kind<'a, M> {
    pub name: Cow<'a, str>,
    pub is_folder: bool,
    pub on: bool,
    pub press: M,
}

/// How round the corners in a picture are: the picture, the window in it and its buttons
pub type Corners = [f32; 3];

/// A window in miniature, in these colours
pub fn window(look: Colors) -> Drawing {
    pane(look, look)
}

/// The same, half in light colours and half in dark ones
pub fn window_by_day(light: Colors, dark: Colors) -> Drawing {
    pane(light, dark)
}

fn pane(light: Colors, dark: Colors) -> Drawing {
    let split = Linear::new(Radians(115_f32.to_radians()))
        .add_stop(0.0, light.surface)
        .add_stop(0.499, light.surface)
        .add_stop(0.501, dark.surface)
        .add_stop(1.0, dark.surface);
    let grey = |look: Colors| between(look.quiet, look.surface, 0.25);
    let (left, right) = (grey(light), grey(dark));
    Drawing::new(132.0, 80.0)
        .shape([0.0, 0.0, 132.0, 80.0], 8.0, iced::Gradient::from(split))
        .outlined(between(light.line, dark.line, 0.5), 1.0)
        .shape([36.0, 1.0, 1.0, 78.0], 0.0, light.line)
        .shape([7.0, 10.0, 24.0, 4.0], 2.0, left)
        .shape([7.0, 20.0, 24.0, 8.0], 3.0, light.track)
        .shape([7.0, 34.0, 24.0, 4.0], 2.0, left)
        .shape([46.0, 12.0, 34.0, 5.0], 2.0, right)
        .shape([46.0, 26.0, 54.0, 4.0], 2.0, dark.accent)
        .shape([46.0, 39.0, 64.0, 4.0], 2.0, dark.line)
}

/// A theme: its background, words and accent colour
pub fn theme(look: Colors, line: Color) -> Drawing {
    let ink = between(look.quiet, look.surface, 0.2);
    Drawing::new(104.0, 64.0)
        .shape([0.0, 0.0, 104.0, 64.0], 8.0, look.surface)
        .outlined(line, 1.0)
        .shape([10.0, 12.0, 50.0, 4.0], 2.0, ink)
        .shape([10.0, 23.0, 68.0, 4.0], 2.0, ink.scale_alpha(0.45))
        .shape([10.0, 39.0, 16.0, 16.0], 8.0, look.accent)
}

/// Two windows next to a big one, with the gaps between them and the line around the active one
pub fn windows(look: Colors, gap: f32, line: f32, color: Color) -> Drawing {
    const WIDTH: f32 = 494.0;
    const HEIGHT: f32 = 112.0;
    let radius = look.radius;
    let big = ((WIDTH - 3.0 * gap) * 1.3 / 2.3).round();
    let small = WIDTH - 3.0 * gap - big;
    let half = (HEIGHT - 3.0 * gap) / 2.0;
    let x = 2.0 * gap + big;
    Drawing::new(WIDTH, HEIGHT)
        .shape([0.0, 0.0, WIDTH, HEIGHT], 10.0, look.hover)
        .outlined(look.line, 1.0)
        .shape(
            [
                gap - line,
                gap - line,
                big + 2.0 * line,
                HEIGHT - 2.0 * (gap - line),
            ],
            if radius < 4.0 { radius } else { radius + line },
            color,
        )
        .shape([gap, gap, big, HEIGHT - 2.0 * gap], radius, look.surface)
        .shape([x, gap, small, half], radius, look.surface)
        .outlined(look.line, 1.0)
        .shape([x, 2.0 * gap + half, small, half], radius, look.surface)
        .outlined(look.line, 1.0)
}

impl Colors {
    /// Buttons on a window, to show how round things are
    pub fn style_picture(self, corners: Corners) -> Drawing {
        self.buttons(corners, self.hover, self.surface)
    }

    /// The same window in front of something colourful, with this much of it covered
    pub fn glass_picture(self, covered: f32) -> Drawing {
        let colors = Linear::new(Radians(242_f32.to_radians()))
            .add_stop(0.0, iced::color!(0x82a1ca))
            .add_stop(0.5, iced::color!(0xa082b1))
            .add_stop(1.0, iced::color!(0x3eb0be));
        let pane = self.surface.scale_alpha(covered);
        self.buttons([8.0, 6.0, 8.0], iced::Gradient::from(colors), pane)
    }

    fn buttons(
        self,
        [outer, window, button]: Corners,
        back: impl Into<iced::Background>,
        pane: Color,
    ) -> Drawing {
        Drawing::new(132.0, 72.0)
            .shape([0.0, 0.0, 132.0, 72.0], outer, back)
            .outlined(self.line, 1.0)
            .shape(
                [14.0, 14.0, 104.0, 57.0],
                Radius::default().top(window),
                pane,
            )
            .outlined(self.line, 1.0)
            .shape([26.0, 26.0, 48.0, 5.0], 2.0, self.quiet)
            .shape([26.0, 40.0, 40.0, 16.0], button, self.accent)
            .shape([72.0, 40.0, 34.0, 16.0], button, self.off)
    }

    /// Three pictures across the page
    pub fn pictures<'a, M: Clone + 'a>(
        self,
        choices: [Choice<'a, M>; 3],
        radius: f32,
    ) -> Element<'a, M> {
        let sides = [Alignment::Start, Alignment::Center, Alignment::End];
        let choices = choices.into_iter().zip(sides).map(|(choice, side)| {
            container(self.choice_of_look(choice, 3.0, radius + 5.0, 12.5))
                .width(Length::Fill)
                .align_x(side)
                .into()
        });
        row(choices)
            .spacing(12)
            .padding(iced::padding::top(4).right(EDGE).bottom(6).left(START))
            .into()
    }

    /// As many smaller pictures as there are
    pub fn cards<'a, M: Clone + 'a>(
        self,
        cards: impl IntoIterator<Item = Choice<'a, M>>,
    ) -> Element<'a, M> {
        let cards = cards
            .into_iter()
            .map(|card| self.choice_of_look(card, 2.0, 12.0, 12.0));
        // The frame reaches out, so that the pictures line up with the words
        container(row(cards).spacing(10).wrap().vertical_spacing(10))
            .padding(
                iced::padding::top(2)
                    .right(EDGE)
                    .bottom(6)
                    .left(START - 3.0),
            )
            .into()
    }

    /// A picture with a frame around the one that is chosen, and its name
    fn choice_of_look<'a, M: Clone + 'a>(
        self,
        choice: Choice<'a, M>,
        room: f32,
        radius: f32,
        size: f32,
    ) -> Element<'a, M> {
        let ring = if choice.on {
            self.accent
        } else {
            Color::TRANSPARENT
        };
        let framed = container(choice.picture)
            .padding(room + 2.0)
            .style(move |_: &Theme| container::Style {
                border: Border {
                    color: ring,
                    width: 2.0,
                    radius: radius.into(),
                },
                ..container::Style::default()
            });
        let ink = if choice.on { self.text } else { self.quiet };
        let name = self.words(self.fit(&choice.name, size, 116.0), size, ink);
        let content = column![framed, name].spacing(6).align_x(Alignment::Center);
        self.bare(content, choice.press, choice.point)
    }

    /// A button without a look of its own, that may say when the pointer is on it
    fn bare<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        press: M,
        point: Option<(M, M)>,
    ) -> Element<'a, M> {
        let button = button(content)
            .on_press(press)
            .padding(0)
            .style(move |_: &Theme, _| button::Style {
                text_color: self.text,
                ..button::Style::default()
            });
        match point {
            Some((enter, leave)) => mouse_area(button).on_enter(enter).on_exit(leave).into(),
            None => button.into(),
        }
    }

    /// A picture across the page
    pub fn preview<'a, M: 'a>(self, picture: Drawing) -> Element<'a, M> {
        container(picture)
            .padding(iced::padding::top(2).right(EDGE).bottom(8).left(START))
            .into()
    }

    /// Around a small picture
    pub fn edge(self) -> Color {
        self.line
    }

    /// Many choices, with a field to search them. They scroll by themselves.
    pub fn long_list<'a, M: Clone + 'a>(
        self,
        field: impl Into<Element<'a, M>>,
        rows: Vec<Element<'a, M>>,
    ) -> Element<'a, M> {
        const SHOWN: f32 = 7.5;
        if rows.is_empty() {
            return column![
                self.under(field),
                self.centered(None, crate::fl!("common-gallery-empty"))
            ]
            .into();
        }
        let height = 36.0 * SHOWN.min(rows.len() as f32);
        let list = container(self.scroll_with_bar(column(rows))).height(height);
        column![self.under(field), list].into()
    }

    /// A small quiet title inside a group
    pub fn caption<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        container(self.explain(words))
            .padding(iced::padding::right(EDGE).bottom(6).left(START))
            .into()
    }

    /// The theme in use, and what can be done with it
    pub fn theme_bar<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        rename: Option<M>,
        remove: Option<M>,
        customize: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let symbol = |icon, message: Option<M>| {
            message.map(|message| self.round_button(icon, 28.0, Tint::Quiet, message))
        };
        let customize = {
            let words = row![
                self.words(crate::fl!("common-gallery-customize"), MEDIUM, self.accent),
                self.sized(Icon::ChevronRight, self.accent, 14.0)
            ]
            .spacing(4)
            .align_y(Alignment::Center);
            button(container(words).center_y(Length::Fill))
                .on_press(customize)
                .padding([0, 8])
                .height(28)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active).then(|| self.hover.into()),
                    border: border::rounded(14),
                    ..button::Style::default()
                })
        };
        let name = self.words(self.fit(&name, TEXT, 240.0), TEXT, self.text);
        let content = row![container(name).width(Length::Fill)]
            .push(symbol(Icon::Pencil, rename))
            .push(symbol(Icon::Bin, remove))
            .push(customize)
            .spacing(4)
            .align_y(Alignment::Center);
        container(content)
            .center_y(36)
            .padding(iced::padding::left(START).right(6))
            .into()
    }

    /// A row for something that isn't there yet, such as a new theme
    pub fn quiet_row<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let row = self
            .press(
                container(self.words(name, TEXT, self.quiet)).center_y(Length::Fill),
                message,
            )
            .padding(iced::padding::left(START).right(EDGE))
            .width(Length::Fill)
            .height(36);
        self.mark_highlight(row, &label)
    }

    /// The file that is chosen, or a way to choose one
    pub fn file<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let content = row![
            self.sized(Icon::File, self.quiet, 14.0),
            self.words(self.fit(&name, 13.0, 380.0), 13.0, self.text)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding([0.0, EDGE])
            .height(32)
            .into()
    }

    /// Colours on a line, and one of your own at the end
    pub fn dots<'a, M: Clone + 'a>(self, dots: impl IntoIterator<Item = Dot<M>>) -> Element<'a, M> {
        let dots = dots.into_iter().map(|dot| {
            let inner: Element<'a, M> = match dot.color {
                Some(color) => container(space())
                    .width(22)
                    .height(22)
                    .style(move |_: &Theme| {
                        container::Style::default()
                            .background(color)
                            .border(border::rounded(11))
                    })
                    .into(),
                None => svg(wheel()).width(22).height(22).into(),
            };
            let halo = dot.on.then_some(self.off);
            let dot_with_halo =
                container(inner)
                    .center(34)
                    .style(move |_: &Theme| container::Style {
                        background: halo.map(Into::into),
                        border: border::rounded(17),
                        ..container::Style::default()
                    });
            self.bare(dot_with_halo, dot.press, dot.point)
        });
        container(row(dots).spacing(4).wrap())
            .padding(
                iced::padding::top(2)
                    .right(EDGE)
                    .bottom(8)
                    .left(START - 6.0),
            )
            .into()
    }

    /// A row that shows a colour, and opens the way to change it
    pub fn color_row<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: Option<Cow<'a, str>>,
        chip: Chip,
        message: M,
    ) -> Element<'a, M> {
        let end: Element<'a, M> = match chip {
            Chip::Auto => self.words(crate::fl!("common-auto"), MEDIUM, self.quiet),
            Chip::Color(color) => container(space())
                .width(40)
                .height(22)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(color)
                        .border(border::rounded(11).color(self.line).width(1))
                })
                .into(),
        };
        self.noted_row(name, note, end, message)
    }

    /// All hues, with the colour in words and a way back. The words can be typed over.
    pub fn hues<'a, M: Clone + 'a>(
        self,
        hue: f32,
        (hint, words): (&str, &'a str),
        on_hue: impl Fn(u32) -> M + 'a,
        on_words: impl Fn(String) -> M + 'a,
        (back, reset): (impl text::IntoFragment<'a>, M),
    ) -> Element<'a, M> {
        let knob = hsl(hue, 0.7, 0.55);
        let line = Dots::hues(hue.round() as u32 % 360, knob, on_hue);
        let words = container(self.field(hint, words).on_change(on_words)).width(104);
        let bottom = row![
            words,
            space().width(Length::Fill),
            self.text_button(back, reset)
        ]
        .align_y(Alignment::Center);
        self.under(column![line, bottom].spacing(4))
    }

    /// A quiet button with only words
    pub fn text_button<'a, M: Clone + 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        self.ink_button(words, self.quiet, message)
    }

    /// The same in another colour
    pub(crate) fn ink_button<'a, M: Clone + 'a>(
        self,
        words: impl iced::widget::text::IntoFragment<'a>,
        ink: Color,
        message: M,
    ) -> Element<'a, M> {
        button(container(self.words(words, MEDIUM, ink)).center_y(Length::Fill))
            .on_press(message)
            .padding([0.0, EDGE])
            .height(28)
            .style(move |_: &Theme, status| button::Style {
                background: (status != button::Status::Active).then(|| self.hover.into()),
                border: border::rounded(14),
                ..button::Style::default()
            })
            .into()
    }

    /// A number with buttons for less and more. At an end, one of them has nothing to do.
    pub fn count<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: impl text::IntoFragment<'a>,
        less: Option<M>,
        more: Option<M>,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let step = |icon, message: Option<M>| -> Element<'a, M> {
            match message {
                Some(message) => self.round_button(icon, 28.0, Tint::Quiet, message),
                None => container(self.sized(icon, self.line, 16.0))
                    .center(28)
                    .into(),
            }
        };
        let content = row![
            container(self.words(name, TEXT, self.text)).width(Length::Fill),
            step(Icon::Minus, less),
            container(self.words(value, TEXT, self.text)).center_x(28),
            step(Icon::Plus, more),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        let row = container(content)
            .center_y(self.row)
            .padding(iced::padding::left(START).right(EDGE));
        self.mark_highlight(row, &label)
    }

    /// A line from less to more
    pub fn span<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: u32,
        most: u32,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let line = Dots::new(value, most, self.accent, self.dots, self.text, on_change).on_page();
        let line = row![
            self.words(crate::fl!("common-less"), 11.5, self.quiet),
            line,
            self.words(crate::fl!("common-more"), 11.5, self.quiet),
        ];
        self.line_row(None, (name, 112.0), line, 40.0)
    }

    /// The day as a line, solid while it is light. Moving along it looks ahead to another time.
    pub fn day<'a, M: Clone + 'a>(
        self,
        words: String,
        day: Day,
        minute: f32,
        on_change: impl Fn(u32) -> M + 'a,
        back: Option<M>,
    ) -> Element<'a, M> {
        let back = back.map(|back| {
            button(self.words(
                crate::fl!("common-gallery-back-to-now"),
                MEDIUM,
                self.accent,
            ))
            .on_press(back)
            .padding(0)
            .style(|_: &Theme, _| button::Style::default())
        });
        let top = row![container(self.words(words, MEDIUM, self.quiet)).width(Length::Fill)]
            .push(back)
            .spacing(8)
            .height(24)
            .align_y(Alignment::Center);
        let light = (day.sunrise as u32, day.sunset as u32);
        let colors = [self.accent, self.dots, self.surface, self.line];
        let line = Dots::day(minute as u32, light, colors, on_change);
        // Each time is under its end of the light. Shares of the row put it there.
        let whole = 24.0 * 60.0;
        let time = |minutes: f32| {
            text(bluecosm_core::locale::day::clock(minutes))
                .size(11)
                .font(self.font)
                .color(self.quiet)
        };
        let part = |minutes: f32| Length::FillPortion((minutes.max(1.0) * 10.0) as u16);
        let half = 60.0_f32.min(day.sunrise).min(whole - day.sunset);
        let half = half.min((day.sunset - day.sunrise) / 2.0);
        let times = row![
            space().width(part(day.sunrise - half)),
            container(time(day.sunrise)).center_x(part(2.0 * half)),
            space().width(part(day.sunset - day.sunrise - 2.0 * half)),
            container(time(day.sunset)).center_x(part(2.0 * half)),
            space().width(part(whole - day.sunset - half)),
        ];
        container(column![top, line, times])
            .padding(iced::padding::left(START).right(EDGE).bottom(8))
            .into()
    }

    /// Words at the bottom of the window, with something to do about them. `shown` brings them up
    /// from below.
    pub fn offer<'a, M: Clone + 'a>(self, offer: Offer<'a, M>, shown: f32) -> Element<'a, M> {
        let fade = move |color: Color| color.scale_alpha(shown);
        let dot = offer.dot.map(|color| {
            container(space())
                .width(18)
                .height(18)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(fade(color))
                        .border(border::rounded(9))
                })
        });
        let press = offer.action.map(|(name, message)| {
            button(container(self.words(name, 13.0, fade(self.accent))).center_y(Length::Fill))
                .on_press(message)
                .padding([0, 12])
                .height(28)
                .style(move |_: &Theme, status| button::Style {
                    background: Some(
                        fade(match status {
                            button::Status::Active => self.tint,
                            _ => self.track,
                        })
                        .into(),
                    ),
                    border: border::rounded(14),
                    ..button::Style::default()
                })
        });
        let close = offer.close.map(|message| {
            button(container(self.sized(Icon::Close, fade(self.quiet), 14.0)).center(28))
                .on_press(message)
                .padding(0)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active).then(|| fade(self.hover).into()),
                    border: border::rounded(14),
                    ..button::Style::default()
                })
        });
        let content = row![]
            .push(dot)
            .push(self.words(offer.words, 13.0, fade(self.text)))
            .push(press)
            .push(close)
            .spacing(if offer.left.is_some() { 14 } else { 12 })
            .align_y(Alignment::Center);
        let content = container(content)
            .center_y(40)
            .padding(iced::padding::left(18).right(8));
        let line = offer.left.map(|left| {
            let line = SolidProgress {
                filled: left,
                shown,
                full: self.accent,
                empty: self.track,
            };
            container(line)
                .align_bottom(40)
                .width(Length::Fill)
                .padding(iced::padding::horizontal(self.round + 2.0).bottom(2))
        });
        let pill = container(iced::widget::stack![content].push(line)).style(move |_: &Theme| {
            container::Style {
                background: Some(fade(self.surface).into()),
                border: Border {
                    color: fade(self.line),
                    width: 1.0,
                    radius: (self.round + 4.0).into(),
                },
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.3 * shown),
                    offset: Vector::new(0.0, 8.0),
                    blur_radius: 26.0,
                },
                ..container::Style::default()
            }
        });
        container(iced::widget::opaque(pill))
            .center_x(Length::Fill)
            .align_bottom(Length::Fill)
            .padding(iced::padding::bottom(6.0 + 10.0 * shown))
            .into()
    }

    /// Displays next to each other, as wide as their part of the row, with their names
    pub fn screens<'a, M: Clone + 'a>(
        self,
        screens: Vec<(Screen<'a, M>, Cow<'a, str>)>,
        height: f32,
    ) -> Element<'a, M> {
        const GAP: f32 = 14.0;
        const WIDEST: f32 = 320.0;
        const MOST: f32 = 510.0;
        let count = screens.len() as f32;
        let widths = screens
            .iter()
            .map(|(screen, _)| (screen.shape * height).min(WIDEST) + 10.0);
        let all = widths.clone().sum::<f32>();
        let room = MOST - GAP * (count - 1.0).max(0.0);
        let widths: Vec<f32> = widths.map(|width| width * (room / all).min(1.0)).collect();
        let whole = widths.iter().sum::<f32>() + GAP * (count - 1.0).max(0.0);
        let screens = screens
            .into_iter()
            .zip(widths)
            .map(|((screen, name), width)| {
                let ink = if screen.ring.is_some() {
                    self.text
                } else {
                    self.quiet
                };
                let name = self.words(self.fit(&name, SMALL, width), SMALL, ink);
                column![screen, name]
                    .spacing(6)
                    .align_x(Alignment::Center)
                    .width(Length::FillPortion(width as u16))
                    .into()
            });
        let screens = row(screens).spacing(GAP).align_y(Alignment::End);
        container(container(screens).max_width(whole))
            .center_x(Length::Fill)
            .padding(iced::padding::top(2).horizontal(EDGE).bottom(6))
            .into()
    }

    /// When a slideshow goes on, and a way to do so now. `left` is how much of the time is left.
    pub fn next_picture<'a, M: Clone + 'a>(
        self,
        words: String,
        left: f32,
        next: M,
    ) -> Element<'a, M> {
        let button = {
            let words = row![
                self.words(crate::fl!("common-gallery-next-now"), MEDIUM, self.accent),
                self.sized(Icon::Next, self.accent, 13.0)
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            button(container(words).center_y(Length::Fill))
                .on_press(next)
                .padding([0.0, EDGE])
                .height(26)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active).then(|| self.hover.into()),
                    border: border::rounded(13),
                    ..button::Style::default()
                })
        };
        let top = row![
            container(self.words(words, MEDIUM, self.quiet)).width(Length::Fill),
            button
        ]
        .height(28)
        .align_y(Alignment::Center);
        let line = SolidProgress {
            filled: left,
            shown: 1.0,
            full: self.accent,
            empty: self.off,
        };
        container(container(column![top, line].spacing(3)).max_width(326))
            .center_x(Length::Fill)
            .padding(iced::padding::horizontal(4).bottom(8))
            .into()
    }

    /// Kinds of things to choose from, and a way to add one at the end
    pub fn kinds<'a, M: Clone + 'a>(
        self,
        kinds: impl IntoIterator<Item = Kind<'a, M>>,
        add: Option<(Cow<'a, str>, M)>,
    ) -> Element<'a, M> {
        let kinds = kinds.into_iter().map(|kind| {
            let ink = if kind.on { self.text } else { self.quiet };
            let icon = kind
                .is_folder
                .then(|| self.sized(Icon::Folder, self.quiet, 13.0));
            let content = row![]
                .push(icon)
                .push(self.words(self.fit(&kind.name, 13.0, 150.0), 13.0, ink))
                .spacing(6)
                .align_y(Alignment::Center);
            button(container(content).center_y(Length::Fill))
                .on_press(kind.press)
                .padding([0, 12])
                .height(30)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        _ if kind.on => Some(self.tint.into()),
                        button::Status::Active => None,
                        _ => Some(self.hover.into()),
                    },
                    border: border::rounded(self.round),
                    ..button::Style::default()
                })
                .into()
        });
        let add = add.map(|(name, message)| {
            let content = row![
                self.sized(Icon::Plus, self.accent, 14.0),
                self.words(name, 13.0, self.accent)
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            button(container(content).center_y(Length::Fill))
                .on_press(message)
                .padding([0, 6])
                .height(30)
                .style(|_: &Theme, _| button::Style::default())
        });
        let kinds = row(kinds).spacing(4).wrap().vertical_spacing(4);
        row![container(kinds).width(Length::Fill)]
            .push(add)
            .spacing(4)
            .padding(
                iced::padding::top(4)
                    .right(EDGE)
                    .bottom(6)
                    .left(START - 4.0),
            )
            .into()
    }

    /// Pictures and colours to choose from, three in a row
    pub fn tiles<'a, M: Clone + 'a>(self, tiles: Vec<Tile<'a, M>>) -> Element<'a, M> {
        const ACROSS: usize = 3;
        let mut rows = column![].spacing(8);
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let mut cells: Vec<Element<'a, M>> =
                tiles.by_ref().take(ACROSS).map(Element::from).collect();
            // The last row keeps its columns
            cells.resize_with(ACROSS, || space().width(Length::Fill).into());
            rows = rows.push(row(cells).spacing(8));
        }
        container(rows)
            .id(STAYING)
            .padding(
                iced::padding::top(2)
                    .right(EDGE)
                    .bottom(8)
                    .left(START - 3.0),
            )
            .into()
    }

    /// A line of hues to make a new colour, which can be typed too
    pub fn new_color<'a, M: Clone + 'a>(
        self,
        title: impl text::IntoFragment<'a>,
        (hue, color): (f32, Color),
        words: &'a str,
        on_hue: impl Fn(u32) -> M + 'a,
        on_words: impl Fn(String) -> M + 'a,
        (cancel, add): (M, Option<M>),
    ) -> Element<'a, M> {
        let line = Dots::hues(hue.round() as u32 % 360, color, on_hue);
        let colour = crate::fl!("common-gallery-colour");
        let words = container(self.field(&colour, words).on_change(on_words)).width(104);
        let bottom = row![
            words,
            space().width(Length::Fill),
            self.pill(crate::fl!("common-cancel"), Pill::Plain, Some(cancel)),
            self.pill(crate::fl!("common-add"), Pill::Main, add),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        self.under(column![self.question(title), line, bottom].spacing(8))
    }

    /// The wallpaper in use, as the way to the page that changes it
    pub fn wallpaper_row<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        layer: Layer,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let picture = Thumb {
            layer,
            radius: self.radius,
            back: self.hover,
        };
        let content = row![
            container(picture).width(96).height(58),
            container(self.words(name, TEXT, self.text)).width(Length::Fill),
            self.sized(Icon::ChevronRight, self.quiet, 14.0),
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let row = self
            .press(content, message)
            .padding(iced::padding::vertical(6).left(START).right(EDGE))
            .width(Length::Fill);
        self.mark_highlight(row, &label)
    }
}

/// All hues around a circle with a plus in the middle, for a colour of your own
fn wheel() -> svg::Handle {
    use std::{fmt::Write as _, sync::LazyLock};
    static WHEEL: LazyLock<svg::Handle> = LazyLock::new(|| {
        const PARTS: u32 = 24;
        let mut slices = String::new();
        let at = |turn: f32| {
            let (sin, cos) = turn.to_radians().sin_cos();
            (12.0 + 12.0 * sin, 12.0 - 12.0 * cos)
        };
        for part in 0..PARTS {
            let turn = part as f32 * 360.0 / PARTS as f32;
            let (x, y) = at(turn);
            // A little over the next one, so that no gap shows
            let (to_x, to_y) = at(turn + 360.0 / PARTS as f32 + 1.0);
            let [red, green, blue, _] = hsl(turn, 0.72, 0.68).into_rgba8();
            let _ = write!(
                slices,
                r##"<path fill="#{red:02x}{green:02x}{blue:02x}" d="M12 12L{x} {y}A12 12 0 0 1 {to_x} {to_y}Z"/>"##
            );
        }
        let drawing = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">{slices}<path d="M7 12h10M12 7v10" stroke="white" stroke-width="2" stroke-linecap="round"/></svg>"#
        );
        svg::Handle::from_memory(drawing.into_bytes())
    });
    WHEEL.clone()
}
