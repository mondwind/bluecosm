//! What applets in the panel are made of: their buttons, workspaces, and the rows of their menus.

use std::f32::consts::PI;

use iced::{
    Alignment, Border, Color, Element, Length, Theme, border,
    widget::{button, column, container, mouse_area, row, space, stack, text},
};

use crate::apps::Picture;
use crate::kit::{CHECK, Colors, Icon};
use crate::motion::mix;
use crate::services::clips::Clip;
use crate::widgets::drawing::Drawing;
use crate::widgets::islands::Paint;
use crate::widgets::live::Link;
use crate::widgets::switch::between;
use crate::widgets::window_lines::{Line, WindowLines};
use bluecosm_core::desktop::panel::Edge;

const BODY: f32 = 13.0;
const SMALL: f32 = 12.0;
const TINY: f32 = 11.5;
/// The words of applets
const WORDS: f32 = 12.5;
const SYMBOL: f32 = 16.0;
/// How high applets are, and their round ends
const HEIGHT: f32 = 26.0;
const LEAST: f32 = 30.0;
/// From the edge of a menu to its lines and icons, as in the quick menu
const INSET: f32 = 16.0;
const ROW: f32 = 34.0;
/// What a program from elsewhere shows is this large
const FOREIGN: f32 = 16.0;

/// A workspace in the switcher
pub struct Space<M> {
    pub name: String,
    pub is_active: bool,
    pub is_urgent: bool,
    pub is_empty: bool,
    /// Its windows, if it shows them
    pub lines: Vec<Line<M>>,
    pub press: M,
}

/// What an applet shows
pub enum Sign<'a> {
    Icon(Icon),
    /// One that asks for attention, such as a battery that is low
    Alert(Icon),
    /// One with a dot, since there is something new
    New(Icon),
    /// Such as "de"
    Words(String),
    /// Of a program from elsewhere
    Picture(&'a Picture),
    /// The same, in the colour of the words around it
    Symbol(&'a Picture),
}

impl Colors {
    /// The colours of an island: `self` is the bar's palette (via `for_panel`), and `menu` is the
    /// open applet menu's palette (via `for_glass(GlassTarget::Applets)`).
    pub fn paint(self, menu: Self, opacity: f32, radius: f32) -> Paint {
        let (cover, blur) = self.panel_glass(opacity);
        Paint {
            surface: self.surface,
            line: self.line,
            menu_line: menu.line,
            panel_opacity: opacity.clamp(0.0, 1.0),
            cover,
            blur,
            menu_cover: menu.glass(),
            menu_blur: menu.is_glass(),
            radius,
        }
    }

    /// The button of an applet. Its middle button and wheel can do something too.
    pub fn applet<'a, M: Clone + 'a>(
        self,
        signs: Vec<Sign<'a>>,
        ink: Color,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        let link = Link::default();
        let content = container(self.signs(signs, ink, &link)).center_y(Length::Fill);
        let held = row![space().height(HEIGHT), content].align_y(Alignment::Center);
        let inside = container(held).center_x(Length::Shrink);
        let button = self
            .plain_button(inside, message)
            .padding([0, 7])
            .height(HEIGHT);
        self.live(button, HEIGHT / 2.0, on.then_some(self.tint), link)
    }

    /// Symbols and words next to each other
    fn signs<'a, M: 'a>(self, signs: Vec<Sign<'a>>, ink: Color, link: &Link) -> Element<'a, M> {
        let glyph = |icon, ink| self.glyph(icon, (ink, ink), SYMBOL, link);
        let is_alone = signs.len() == 1;
        let signs = signs.into_iter().map(|sign| match sign {
            Sign::Icon(icon) if is_alone => {
                container(glyph(icon, ink)).center_x(LEAST - 14.0).into()
            }
            Sign::Icon(icon) => glyph(icon, ink),
            Sign::Alert(icon) => glyph(icon, self.danger),
            Sign::New(icon) => {
                let dot = container(space().width(6).height(6)).style(move |_: &Theme| {
                    container::Style {
                        background: Some(self.accent.into()),
                        border: border::rounded(3),
                        ..container::Style::default()
                    }
                });
                let symbol = container(glyph(icon, ink)).padding([0, 1]);
                stack![symbol, container(dot).align_right(Length::Fill)].into()
            }
            Sign::Words(words) => self.words(words, WORDS, ink),
            Sign::Picture(picture) => shown(picture, FOREIGN, None),
            Sign::Symbol(picture) => shown(picture, FOREIGN, Some(ink)),
        });
        row(signs).spacing(7).align_y(Alignment::Center).into()
    }

    /// The words of an applet, cut off where there is no more room
    pub fn shortened(self, words: &str, room: f32) -> String {
        self.fit(words, WORDS, room)
    }

    pub fn accent_ink(self, on: bool) -> Color {
        if on { self.accent } else { self.text }
    }

    pub fn dots_color(self) -> Color {
        self.dots
    }

    pub fn quiet_color(self) -> Color {
        self.quiet
    }

    pub fn danger_color(self) -> Color {
        self.danger
    }

    /// A line around an applet that can be dragged, or that is selected
    pub fn draggable<'a, M: 'a>(self, content: Element<'a, M>, is_chosen: bool) -> Element<'a, M> {
        if is_chosen {
            let ring = container(space().width(Length::Fill).height(Length::Fill)).style(
                move |_: &Theme| container::Style {
                    border: Border {
                        color: self.accent,
                        width: 1.0,
                        radius: (HEIGHT / 2.0).into(),
                    },
                    ..container::Style::default()
                },
            );
            return container(stack![content, ring]).padding([0, 2]).into();
        }
        let ring = crate::widgets::dotted::Dotted {
            color: self.dots,
            radius: f32::INFINITY,
        };
        container(stack![content, ring]).padding([0, 2]).into()
    }

    /// The workspaces of a display. The one in use has a map of its windows.
    pub fn spaces<'a, M: Clone + 'a>(self, spaces: Vec<Space<M>>) -> Element<'a, M> {
        let spaces = spaces.into_iter().map(|space| {
            let ink = match () {
                () if space.is_active => self.accent,
                () if space.is_urgent => self.danger,
                () if space.is_empty => self.quiet,
                () => self.text,
            };
            let font = if space.is_empty && !space.is_active {
                self.font
            } else {
                self.strong()
            };
            let name = text(space.name).size(WORDS).font(font).color(ink);
            let name = name.wrapping(text::Wrapping::None);
            let number = button(container(name).center_y(Length::Fill))
                .on_press(space.press)
                .padding([0, 9])
                .height(HEIGHT)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active && !space.is_active)
                        .then(|| self.hover.into()),
                    border: border::rounded(HEIGHT / 2.0),
                    ..button::Style::default()
                });
            if !space.is_active {
                return number.into();
            }
            let map = (!space.lines.is_empty()).then(|| {
                let lines = WindowLines {
                    lines: space.lines,
                    accent: self.accent,
                    dots: self.dots,
                };
                container(lines).padding(iced::padding::right(8))
            });
            container(row![number].push(map))
                .style(move |_: &Theme| container::Style {
                    background: Some(self.tint.into()),
                    border: border::rounded(HEIGHT / 2.0),
                    ..container::Style::default()
                })
                .into()
        });
        row(spaces).spacing(1).into()
    }

    /// The name of a part of a menu
    pub fn menu_title<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        container(self.words(words, SMALL, self.quiet))
            .padding(iced::padding::top(4).bottom(2).left(INSET).right(INSET))
            .into()
    }

    /// A row with a symbol, and something at its end
    pub fn menu_row<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        words: impl text::IntoFragment<'a>,
        end: Option<Element<'a, M>>,
        message: M,
    ) -> Element<'a, M> {
        let link = Link::default();
        let content = row![
            self.glyph(icon, (self.quiet, self.text), SYMBOL, &link),
            self.words(words, BODY, self.text),
            space().width(Length::Fill),
        ]
        .push(end)
        .spacing(10)
        .align_y(Alignment::Center);
        let press = self
            .plain_button(container(content).center_y(Length::Fill), message)
            .padding([0, 8])
            .width(Length::Fill)
            .height(ROW);
        let press = self.live(press, self.radius, None, link);
        container(press).padding([0, 8]).into()
    }

    /// Something that is only told, with a value at the end
    pub fn menu_told<'a, M: 'a>(
        self,
        icon: Icon,
        words: impl text::IntoFragment<'a>,
        value: impl text::IntoFragment<'a>,
    ) -> Element<'a, M> {
        let content = row![
            self.sized(icon, self.quiet, SYMBOL),
            self.words(words, BODY, self.text),
            space().width(Length::Fill),
            self.words(value, SMALL, self.quiet),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        container(content)
            .center_y(ROW)
            .padding([0.0, INSET])
            .into()
    }

    /// Words at the end of a row
    pub fn menu_end<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        self.words(words, SMALL, self.quiet)
    }

    /// A row of a window, with its app
    pub fn menu_window<'a, M: Clone + 'a>(
        self,
        picture: Option<&'a Picture>,
        title: &str,
        message: M,
    ) -> Element<'a, M> {
        let picture = match picture {
            Some(picture) => shown(picture, 20.0, None),
            None => self.sized(Icon::Window, self.quiet, 20.0),
        };
        let content = row![
            picture,
            self.words(self.fit(title, BODY, 220.0), BODY, self.text)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let press = self
            .press(container(content).center_y(Length::Fill), message)
            .padding([0, 8])
            .width(Length::Fill)
            .height(ROW);
        container(press).padding([0, 8]).into()
    }

    /// A row of the menu of a program: whether it is ticked, if it can be, and how far the rows under
    /// it are open, if it has some. Without a message it can't be used now.
    pub fn program_row<'a, M: Clone + 'a>(
        self,
        words: &str,
        mark: Option<bool>,
        more: Option<f32>,
        indent: f32,
        message: Option<M>,
    ) -> Element<'a, M> {
        let ink = if message.is_some() {
            self.text
        } else {
            self.quiet
        };
        let mark = mark.map(|on| -> Element<'a, M> {
            if on {
                self.sized(Icon::Check, self.accent, CHECK)
            } else {
                space().width(CHECK).into()
            }
        });
        let arrow = more.map(|open| self.arrow(Icon::ChevronDown, 14.0, open * PI));
        let content = row![]
            .push(mark)
            .push(self.words(self.fit(words, BODY, 210.0), BODY, ink))
            .push(space().width(Length::Fill))
            .push(arrow)
            .spacing(10)
            .align_y(Alignment::Center);
        let content = container(content).center_y(Length::Fill);
        let padding = iced::padding::left(8.0 + indent).right(8);
        let line: Element<'a, M> = match message {
            Some(message) => self
                .press(content, message)
                .padding(padding)
                .width(Length::Fill)
                .height(ROW)
                .into(),
            None => container(content)
                .padding(padding)
                .width(Length::Fill)
                .height(ROW)
                .into(),
        };
        container(line).padding([0, 8]).into()
    }

    /// All of a menu, with room at the end that is away from the applets
    pub fn menu<'a, M: 'a>(self, rows: Vec<Element<'a, M>>, edge: Edge) -> Element<'a, M> {
        let padding = match edge {
            Edge::Top => iced::padding::bottom(8),
            Edge::Bottom => iced::padding::top(8),
        };
        container(column(rows))
            .padding(padding)
            .width(Length::Fill)
            .into()
    }

    /// A line of a menu that shows a part of something
    pub fn menu_part<'a, M: 'a>(self, part: f32) -> Element<'a, M> {
        let line = self.under_amount(part.clamp(0.0, 1.0));
        container(line)
            .padding(iced::padding::left(INSET + 26.0).right(INSET).bottom(8))
            .into()
    }

    /// Full-width dotted meter for System Load and compact telemetry blocks.
    pub fn menu_meter<'a, M: 'a>(self, part: f32) -> Element<'a, M> {
        self.under_amount(part.clamp(0.0, 1.0))
    }

    /// Reactive pill ↔ rounded-rectangle text toggle (for Do Not Disturb, etc.).
    pub fn menu_pill_toggle<'a, M: Clone + 'a>(
        self,
        label: impl text::IntoFragment<'a>,
        is_on: bool,
        message: M,
    ) -> Element<'a, M> {
        let (bg, fg) = if is_on {
            (self.accent, self.on_accent())
        } else {
            (self.off, self.quiet)
        };
        let radius = if is_on { 9.0_f32.min(self.round) } else { 14.0 };
        let font = if is_on { self.strong() } else { self.font };
        let words = text(label)
            .size(self.text_size(TINY))
            .font(font)
            .color(fg)
            .wrapping(text::Wrapping::None);
        button(container(words).center_y(Length::Fill))
            .on_press(message)
            .padding([0, 13])
            .height(26)
            .style(move |_: &Theme, status| button::Style {
                background: Some(
                    match status {
                        button::Status::Active => bg,
                        button::Status::Hovered => between(bg, self.text, 0.08),
                        button::Status::Pressed => between(bg, Color::BLACK, 0.10),
                        button::Status::Disabled => bg,
                    }
                    .into(),
                ),
                border: border::rounded(radius),
                text_color: fg,
                ..button::Style::default()
            })
            .into()
    }

    fn under_amount<'a, M: 'a>(self, part: f32) -> Element<'a, M> {
        let filled = ((part * 1000.0) as u16).max(1);
        let rest = 1000 - filled.min(999);
        row![
            self.mark(true, Length::FillPortion(filled), 5.0),
            self.mark(false, Length::FillPortion(rest), 5.0)
        ]
        .spacing(3)
        .into()
    }

    /// The panel below, while applets are arranged
    pub fn arranging<'a, M: Clone + 'a>(
        self,
        title: Element<'a, M>,
        done: M,
        parts: Vec<Element<'a, M>>,
    ) -> Element<'a, M> {
        let done = button(
            container(self.words(crate::fl!("common-done"), SMALL, self.accent)).center_y(28),
        )
        .on_press(done)
        .padding([0, 12])
        .style(move |_: &Theme, status| button::Style {
            background: (status != button::Status::Active).then(|| self.hover.into()),
            border: border::rounded(14),
            ..button::Style::default()
        });
        let top = row![title, space().width(Length::Fill), done].align_y(Alignment::Center);
        let top = container(top).padding(iced::padding::left(INSET).right(6));
        let content = parts.into_iter().fold(column![top], |content, part| {
            content.push(self.separator()).push(part)
        });
        self.surface(container(content).padding([8, 0]), 14.0)
            .width(640)
            .into()
    }

    /// The name of an applet that is being changed, or what can be done
    pub fn arranging_title<'a, M: 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        note: impl text::IntoFragment<'a>,
    ) -> Element<'a, M> {
        row![
            text(words).size(BODY).font(self.strong()).color(self.text),
            self.words(note, SMALL, self.quiet)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .into()
    }

    /// Choices on a line, each with its name under it
    pub fn arranging_steps<'a, M: 'a>(self, steps: Vec<Element<'a, M>>) -> Element<'a, M> {
        container(row(steps).spacing(4))
            .padding([2.0, INSET])
            .into()
    }

    /// The button of the hub, which has no background of its own, nor room at its ends
    pub fn hub_clock<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        message: M,
    ) -> Element<'a, M> {
        button(container(content).center_y(Length::Fill))
            .on_press(message)
            .padding(0)
            .height(HEIGHT)
            .style(|_: &Theme, _| button::Style::default())
            .into()
    }

    /// Content that gives up its room and fades as less of it shows, from 1 to 0
    fn leaving<'a, M: 'a>(
        content: impl Into<Element<'a, M>>,
        width: f32,
        shows: f32,
    ) -> Element<'a, M> {
        container(content).width(width * shows).clip(true).into()
    }

    /// The song that plays, in the closed hub
    pub fn hub_song<'a, M: 'a>(self, title: &str, shows: f32) -> Element<'a, M> {
        const BARS: [f32; 3] = [6.0, 11.0, 8.0];
        const GAP: f32 = 12.0;
        let title = self.fit(title, WORDS, 140.0);
        let width = 10.0 + 8.0 + self.width(&title, WORDS) + 2.0 + GAP;
        let bars = BARS.into_iter().enumerate().fold(
            Drawing::new(10.0, 12.0),
            |drawing, (index, height)| {
                let place = [index as f32 * 4.0, 12.0 - height, 2.0, height];
                drawing.shape(place, 1.0, self.accent.scale_alpha(shows))
            },
        );
        let ink = self.text.scale_alpha(shows);
        let content = row![Element::from(bars), self.words(title, WORDS, ink)]
            .spacing(8)
            .align_y(Alignment::Center);
        Self::leaving(content, width, shows)
    }

    /// The date in the hub, or the name of what the pointer is on. `open` is how far the hub is open, and
    /// `chosen` how far it shows the calendar.
    pub fn hub_date<'a, M: 'a>(
        self,
        date: String,
        name: Option<String>,
        (is_shown, open, chosen): (bool, f32, f32),
    ) -> Element<'a, M> {
        /// Room for every name, so that the time stays where it is
        const NAMES: f32 = 60.0;
        const GAP: f32 = 9.0;
        let own = self.width(&date, WORDS) + 2.0;
        let closed = if is_shown { own + GAP } else { 0.0 };
        let width = mix(closed, own.max(NAMES) + GAP, open);
        let alpha = if is_shown { 1.0 } else { open };
        let words = match name {
            Some(name) => self.words(name, WORDS, self.accent),
            None => {
                let ink = between(self.quiet, self.accent, chosen);
                self.words(date, WORDS, ink.scale_alpha(alpha))
            }
        };
        container(words)
            .align_right(width)
            .padding(iced::padding::right(GAP.min(width)))
            .clip(true)
            .into()
    }

    pub fn hub_time<'a, M: 'a>(self, time: String, chosen: f32) -> Element<'a, M> {
        text(time)
            .size(BODY)
            .font(self.strong())
            .color(between(self.text, self.accent, chosen))
            .wrapping(text::Wrapping::None)
            .into()
    }

    /// What is left of a timer, in the closed hub
    pub fn hub_left<'a, M: 'a>(self, left: &str, shows: f32) -> Element<'a, M> {
        const GAP: f32 = 12.0;
        let width = GAP + self.width(left, WORDS) + 2.0;
        let words = self.words(left.to_owned(), WORDS, self.accent.scale_alpha(shows));
        let words = container(words).padding(iced::padding::left(GAP * shows));
        Self::leaving(words, width, shows)
    }

    /// A notification: its title, where and when it is from, and its words
    pub fn menu_note<'a, M: Clone + 'a>(
        self,
        picture: Option<Picture>,
        [title, about, words]: [&str; 3],
        show: M,
        clear: M,
    ) -> Element<'a, M> {
        // Next to the picture and the button that clears it
        const ROOM: f32 = 254.0;
        let picture = match picture {
            Some(picture) => shown(&picture, FOREIGN, None),
            None => self.sized(Icon::Bell, self.quiet, SYMBOL),
        };
        let title_room = ROOM - self.width(about, TINY) - 8.0;
        let title = text(self.fit(title, BODY, title_room))
            .size(BODY)
            .font(self.strong())
            .color(self.text)
            .wrapping(text::Wrapping::None);
        let top = row![
            title,
            space().width(Length::Fill),
            self.words(about.to_owned(), TINY, self.quiet)
        ]
        .align_y(Alignment::Center);
        let words = (!words.is_empty()).then(|| {
            // Two lines, of which the first rarely ends at the edge
            text(self.fit(words, SMALL, ROOM * 1.8))
                .size(SMALL)
                .font(self.font)
                .color(self.quiet)
        });
        let clear = self
            .press(self.sized(Icon::Close, self.quiet, 14.0), clear)
            .padding(3);
        let content = row![
            container(picture).padding(iced::padding::top(1)),
            column![top].push(words).spacing(2).width(ROOM),
            clear,
        ]
        .spacing(10);
        let press = self
            .press(content, show)
            .padding(iced::padding::all(8).right(4))
            .width(Length::Fill);
        container(press).padding([0, 8]).into()
    }

    /// Something that was copied, and whether a paste would give it now
    pub fn menu_clip<'a, M: Clone + 'a>(
        self,
        clip: &Clip,
        is_current: bool,
        copy: M,
        clear: M,
    ) -> Element<'a, M> {
        const ROOM: f32 = 224.0;
        let is_image = matches!(clip.picture, Some(Picture::Image(_)));
        let (inv_bg, inv_fg) = self.inverted();
        let (row_bg, fg, quiet_fg, mark_color) = if is_current && !is_image {
            (Some(inv_bg), inv_fg, inv_fg.scale_alpha(0.72), inv_fg)
        } else if is_current {
            (Some(self.tint), self.text, self.quiet, self.accent)
        } else {
            (None, self.text, self.quiet, self.accent)
        };
        let mark: Element<'a, M> = if is_current {
            self.sized(Icon::Check, mark_color, CHECK)
        } else {
            space().width(CHECK).into()
        };
        let content = match &clip.picture {
            Some(Picture::Image(handle)) => iced::widget::image(handle.clone())
                .height(48)
                .border_radius(4)
                .into(),
            _ => self.words(self.fit(&clip.words, SMALL, ROOM), SMALL, fg),
        };
        let clear = button(self.sized(Icon::Close, quiet_fg, 14.0))
            .on_press(clear)
            .padding(3)
            .style(move |_: &Theme, status| button::Style {
                background: (status != button::Status::Active).then(|| {
                    if is_current && !is_image {
                        inv_fg.scale_alpha(0.14).into()
                    } else {
                        self.hover.into()
                    }
                }),
                border: border::rounded(6.0),
                ..button::Style::default()
            });
        let content = row![mark, container(content).width(Length::Fill), clear]
            .spacing(10)
            .align_y(Alignment::Center);
        let radius = if is_current {
            10.0_f32.min(self.round)
        } else {
            self.radius
        };
        let press = button(content)
            .on_press(copy)
            .padding(iced::padding::all(7).left(10).right(6))
            .width(Length::Fill)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    button::Status::Active => row_bg.map(iced::Background::Color),
                    button::Status::Hovered => Some(
                        row_bg
                            .map_or(self.hover, |bg| between(bg, self.surface, 0.08))
                            .into(),
                    ),
                    button::Status::Pressed => Some(
                        row_bg
                            .map_or(self.line, |bg| between(bg, Color::BLACK, 0.10))
                            .into(),
                    ),
                    button::Status::Disabled => row_bg.map(iced::Background::Color),
                },
                border: border::rounded(radius),
                text_color: fg,
                ..button::Style::default()
            });
        container(press).padding([2, 8]).into()
    }

    /// A small remark in a menu, which can take several lines
    pub fn menu_remark<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        let words = text(words).size(TINY).font(self.font).color(self.quiet);
        container(words)
            .padding(iced::padding::top(4).bottom(4).left(INSET).right(INSET))
            .into()
    }
}

/// What the wheel and the other buttons do on something
pub fn with_wheel<'a, M: Clone + 'a>(
    content: impl Into<Element<'a, M>>,
    turn: impl Fn(f32) -> M + 'a,
) -> Element<'a, M> {
    mouse_area(content)
        .on_scroll(move |delta| {
            turn(match delta {
                iced::mouse::ScrollDelta::Lines { y, .. } => y,
                iced::mouse::ScrollDelta::Pixels { y, .. } => y / 40.0,
            })
        })
        .into()
}

pub(crate) fn shown<'a, M: 'a>(picture: &Picture, size: f32, ink: Option<Color>) -> Element<'a, M> {
    match picture {
        Picture::Svg(handle) => iced::widget::svg(handle.clone())
            .width(size)
            .height(size)
            .style(move |_: &Theme, _| iced::widget::svg::Style { color: ink })
            .into(),
        Picture::Image(handle) => iced::widget::image(handle.clone())
            .width(size)
            .height(size)
            .into(),
    }
}

/// The same, but only this much of it shows
pub(crate) fn shown_part<'a, M: 'a>(picture: &Picture, size: f32, shows: f32) -> Element<'a, M> {
    match picture {
        Picture::Svg(handle) => iced::widget::svg(handle.clone())
            .width(size)
            .height(size)
            .opacity(shows)
            .into(),
        Picture::Image(handle) => iced::widget::image(handle.clone())
            .width(size)
            .height(size)
            .opacity(shows)
            .into(),
    }
}
