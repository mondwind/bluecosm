//! The parts of pages where you choose how something looks: small pictures, colours, and lines
//! that show what they change.

use iced::{
    Alignment, Border, Color, Element, Length, Radians, Shadow, Theme, Vector, border,
    border::Radius,
    gradient::Linear,
    widget::{button, column, container, mouse_area, row, space, svg, text},
};

use crate::{
    attempt::Line,
    day::Day,
    dots::{Dots, Progress, hsl},
    drawing::Drawing,
    kit::{Colors, Icon},
    page::{EDGE, MEDIUM, START, TEXT, Tint},
    switch::between,
};

/// A picture to choose
pub struct Choice<'a, M> {
    pub picture: Drawing,
    pub name: &'a str,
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
        let name = self.words(self.fit(choice.name, size, 116.0), size, ink);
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
                self.centered(None, "Nothing matches that.")
            ]
            .into();
        }
        let height = 36.0 * SHOWN.min(rows.len() as f32);
        let list = container(self.scroll_with_bar(column(rows))).height(height);
        column![self.under(field), list].into()
    }

    /// A small quiet title inside a group
    pub fn caption<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        container(self.explain(words))
            .padding(iced::padding::right(EDGE).bottom(6).left(START))
            .into()
    }

    /// The theme in use, and what can be done with it
    pub fn theme_bar<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        rename: Option<M>,
        remove: Option<M>,
        customize: M,
    ) -> Element<'a, M> {
        let symbol = |icon, message: Option<M>| {
            message.map(|message| self.round_button(icon, 28.0, Tint::Quiet, message))
        };
        let customize = {
            let words = row![
                self.words("Customize", MEDIUM, self.accent),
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
        let name = self.words(self.fit(name, TEXT, 240.0), TEXT, self.text);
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
    pub fn quiet_row<'a, M: Clone + 'a>(self, name: &'a str, message: M) -> Element<'a, M> {
        self.press(
            container(self.words(name, TEXT, self.quiet)).center_y(Length::Fill),
            message,
        )
        .padding(iced::padding::left(START).right(EDGE))
        .width(Length::Fill)
        .height(36)
        .into()
    }

    /// The file that is chosen, or a way to choose one
    pub fn file<'a, M: Clone + 'a>(self, name: &'a str, message: M) -> Element<'a, M> {
        let content = row![
            self.sized(Icon::File, self.quiet, 14.0),
            self.words(self.fit(name, 13.0, 380.0), 13.0, self.text)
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
        name: &'a str,
        note: Option<&'a str>,
        chip: Chip,
        message: M,
    ) -> Element<'a, M> {
        let end: Element<'a, M> = match chip {
            Chip::Auto => self.words("Auto", MEDIUM, self.quiet),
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
        (hint, words): (&'a str, &'a str),
        on_hue: impl Fn(u32) -> M + 'a,
        on_words: impl Fn(String) -> M + 'a,
        (back, reset): (&'a str, M),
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
    pub fn text_button<'a, M: Clone + 'a>(self, words: &'a str, message: M) -> Element<'a, M> {
        button(container(self.words(words, MEDIUM, self.quiet)).center_y(Length::Fill))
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
        name: &'a str,
        value: u32,
        less: Option<M>,
        more: Option<M>,
    ) -> Element<'a, M> {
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
            container(self.words(value.to_string(), TEXT, self.text)).center_x(28),
            step(Icon::Plus, more),
        ]
        .spacing(6)
        .align_y(Alignment::Center);
        container(content)
            .center_y(self.row)
            .padding(iced::padding::left(START).right(EDGE))
            .into()
    }

    /// A line from less to more
    pub fn span<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        value: u32,
        most: u32,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let line = Dots::new(value, most, self.accent, self.dots, self.text, on_change).on_page();
        row![
            container(self.words(name, TEXT, self.text)).width(112),
            self.words("less", 11.5, self.quiet),
            line,
            self.words("more", 11.5, self.quiet),
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .height(40)
        .padding(iced::padding::left(START).right(EDGE))
        .into()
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
            button(self.words("Back to now", MEDIUM, self.accent))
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
            text(crate::day::clock(minutes))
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

    /// What has just changed, at the bottom of the window, with a way to undo it. The dashed line
    /// runs down meanwhile. `shown` brings it up from below.
    pub fn offer<'a, M: Clone + 'a>(
        self,
        words: String,
        action: (&'a str, M),
        left: f32,
        shown: f32,
    ) -> Element<'a, M> {
        let fade = move |color: Color| color.scale_alpha(shown);
        let (name, message) = action;
        let press =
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
                });
        let content = row![self.words(words, 13.0, fade(self.text)), press]
            .spacing(14)
            .align_y(Alignment::Center);
        let content = container(content)
            .center_y(40)
            .padding(iced::padding::left(18).right(8));
        let line = Progress {
            line: Line {
                filled: left,
                shown,
                failed: false,
            },
            full: self.accent,
            empty: self.track,
        };
        let line = container(line)
            .align_bottom(40)
            .width(Length::Fill)
            .padding(iced::padding::horizontal(self.round + 2.0).bottom(2));
        let pill = container(iced::widget::stack![content, line]).style(move |_: &Theme| {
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
