//! The parts that pages of the settings window are made of. Everything lines up at the same
//! place, whether a row has a check mark in front of it or not.

use std::borrow::Cow;

use iced::{
    Alignment, Border, Color, Element, Font, Length, Theme, border, font,
    widget::{
        button, column, container, mouse_area, opaque, row, scrollable, space, stack, svg, text,
        text_input,
    },
};

use crate::{
    columns::Columns,
    kit::{CHECK, Colors, Icon},
    reveal::PAGE,
    switch::Switch,
};

pub(crate) const TEXT: f32 = 13.5;
pub(crate) const MEDIUM: f32 = 12.5;
pub(crate) const SMALL: f32 = 12.0;
/// How wide a page gets, and the room next to it when the window is narrow
const USUAL: f32 = 540.0;
/// The most, for one list and for two columns
const WIDEST: [f32; 2] = [860.0, 1600.0];
const MARGIN: f32 = 24.0;
/// Where a row starts, and where its words start
pub(crate) const EDGE: f32 = 10.0;
pub(crate) const START: f32 = EDGE + CHECK + 10.0;
/// The words in front of a line of choices
const LABEL: f32 = 120.0;

/// Rows that belong together, with a title if they need one
pub struct Group<'a, M> {
    pub title: Option<Cow<'a, str>>,
    pub rows: Vec<Element<'a, M>>,
}

/// How wide a page is where there is this much room. It grows with the window, but slower, so that
/// the end of a row stays near its start. With enough room, a page with several groups has them
/// next to each other.
pub fn page_width(room: f32, is_list: bool) -> f32 {
    /// The room in a window that has its usual size
    const ROOM: f32 = 667.0;
    /// The least room for two columns
    const COLUMNS: f32 = 1240.0;
    let width = if room < COLUMNS || is_list {
        (USUAL + (room - ROOM) * 0.55).clamp(USUAL, WIDEST[0])
    } else {
        (room * 0.86).min(WIDEST[1])
    };
    width.min(room - MARGIN * 2.0).max(0.0)
}

impl Colors {
    pub(crate) fn strong(self) -> Font {
        Font {
            weight: font::Weight::Semibold,
            ..self.font
        }
    }

    /// The window itself. A window that fills the screen has no round corners.
    pub fn window<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        maximized: bool,
    ) -> Element<'a, M> {
        let (width, radius) = if maximized {
            (0.0, 0.0)
        } else {
            (1.0, self.window_radius)
        };
        container(content)
            .padding(width)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(self.surface.scale_alpha(self.glass).into()),
                border: Border {
                    color: self.line,
                    width,
                    radius: radius.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    pub(crate) fn hairline<'a, M: 'a>(
        self,
        width: impl Into<Length>,
        height: impl Into<Length>,
    ) -> Element<'a, M> {
        container(space().width(width).height(height))
            .style(move |_: &Theme| container::Style::default().background(self.line))
            .into()
    }

    /// The sidebar, which can have a colour of its own
    pub fn side<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        maximized: bool,
    ) -> container::Container<'a, M> {
        // It fits into the corners of the window
        let radius = if maximized {
            0.0
        } else {
            (self.window_radius - 1.0).max(0.0)
        };
        let color = self
            .sidebar
            .map(|color| color.scale_alpha(self.glass).into());
        container(content)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: color,
                border: border::rounded(border::left(radius)),
                ..container::Style::default()
            })
    }

    /// The sidebar over a page, which is darker meanwhile. A press next to it closes it.
    pub fn over<'a, M: Clone + 'a>(
        self,
        side: impl Into<Element<'a, M>>,
        maximized: bool,
        shown: f32,
        close: M,
    ) -> Element<'a, M> {
        let radius = if maximized {
            0.0
        } else {
            (self.window_radius - 1.0).max(0.0)
        };
        let corners = border::radius(0).left(radius);
        let side = container(row![side.into(), self.divider()]).style(move |_: &Theme| {
            container::Style::default()
                .background(self.surface)
                .border(border::rounded(corners))
        });
        let shade =
            container(space().width(Length::Fill).height(Length::Fill)).style(move |_: &Theme| {
                container::Style::default()
                    .background(Color::BLACK.scale_alpha(0.35 * shown))
                    .border(border::rounded(border::radius(0).right(radius)))
            });
        let shade = mouse_area(shade).on_press(close);
        opaque(row![side, shade])
    }

    /// The line between the sidebar and the page
    pub fn divider<'a, M: 'a>(self) -> Element<'a, M> {
        self.hairline(1, Length::Fill)
    }

    /// Between groups in the sidebar
    pub fn side_line<'a, M: 'a>(self) -> Element<'a, M> {
        container(self.hairline(Length::Fill, 1))
            .padding([5, 10])
            .into()
    }

    /// A page in the sidebar. `elsewhere` marks one that opens another program.
    pub fn side_row<'a, M: Clone + 'a>(
        self,
        (icon, name): (Icon, &'a str),
        here: bool,
        names: bool,
        elsewhere: bool,
        message: M,
    ) -> Element<'a, M> {
        let tint = if here { self.accent } else { self.quiet };
        let mut content = row![self.sized(icon, tint, 16.0)]
            .spacing(10)
            .align_y(Alignment::Center);
        if names {
            content = content
                .push(self.words(name, 13.0, self.text))
                .push(space().width(Length::Fill));
            if elsewhere {
                content = content.push(self.sized(Icon::Elsewhere, self.quiet, 13.0));
            }
        }
        button(container(content).center_y(Length::Fill))
            .on_press(message)
            .padding([0, 10])
            .width(Length::Fill)
            .height(self.side_row)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    _ if here => Some(self.tint.into()),
                    button::Status::Active => None,
                    _ => Some(self.hover.into()),
                },
                border: border::rounded(self.radius),
                ..button::Style::default()
            })
            .into()
    }

    pub fn title<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        crate::short::Short::new(words, 19.0, self.strong(), self.text).into()
    }

    /// The top of a page: its title in line with what is below, and the button that closes the
    /// window in the corner. `room` is the width there is for the page, which is `width` wide.
    pub fn page_top<'a, M: Clone + 'a>(
        self,
        room: f32,
        width: f32,
        title: impl Into<Element<'a, M>>,
        close: M,
    ) -> Element<'a, M> {
        const CLOSE: f32 = 36.0;
        let side = ((room - width) / 2.0).max(MARGIN);
        let right = side.max(EDGE + CLOSE + 8.0);
        let title = container(title)
            .center_y(CLOSE)
            .width(Length::Fill)
            .padding(iced::padding::left(side).right(right));
        let close = container(self.round_button(Icon::Close, CLOSE, Tint::Quiet, close))
            .align_right(Length::Fill)
            .padding(iced::padding::right(EDGE));
        container(stack![title, close])
            .padding(iced::padding::top(10).bottom(6))
            .into()
    }

    /// A round button without a background until the pointer is on it
    pub fn round_button<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        size: f32,
        tint: Tint,
        message: M,
    ) -> Element<'a, M> {
        let tint = self.of(tint);
        button(container(self.sized(icon, tint, 16.0)).center(size))
            .on_press(message)
            .padding(0)
            .style(move |_: &Theme, status| button::Style {
                background: (status != button::Status::Active).then(|| self.hover.into()),
                border: border::rounded(size / 2.0),
                ..button::Style::default()
            })
            .into()
    }

    fn of(self, tint: Tint) -> Color {
        match tint {
            Tint::Text => self.text,
            Tint::Quiet => self.quiet,
        }
    }

    /// Keeps a page in the middle and lets it scroll. See `page_width`.
    pub fn page<'a, M: 'a>(self, width: f32, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let content = container(content).max_width(width).width(Length::Fill);
        let content = container(content)
            .center_x(Length::Fill)
            .padding(iced::padding::top(16).right(MARGIN).bottom(24).left(MARGIN));
        self.bar(content).id(PAGE).into()
    }

    pub fn scroll_with_bar<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        self.bar(content).into()
    }

    pub(crate) fn bar<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
    ) -> scrollable::Scrollable<'a, M> {
        let bar = scrollable::Scrollbar::new()
            .width(5)
            .scroller_width(5)
            .margin(3);
        scrollable(content)
            .direction(scrollable::Direction::Vertical(bar))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |theme: &Theme, status| {
                let mut style = scrollable::default(theme, status);
                let held = !matches!(status, scrollable::Status::Active { .. });
                let color = if held { self.dots } else { self.line };
                style.container = container::Style::default();
                style.vertical_rail = scrollable::Rail {
                    background: None,
                    border: Border::default(),
                    scroller: scrollable::Scroller {
                        background: color.into(),
                        border: border::rounded(2.5),
                    },
                };
                style
            })
    }

    /// Everything on a page, with a line between the groups. A wide window has them next to each
    /// other.
    pub fn groups<'a, M: 'a>(
        self,
        groups: impl IntoIterator<Item = Group<'a, M>>,
    ) -> Element<'a, M> {
        let mut names = Vec::new();
        let groups = groups.into_iter().map(|group| {
            names.push(group.title.as_ref().map(ToString::to_string));
            let title = group.title.map(|title| {
                let padding = iced::padding::top(4).right(EDGE).bottom(6).left(START);
                container(self.words(title, SMALL, self.quiet)).padding(padding)
            });
            column![]
                .push(title)
                .extend(group.rows)
                .width(Length::Fill)
                .into()
        });
        let groups = groups.collect();
        Columns::new(groups, names, self.line).into()
    }

    pub fn switch<'a, M: 'a>(self, on: bool) -> Element<'a, M> {
        Switch {
            on,
            track: (self.off, self.track),
            knob: (self.dots, self.accent),
        }
        .into()
    }

    /// A row that takes a click anywhere, with this at its end
    pub(crate) fn page_row<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        end: impl Into<Element<'a, M>>,
        height: f32,
        message: M,
    ) -> Element<'a, M> {
        let content = row![container(content).width(Length::Fill), end.into()]
            .spacing(10)
            .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding(iced::padding::left(START).right(EDGE))
            .width(Length::Fill)
            .height(height)
            .into()
    }

    /// A setting that is on or off, with a note for what isn't clear from its name
    pub fn toggle<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        note: Option<&'a str>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        self.noted_row(name, note, self.switch(on), message)
    }

    /// A row with a note under its name, if it has one
    pub(crate) fn noted_row<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        note: Option<&'a str>,
        end: Element<'a, M>,
        message: M,
    ) -> Element<'a, M> {
        let name = self.words(name, TEXT, self.text);
        let Some(note) = note else {
            return self.page_row(name, end, self.row, message);
        };
        // The note takes more lines in a narrow window, and the row grows with it
        let note = text(note).size(SMALL).font(self.font).color(self.quiet);
        let words = column![name, note].spacing(2).width(Length::Fill);
        let content = row![words, end].spacing(16).align_y(Alignment::Center);
        self.press(content, message)
            .padding(iced::padding::vertical(8).left(START).right(EDGE))
            .width(Length::Fill)
            .into()
    }

    /// A row that opens a page inside this one, with how things are there
    pub fn inner_page<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        value: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let end = row![
            self.words(value, MEDIUM, self.quiet),
            self.sized(Icon::ChevronRight, self.quiet, 14.0)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.page_row(self.words(name, TEXT, self.text), end, self.row, message)
    }

    /// A row that opens another program
    pub fn elsewhere<'a, M: Clone + 'a>(self, name: &'a str, message: M) -> Element<'a, M> {
        let icon = self.sized(Icon::Elsewhere, self.quiet, 14.0);
        self.page_row(self.words(name, TEXT, self.quiet), icon, 36.0, message)
    }

    /// One of several choices, with a check mark in front of the one in use
    pub fn pick<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        // A long name takes more lines in a narrow window, and the row grows with it
        let name = text(name).size(TEXT).font(self.font).color(self.text);
        let content = row![self.check(on), name]
            .spacing(10)
            .align_y(Alignment::Center);
        self.press(content, message)
            .padding([9.2, EDGE])
            .width(Length::Fill)
            .into()
    }

    fn check<'a, M: 'a>(self, on: bool) -> Element<'a, M> {
        if on {
            self.sized(Icon::Check, self.accent, CHECK)
        } else {
            space().width(CHECK).into()
        }
    }

    /// Words in the middle, where rows would be
    pub fn centered<'a, M: 'a>(self, icon: Option<Icon>, words: &'a str) -> Element<'a, M> {
        let content = row![]
            .push(icon.map(|icon| self.sized(icon, self.quiet, 15.0)))
            .push(self.words(words, 13.0, self.quiet))
            .spacing(8)
            .align_y(Alignment::Center);
        container(content)
            .center_x(Length::Fill)
            .center_y(40)
            .into()
    }

    /// A setting with a few choices on a line. The note can be empty.
    pub fn steps<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        note: &'a str,
        choices: impl IntoIterator<Item = (&'a str, bool, M)>,
    ) -> Element<'a, M> {
        let note = (!note.is_empty()).then(|| self.words(note, SMALL, self.quiet));
        let words = column![self.words(name, TEXT, self.text)]
            .push(note)
            .spacing(2)
            .width(LABEL);
        let choices = choices
            .into_iter()
            .map(|(name, on, message)| self.step(name, on, message));
        row![words, row(choices).spacing(4)]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding(iced::padding::vertical(4).left(START).right(EDGE))
            .into()
    }

    /// Pointers in several sizes on a line, to choose one
    pub fn pointers<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        choices: impl IntoIterator<Item = (f32, bool, M)>,
    ) -> Element<'a, M> {
        let choices = choices.into_iter().map(|(size, on, message)| {
            let tint = if on { self.text } else { self.quiet };
            let content =
                column![self.pointer(size, tint), self.mark(on, Length::Fill, 5.0)].spacing(7);
            button(container(content).align_bottom(Length::Fill))
                .on_press(message)
                .padding(iced::padding::bottom(6))
                .width(Length::Fill)
                .height(48)
                .style(|_: &Theme, _| button::Style::default())
                .into()
        });
        row![
            container(self.words(name, TEXT, self.text)).width(LABEL),
            row(choices).spacing(4)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding(iced::padding::top(6).bottom(6).left(START).right(EDGE))
        .into()
    }

    fn pointer<'a, M: 'a>(self, size: f32, tint: Color) -> Element<'a, M> {
        let outline = String::from_utf8_lossy(Icon::Pointer.bytes());
        let filled = outline.replace("fill=\"none\"", "fill=\"currentColor\"");
        svg(svg::Handle::from_memory(filled.into_bytes()))
            .width(size)
            .height(size)
            .style(move |_: &Theme, _| svg::Style { color: Some(tint) })
            .into()
    }

    /// The field that searches all settings, or a long list
    pub fn search<'a, M: Clone + 'a>(
        self,
        hint: &'a str,
        words: &'a str,
        on_change: impl Fn(String) -> M + 'a,
    ) -> Element<'a, M> {
        let field = self.input(hint, words).on_input(on_change).padding(0);
        let content = row![self.sized(Icon::Search, self.quiet, 15.0), field]
            .spacing(8)
            .align_y(Alignment::Center);
        container(content)
            .center_y(34)
            .padding([0, 10])
            .style(move |_: &Theme| container::Style {
                border: Border {
                    color: self.line,
                    width: 1.0,
                    radius: (self.round + 1.0).into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    fn input<'a, M: Clone + 'a>(
        self,
        hint: &'a str,
        words: &'a str,
    ) -> text_input::TextInput<'a, M> {
        text_input(hint, words)
            .size(13)
            .font(self.font)
            .style(move |_: &Theme, _| self.input_style(Border::default()))
    }

    fn input_style(self, border: Border) -> text_input::Style {
        text_input::Style {
            background: Color::TRANSPARENT.into(),
            border,
            icon: self.quiet,
            placeholder: self.quiet,
            value: self.text,
            selection: self.track,
        }
    }

    /// Something that a search found, with the page it is on
    pub fn result<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        name: String,
        page: &'a str,
        elsewhere: bool,
        message: M,
    ) -> Element<'a, M> {
        let icon_there = elsewhere.then(|| self.sized(Icon::Elsewhere, self.quiet, 13.0));
        let content = row![
            self.sized(icon, self.quiet, 16.0),
            space().width(0),
            self.words(name, TEXT, self.text),
            space().width(Length::Fill),
        ]
        .push((!self.is_narrow).then(|| self.words(page, SMALL, self.quiet)))
        .push(icon_there)
        .spacing(10)
        .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding([0.0, EDGE])
            .width(Length::Fill)
            .height(self.row)
            .into()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Tint {
    Text,
    Quiet,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_grows_with_its_window() {
        assert_eq!(page_width(667.0, false), USUAL);
        assert_eq!(page_width(400.0, false), 352.0);
        let widths: Vec<f32> = (300..4000)
            .map(|room| page_width(room as f32, false))
            .collect();
        assert!(widths.is_sorted());
        assert_eq!(page_width(4000.0, false), WIDEST[1]);
        assert_eq!(page_width(4000.0, true), WIDEST[0]);
    }
}
