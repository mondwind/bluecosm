//! The parts that pages of the settings window are made of. Everything lines up at the same
//! place, whether a row has a check mark in front of it or not.

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Theme, border, font,
    widget::{
        button, column, container, mouse_area, row, scrollable, space, stack, svg, text, text_input,
    },
};

use crate::{
    kit::{CHECK, Colors, FONT, Icon, RADIUS, fit, width},
    motion::Slide,
    reveal::{OPENING, PAGE},
    switch::{Switch, between},
};

const TEXT: f32 = 13.5;
const MEDIUM: f32 = 12.5;
const SMALL: f32 = 12.0;
/// How wide a page gets, and the room next to it when the window is narrow
const WIDEST: f32 = 540.0;
const MARGIN: f32 = 24.0;
/// Where a row starts, and where its words start
const EDGE: f32 = 10.0;
const START: f32 = EDGE + CHECK + 10.0;
const ROW: f32 = 44.0;
/// The words in front of a line of choices
const LABEL: f32 = 120.0;

const STRONG: Font = Font {
    weight: font::Weight::Semibold,
    ..FONT
};

/// Rows that belong together, with a title if they need one
pub struct Group<'a, M> {
    pub title: Option<&'a str>,
    pub rows: Vec<Element<'a, M>>,
}

/// How a pill-shaped button looks
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pill {
    Plain,
    /// What you most likely want
    Main,
    /// Takes something away
    Danger,
}

/// A network, as a page shows it
pub struct NetworkRow<'a, M> {
    pub name: &'a str,
    pub secured: bool,
    pub arcs: usize,
    pub state: RowState<M>,
    /// Only for networks that this computer knows
    pub more: Option<More<M>>,
}

/// A Bluetooth device, as a page shows it
pub struct DeviceRow<'a, M> {
    pub name: &'a str,
    pub note: Option<String>,
    pub icon: Icon,
    pub state: RowState<M>,
    /// Opens what you can do with it, and how far that is open. Only for known devices.
    pub options: Option<(M, f32)>,
}

/// What a row for something to connect to has in common with others. The numbers say how much
/// something shows, from 0 to 1.
pub struct RowState<M> {
    pub status: Status<M>,
    /// Whether the pointer is on it
    pub pointed: f32,
    pub press: Option<M>,
    pub point: M,
    pub leave: M,
}

pub enum Status<M> {
    Connected {
        /// Whether the pointer is on the word, which then offers to disconnect
        pointed: f32,
        point: M,
        leave: M,
        disconnect: M,
    },
    /// Something is under way, such as “Connecting…”
    Busy(&'static str),
    Joinable(M),
}

pub struct More<M> {
    pub code: M,
    pub code_open: bool,
    pub options: M,
    pub options_open: f32,
}

impl<M> RowState<M> {
    fn is_connected(&self) -> bool {
        matches!(self.status, Status::Connected { .. })
    }
}

fn filled(color: Option<Color>, radius: f32) -> container::Style {
    container::Style {
        background: color.map(Background::Color),
        border: border::rounded(radius),
        ..container::Style::default()
    }
}

impl Colors {
    /// The window itself. A window that fills the screen has no round corners.
    pub fn window<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        maximized: bool,
    ) -> Element<'a, M> {
        let (width, radius) = if maximized { (0.0, 0.0) } else { (1.0, 14.0) };
        container(content)
            .padding(width)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(self.surface.into()),
                border: Border {
                    color: self.line,
                    width,
                    radius: radius.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    fn hairline<'a, M: 'a>(
        self,
        width: impl Into<Length>,
        height: impl Into<Length>,
    ) -> Element<'a, M> {
        container(space().width(width).height(height))
            .style(move |_: &Theme| container::Style::default().background(self.line))
            .into()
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
            .height(31)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    _ if here => Some(self.tint.into()),
                    button::Status::Active => None,
                    _ => Some(self.hover.into()),
                },
                border: border::rounded(RADIUS),
                ..button::Style::default()
            })
            .into()
    }

    pub fn title<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        text(words)
            .size(19)
            .font(STRONG)
            .color(self.text)
            .wrapping(text::Wrapping::None)
            .into()
    }

    /// The top of a page: its title in line with what is below, and the button that closes the
    /// window in the corner. `room` is the width there is for the page.
    pub fn page_top<'a, M: Clone + 'a>(
        self,
        room: f32,
        title: impl Into<Element<'a, M>>,
        close: M,
    ) -> Element<'a, M> {
        const CLOSE: f32 = 36.0;
        let side = ((room - WIDEST) / 2.0).max(MARGIN);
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

    /// Keeps a page in the middle and lets it scroll.
    pub fn page<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let content = container(content).max_width(WIDEST).width(Length::Fill);
        let content = container(content)
            .center_x(Length::Fill)
            .padding(iced::padding::top(16).right(MARGIN).bottom(24).left(MARGIN));
        self.bar(content).id(PAGE).into()
    }

    pub fn scroll_with_bar<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        self.bar(content).into()
    }

    fn bar<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> scrollable::Scrollable<'a, M> {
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

    /// Everything on a page, with a line between the groups
    pub fn groups<'a, M: 'a>(
        self,
        groups: impl IntoIterator<Item = Group<'a, M>>,
    ) -> Element<'a, M> {
        let mut content = column![].width(Length::Fill);
        for (index, group) in groups.into_iter().enumerate() {
            if index > 0 {
                let line = container(self.hairline(Length::Fill, 1)).padding([10, 0]);
                content = content.push(line);
            }
            if let Some(title) = group.title {
                let padding = iced::padding::top(4).right(EDGE).bottom(6).left(START);
                content =
                    content.push(container(self.words(title, SMALL, self.quiet)).padding(padding));
            }
            content = content.extend(group.rows);
        }
        content.into()
    }

    pub fn switch<'a, M: 'a>(self, on: bool) -> Element<'a, M> {
        Switch {
            on,
            track: (self.off, self.track),
            knob: (self.dots, self.accent),
        }
        .into()
    }

    /// The switch for a whole page, next to its title
    pub fn main_switch<'a, M: Clone + 'a>(self, on: bool, message: M) -> Element<'a, M> {
        button(self.switch(on))
            .on_press(message)
            .padding([0.0, EDGE])
            .style(|_: &Theme, _| button::Style::default())
            .into()
    }

    /// A row that takes a click anywhere, with this at its end
    fn page_row<'a, M: Clone + 'a>(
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
        let name = self.words(name, TEXT, self.text);
        let Some(note) = note else {
            return self.page_row(name, self.switch(on), ROW, message);
        };
        // The note takes more lines in a narrow window, and the row grows with it
        let note = text(note).size(SMALL).font(FONT).color(self.quiet);
        let words = column![name, note].spacing(2).width(Length::Fill);
        let content = row![words, self.switch(on)]
            .spacing(16)
            .align_y(Alignment::Center);
        self.press(content, message)
            .padding(iced::padding::vertical(8).left(START).right(EDGE))
            .width(Length::Fill)
            .into()
    }

    /// A row that opens a page inside this one, with how things are there
    pub fn inner_page<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        value: &'a str,
        message: M,
    ) -> Element<'a, M> {
        let end = row![
            self.words(value, MEDIUM, self.quiet),
            self.sized(Icon::ChevronRight, self.quiet, 14.0)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.page_row(self.words(name, TEXT, self.text), end, ROW, message)
    }

    /// Something to know about the whole page, above its groups
    pub fn remark<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        container(self.explain(words))
            .padding(iced::padding::top(2).right(EDGE).bottom(10).left(START))
            .into()
    }

    /// Something that is wrong, with a button that may help
    pub fn issue<'a, M: 'a>(
        self,
        words: &'a str,
        button: Option<Element<'a, M>>,
    ) -> Element<'a, M> {
        let words = text(words).size(TEXT).font(FONT).color(self.text);
        let content = row![container(words).width(Length::Fill)]
            .push(button)
            .spacing(12)
            .align_y(Alignment::Center);
        container(content)
            .padding(iced::padding::vertical(6).left(START).right(EDGE))
            .into()
    }

    /// A code to compare or to type somewhere else
    pub fn digits<'a, M: 'a>(self, code: &str) -> Element<'a, M> {
        // Thin spaces, since text can't have more room between its letters
        let spaced: Vec<String> = code.chars().map(String::from).collect();
        let digits = text(spaced.join("\u{2009}"))
            .size(30)
            .font(STRONG)
            .color(self.text)
            .wrapping(text::Wrapping::None);
        container(digits)
            .center_x(Length::Fill)
            .padding([4, 0])
            .into()
    }

    pub fn centered_note<'a, M: 'a>(self, words: String) -> Element<'a, M> {
        container(self.words(words, MEDIUM, self.quiet))
            .center_x(Length::Fill)
            .into()
    }

    /// A row that opens another program
    pub fn elsewhere<'a, M: Clone + 'a>(self, name: &'a str, message: M) -> Element<'a, M> {
        let icon = self.sized(Icon::Elsewhere, self.quiet, 14.0);
        self.page_row(self.words(name, TEXT, self.quiet), icon, 36.0, message)
    }

    /// A row with the value in use, whose choices open under it
    pub fn unfold<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        value: &'a str,
        open: f32,
        message: M,
    ) -> Element<'a, M> {
        let end = row![
            self.words(value, MEDIUM, self.quiet),
            self.arrow(Icon::ChevronDown, 14.0, open * std::f32::consts::PI)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.page_row(self.words(name, TEXT, self.text), end, ROW, message)
    }

    /// One of several choices, with a check mark in front of the one in use
    pub fn pick<'a, M: Clone + 'a>(self, name: &'a str, on: bool, message: M) -> Element<'a, M> {
        let content = row![self.check(on), self.words(name, TEXT, self.text)]
            .spacing(10)
            .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding([0.0, EDGE])
            .width(Length::Fill)
            .height(36)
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

    /// A setting with a few choices on a line
    pub fn steps<'a, M: Clone + 'a>(
        self,
        name: &'a str,
        note: &'a str,
        choices: impl IntoIterator<Item = (&'a str, bool, M)>,
    ) -> Element<'a, M> {
        let words = column![
            self.words(name, TEXT, self.text),
            self.words(note, SMALL, self.quiet)
        ]
        .spacing(2)
        .width(LABEL);
        let choices = choices
            .into_iter()
            .map(|(name, on, message)| self.step(name, on, message));
        row![words, row(choices).spacing(4)]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding(iced::padding::top(4).bottom(4).left(START).right(EDGE))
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
                    radius: 17.0.into(),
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
            .font(FONT)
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

    /// A field to type in, with a line around it that lights up while you type
    pub fn field<'a, M: Clone + 'a>(self, hint: &'a str, words: &'a str) -> Field<'a, M> {
        let input = self
            .input(hint, words)
            .padding(iced::padding::vertical(9).left(10).right(10))
            .style(move |_: &Theme, status| {
                let focused = matches!(status, text_input::Status::Focused { .. });
                self.input_style(Border {
                    color: if focused { self.accent } else { self.line },
                    width: 1.0,
                    radius: RADIUS.into(),
                })
            });
        Field { kit: self, input }
    }

    pub fn pill<'a, M: Clone + 'a>(
        self,
        words: &'a str,
        look: Pill,
        message: Option<M>,
    ) -> Element<'a, M> {
        let (tint, background) = match look {
            Pill::Plain => (self.text, None),
            Pill::Main => (self.text, Some(self.tint)),
            Pill::Danger => (self.danger, Some(self.danger_tint)),
        };
        let tint = if message.is_some() { tint } else { self.quiet };
        button(container(self.words(words, 13.0, tint)).center_y(Length::Fill))
            .on_press_maybe(message)
            .padding([0, 16])
            .height(32)
            .style(move |_: &Theme, status| button::Style {
                background: match (status, background) {
                    (button::Status::Active | button::Status::Disabled, color) => {
                        color.map(Background::Color)
                    }
                    (_, None) => Some(self.hover.into()),
                    (_, Some(color)) => Some(between(color, self.text, 0.08).into()),
                },
                border: border::rounded(16),
                ..button::Style::default()
            })
            .into()
    }

    /// Slides open what belongs to a row. At 0 it is closed, at 1 open. `opens` is false for what
    /// is on its way out.
    pub fn slide<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        progress: f32,
        opens: bool,
    ) -> Element<'a, M> {
        let slide = container(Slide::new(content, progress, self.surface));
        if opens {
            slide.id(OPENING).into()
        } else {
            slide.into()
        }
    }

    /// Something that opens under a row, in line with its words
    pub fn under<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(content)
            .padding(iced::padding::top(2).right(EDGE).bottom(12).left(START))
            .width(Length::Fill)
            .into()
    }

    /// A question under a row
    pub fn question<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        text(words).size(TEXT).font(STRONG).color(self.text).into()
    }

    /// An explanation, which may take several lines
    pub fn explain<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(MEDIUM)
            .font(FONT)
            .line_height(1.5)
            .color(self.quiet)
            .into()
    }

    pub fn plain<'a, M: 'a>(self, words: &'a str) -> Element<'a, M> {
        text(words)
            .size(13)
            .font(FONT)
            .color(self.text)
            .wrapping(text::Wrapping::WordOrGlyph)
            .into()
    }

    /// Buttons at the end of what opens under a row
    pub fn answers<'a, M: 'a>(self, answers: Vec<Element<'a, M>>) -> Element<'a, M> {
        container(row(answers).spacing(8))
            .align_right(Length::Fill)
            .into()
    }

    /// The short list of what you can do with a row, under it
    pub fn actions<'a, M: Clone + 'a>(
        self,
        actions: impl IntoIterator<Item = (&'a str, bool, M)>,
    ) -> Element<'a, M> {
        let rows = actions.into_iter().map(|(words, elsewhere, message)| {
            let icon = elsewhere.then(|| self.sized(Icon::Elsewhere, self.quiet, 13.0));
            let content = row![self.words(words, 13.0, self.text)]
                .push(icon)
                .spacing(8)
                .align_y(Alignment::Center);
            self.press(container(content).center_y(Length::Fill), message)
                .padding([0.0, EDGE])
                .width(Length::Fill)
                .height(32)
                .into()
        });
        // The words line up with those above, so the highlight starts before them
        container(column(rows))
            .padding(iced::padding::bottom(6).left(START - EDGE))
            .into()
    }

    /// A code to scan. It is always dark on white, which every camera can read.
    pub fn code<'a, M: 'a>(self, picture: svg::Handle) -> Element<'a, M> {
        container(svg(picture).width(116).height(116))
            .padding(8)
            .style(|_: &Theme| filled(Some(Color::WHITE), 10.0))
            .into()
    }

    pub fn network<'a, M: Clone + 'a>(self, network: NetworkRow<'a, M>) -> Element<'a, M> {
        let state = network.state;
        let behind = self.behind(&state);
        let ink = self.ink(&state);
        let content = row![
            self.signal(network.arcs, ink, behind),
            self.words(fit(network.name, TEXT, 250.0), TEXT, self.text),
        ]
        .push(
            network
                .secured
                .then(|| self.sized(Icon::Lock, self.quiet, 12.0)),
        )
        .spacing(10)
        .align_y(Alignment::Center);
        let end: Element<'a, M> = match network.more {
            Some(more) => {
                let shows = if state.is_connected() || more.code_open {
                    1.0
                } else {
                    state.pointed
                };
                let color = if more.code_open {
                    self.accent
                } else {
                    between(behind, self.quiet, shows)
                };
                let code: Element<'a, M> = if shows > 0.0 {
                    let icon = self.sized(Icon::Code, color, 15.0);
                    self.small_button(icon, 30.0, false, more.code)
                } else {
                    space().width(30).into()
                };
                row![code, self.options_button(more.options, more.options_open)].into()
            }
            None => space().width(58).into(),
        };
        self.connectable(state, content, 42.0, end)
    }

    pub fn device<'a, M: Clone + 'a>(self, device: DeviceRow<'a, M>) -> Element<'a, M> {
        let note = device.note.map(|note| self.words(note, SMALL, self.quiet));
        let name = self.words(fit(device.name, TEXT, 250.0), TEXT, self.text);
        let content = row![
            self.sized(device.icon, self.ink(&device.state), 16.0),
            column![name].push(note).spacing(2)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let end = match device.options {
            Some((message, open)) => self.options_button(message, open),
            None => space().width(28).into(),
        };
        self.connectable(device.state, content, ROW, end)
    }

    /// The background of a row, for colours that fade into it
    fn behind<M>(self, state: &RowState<M>) -> Color {
        if state.pointed > 0.0 {
            self.hover
        } else {
            self.surface
        }
    }

    fn ink<M>(self, state: &RowState<M>) -> Color {
        if state.is_connected() {
            self.accent
        } else {
            self.text
        }
    }

    /// The arrow that opens the list of what you can do
    fn options_button<'a, M: Clone + 'a>(self, message: M, open: f32) -> Element<'a, M> {
        let arrow = self.arrow(Icon::ChevronDown, 14.0, open * std::f32::consts::PI);
        self.small_button(arrow, 28.0, open > 0.0, message)
    }

    /// A row for something to connect to: a check mark if it is, and how things are at the end
    fn connectable<'a, M: Clone + 'a>(
        self,
        state: RowState<M>,
        content: impl Into<Element<'a, M>>,
        height: f32,
        end: Element<'a, M>,
    ) -> Element<'a, M> {
        let behind = self.behind(&state);
        let background = (state.pointed > 0.0).then_some(self.hover);
        let content = row![self.check(state.is_connected()), content.into()]
            .spacing(10)
            .align_y(Alignment::Center);
        let main = button(container(content).center_y(Length::Fill))
            .on_press_maybe(state.press)
            .padding(iced::padding::left(EDGE).right(6))
            .width(Length::Fill)
            .height(height)
            .style(|_: &Theme, _| button::Style::default());

        let status: Option<Element<'a, M>> = match state.status {
            Status::Connected {
                pointed,
                point,
                leave,
                disconnect,
            } => {
                let room = width("Disconnect", MEDIUM).max(width("Connected", MEDIUM)) + 16.0;
                let word = |words, color| {
                    container(self.words(words, MEDIUM, color))
                        .align_right(room)
                        .center_y(28)
                        .padding([0, 8])
                };
                let words = stack![
                    word("Connected", between(self.quiet, behind, pointed)),
                    word("Disconnect", self.danger.scale_alpha(pointed)),
                ];
                let press = button(words)
                    .on_press(disconnect)
                    .padding(0)
                    .style(|_: &Theme, _| button::Style::default());
                Some(mouse_area(press).on_enter(point).on_exit(leave).into())
            }
            Status::Busy(words) => Some(
                container(self.words(words, MEDIUM, self.quiet))
                    .padding([0, 8])
                    .into(),
            ),
            Status::Joinable(join) if state.pointed > 0.0 => {
                let color = between(behind, self.accent, state.pointed);
                let press = button(container(self.words("Connect", MEDIUM, color)).center_y(28))
                    .on_press(join)
                    .padding([0, 8])
                    .style(|_: &Theme, _| button::Style::default());
                Some(press.into())
            }
            Status::Joinable(_) => None,
        };
        let content = row![main]
            .push(status)
            .push(end)
            .align_y(Alignment::Center)
            .padding(iced::padding::right(6));
        mouse_area(container(content).style(move |_: &Theme| filled(background, RADIUS)))
            .on_enter(state.point)
            .on_exit(state.leave)
            .into()
    }

    /// A symbol inside a row, which has its own highlight on top of the row's
    fn small_button<'a, M: Clone + 'a>(
        self,
        icon: Element<'a, M>,
        width: f32,
        active: bool,
        message: M,
    ) -> Element<'a, M> {
        button(container(icon).center_x(width).center_y(28))
            .on_press(message)
            .padding(0)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    button::Status::Active if active => Some(self.hover.into()),
                    button::Status::Active => None,
                    _ => Some(between(self.hover, self.dots, 0.22).into()),
                },
                border: border::rounded(14),
                ..button::Style::default()
            })
            .into()
    }

    /// How strong a network is: lit arcs in front of faint ones
    fn signal<'a, M: 'a>(self, arcs: usize, ink: Color, behind: Color) -> Element<'a, M> {
        const DOT: &str = "M12 20h.01";
        const ARCS: [&str; 3] = [
            "M8.5 16.429a5 5 0 0 1 7 0",
            "M5 12.859a10 10 0 0 1 14 0",
            "M2 8.82a15 15 0 0 1 20 0",
        ];
        let lines = |color: Color, paths: String| {
            let [red, green, blue, _] = color.into_rgba8();
            format!(r##"<path stroke="#{red:02x}{green:02x}{blue:02x}" d="{paths}"/>"##)
        };
        let faint = lines(
            between(behind, self.dots, 0.4),
            ARCS[arcs.min(3)..].join(" "),
        );
        let lit = lines(ink, [&[DOT], &ARCS[..arcs.min(3)]].concat().join(" "));
        let drawing = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">{faint}{lit}</svg>"#
        );
        svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(16)
            .height(16)
            .into()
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
            self.words(page, SMALL, self.quiet),
        ]
        .push(icon_there)
        .spacing(10)
        .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding([0.0, EDGE])
            .width(Length::Fill)
            .height(ROW)
            .into()
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Tint {
    Text,
    Quiet,
}

/// A field to type in, before it knows what to do
pub struct Field<'a, M> {
    kit: Colors,
    input: text_input::TextInput<'a, M>,
}

impl<'a, M: Clone + 'a> Field<'a, M> {
    pub fn on_change(mut self, change: impl Fn(String) -> M + 'a) -> Self {
        self.input = self.input.on_input(change);
        self
    }

    pub fn on_submit(mut self, message: M) -> Self {
        self.input = self.input.on_submit(message);
        self
    }

    pub fn id(mut self, id: &'static str) -> Self {
        self.input = self.input.id(id);
        self
    }

    /// Hides what is typed, with an eye at the end to show it.
    pub fn secret(self, visible: bool, look: M) -> Element<'a, M> {
        let icon = if visible { Icon::EyeOff } else { Icon::Eye };
        let input = self
            .input
            .secure(!visible)
            .padding(iced::padding::vertical(9).left(10).right(40));
        let eye = self.kit.round_button(icon, 28.0, Tint::Quiet, look);
        stack![
            input,
            container(eye)
                .align_right(Length::Fill)
                .center_y(Length::Fill)
                .padding(iced::padding::right(4))
        ]
        .into()
    }
}

impl<'a, M: Clone + 'a> From<Field<'a, M>> for Element<'a, M> {
    fn from(field: Field<'a, M>) -> Self {
        field.input.into()
    }
}
