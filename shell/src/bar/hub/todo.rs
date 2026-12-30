//! The to-do list.

use bluecosm_shell::{
    kit::{Colors, Icon},
    todo::Entry,
};
use iced::{
    Alignment, Element, Length, Theme, border,
    widget::{button, column, container, rich_text, row, space, span, text},
};
use jiff::{ToSpan as _, civil::Date};

use super::{BODY, FIELD, Message, word_button};
use crate::Bar;

const ROW: f32 = 32.0;
const TICK: f32 = 18.0;
const SPACING: f32 = 12.0;
/// Beside the words of an entry: what is in front of them, and the day
const BESIDE: f32 = 144.0;
const BUTTON: (f32, f32) = (24.0, 8.0);

impl Bar {
    pub fn todo(&self, kit: Colors) -> Element<'_, Message> {
        let todo = &self.hub.todo;
        let done = todo.done();
        let clear = if todo.can_undo() {
            Some("Put back".to_owned())
        } else {
            (done > 0).then(|| format!("Clear {done} done"))
        };
        let clear = clear.map(|words| word_button(kit, words, false, BUTTON, Message::ClearDone));
        let field = kit
            .input("Add something", &self.hub.words)
            .id(FIELD)
            .on_input(Message::Type)
            .on_submit(Message::Add)
            .padding([9, 0]);
        let plus = kit.sized(Icon::Plus, kit.accent_color(), 16.0);
        let top = row![container(plus).center_x(TICK), field]
            .push(clear)
            .spacing(SPACING)
            .height(36)
            .align_y(Alignment::Center);
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(kit.line_color()));
        let line = container(line).padding(iced::padding::left(TICK + SPACING).bottom(5));

        let today = self.time.date();
        let entries = todo.all().iter().enumerate();
        let entries = entries.map(|(index, entry)| self.entry(kit, index, entry, today));
        column![top, line, kit.scroll(column(entries))].into()
    }

    fn entry<'a>(
        &self,
        kit: Colors,
        index: usize,
        entry: &Entry,
        today: Date,
    ) -> Element<'a, Message> {
        let is_done = entry.is_done;
        let tick = container(is_done.then(|| kit.sized(Icon::Check, kit.on_accent(), 12.0)))
            .center(TICK)
            .style(move |_: &Theme| {
                let (fill, line) = if is_done {
                    (Some(kit.accent_color().into()), kit.accent_color())
                } else {
                    (None, kit.dots_color())
                };
                container::Style {
                    background: fill,
                    border: border::rounded(TICK / 2.0).color(line).width(1.5),
                    ..container::Style::default()
                }
            });
        let room = self.panel.hub.room().width - BESIDE;
        let words = kit.fit_in(&entry.words, BODY, room, kit.font());
        let ink = if is_done {
            kit.quiet_color()
        } else {
            kit.text()
        };
        let words = span(words).color(ink).strikethrough(is_done);
        let words: text::Rich<'_, (), Message> = rich_text![words]
            .size(BODY)
            .font(kit.font())
            .wrapping(text::Wrapping::None);
        let content = row![tick, words]
            .spacing(SPACING)
            .align_y(Alignment::Center);
        let press = button(container(content).center_y(Length::Fill))
            .on_press(Message::Tick(index))
            .padding(0)
            .width(Length::Fill)
            .height(ROW)
            .style(move |_: &Theme, status| button::Style {
                background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                    .then(|| kit.hover_color().into()),
                border: border::rounded(12),
                ..button::Style::default()
            });
        let day = entry
            .day()
            .map_or("When?".to_owned(), |day| self.day(day, today));
        let day = word_button(kit, day, false, BUTTON, Message::TurnDay(index));
        row![press, day].align_y(Alignment::Center).into()
    }

    /// "Today", or "Mon 28"
    pub fn day(&self, day: Date, today: Date) -> String {
        let near = |days: i64| today.checked_add(days.days()).ok() == Some(day);
        if day == today {
            "Today".to_owned()
        } else if near(1) {
            "Tomorrow".to_owned()
        } else if near(-1) {
            "Yesterday".to_owned()
        } else {
            let weekday = self.formats.short_weekday(day.at(0, 0, 0, 0));
            format!("{weekday} {}", day.day())
        }
    }
}
