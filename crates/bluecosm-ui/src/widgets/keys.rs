//! The controls of the Keyboard page: a drawn keyboard, the keys of a shortcut, and a key to try
//! how fast it repeats.

use iced::{
    Alignment, Background, Border, Color, Element, Length, Rectangle, Renderer, Size, Theme,
    advanced::{
        Layout, Widget, layout, mouse,
        renderer::{Quad, Renderer as _, Style},
        widget::Tree,
    },
    border,
    widget::{button, column, container, mouse_area, row, space, stack, text},
};

use crate::kit::{Colors, Icon};
use crate::motion::mix;
use crate::widgets::charge::LOW;
use crate::widgets::dots::Dots;
use crate::widgets::page::{EDGE, MEDIUM, Pill, SMALL, START, TEXT};
use crate::widgets::switch::between;
use bluecosm_core::hardware::keyboard::{Jobs, Key, Letters, Range};

/// The keyboard at the top of the page
pub struct Board<'a> {
    pub letters: Option<&'a Letters>,
    pub jobs: Jobs,
    /// The jobs before those, and how far the keys are on their way from them
    pub before: Jobs,
    pub changed: f32,
    /// What is under it, and whether that is a warning
    pub caption: String,
    pub is_warning: bool,
}

/// A layout, as a page shows it
pub struct SourceRow<'a, M> {
    pub name: &'a str,
    pub in_use: bool,
    pub options: (M, f32),
    pub point: M,
    pub leave: M,
}

/// A layout that can be added
pub struct NewSource<'a, M> {
    pub name: &'a str,
    pub is_inside: bool,
    /// None if it is there already
    pub add: Option<M>,
    pub point: M,
    pub leave: M,
}

/// The place where a combination is typed
pub struct Typed<M> {
    pub keys: Vec<String>,
    pub is_listening: bool,
    pub press: M,
}

/// How long the line under the key is, in milliseconds
const SPAN: f32 = 2000.0;
/// The most letters that there is room for
const LETTERS: usize = 120;

/// How often a key has typed its letter after this many milliseconds
pub fn typed(held: f32, delay: u32, rate: u32) -> usize {
    let repeats = (held - delay as f32) * rate as f32 / 1000.0;
    if repeats < 0.0 {
        1
    } else {
        2 + repeats as usize
    }
}

impl Colors {
    pub fn board<'a, M: 'a>(self, board: &Board<'_>) -> Element<'a, M> {
        const HEIGHT: f32 = 25.0;
        const GAP: f32 = 3.0;
        let key = |words: String, share: f32, tint: f32| {
            let is_letter = words.chars().count() == 1 && words != "⌫";
            let ink = if is_letter { self.text } else { self.quiet };
            let ink = between(ink, self.accent, tint);
            let fill = between(self.off, self.tint, tint);
            let size = match words.chars().count() {
                _ if is_letter => SMALL,
                0..=5 if self.is_narrow => 8.5,
                _ if self.is_narrow => 6.5,
                0..=5 => 10.5,
                _ => 8.0,
            };
            container(self.words(words, size, ink))
                .center_x(Length::FillPortion((share * 10.0) as u16))
                .center_y(HEIGHT)
                .clip(true)
                .style(move |_: &Theme| {
                    container::Style::default()
                        .background(fill)
                        .border(border::rounded(5))
                })
                .into()
        };
        let plain = |words: &str, share| key(words.to_owned(), share, 0.0);
        // The words change at once, and the colour glides
        let special = |at: Key, words: &str, share| {
            let job = board.jobs.on(at);
            let [now, before] = [job, board.before.on(at)].map(|job| f32::from(job.is_some()));
            let words = job.map_or(words, |(words, _)| words);
            key(words.to_owned(), share, mix(before, now, board.changed))
        };
        let letters = |row: usize, count: usize| {
            (0..count).map(move |at| {
                let letter = board.letters.and_then(|all| all[row].get(at).cloned());
                key(letter.unwrap_or_default(), 1.0, 0.0)
            })
        };
        let line = |keys: Vec<Element<'a, M>>| row(keys).spacing(GAP).into();
        let mut top: Vec<_> = letters(0, 13).collect();
        top.push(plain("⌫", 2.0));
        let mut second = vec![plain(&crate::fl!("common-key-tab"), 1.5)];
        second.extend(letters(1, 12));
        let last = board.letters.and_then(|all| all[1].get(12).cloned());
        second.push(key(last.unwrap_or_default(), 1.5, 0.0));
        let mut third = vec![special(Key::CapsLock, &crate::fl!("common-key-caps"), 1.8)];
        third.extend(letters(2, 11));
        third.push(plain(&crate::fl!("common-key-enter"), 2.2));
        let shift = crate::fl!("common-key-shift");
        let mut fourth = vec![plain(&shift, 2.3)];
        fourth.extend(letters(3, 10));
        fourth.push(plain(&shift, 2.7));
        // "Compose" has to fit on any of these
        let ctrl = crate::fl!("common-key-ctrl");
        let super_key = crate::fl!("common-key-super");
        let alt = crate::fl!("common-key-alt");
        let menu = crate::fl!("common-key-menu");
        let bottom = vec![
            special(Key::LeftCtrl, &ctrl, 1.6),
            special(Key::LeftSuper, &super_key, 1.6),
            special(Key::LeftAlt, &alt, 1.6),
            plain("", 4.0),
            special(Key::RightAlt, &alt, 1.6),
            special(Key::RightSuper, &super_key, 1.6),
            special(Key::Menu, &menu, 1.6),
            special(Key::RightCtrl, &ctrl, 1.6),
        ];
        let lines = [top, second, third, fourth, bottom].map(line);
        let ink = if board.is_warning {
            self.amber()
        } else {
            self.quiet
        };
        let caption = text(board.caption.clone())
            .size(SMALL)
            .font(self.font)
            .color(ink)
            .center()
            .width(Length::Fill);
        container(column![column(lines).spacing(GAP), caption].spacing(8))
            .padding(iced::padding::left(START).right(EDGE).bottom(8))
            .into()
    }

    /// The keys to press together, each as it looks on a keyboard
    pub fn caps<'a, M: 'a>(self, keys: Vec<String>) -> Element<'a, M> {
        let keys = keys.into_iter().map(|key| {
            let cap = container(self.words(key, 11.5, self.quiet))
                .center_y(20)
                .padding([0, 6])
                .style(move |_: &Theme| container::Style {
                    border: border::rounded(5)
                        .color(self.dots.scale_alpha(0.45))
                        .width(1),
                    ..container::Style::default()
                });
            // The front of the key, so its bottom edge is thicker
            let front = container(space().width(Length::Fill).height(1)).style(move |_: &Theme| {
                container::Style::default().background(self.dots.scale_alpha(0.45))
            });
            let front = container(front)
                .align_bottom(Length::Fill)
                .width(Length::Fill)
                .padding(iced::padding::horizontal(3).bottom(1));
            stack![cap, front].into()
        });
        row(keys).spacing(3).align_y(Alignment::Center).into()
    }

    /// What a few keys type one after the other, for a key that puts characters together
    pub fn examples<'a, M: 'a>(
        self,
        examples: impl IntoIterator<Item = (Vec<String>, &'a str)>,
    ) -> Element<'a, M> {
        let examples = examples.into_iter().map(|(keys, gives)| {
            row![
                self.caps(keys),
                self.words(crate::fl!("common-keys-gives"), SMALL, self.quiet),
                self.words(gives, 15.0, self.text)
            ]
            .spacing(5)
            .align_y(Alignment::Center)
            .into()
        });
        container(row(examples).spacing(18).wrap().vertical_spacing(6))
            .padding(iced::padding::left(START).right(EDGE).bottom(8))
            .into()
    }

    pub fn source<'a, M: Clone + 'a>(self, source: SourceRow<'a, M>) -> Element<'a, M> {
        let in_use = source
            .in_use
            .then(|| self.words(crate::fl!("common-in-use"), SMALL, self.quiet));
        let content = row![container(self.words(source.name, TEXT, self.text)).width(Length::Fill)]
            .push(in_use)
            .push(self.options_button(Some(source.options)))
            .spacing(10)
            .align_y(Alignment::Center);
        let content = container(content)
            .center_y(self.row)
            .padding(iced::padding::left(START).right(6));
        mouse_area(content)
            .on_enter(source.point)
            .on_exit(source.leave)
            .into()
    }

    /// What can be done with a row, and what can't right now
    pub fn choices<'a, M: Clone + 'a>(
        self,
        choices: impl IntoIterator<Item = (std::borrow::Cow<'a, str>, Option<M>)>,
    ) -> Element<'a, M> {
        let rows = choices.into_iter().map(|(name, message)| {
            let ink = if message.is_some() {
                self.text
            } else {
                self.text.scale_alpha(0.4)
            };
            self.small_row(self.words(name, 13.0, ink), None, message)
        });
        container(column(rows))
            .padding(iced::padding::bottom(6).left(START - EDGE))
            .into()
    }

    pub(crate) fn small_row<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        end: Option<Element<'a, M>>,
        message: Option<M>,
    ) -> Element<'a, M> {
        let content = row![container(content).width(Length::Fill)]
            .push(end)
            .spacing(10)
            .align_y(Alignment::Center);
        let is_off = message.is_none();
        button(container(content).center_y(Length::Fill))
            .on_press_maybe(message)
            .padding([0.0, EDGE])
            .width(Length::Fill)
            .height(32)
            .style(move |_: &Theme, status| button::Style {
                background: (!is_off && status != button::Status::Active)
                    .then(|| self.hover.into()),
                border: border::rounded(self.radius),
                ..button::Style::default()
            })
            .into()
    }

    /// A row that adds something, in the colour of what can be done
    pub fn add_row<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        let content = row![
            self.sized(Icon::Plus, self.accent, 15.0),
            self.words(name, TEXT, self.accent)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        self.press(container(content).center_y(Length::Fill), message)
            .padding(iced::padding::left(START).right(EDGE))
            .width(Length::Fill)
            .height(self.row)
            .into()
    }

    /// The list of layouts to add, with a field to search it and whether it has the rare ones too
    pub fn new_sources<'a, M: Clone + 'a>(
        self,
        field: impl Into<Element<'a, M>>,
        (extended, toggle): (bool, M),
        sources: Vec<NewSource<'a, M>>,
    ) -> Element<'a, M> {
        const HEIGHT: f32 = 192.0;
        let words = self.words(crate::fl!("common-keys-show-extended"), 13.0, self.text);
        let extended = self.small_row(words, Some(self.switch(extended)), Some(toggle));
        let list: Element<'a, M> = if sources.is_empty() {
            let words = crate::fl!("common-keys-none");
            container(self.words(words, MEDIUM, self.quiet))
                .padding([6.0, EDGE])
                .into()
        } else {
            let height = HEIGHT.min(32.0 * sources.len() as f32);
            let rows = sources.into_iter().map(|source| {
                let (state, ink) = if source.add.is_some() {
                    (crate::fl!("common-add"), self.accent)
                } else {
                    (crate::fl!("common-added"), self.quiet)
                };
                let name = container(self.words(source.name, 13.0, self.text))
                    .padding(iced::padding::left(if source.is_inside { 16 } else { 0 }))
                    .clip(true);
                let state = self.words(state, SMALL, ink);
                let row = self.small_row(name, Some(state), source.add);
                mouse_area(row)
                    .on_enter(source.point)
                    .on_exit(source.leave)
                    .into()
            });
            // The bar runs in the margin
            let rows = container(column(rows)).padding(iced::padding::right(8));
            container(self.scroll_with_bar(rows)).height(height).into()
        };
        let field = container(field).padding(iced::padding::left(EDGE));
        container(column![field, extended, list].spacing(4))
            .padding(
                iced::padding::vertical(4)
                    .bottom(10)
                    .left(START - EDGE)
                    .right(EDGE),
            )
            .into()
    }

    /// Choices that open under a row, in line with its words
    pub fn picks<'a, M: Clone + 'a>(
        self,
        about: Option<std::borrow::Cow<'a, str>>,
        choices: impl IntoIterator<Item = (impl text::IntoFragment<'a>, bool, M)>,
    ) -> Element<'a, M> {
        let about = about.map(|words| {
            container(self.explain(words)).padding(iced::padding::horizontal(EDGE).top(2).bottom(6))
        });
        let rows = choices
            .into_iter()
            .map(|(name, on, message)| self.pick_under(name, on, message));
        self.picks_in_line(about.map(Into::into).into_iter().chain(rows).collect())
    }

    /// Rows that open under another one, in line with its words
    pub fn picks_in_line<'a, M: 'a>(self, rows: Vec<Element<'a, M>>) -> Element<'a, M> {
        container(column(rows))
            .padding(iced::padding::bottom(6).left(START - EDGE))
            .into()
    }

    /// One of the choices that open under a row
    pub fn pick_under<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        on: bool,
        message: M,
    ) -> Element<'a, M> {
        let check: Element<'a, M> = if on {
            self.sized(Icon::Check, self.accent, 15.0)
        } else {
            space().width(15).into()
        };
        let content = row![check, self.words(name, 13.0, self.text)]
            .spacing(10)
            .align_y(Alignment::Center);
        self.small_row(content, None, Some(message))
    }

    /// A line with words at both ends, and a mark at the usual place
    pub fn between_ends<'a, M: 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        [low, high]: [impl text::IntoFragment<'a>; 2],
        value: u32,
        range: Range,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let step = move |value: u32| {
            value
                .clamp(range.least, range.most)
                .saturating_sub(range.least)
                / range.step
        };
        let change = move |at: u32| on_change(range.least + at * range.step);
        let most = step(range.most);
        let line = Dots::new(step(value), most, self.accent, self.dots, self.text, change)
            .on_page()
            .marked(step(range.usual), self.accent);
        let line = row![
            container(self.words(low, 11.5, self.quiet)).width(30),
            line,
            container(self.words(high, 11.5, self.quiet)).align_right(30)
        ];
        self.line_row(None, (name, 112.0), line, 40.0)
    }

    /// A key to hold with the pointer. `held` is for how many milliseconds it has been.
    pub fn try_key<'a, M: Clone + 'a>(
        self,
        held: Option<f32>,
        delay: u32,
        rate: u32,
        hold: impl Fn(bool) -> M,
    ) -> Element<'a, M> {
        const SIDE: f32 = 40.0;
        let depth = if held.is_some() { 0.0 } else { 2.0 };
        let fill = held.map(|_| Background::Color(self.tint));
        let edge = self.dots.scale_alpha(0.45);
        let key = container(self.words("a", 15.0, self.text))
            .center_x(SIDE)
            .center_y(SIDE - 2.0)
            .style(move |_: &Theme| container::Style {
                background: Some(fill.unwrap_or(self.surface.into())),
                border: Border {
                    color: edge,
                    width: 1.0,
                    radius: self.radius.into(),
                },
                ..container::Style::default()
            });
        // Its front shows under it until it is down
        let below = if held.is_some() {
            Color::TRANSPARENT
        } else {
            edge
        };
        let front = container(space().width(SIDE).height(SIDE - 2.0)).style(move |_: &Theme| {
            container::Style::default()
                .background(below)
                .border(border::rounded(self.radius))
        });
        let front = container(front).padding(iced::padding::top(2));
        let top = container(key).padding(iced::padding::top(2.0 - depth));
        let key = mouse_area(stack![front, top])
            .on_enter(hold(true))
            .on_exit(hold(false))
            .on_press(hold(held.is_none()));
        let words = match held {
            Some(held) => self.words(
                "a".repeat(typed(held, delay, rate).min(LETTERS)),
                14.0,
                self.text,
            ),
            None => self.words(crate::fl!("common-keys-try-hint"), 14.0, self.quiet),
        };
        let words = container(words).height(18).width(Length::Fill).clip(true);
        let ticks = Ticks {
            held,
            delay,
            rate,
            colors: (self.accent, self.off),
        };
        row![key, column![words, Element::new(ticks)].spacing(6)]
            .spacing(12)
            .align_y(Alignment::Center)
            .padding(iced::padding::top(4).bottom(8).left(START).right(EDGE))
            .into()
    }

    /// Something that can have shortcuts, with those it has
    pub fn shortcut<'a, M: Clone + 'a>(
        self,
        name: String,
        is_changed: bool,
        combinations: Vec<Vec<String>>,
        open: f32,
        message: M,
    ) -> Element<'a, M> {
        let is_off = combinations.is_empty();
        let combinations = combinations.into_iter().map(|keys| self.caps(keys));
        let combinations = column(combinations).spacing(3).align_x(Alignment::End);
        let name = text(name).size(TEXT).font(self.font).color(self.text);
        let content = row![container(name).width(Length::Fill)]
            .push(
                is_changed
                    .then(|| self.words(crate::fl!("common-keys-changed"), SMALL, self.accent)),
            )
            .push(combinations)
            .push(
                is_off.then(|| self.words(crate::fl!("common-keys-disabled"), MEDIUM, self.quiet)),
            )
            .push(self.arrow(Icon::ChevronDown, 14.0, open * std::f32::consts::PI))
            .spacing(10)
            .align_y(Alignment::Center);
        // It grows with its shortcuts, but isn't lower than other rows
        let content = row![space().height(self.row - 12.0), content].align_y(Alignment::Center);
        self.press(content, message)
            .padding(iced::padding::vertical(6).left(START).right(EDGE))
            .width(Length::Fill)
            .into()
    }

    /// What opens under a shortcut, on a ground of its own
    pub fn panel<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let panel = container(content)
            .padding([8, 10])
            .width(Length::Fill)
            .style(move |_: &Theme| {
                container::Style::default()
                    .background(self.hover)
                    .border(border::rounded(10))
            });
        container(panel)
            .padding(iced::padding::left(START).right(EDGE).bottom(8))
            .into()
    }

    /// One combination of a shortcut, with a way to take it away
    pub fn combination<'a, M: Clone + 'a>(
        self,
        keys: Vec<String>,
        remove: Option<M>,
    ) -> Element<'a, M> {
        let bin = remove.map(|remove| {
            let icon = self.sized(Icon::Bin, self.quiet, 14.0);
            self.small_button(icon, 28.0, false, remove)
        });
        row![self.caps(keys), space().width(Length::Fill)]
            .push(bin)
            .height(30)
            .align_y(Alignment::Center)
            .into()
    }

    /// Shows a combination while it is typed.
    pub fn typed<'a, M: Clone + 'a>(self, typed: Typed<M>) -> Element<'a, M> {
        let content: Element<'a, M> = if typed.keys.is_empty() {
            self.words(crate::fl!("common-keys-type-combo"), 13.0, self.quiet)
        } else {
            self.caps(typed.keys)
        };
        let edge = if typed.is_listening {
            self.accent
        } else {
            self.line
        };
        let field = container(content)
            .center_y(34)
            .width(Length::Fill)
            .padding([0, 10])
            .style(move |_: &Theme| container::Style {
                border: border::rounded(self.radius).color(edge).width(1),
                ..container::Style::default()
            });
        mouse_area(field)
            .on_press(typed.press)
            .interaction(mouse::Interaction::Pointer)
            .into()
    }

    /// Asks whether a shortcut may move from one thing to another.
    pub fn replace<'a, M: Clone + 'a>(
        self,
        question: String,
        cancel: M,
        replace: M,
    ) -> Element<'a, M> {
        let answers = self.answers(vec![
            self.pill(crate::fl!("common-cancel"), Pill::Plain, Some(cancel)),
            self.pill(crate::fl!("common-replace"), Pill::Main, Some(replace)),
        ]);
        column![
            self.question(crate::fl!("common-keys-replace-title")),
            self.explain(question),
            answers
        ]
        .spacing(6)
        .into()
    }

    /// Quiet buttons at the end of a panel, with the one that takes something away on the left
    pub fn panel_buttons<'a, M: Clone + 'a>(
        self,
        remove: Option<(std::borrow::Cow<'a, str>, M)>,
        buttons: impl IntoIterator<Item = (std::borrow::Cow<'a, str>, M)>,
    ) -> Element<'a, M> {
        let remove = remove.map(|(words, message)| self.ink_button(words, self.quiet, message));
        let buttons = buttons
            .into_iter()
            .map(|(words, message)| self.ink_button(words, self.accent, message));
        row![]
            .push(remove)
            .push(space().width(Length::Fill))
            .extend(buttons)
            .spacing(4)
            .into()
    }

    /// What a combination does, as an answer to pressing it
    pub fn found<'a, M: Clone + 'a>(
        self,
        keys: Vec<String>,
        name: String,
        place: impl text::IntoFragment<'a>,
        open: Option<M>,
    ) -> Element<'a, M> {
        let content = row![
            self.caps(keys),
            container(self.words(name, TEXT, self.text)).width(Length::Fill),
            self.words(place, SMALL, self.quiet)
        ]
        .spacing(10)
        .align_y(Alignment::Center);
        let fill = self.tint;
        button(container(content).center_y(Length::Fill))
            .on_press_maybe(open)
            .padding([0, 10])
            .width(Length::Fill)
            .height(40)
            .style(move |_: &Theme, _| button::Style {
                background: Some(fill.into()),
                border: border::rounded(10),
                ..button::Style::default()
            })
            .into()
    }

    /// For words of warning. Amber is hard to read on a light surface, so it is darker there.
    pub fn amber(self) -> Color {
        if self.text.relative_luminance() > 0.5 {
            LOW
        } else {
            between(LOW, Color::BLACK, 0.35)
        }
    }

    /// The name of a field, above it
    pub fn label<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        self.words(words, SMALL, self.quiet)
    }

    /// A word of warning next to buttons
    pub fn warning<'a, M: 'a>(self, words: String) -> Element<'a, M> {
        text(words)
            .size(SMALL)
            .font(self.font)
            .color(self.amber())
            .into()
    }
}

/// When a held key types: once at first, and again and again after a while
struct Ticks {
    held: Option<f32>,
    delay: u32,
    rate: u32,
    /// For what has been typed, and for what will be
    colors: (Color, Color),
}

impl Ticks {
    const HEIGHT: f32 = 6.0;

    fn times(&self) -> impl Iterator<Item = f32> + use<> {
        let (delay, step) = (self.delay as f32, 1000.0 / self.rate.max(1) as f32);
        let repeats = (0..).map(move |at| delay + at as f32 * step);
        std::iter::once(0.0).chain(repeats.take_while(|time| *time < SPAN))
    }
}

impl<M> Widget<M, Theme, Renderer> for Ticks {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fixed(Self::HEIGHT))
    }

    fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
        layout::atomic(limits, Length::Fill, Self::HEIGHT)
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
        let bounds = layout.bounds();
        // Fast repeats are close together, so their ticks are thinner
        let thin = (90.0 / self.rate.max(1) as f32).clamp(2.0, 6.0);
        for time in self.times() {
            let x = bounds.width * time / SPAN;
            let width = if time == 0.0 { 10.0 } else { thin };
            let quad = Quad {
                bounds: Rectangle {
                    x: bounds.x + x,
                    y: bounds.y,
                    width: width.min(bounds.width - x),
                    height: 5.0,
                },
                border: border::rounded(2),
                snap: false,
                ..Quad::default()
            };
            let is_past = self.held.is_some_and(|held| time <= held);
            let (past, ahead) = self.colors;
            renderer.fill_quad(quad, if is_past { past } else { ahead });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_key_repeats() {
        assert_eq!(typed(0.0, 600, 25), 1);
        assert_eq!(typed(599.0, 600, 25), 1);
        assert_eq!(typed(600.0, 600, 25), 2);
        assert_eq!(typed(1601.0, 600, 25), 27);
    }

    #[test]
    fn ticks_are_where_letters_come() {
        let ticks = Ticks {
            held: None,
            delay: 600,
            rate: 25,
            colors: (Color::BLACK, Color::WHITE),
        };
        let times: Vec<_> = ticks.times().collect();
        assert_eq!(times[..3], [0.0, 600.0, 640.0]);
        assert_eq!(times.len(), 36);
    }
}
