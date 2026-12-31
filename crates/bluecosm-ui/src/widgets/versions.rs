//! The controls of the Updates & storage page: how things stand, with what to do about it.

use iced::{
    Alignment, Element, Length,
    widget::{column, container, row, text},
};

use crate::kit::Colors;
use crate::widgets::dots::Progress;
use crate::widgets::page::{EDGE, MEDIUM, SMALL, START, TEXT};
use bluecosm_core::attempt::Line;

/// How things stand, in words
pub struct Standing<'a, M> {
    pub title: String,
    pub words: String,
    /// How far it has come, while something is under way
    pub line: Option<Line>,
    pub buttons: Vec<Element<'a, M>>,
}

impl Colors {
    /// The first thing on a page: how things stand, and the buttons for that
    pub fn standing<'a, M: 'a>(self, standing: Standing<'a, M>) -> Element<'a, M> {
        let title = text(standing.title)
            .size(16)
            .font(self.strong())
            .color(self.text);
        let words = (!standing.words.is_empty()).then(|| self.explain(standing.words));
        let line = standing
            .line
            .map(|line| container(self.progress(line)).padding(iced::padding::top(8).bottom(4)));
        let buttons = (!standing.buttons.is_empty())
            .then(|| container(row(standing.buttons).spacing(8)).padding(iced::padding::top(8)));
        let content = column![title].push(words).push(line).push(buttons);
        container(content.spacing(4))
            .padding(iced::padding::top(4).right(EDGE).bottom(10).left(START))
            .width(Length::Fill)
            .into()
    }

    pub fn progress<'a, M: 'a>(self, line: Line) -> Element<'a, M> {
        Progress {
            line,
            full: self.accent,
            empty: self.off,
            high: None,
        }
        .into()
    }

    /// Something with a note under its name, and something at the end that isn't part of the row
    pub fn noted<'a, M: 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        note: impl text::IntoFragment<'a>,
        end: impl Into<Element<'a, M>>,
    ) -> Element<'a, M> {
        let name = text(name).size(TEXT).font(self.font).color(self.text);
        let note = text(note).size(SMALL).font(self.font).color(self.quiet);
        let words = column![name, note].spacing(2).width(Length::Fill);
        let content = row![words, end.into()]
            .spacing(16)
            .align_y(Alignment::Center);
        container(content)
            .padding(iced::padding::vertical(8).left(START).right(EDGE))
            .into()
    }

    /// How much of the disk is in use, as a line that can only be read
    pub fn disk<'a, M: 'a>(self, words: String, used: f32) -> Element<'a, M> {
        let line = Line {
            filled: used,
            shown: 1.0,
            failed: false,
        };
        let content = column![self.words(words, MEDIUM, self.quiet), self.progress(line)];
        container(content.spacing(10))
            .padding(iced::padding::vertical(8).left(START).right(EDGE))
            .into()
    }

    /// Words at the end of a row
    pub fn end_words<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        self.words(words, MEDIUM, self.quiet)
    }
}
