//! What takes the place of the clock for a moment: how loud or bright something is, news such as a battery
//! that is low, and notifications. A notification opens below its line, with what its app can do.

use iced::{
    Alignment, Color, Element, Length,
    widget::{column, container, row, space, stack, text},
};

use crate::apps::Picture;
use crate::kit::{Colors, Icon};
use crate::widgets::applets::shown_part;
use crate::widgets::field::{Dots, Field};
use crate::widgets::islands::HEIGHT;
use crate::widgets::press::Press;

const WORDS: f32 = 12.5;
const BODY: f32 = 13.0;
const LINE: f32 = 19.0;
const TINY: f32 = 11.5;
const SYMBOL: f32 = 17.0;
const PICTURE: f32 = 22.0;
/// Between the parts of a line
const GAP: f32 = 12.0;
/// At its ends, next to words and symbols, and next to a picture
const END: f32 = 10.0;
const PICTURE_END: f32 = 3.0;
/// Room for "100"
const NUMBER: f32 = 25.0;
/// How wide a line is that shows an amount, and one with a few words too
const AMOUNT: f32 = 292.0;
const AMOUNT_NAMED: f32 = 342.0;
/// How wide a notification is
pub const NOTE: f32 = 432.0;
const SENDER: f32 = 170.0;
/// How many lines of words a notification shows once it is open
const LINES: u32 = 6;
/// Its buttons
const BUTTON: f32 = 30.0;

/// The colour of a symbol
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ink {
    Text,
    Quiet,
    Accent,
    Danger,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Amount {
    /// In percent
    Part(u32),
    /// The step, and how many there are
    Step(u32, u32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Pop {
    pub icon: Icon,
    pub ink: Ink,
    pub amount: Option<Amount>,
    pub words: String,
    /// What can be done about it, as a button says it
    pub offer: Option<String>,
}

impl Pop {
    pub fn words(icon: Icon, ink: Ink, words: impl Into<String>) -> Self {
        Self {
            icon,
            ink,
            amount: None,
            words: words.into(),
            offer: None,
        }
    }

    /// The words say what it is about, such as the headphones. There may be none.
    pub fn amount(icon: Icon, amount: Amount, words: impl Into<String>) -> Self {
        Self {
            amount: Some(amount),
            ..Self::words(icon, Ink::Text, words)
        }
    }
}

/// A notification that takes the place of the clock
pub struct Banner<'a> {
    pub picture: Option<&'a Picture>,
    pub title: &'a str,
    pub words: &'a str,
    /// When it came, for when it is open
    pub about: &'a str,
    /// How many others came with it
    pub more: usize,
}

impl Colors {
    /// The same, but only this much of everything that is written or drawn shows
    pub fn faded(self, shows: f32) -> Self {
        let fade = |color: Color| color.scale_alpha(shows);
        Self {
            text: fade(self.text),
            quiet: fade(self.quiet),
            accent: fade(self.accent),
            danger: fade(self.danger),
            dots: fade(self.dots),
            line: fade(self.line),
            hover: fade(self.hover),
            ..self
        }
    }

    fn ink_of(self, ink: Ink) -> Color {
        match ink {
            Ink::Text => self.text,
            Ink::Quiet => self.quiet,
            Ink::Accent => self.accent,
            Ink::Danger => self.danger,
        }
    }

    fn firm<'a, M: 'a>(self, words: String, size: f32, ink: Color) -> Element<'a, M> {
        text(words)
            .size(size)
            .font(self.strong())
            .color(ink)
            .wrapping(text::Wrapping::None)
            .into()
    }

    /// How wide a line is
    pub fn pop_width(self, pop: &Pop) -> f32 {
        match pop.amount {
            Some(_) if pop.words.is_empty() => AMOUNT,
            // The name of a step is as short as a number
            Some(Amount::Step(..)) => AMOUNT,
            Some(_) => AMOUNT_NAMED,
            None => {
                let words = SYMBOL + GAP + self.width(&pop.words, WORDS) + 2.0;
                let offer = pop.offer.as_deref().map_or(0.0, |offer| {
                    2.0 * GAP + self.width_in(offer, WORDS, self.strong()) + 2.0
                });
                2.0 * END + words + offer
            }
        }
    }

    /// `part` is how far the line is, which may be on its way.
    pub fn pop<'a, M: Clone + 'a>(self, pop: &Pop, part: f32, take: M) -> Element<'a, M> {
        let line = row![self.sized(pop.icon, self.ink_of(pop.ink), SYMBOL)]
            .spacing(GAP)
            .align_y(Alignment::Center)
            .height(HEIGHT);
        let line = match pop.amount {
            Some(Amount::Part(percent)) => {
                let field = Field {
                    bar: self.accent,
                    empty: self.dots,
                    dots: Dots::Line(part),
                    shown: 1.0,
                };
                let words = (!pop.words.is_empty()).then(|| {
                    let words = self.fit(&pop.words, WORDS, 130.0);
                    self.words(words, WORDS, self.quiet)
                });
                let number = self.firm(percent.to_string(), WORDS, self.text);
                line.push(Element::from(field))
                    .push(words)
                    .push(container(number).align_right(NUMBER))
            }
            Some(Amount::Step(step, steps)) => {
                let marks = (0..steps).map(|at| self.mark(at < step, Length::Fill, 5.0));
                line.push(row(marks).spacing(5).width(Length::Fill))
                    .push(self.firm(pop.words.clone(), WORDS, self.text))
            }
            None => line.push(self.words(pop.words.clone(), WORDS, self.text)),
        };
        let offer = pop.offer.as_deref().map(|offer| {
            let words = container(self.firm(offer.to_owned(), WORDS, self.accent))
                .center_y(HEIGHT - 8.0)
                .padding([0.0, GAP]);
            Press::new(words, take)
                .back(HEIGHT / 2.0 - 4.0, Color::TRANSPARENT)
                .lit(self.hover)
        });
        let line = match offer {
            Some(offer) => row![line, space().width(Length::Fill), offer]
                .align_y(Alignment::Center)
                .padding(iced::padding::left(END)),
            None => line.padding([0.0, END]),
        };
        line.width(self.pop_width(pop)).into()
    }

    /// The line of a notification. Its words make way for when it came as it opens.
    pub fn banner<'a, M: 'a>(self, banner: &Banner<'_>, open: f32) -> Element<'a, M> {
        let title = self.fit_in(banner.title, WORDS, SENDER, self.strong());
        let title_width = self.width_in(&title, WORDS, self.strong());
        let more = (banner.more > 0).then(|| format!("+{}", banner.more));
        let more_width = more
            .as_ref()
            .map_or(0.0, |more| 10.0 + self.width(more, WORDS) + 4.0);
        let start = PICTURE_END + PICTURE + 10.0;
        let room = NOTE - start - title_width - 10.0 - more_width - END - 4.0;
        let fades = self.faded((1.0 - 2.5 * open).clamp(0.0, 1.0));
        let comes = self.faded((2.5 * open - 1.5).clamp(0.0, 1.0));
        let words = self.fit(banner.words, WORDS, room);
        let about = self.fit(banner.about, TINY, room);
        let more = more.map(|more| self.firm(more, WORDS, self.accent));
        let rest = stack![
            container(self.words(words, WORDS, fades.quiet)).width(Length::Fill),
            container(self.words(about, TINY, comes.quiet)).align_right(Length::Fill),
        ];
        row![
            self.sign_of(banner.picture, PICTURE),
            self.firm(title, WORDS, self.text),
            rest
        ]
        .push(more)
        .spacing(10)
        .align_y(Alignment::Center)
        .width(NOTE)
        .height(HEIGHT)
        .padding(iced::padding::left(PICTURE_END).right(END))
        .into()
    }

    /// The picture of an app, or a bell if it has none
    fn sign_of<'a, M: 'a>(self, picture: Option<&Picture>, size: f32) -> Element<'a, M> {
        match picture {
            Some(picture) => shown_part(picture, size, self.text.a),
            None => container(self.sized(Icon::Bell, self.quiet, SYMBOL))
                .center(size)
                .into(),
        }
    }

    /// What is below the line of a notification that is open: all its words, and what can be done. The
    /// first of that stands out.
    pub fn banner_menu<'a, M: Clone + 'a>(
        self,
        words: &str,
        actions: Vec<(String, M)>,
        (above, below): (f32, f32),
    ) -> Element<'a, M> {
        const START: f32 = 4.0 + PICTURE_END + PICTURE + 10.0;
        const SIDE: f32 = 14.0;
        let room = NOTE + 8.0 - START - SIDE;
        let words = (!words.is_empty()).then(|| {
            text(self.fit_lines(words, (BODY, LINE), room, LINES))
                .size(BODY)
                .line_height(text::LineHeight::Absolute(LINE.into()))
                .font(self.font)
                .color(self.quiet)
        });
        let count = actions.len();
        let most = (room - 8.0 * count.saturating_sub(1) as f32) / count.max(1) as f32 - 28.0;
        let buttons = actions.into_iter().enumerate().map(|(index, (name, act))| {
            let (back, lit, ink) = if index == 0 {
                (self.accent, self.accent.scale_alpha(0.88), self.surface)
            } else {
                (self.off, self.line, self.text)
            };
            let name = self.fit_in(&name, WORDS, most, self.strong());
            let name = container(self.firm(name, WORDS, ink))
                .center_y(BUTTON)
                .padding([0, 14]);
            Element::from(Press::new(name, act).back(BUTTON / 2.0, back).lit(lit))
        });
        let buttons = row(buttons).spacing(8);
        container(column![].push(words).push(buttons).spacing(11))
            .padding(
                iced::padding::left(START)
                    .right(SIDE)
                    .top(above)
                    .bottom(below),
            )
            .width(Length::Fill)
            .into()
    }
}
