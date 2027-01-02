//! The parts that pages of the settings window are made of. Everything lines up at the same
//! place, whether a row has a check mark in front of it or not.

use crate::kit::IconExt as _;
use std::borrow::Cow;

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Shadow, Theme, Vector, border,
    font,
    widget::{
        Row, button, column, container, mouse_area, opaque, row, scrollable, space, stack, svg,
        text, text_input, tooltip,
    },
};

use crate::kit::{CHECK, Colors, Icon};
use crate::motion::{Slide, mix};
use crate::title_bar::{Buttons, Side};
use crate::widgets::charge::LOW;
use crate::widgets::columns::Columns;
use crate::widgets::dots::{Progress, SolidProgress};
use crate::widgets::live::Link;
use crate::widgets::reveal::{HIGHLIGHT, OPENING, PAGE};
use crate::widgets::switch::{Switch, between};
use bluecosm_core::attempt::Line;

pub(crate) const TEXT: f32 = 13.5;
pub(crate) const MEDIUM: f32 = 12.5;
pub(crate) const SMALL: f32 = 12.0;
/// Maximum readable width of a settings page (always a single scrollable column)
const MAX_WIDTH: f32 = 760.0;
const MARGIN: f32 = 10.0;
/// Where a row starts, and where its words start
pub(crate) const EDGE: f32 = 8.0;
const CHECK_GAP: f32 = 6.0;
pub(crate) const START: f32 = EDGE + CHECK + CHECK_GAP;
/// How long the name of a switch can be for one line where there is little room
const SHORT: f32 = 190.0;
/// How long a name and what is next to it can be together there
const BESIDE: f32 = 214.0;
/// The words in front of a line of choices
const LABEL: f32 = 120.0;

/// Rows that belong together, with a title if they need one
pub struct Group<'a, M> {
    pub title: Option<Cow<'a, str>>,
    pub rows: Vec<Element<'a, M>>,
}

/// How a pill-shaped button looks
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Pill {
    Plain,
    /// One of two answers, but not the main one
    Other,
    /// What you most likely want
    Main,
    /// Takes something away
    Danger,
}

/// A network, as a page shows it
pub struct NetworkRow<'a, M> {
    pub name: &'a str,
    pub secured: bool,
    pub security_note: Cow<'a, str>,
    pub arcs: usize,
    pub state: RowState<M>,
    /// Shows the code to share it. Only for networks that this computer knows.
    pub code: Option<Code<M>>,
    /// Opens what you can do with it, and how far that is open
    pub options: Option<(M, f32)>,
}

/// A Bluetooth device, as a page shows it
pub struct DeviceRow<'a, M> {
    pub name: &'a str,
    pub note: Option<String>,
    pub icon: Icon,
    pub state: RowState<M>,
    /// Opens what you can do with it, and how far that is open
    pub options: Option<(M, f32)>,
}

/// A connection over cable or VPN, as a page shows it
pub struct ConnectionRow<'a, M> {
    pub name: &'a str,
    pub icon: Icon,
    pub address: Option<Address<'a, M>>,
    pub state: RowState<M>,
    /// Opens what you can do with it, and how far that is open
    pub options: (M, f32),
}

/// An address that a click copies
pub struct Address<'a, M> {
    pub words: &'a str,
    /// How far the word that it is copied has come up, while that shows
    pub copied: Option<f32>,
    pub copy: M,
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
    /// The dashed line along the bottom while it connects
    pub line: Option<Line>,
}

pub enum Status<M> {
    Connected {
        /// Whether the pointer is on the word, which then offers to disconnect
        pointed: f32,
        point: M,
        leave: M,
        disconnect: M,
    },
    /// Something is under way, such as “Connecting…”, or in the way
    Busy(Cow<'static, str>),
    /// It didn't connect. Under the pointer it offers to try again.
    Failed {
        retry: M,
        /// How far the word is to the side while it shakes
        shake: f32,
    },
    Joinable(M),
}

pub struct Code<M> {
    pub toggle: M,
    pub open: bool,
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

/// How wide a page is where there is this much room: fills narrow windows cleanly while capping at
/// a comfortable single-column reading width even when fullscreened.
pub fn page_width(room: f32) -> f32 {
    MAX_WIDTH.min(room - MARGIN * 2.0).max(0.0)
}

impl Colors {
    pub fn strong(self) -> Font {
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
        let background = self.glass_surface();
        let border_color = self.border_over(background);
        container(content)
            .padding(width)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(background.into()),
                border: Border {
                    color: border_color,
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

    /// The sidebar, which can have a colour of its own. `full_window` rounds all corners when it
    /// fills a narrow window by itself.
    pub fn side<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        maximized: bool,
        full_window: bool,
    ) -> container::Container<'a, M> {
        // It fits into the corners of the window
        let radius = if maximized {
            0.0
        } else {
            (self.window_radius - 1.0).max(0.0)
        };
        let corners = if full_window {
            border::rounded(radius)
        } else {
            border::rounded(border::left(radius))
        };
        let color = self
            .sidebar
            .map(|color| color.scale_alpha(self.glass).into());
        container(content)
            .height(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: color,
                border: corners,
                ..container::Style::default()
            })
    }

    /// A question over the whole window, which has to be answered before the line has run out.
    /// The last answer is the one you most likely want.
    pub fn timed_question<'a, M: Clone + 'a>(
        self,
        (question, words): (impl text::IntoFragment<'a>, String),
        left: f32,
        answers: [(std::borrow::Cow<'a, str>, M); 2],
        maximized: bool,
        shown: f32,
    ) -> Element<'a, M> {
        let line = SolidProgress {
            filled: left,
            shown: 1.0,
            full: self.accent,
            empty: self.off,
        };
        let [other, main] = answers.map(|(words, message)| (words, Some(message)));
        let answers = vec![
            self.pill(other.0, Pill::Other, other.1),
            self.pill(main.0, Pill::Main, main.1),
        ];
        let content = column![
            text(question)
                .size(self.text_size(15.0))
                .font(self.strong())
                .color(self.text),
            self.explain(words),
            line,
            container(self.answers(answers)).padding(iced::padding::top(4)),
        ]
        .spacing(10);
        let card = container(content)
            .padding(iced::padding::horizontal(20).top(18).bottom(14))
            .max_width(390)
            .style(move |_: &Theme| container::Style {
                background: Some(
                    Color {
                        a: 1.0,
                        ..self.surface
                    }
                    .into(),
                ),
                border: border::rounded(self.window_radius + 2.0)
                    .color(self.line)
                    .width(1),
                shadow: Shadow {
                    color: Color::BLACK.scale_alpha(0.4 * shown),
                    offset: Vector::new(0.0, 18.0),
                    blur_radius: 50.0,
                },
                ..container::Style::default()
            });
        let radius = if maximized { 0.0 } else { self.window_radius };
        let shade = container(card)
            .center(Length::Fill)
            .padding(MARGIN)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(Color::BLACK.scale_alpha(0.38 * shown))
                    .border(border::rounded(radius))
            });
        opaque(shade)
    }

    /// The line between the sidebar and the page
    pub fn divider<'a, M: 'a>(self) -> Element<'a, M> {
        self.hairline(1, Length::Fill)
    }

    /// Between groups in the sidebar
    pub fn side_line<'a, M: 'a>(self) -> Element<'a, M> {
        let vertical = if self.side_row >= 42.0 {
            8.0
        } else if self.side_row >= 34.0 {
            6.0
        } else {
            5.0
        };
        container(self.hairline(Length::Fill, 1))
            .padding([vertical, 10.0])
            .into()
    }

    /// Wraps a settings row or group heading in an accent highlight frame when it matches the
    /// active search target/query.
    pub(crate) fn mark_highlight<'a, M: 'a>(
        self,
        element: impl Into<Element<'a, M>>,
        label: &str,
    ) -> Element<'a, M> {
        let element = element.into();
        if !self.is_highlighted(label) {
            return element;
        }
        let accent = self.accent.scale_alpha(0.65);
        container(element)
            .id(HIGHLIGHT)
            .width(Length::Fill)
            .style(move |_: &Theme| container::Style {
                background: Some(self.tint.into()),
                border: Border {
                    color: accent,
                    width: 1.5,
                    radius: self.radius.into(),
                },
                ..container::Style::default()
            })
            .into()
    }

    /// A search hit shown in the sidebar (GNOME-style card with setting title and breadcrumb).
    /// Hovering previews the target page when `on_hover` is provided; clicking commits and closes
    /// search.
    pub fn search_hit<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        title: impl Into<Cow<'a, str>>,
        place: impl Into<Cow<'a, str>>,
        selected: bool,
        on_hover: Option<M>,
        on_press: M,
    ) -> Element<'a, M> {
        let title: Cow<'a, str> = title.into();
        let place: Cow<'a, str> = place.into();
        let inks = if selected {
            (self.accent, self.accent)
        } else {
            (self.quiet, self.text)
        };
        let link = Link::default();
        let title_font = if selected { self.strong() } else { self.font };
        let title_text = text(title)
            .size(self.text_size(13.0))
            .font(title_font)
            .color(self.text);
        let subtitle = (!place.is_empty()).then(|| {
            text(place)
                .size(self.text_size(11.5))
                .font(self.font)
                .color(self.quiet)
        });
        let words = column![title_text]
            .push(subtitle)
            .spacing(2)
            .width(Length::Fill);
        let icon = container(self.glyph(icon, inks, 16.0, &link)).padding(iced::padding::top(1));
        let content = row![icon, words].spacing(10).align_y(Alignment::Start);
        let button = self
            .plain_button(content, on_press)
            .padding([7, 10])
            .width(Length::Fill);
        let hit = self.live(button, self.radius, selected.then_some(self.tint), link);
        match on_hover {
            Some(hover) => mouse_area(hit).on_enter(hover).into(),
            None => hit,
        }
    }

    /// A page in the sidebar
    pub fn side_row<'a, M: Clone + 'a>(
        self,
        (icon, name): (Icon, impl Into<Cow<'a, str>>),
        here: bool,
        message: M,
    ) -> Element<'a, M> {
        let name: Cow<'a, str> = name.into();
        let inks = if here {
            (self.accent, self.accent)
        } else {
            (self.quiet, self.text)
        };
        let link = Link::default();
        let spacious = self.side_row >= 42.0;
        let gap = if spacious { 12.0 } else { 10.0 };
        let horizontal = if spacious { 12.0 } else { 10.0 };
        let content = row![
            self.glyph(icon, inks, 16.0, &link),
            self.words(name, 13.0, self.text),
            space().width(Length::Fill),
        ]
        .spacing(gap)
        .align_y(Alignment::Center);
        let button = self
            .plain_button(container(content).center_y(Length::Fill), message)
            .padding([0.0, horizontal])
            .width(Length::Fill)
            .height(self.side_row);
        self.live(button, self.radius, here.then_some(self.tint), link)
    }

    pub fn title<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        crate::widgets::short::Short::new(
            words.into_fragment(),
            self.text_size(19.0),
            self.strong(),
            self.text,
        )
        .into()
    }

    /// The top of a page: its title in line with what is below, and the buttons of the window in the
    /// corner that they belong to. `room` is the width there is for the page, which is `width` wide.
    pub fn page_top<'a, M: Clone + 'a>(
        self,
        room: f32,
        width: f32,
        title: impl Into<Element<'a, M>>,
        (buttons, corner): (Buttons<M>, Side),
    ) -> Element<'a, M> {
        let height = 38.0 * self.text_scale.max(1.0);
        let side = ((room - width) / 2.0).max(MARGIN);
        let beside = side.max(EDGE + buttons.whole_width() + 8.0);
        let (left, right) = match corner {
            Side::Left => (beside, side),
            Side::Right => (side, beside),
        };
        let title = container(title)
            .center_y(height)
            .width(Length::Fill)
            .padding(iced::padding::left(left).right(right));
        let buttons = container(buttons)
            .center_y(height)
            .width(Length::Fill)
            .padding([0.0, EDGE]);
        let buttons = match corner {
            Side::Left => buttons,
            Side::Right => buttons.align_x(Alignment::End),
        };
        container(stack![title, buttons])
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
        let link = Link::default();
        let icon = self.glyph(icon, (self.of(tint), self.text), 16.0, &link);
        let button = self
            .plain_button(container(icon).center(size), message)
            .padding(0);
        self.live(button, size / 2.0, None, link)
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
            .padding(iced::padding::top(12).right(MARGIN).bottom(24).left(MARGIN));
        self.bar(content).id(PAGE).into()
    }

    /// Something above a page that stays there when the page scrolls
    pub fn over_page<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        container(content)
            .center_x(Length::Fill)
            .padding(iced::padding::horizontal(MARGIN).top(8))
            .into()
    }

    /// Worst-case width needed for `title_tabs` on one line (with the widest tab selected), so
    /// callers can wrap cleanly on tiny windows without jitter during tab transitions.
    pub fn title_tabs_width<M>(self, tabs: &[(String, bool, M)]) -> f32 {
        const GAP: f32 = 6.0;
        const PAD_X: f32 = 16.0;
        const ACTIVE: f32 = 19.5;
        const IDLE: f32 = 14.0;
        let strong = self.strong();
        let idle_sum: f32 = tabs
            .iter()
            .map(|(name, ..)| self.width_in(name, IDLE, self.font) + PAD_X)
            .sum();
        let max_growth = tabs
            .iter()
            .map(|(name, ..)| {
                (self.width_in(name, ACTIVE, strong) - self.width_in(name, IDLE, self.font))
                    .max(0.0)
            })
            .fold(0.0_f32, f32::max);
        let gaps = tabs.len().saturating_sub(1) as f32 * GAP;
        idle_sum + max_growth + gaps
    }

    /// Sub-menus rendered as reactive title tabs: the active one grows to full title size with a
    /// rounded accent indicator underneath, while unselected ones sit cleanly on the same baseline
    /// at a smaller, muted scale and brighten on hover. Each item carries its animation level
    /// (`0.0` = unselected, `1.0` = selected).
    pub fn title_tabs<'a, M: Clone + 'a>(
        self,
        tabs: impl IntoIterator<Item = (String, f32, M)>,
    ) -> Element<'a, M> {
        const ACTIVE: f32 = 19.5;
        const IDLE: f32 = 14.0;
        let strong = self.strong();
        let regular = self.font;
        let muted = between(self.surface, self.text, 0.45);
        let tabs = tabs.into_iter().map(|(name, level, message)| {
            let level = level.clamp(0.0, 1.0);
            let is_active = level >= 0.5;
            let size = self.text_size(mix(IDLE, ACTIVE, level));
            let font = if is_active { strong } else { regular };
            let ink = between(muted, self.text, level);
            let text_width = self.width_in(&name, mix(IDLE, ACTIVE, level), font);
            let bar_width = (text_width * level).max(0.0);
            let bar_color = self.accent.scale_alpha(level);
            let indicator =
                container(space().width(bar_width).height(2.5)).style(move |_: &Theme| {
                    container::Style {
                        background: (bar_color.a > 0.01).then_some(bar_color.into()),
                        border: border::rounded(1.25),
                        ..container::Style::default()
                    }
                });
            let label = text(name)
                .size(size)
                .font(font)
                .wrapping(text::Wrapping::None);
            let content = column![label, indicator]
                .spacing(3)
                .align_x(Alignment::Center);
            button(content)
                .on_press(message)
                .padding(iced::padding::horizontal(8).top(2).bottom(1))
                .style(move |_: &Theme, status| {
                    let hovered = matches!(status, button::Status::Hovered);
                    let pressed = matches!(status, button::Status::Pressed);
                    button::Style {
                        background: if !is_active && pressed {
                            Some(self.line.into())
                        } else if !is_active && hovered {
                            Some(self.hover.into())
                        } else {
                            None
                        },
                        text_color: if hovered || pressed { self.text } else { ink },
                        border: border::rounded(self.radius),
                        ..button::Style::default()
                    }
                })
                .into()
        });
        row(tabs).spacing(6).align_y(Alignment::End).into()
    }

    /// Secondary row for other sub-menus when the window is too narrow for all tabs to sit on the
    /// title line.
    pub fn sub_tabs<'a, M: Clone + 'a>(
        self,
        tabs: impl IntoIterator<Item = (String, M)>,
    ) -> Element<'a, M> {
        let size = self.text_size(14.0);
        let muted = between(self.surface, self.text, 0.45);
        let tabs = tabs.into_iter().map(|(name, message)| {
            let label = text(name)
                .size(size)
                .font(self.font)
                .wrapping(text::Wrapping::None);
            button(container(label).center_y(Length::Fill))
                .on_press(message)
                .padding([2, 8])
                .height(26)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        button::Status::Hovered => Some(self.hover.into()),
                        button::Status::Pressed => Some(self.line.into()),
                        _ => None,
                    },
                    text_color: if matches!(
                        status,
                        button::Status::Hovered | button::Status::Pressed
                    ) {
                        self.text
                    } else {
                        muted
                    },
                    border: border::rounded(self.radius),
                    ..button::Style::default()
                })
                .into()
        });
        row(tabs).spacing(6).align_y(Alignment::Center).into()
    }

    /// Cards next to each other, two by two if there is little room
    pub fn button_samples<'a, M: 'a>(self, cards: Vec<Element<'a, M>>) -> Element<'a, M> {
        let beside = if self.is_narrow { 2 } else { cards.len() };
        let mut cards = cards.into_iter();
        let mut rows = column![].spacing(8);
        while cards.len() > 0 {
            rows = rows.push(row(cards.by_ref().take(beside)).spacing(8));
        }
        container(rows)
            .padding(iced::padding::vertical(4).left(START).right(EDGE).bottom(8))
            .into()
    }

    /// A card with the buttons of a window, to choose how they look
    pub fn button_sample<'a, M: Clone + 'a>(
        self,
        buttons: Buttons<M>,
        name: impl text::IntoFragment<'a>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        let content = column![buttons, self.words(name, MEDIUM, self.text)]
            .spacing(9)
            .align_x(Alignment::Center);
        button(container(content).center(Length::Fill))
            .on_press(message)
            .padding(0)
            .height(84)
            .style(move |_: &Theme, status| {
                let (line, width) = if on {
                    (self.accent, 2.0)
                } else {
                    (self.line, 1.0)
                };
                let is_pointed = status == button::Status::Hovered;
                button::Style {
                    background: is_pointed.then_some(self.hover.into()),
                    border: border::rounded(self.radius * 1.5).color(line).width(width),
                    ..button::Style::default()
                }
            })
            .into()
    }

    /// A setting with a few values, all of which show
    pub fn either<'a, M: Clone + 'a, const N: usize>(
        self,
        name: impl text::IntoFragment<'a>,
        note: Option<Cow<'a, str>>,
        choices: [(impl text::IntoFragment<'a>, bool, M); N],
    ) -> Element<'a, M> {
        let choices = choices.map(|(name, on, message)| (name.into_fragment(), on, message));
        let long = choices.iter().map(|(name, ..)| self.width(name, MEDIUM));
        let width = long.fold(62.0, |most, long| (long + 20.0).max(most));
        let choices = choices.map(|(name, on, message)| {
            let ink = if on { self.text } else { self.quiet };
            let name = container(self.words(name, MEDIUM, ink)).center(Length::Fill);
            button(name)
                .on_press(message)
                .padding(0)
                .width(width)
                .height(26)
                .style(move |_: &Theme, _| button::Style {
                    background: on.then_some(self.track.into()),
                    border: border::rounded(self.round.min(13.0)),
                    ..button::Style::default()
                })
                .into()
        });
        let choices = container(row(choices).spacing(2))
            .padding(2)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(self.off)
                    .border(border::rounded(self.round.min(15.0)))
            });
        let above = if note.is_some() {
            6.0
        } else {
            (self.row - 30.0) / 2.0
        };
        let name = name.into_fragment();
        let label = name.to_string();
        let note = note.map(|note| {
            text(note)
                .size(self.text_size(SMALL))
                .font(self.font)
                .color(self.quiet)
        });
        let words = column![self.words(name, TEXT, self.text)]
            .push(note)
            .spacing(2)
            .width(Length::Fill);
        let row = container(row![words, choices].spacing(10).align_y(Alignment::Center))
            .padding(iced::padding::vertical(above).left(START).right(EDGE));
        self.mark_highlight(row, &label)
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

    /// Everything on a page, stacked in one scrollable column with thin lines between groups.
    pub fn groups<'a, M: 'a>(
        self,
        groups: impl IntoIterator<Item = Group<'a, M>>,
    ) -> Element<'a, M> {
        let groups = groups
            .into_iter()
            .map(|group| {
                let title = group.title.map(|title| {
                    let padding = iced::padding::top(4).right(EDGE).bottom(6).left(START);
                    let heading =
                        container(self.words(title.clone(), SMALL, self.quiet)).padding(padding);
                    self.mark_highlight(heading, &title)
                });
                column![]
                    .push(title)
                    .extend(group.rows)
                    .width(Length::Fill)
                    .into()
            })
            .collect();
        Columns::new(groups, self.line).into()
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
    pub(crate) fn page_row<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        end: impl Into<Element<'a, M>>,
        height: f32,
        message: M,
    ) -> Element<'a, M> {
        self.linked_row(content, end, height, message, Link::default())
    }

    /// The same, with an icon at its end that answers to the pointer
    fn linked_row<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        end: impl Into<Element<'a, M>>,
        height: f32,
        message: M,
        link: Link,
    ) -> Element<'a, M> {
        let content = row![container(content).width(Length::Fill), end.into()]
            .spacing(10)
            .align_y(Alignment::Center);
        let button = self
            .plain_button(container(content).center_y(Length::Fill), message)
            .padding(iced::padding::left(START).right(EDGE))
            .width(Length::Fill)
            .height(height);
        self.live(button, self.radius, None, link)
    }

    /// A setting that is on or off, with a note for what isn't clear from its name
    pub fn toggle<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: Option<Cow<'a, str>>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        self.noted_row(name, note, self.switch(on), message)
    }

    /// A row with a note under its name, if it has one
    pub(crate) fn noted_row<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: Option<Cow<'a, str>>,
        end: Element<'a, M>,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let row = match note {
            None => {
                if self.is_narrow && self.width(&name, TEXT) > SHORT {
                    let name = text(name)
                        .size(self.text_size(TEXT))
                        .font(self.font)
                        .color(self.text);
                    self.page_row(name, end, self.row + 8.0, message)
                } else {
                    self.page_row(self.words(name, TEXT, self.text), end, self.row, message)
                }
            }
            Some(note) => {
                let name = text(name)
                    .size(self.text_size(TEXT))
                    .font(self.font)
                    .color(self.text);
                // The note takes more lines in a narrow window, and the row grows with it
                let note = text(note)
                    .size(self.text_size(SMALL))
                    .font(self.font)
                    .color(self.quiet);
                let words = column![name, note].spacing(2).width(Length::Fill);
                let content = row![words, end].spacing(16).align_y(Alignment::Center);
                let button = self
                    .plain_button(content, message)
                    .padding(iced::padding::vertical(8).left(START).right(EDGE))
                    .width(Length::Fill);
                self.live(button, self.radius, None, Link::default())
            }
        };
        self.mark_highlight(row, &label)
    }

    /// A row that opens a page inside this one, with how things are there
    pub fn inner_page<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let value = value.into_fragment();
        let taken = self.width(&name, TEXT) + self.width(&value, MEDIUM);
        let link = Link::default();
        let end = row![
            self.words(value, MEDIUM, self.quiet),
            self.glyph(Icon::ChevronRight, (self.quiet, self.text), 14.0, &link)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let row = if self.is_narrow && taken > BESIDE {
            let name = text(name)
                .size(self.text_size(TEXT))
                .font(self.font)
                .color(self.text);
            self.linked_row(name, end, self.row + 8.0, message, link)
        } else {
            self.linked_row(
                self.words(name, TEXT, self.text),
                end,
                self.row,
                message,
                link,
            )
        };
        self.mark_highlight(row, &label)
    }

    /// A row that only tells something
    pub fn told<'a, M: 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: impl text::IntoFragment<'a>,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let content = row![
            container(self.words(name, TEXT, self.text)).width(Length::Fill),
            self.words(value, MEDIUM, self.quiet)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let row = container(content)
            .center_y(self.row)
            .padding(iced::padding::left(START).right(EDGE));
        self.mark_highlight(row, &label)
    }

    /// A row that tells something which can be long, such as the name of a processor. That takes
    /// more lines then, and goes under its name where there is little room.
    pub fn fact<'a, M: 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: String,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let name = self.words(name, TEXT, self.text);
        let value = text(value)
            .size(self.text_size(MEDIUM))
            .font(self.font)
            .color(self.quiet);
        let content: Element<'a, M> = if self.is_narrow {
            column![name, value].spacing(2).into()
        } else {
            let value = value.width(Length::Fill).align_x(Alignment::End);
            row![name, value]
                .spacing(20)
                .align_y(Alignment::Center)
                .into()
        };
        let row = container(content).padding(iced::padding::vertical(9).left(START).right(EDGE));
        self.mark_highlight(row, &label)
    }

    /// A field with its name and a note in front of it. What is wrong shows instead of the note, and
    /// takes as much room.
    pub fn named_field<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: impl text::IntoFragment<'a>,
        wrong: Option<Cow<'a, str>>,
        field: Field<'a, M>,
    ) -> Element<'a, M> {
        let small = |words: Cow<'a, str>, ink| {
            text(words)
                .size(self.text_size(SMALL))
                .font(self.font)
                .color(ink)
        };
        let ink = if wrong.is_some() {
            Color::TRANSPARENT
        } else {
            self.quiet
        };
        let note =
            stack![small(note.into_fragment(), ink)].push(wrong.map(|wrong| small(wrong, LOW)));
        let name = name.into_fragment();
        let label = name.to_string();
        let words = column![self.words(name, TEXT, self.text), note].spacing(2);
        let content: Element<'a, M> = if self.is_narrow {
            column![words, field].spacing(8).into()
        } else {
            row![words.width(Length::Fill), container(field).width(200)]
                .spacing(16)
                .align_y(Alignment::Center)
                .into()
        };
        let row = container(content).padding(iced::padding::vertical(6).left(START).right(EDGE));
        self.mark_highlight(row, &label)
    }

    /// A name with a line after it, which goes under the name where there is little room. `start`
    /// is what stands in front of the name, as wide as this.
    pub(crate) fn line_row<'a, M: 'a>(
        self,
        start: Option<(Element<'a, M>, f32)>,
        (name, width): (impl text::IntoFragment<'a>, f32),
        line: Row<'a, M>,
        height: f32,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let name = text(name)
            .size(self.text_size(TEXT))
            .font(self.font)
            .color(self.text)
            .wrapping(text::Wrapping::Word);
        let line = line.spacing(10).align_y(Alignment::Center);
        let (start, before) = start.map_or((None, 0.0), |(start, width)| (Some(start), width));
        let left = START - before;
        let (content, height): (Element<'a, M>, f32) = if self.is_narrow {
            let top = row![].push(start).push(name).align_y(Alignment::Center);
            let line = container(line).padding(iced::padding::left(before));
            (column![top, line].spacing(2).into(), height + 22.0)
        } else {
            let name = container(name).width(width);
            let top = row![].push(start).push(name).align_y(Alignment::Center);
            let content = row![top, line].spacing(10).align_y(Alignment::Center);
            (content.into(), height)
        };
        let vertical = ((height - 24.0) / 2.0).max(6.0);
        let row = container(content)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .padding(
                iced::padding::top(vertical)
                    .bottom(vertical)
                    .left(left)
                    .right(EDGE),
            );
        self.mark_highlight(row, &label)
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
        words: impl text::IntoFragment<'a>,
        button: Option<Element<'a, M>>,
    ) -> Element<'a, M> {
        let words = text(words)
            .size(self.text_size(TEXT))
            .font(self.font)
            .color(self.text);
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
            .font(self.strong())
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
    pub fn elsewhere<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let icon = self.sized(Icon::Elsewhere, self.quiet, 14.0);
        let row = self.page_row(self.words(name, TEXT, self.quiet), icon, 36.0, message);
        self.mark_highlight(row, &label)
    }

    /// A row with the value in use, whose choices open under it
    pub fn unfold<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        value: impl text::IntoFragment<'a>,
        open: f32,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let end = row![
            self.words(value, MEDIUM, self.quiet),
            self.arrow(Icon::ChevronDown, 14.0, open * std::f32::consts::PI)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let row = self.page_row(self.words(name, TEXT, self.text), end, self.row, message);
        self.mark_highlight(row, &label)
    }

    /// One of several choices, with a check mark in front of the one in use
    pub fn pick<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        // A long name takes more lines in a narrow window, and the row grows with it
        let name = text(name)
            .size(self.text_size(TEXT))
            .font(self.font)
            .color(self.text);
        let content = row![self.check(on), name]
            .spacing(CHECK_GAP)
            .align_y(Alignment::Center);
        let vertical = ((self.row - 24.0) / 2.0).max(8.0);
        let row = self
            .press(content, message)
            .padding([vertical, EDGE])
            .width(Length::Fill);
        self.mark_highlight(row, &label)
    }

    fn check<'a, M: 'a>(self, on: bool) -> Element<'a, M> {
        if on {
            self.sized(Icon::Check, self.accent, CHECK)
        } else {
            space().width(CHECK).into()
        }
    }

    /// Words in the middle, where rows would be
    pub fn centered<'a, M: 'a>(
        self,
        icon: Option<Icon>,
        words: impl text::IntoFragment<'a>,
    ) -> Element<'a, M> {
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

    /// A setting with owned string choices on a line. The note can be empty.
    pub fn steps_owned<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: &'a str,
        choices: impl IntoIterator<Item = (String, bool, M)>,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let note = (!note.is_empty()).then(|| self.words(note, SMALL, self.quiet));
        let words = column![self.words(name, TEXT, self.text)]
            .push(note)
            .spacing(2)
            .width(LABEL);
        let choices = choices.into_iter().map(|(label, on, message)| {
            let (bg, fg, font) = if on {
                (self.tint, self.accent, self.strong())
            } else {
                (Color::TRANSPARENT, self.quiet, self.font)
            };
            button(
                container(text(label).size(self.text_size(SMALL)).font(font).color(fg))
                    .center_x(Length::Shrink),
            )
            .on_press(message)
            .padding([5, 10])
            .style(move |_: &Theme, status| button::Style {
                background: Some(
                    if on {
                        bg
                    } else if status == button::Status::Hovered {
                        self.hover
                    } else {
                        Color::TRANSPARENT
                    }
                    .into(),
                ),
                border: border::rounded(self.round.min(8.0)),
                ..button::Style::default()
            })
            .into()
        });
        let row = row![words, row(choices).spacing(4)]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding(iced::padding::vertical(4).left(START).right(EDGE));
        self.mark_highlight(row, &label)
    }

    /// A setting with a few choices on a line. The note can be empty.
    pub fn steps<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: impl text::IntoFragment<'a>,
        choices: impl IntoIterator<Item = (impl text::IntoFragment<'a>, bool, M)>,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
        let note = note.into_fragment();
        let note = (!note.is_empty()).then(|| self.words(note, SMALL, self.quiet));
        let words = column![self.words(name, TEXT, self.text)]
            .push(note)
            .spacing(2)
            .width(LABEL);
        let choices = choices
            .into_iter()
            .map(|(name, on, message)| self.step(name, on, message));
        let row = row![words, row(choices).spacing(4)]
            .spacing(10)
            .align_y(Alignment::Center)
            .padding(iced::padding::vertical(4).left(START).right(EDGE));
        self.mark_highlight(row, &label)
    }

    /// Pointers in several sizes on a line, to choose one
    pub fn pointers<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        choices: impl IntoIterator<Item = (f32, bool, M)>,
    ) -> Element<'a, M> {
        let name = name.into_fragment();
        let label = name.to_string();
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
        let row = row![
            container(self.words(name, TEXT, self.text)).width(LABEL),
            row(choices).spacing(4)
        ]
        .spacing(10)
        .align_y(Alignment::Center)
        .padding(iced::padding::top(6).bottom(6).left(START).right(EDGE));
        self.mark_highlight(row, &label)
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

    /// The field that searches all settings, or a long list. Shows a clear button when non-empty.
    pub fn search<'a, M: Clone + 'a>(
        self,
        hint: &str,
        words: &'a str,
        on_change: impl Fn(String) -> M + 'a,
    ) -> Element<'a, M> {
        let clear = (!words.is_empty()).then(|| {
            let msg = on_change(String::new());
            let icon = self.clear_icon();
            button(container(icon).center(22))
                .on_press(msg)
                .padding(0)
                .style(move |_: &Theme, status| button::Style {
                    background: match status {
                        button::Status::Hovered => Some(self.hover.into()),
                        button::Status::Pressed => Some(self.line.into()),
                        _ => None,
                    },
                    border: border::rounded(6),
                    ..button::Style::default()
                })
        });
        let field = self.input(hint, words).on_input(on_change).padding(0);
        let content = row![self.sized(Icon::Search, self.quiet, 15.0), field]
            .push(clear)
            .spacing(8)
            .align_y(Alignment::Center);
        container(content)
            .center_y(34)
            .padding(iced::padding::left(10).right(6))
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

    /// Backspace/delete tag icon like GNOME's search entry clear button.
    fn clear_icon<'a, M: 'a>(self) -> Element<'a, M> {
        const SVG: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M10 5a2 2 0 0 0-1.344.519l-6.328 5.74a1 1 0 0 0 0 1.481l6.328 5.741A2 2 0 0 0 10 19h10a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2z"/><path d="m12 9 6 6"/><path d="m18 9-6 6"/></svg>"#;
        svg(svg::Handle::from_memory(SVG))
            .width(15)
            .height(15)
            .style(move |_: &Theme, _| svg::Style {
                color: Some(self.quiet),
            })
            .into()
    }

    pub fn input<'a, M: Clone + 'a>(
        self,
        hint: &str,
        words: &'a str,
    ) -> text_input::TextInput<'a, M> {
        text_input(hint, words)
            .size(self.text_size(13.0))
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

    /// A field to type in, with a line around it that lights up while you type
    pub fn field<'a, M: Clone + 'a>(self, hint: impl AsRef<str>, words: &'a str) -> Field<'a, M> {
        let input = self
            .input(hint.as_ref(), words)
            .padding(iced::padding::vertical(9).left(10).right(10))
            .style(move |_: &Theme, status| {
                let focused = matches!(status, text_input::Status::Focused { .. });
                self.input_style(Border {
                    color: if focused { self.accent } else { self.line },
                    width: 1.0,
                    radius: self.radius.into(),
                })
            });
        Field { kit: self, input }
    }

    pub fn pill<'a, M: Clone + 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        look: Pill,
        message: Option<M>,
    ) -> Element<'a, M> {
        let (tint, background) = match look {
            Pill::Plain => (self.text, None),
            Pill::Other => (self.text, Some(self.off)),
            Pill::Main => (self.text, Some(self.tint)),
            Pill::Danger => {
                let (ink, fill) = self.danger_paint();
                (ink, Some(fill.unwrap_or(self.danger_tint)))
            }
        };
        let tint = if message.is_some() { tint } else { self.quiet };
        let words = match look {
            Pill::Danger => self.danger_words(words, 13.0, tint),
            _ => self.words(words, 13.0, tint),
        };
        button(container(words).center_y(Length::Fill))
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
                border: border::rounded(self.round),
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
        let slide = container(Slide::new(content, progress, self.glass_surface()));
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
    pub fn question<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(self.text_size(TEXT))
            .font(self.strong())
            .color(self.text)
            .into()
    }

    /// Something that went wrong, in what is open under a row
    pub fn complaint<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(self.text_size(MEDIUM))
            .font(self.font)
            .line_height(1.5)
            .color(self.danger)
            .into()
    }

    /// An explanation, which may take several lines
    pub fn explain<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(self.text_size(MEDIUM))
            .font(self.font)
            .line_height(1.5)
            .color(self.quiet)
            .into()
    }

    pub fn plain<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        text(words)
            .size(self.text_size(13.0))
            .font(self.font)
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

    /// The short list of what you can do with a row, under it. `why` says why it didn't connect.
    pub fn actions<'a, M: Clone + 'a>(
        self,
        why: Option<Cow<'a, str>>,
        actions: impl IntoIterator<Item = (impl text::IntoFragment<'a>, bool, M)>,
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
        let why = why.map(|why| {
            container(self.explain(why)).padding(iced::padding::top(2).bottom(4).left(EDGE))
        });
        container(column![].push(why).extend(rows))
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
        let signal = self.signal_tooltip(
            self.signal(network.arcs, network.secured, ink, behind),
            network.security_note,
        );
        let content = row![
            signal,
            self.words(self.fit(network.name, TEXT, 250.0), TEXT, self.text),
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let code: Element<'a, M> = match network.code {
            Some(code) => {
                let shows = if state.is_connected() || code.open {
                    1.0
                } else {
                    state.pointed
                };
                let color = if code.open {
                    self.accent
                } else {
                    between(behind, self.quiet, shows)
                };
                if shows > 0.0 {
                    let icon = self.sized(Icon::Code, color, 15.0);
                    self.small_button(icon, 30.0, false, code.toggle)
                } else {
                    space().width(30).into()
                }
            }
            None => space().width(30).into(),
        };
        let end = row![code, self.options_button(network.options)];
        let row = self.connectable(state, content, self.row, end.into());
        self.mark_highlight(row, network.name)
    }

    pub fn device<'a, M: Clone + 'a>(self, device: DeviceRow<'a, M>) -> Element<'a, M> {
        let note = device.note.map(|note| self.words(note, SMALL, self.quiet));
        let name = self.words(self.fit(device.name, TEXT, 250.0), TEXT, self.text);
        let content = row![
            self.sized(device.icon, self.ink(&device.state), 16.0),
            column![name].push(note).spacing(2)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let end = self.options_button(device.options);
        let row = self.connectable(device.state, content, self.row, end);
        self.mark_highlight(row, device.name)
    }

    pub fn connection<'a, M: Clone + 'a>(self, connection: ConnectionRow<'a, M>) -> Element<'a, M> {
        let state = connection.state;
        let ink = if connection.icon == Icon::Unplugged {
            self.quiet
        } else {
            self.ink(&state)
        };
        let height = if connection.address.is_some() {
            self.row + 8.0
        } else {
            self.row
        };
        let address = connection
            .address
            .map(|address| self.address(address, state.pointed, self.behind(&state)));
        let name = self.words(self.fit(connection.name, TEXT, 250.0), TEXT, self.text);
        let content = row![
            self.sized(connection.icon, ink, 16.0),
            column![name].push(address)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let end = self.options_button(Some(connection.options));
        let row = self.connectable(state, content, height, end);
        self.mark_highlight(row, connection.name)
    }

    /// An address under a name. Under the pointer it shows that a click copies it.
    fn address<'a, M: Clone + 'a>(
        self,
        address: Address<'a, M>,
        pointed: f32,
        behind: Color,
    ) -> Element<'a, M> {
        const HEIGHT: f32 = 18.0;
        let (words, icon, ink, up) = match address.copied {
            Some(shown) => {
                let ink = between(behind, self.accent, shown);
                (
                    crate::fl!("common-copied"),
                    self.sized(Icon::Check, ink, 12.0),
                    ink,
                    shown,
                )
            }
            None => {
                let ink = between(self.quiet, self.text, pointed);
                let icon = self.sized(Icon::Copy, between(behind, self.quiet, pointed), 12.0);
                (address.words.to_owned(), icon, ink, 1.0)
            }
        };
        let content = row![self.words(words, SMALL, ink), icon]
            .spacing(5)
            .align_y(Alignment::Center);
        // The word comes up from a little below
        let content = container(content)
            .height(HEIGHT)
            .align_y(Alignment::Center)
            .padding(iced::padding::top(6.0 * (1.0 - up)));
        button(content)
            .on_press(address.copy)
            .padding(0)
            .style(|_: &Theme, _| button::Style::default())
            .into()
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
    pub(crate) fn options_button<'a, M: Clone + 'a>(
        self,
        options: Option<(M, f32)>,
    ) -> Element<'a, M> {
        let Some((message, open)) = options else {
            return space().width(28).into();
        };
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
            .spacing(CHECK_GAP)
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
                let disconnect_label = crate::fl!("common-disconnect");
                let connected_label = crate::fl!("common-connected");
                let room = self
                    .width(&disconnect_label, MEDIUM)
                    .max(self.width(&connected_label, MEDIUM))
                    + if self.has_red_accent() { 36.0 } else { 16.0 };
                let (ink, fill) = self.danger_paint();
                let word = |words| {
                    container(words)
                        .align_right(room)
                        .center_y(28)
                        .padding([0, 8])
                };
                let connected = between(self.quiet, behind, pointed);
                let disconnect_words =
                    self.danger_words(disconnect_label, MEDIUM, ink.scale_alpha(pointed));
                let fill = fill.map(|fill| fill.scale_alpha(pointed));
                let words = stack![
                    word(self.words(connected_label, MEDIUM, connected)),
                    word(disconnect_words).style(move |_: &Theme| filled(fill, 14.0)),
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
            Status::Failed { retry, shake } => {
                let didnt = crate::fl!("common-didnt-connect");
                let try_again = crate::fl!("common-try-again");
                let room = self
                    .width(&didnt, MEDIUM)
                    .max(self.width(&try_again, MEDIUM));
                let word = |words: String, color, shake: f32| {
                    container(self.words(words, MEDIUM, color))
                        .align_right(room + 16.0)
                        .center_y(28)
                        .padding(iced::padding::left(8.0 + shake).right(8.0 - shake))
                };
                let words = stack![
                    word(didnt, self.danger.scale_alpha(1.0 - state.pointed), shake),
                    word(try_again, self.accent.scale_alpha(state.pointed), 0.0),
                ];
                let press = button(words)
                    .on_press(retry)
                    .padding(0)
                    .style(|_: &Theme, _| button::Style::default());
                Some(press.into())
            }
            Status::Joinable(join) if state.pointed > 0.0 => {
                let color = between(behind, self.accent, state.pointed);
                let press = button(
                    container(self.words(crate::fl!("common-connect"), MEDIUM, color)).center_y(28),
                )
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
        let line: Element<'a, M> = match state.line {
            Some(line) => Progress {
                line,
                full: if line.failed {
                    self.danger
                } else {
                    self.accent
                },
                empty: self.line,
                high: None,
            }
            .into(),
            None => space().into(),
        };
        // It lies over the row, along the words, and takes no room
        let line = container(line)
            .width(Length::Fill)
            .align_bottom(Length::Fill)
            .padding(iced::padding::bottom(1).left(START + 26.0).right(44));
        let content = stack![content, line];
        mouse_area(container(content).style(move |_: &Theme| filled(background, self.radius)))
            .on_enter(state.point)
            .on_exit(state.leave)
            .into()
    }

    /// A symbol inside a row, which has its own highlight on top of the row's
    pub(crate) fn small_button<'a, M: Clone + 'a>(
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

    /// Shows how a Wi-Fi network is protected when hovering over its signal icon.
    fn signal_tooltip<'a, M: 'a>(self, icon: Element<'a, M>, note: Cow<'a, str>) -> Element<'a, M> {
        let words = container(self.words(note, SMALL, self.text)).padding([5, 9]);
        let words = words.style(move |_: &Theme| container::Style {
            background: Some(self.opaque().surface.into()),
            border: Border {
                color: self.line,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..container::Style::default()
        });
        tooltip(icon, words, tooltip::Position::Top)
            .gap(6)
            .delay(std::time::Duration::from_millis(250))
            .into()
    }

    fn signal_svg(self, arcs: usize, secured: bool, ink: Color, behind: Color) -> String {
        const DOT: &str = "M12 20h.01";
        const ARCS: [&str; 3] = [
            "M8.5 16.429a5 5 0 0 1 7 0",
            "M5 12.859a10 10 0 0 1 14 0",
            "M2 8.82a15 15 0 0 1 20 0",
        ];
        let hex = |color: Color| {
            let [red, green, blue, _] = color.into_rgba8();
            format!("#{red:02x}{green:02x}{blue:02x}")
        };
        let lines = |color: Color, paths: String| {
            if paths.is_empty() {
                String::new()
            } else {
                format!(r#"<path stroke="{}" d="{paths}"/>"#, hex(color))
            }
        };
        let faint = lines(
            between(behind, self.dots, 0.4),
            ARCS[arcs.min(3)..].join(" "),
        );
        let lit = lines(ink, [&[DOT], &ARCS[..arcs.min(3)]].concat().join(" "));
        if secured {
            let lock_hex = hex(ink);
            // Cut out the bottom-right corner of the arcs cleanly with a mask so the lock badge
            // stays crisp on any background (default, hover, or frosted glass).
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="26" height="24" viewBox="0 0 26 24" fill="none" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><defs><mask id="w"><rect width="26" height="24" fill="white"/><rect x="15.8" y="12.2" width="10.2" height="11.8" rx="2.6" fill="black"/></mask></defs><g mask="url(#w)">{faint}{lit}</g><path stroke="{lock_hex}" stroke-width="1.8" d="M18.7 17.1v-1.7a2.1 2.1 0 0 1 4.2 0v1.7"/><rect x="17.3" y="16.9" width="7.0" height="5.5" rx="1.3" fill="{lock_hex}" stroke="none"/></svg>"#
            )
        } else {
            format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="26" height="24" viewBox="0 0 26 24" fill="none" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round">{faint}{lit}</svg>"#
            )
        }
    }

    /// How strong a network is: lit arcs in front of faint ones, with an integrated padlock badge
    /// in the bottom-right corner when the network requires a password.
    fn signal<'a, M: 'a>(
        self,
        arcs: usize,
        secured: bool,
        ink: Color,
        behind: Color,
    ) -> Element<'a, M> {
        let drawing = self.signal_svg(arcs, secured, ink, behind);
        svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(20)
            .height(18.5)
            .into()
    }

    /// Something that a search found, with the page it is on
    pub fn result<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        name: String,
        page: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let content = row![
            self.sized(icon, self.quiet, 16.0),
            space().width(0),
            self.words(name, TEXT, self.text),
            space().width(Length::Fill),
        ]
        .push((!self.is_narrow).then(|| self.words(page, SMALL, self.quiet)))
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
        let field = stack![
            input,
            container(eye)
                .align_right(Length::Fill)
                .center_y(Length::Fill)
                .padding(iced::padding::right(4))
        ];
        Slide::new(field, 1.0, Color::TRANSPARENT).into()
    }
}

impl<'a, M: Clone + 'a> From<Field<'a, M>> for Element<'a, M> {
    fn from(field: Field<'a, M>) -> Self {
        field.input.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_grows_with_its_window_up_to_readable_cap() {
        assert_eq!(page_width(400.0), 380.0);
        assert_eq!(page_width(667.0), 647.0);
        assert_eq!(page_width(900.0), MAX_WIDTH);
        let widths: Vec<f32> = (300..4000).map(|room| page_width(room as f32)).collect();
        assert!(widths.is_sorted());
        assert_eq!(page_width(4000.0), MAX_WIDTH);
    }

    #[test]
    fn locked_and_open_wifi_signal_svgs_parse_cleanly() {
        let kit = crate::kit::colors(true);
        let opts = resvg::usvg::Options::default();
        for secured in [false, true] {
            for arcs in 0..=3 {
                let drawing = kit.signal_svg(arcs, secured, kit.text, kit.surface);
                assert!(
                    resvg::usvg::Tree::from_str(&drawing, &opts).is_ok(),
                    "failed to parse signal svg (arcs={arcs}, secured={secured}): {drawing}"
                );
                assert_eq!(drawing.contains("<mask "), secured);
            }
        }
    }

    #[test]
    fn text_scale_grows_fonts_and_rows_without_shrinking_below_default() {
        let base = crate::kit::colors(true);
        let large = base.with_text_scale(1.3);
        assert!(large.text_size(13.5) > base.text_size(13.5));
        assert!(large.side_row > base.side_row);
        assert!(large.row > base.row);
        let small = base.with_text_scale(0.85);
        assert!(small.text_size(13.5) < base.text_size(13.5));
        assert_eq!(small.side_row, base.side_row);
        assert_eq!(small.row, base.row);
    }

    #[test]
    fn title_tabs_width_grows_with_tab_count() {
        let kit = crate::kit::colors(true);
        let one = vec![("Panel".to_owned(), true, ())];
        let three = vec![
            ("Panel".to_owned(), true, ()),
            ("Hub".to_owned(), false, ()),
            ("Dock".to_owned(), false, ()),
        ];
        assert!(kit.title_tabs_width(&three) > kit.title_tabs_width(&one));
    }
}
