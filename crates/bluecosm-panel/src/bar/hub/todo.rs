//! The to-do list.

use bluecosm_ui::widgets::hub::SetupExt as _;
use std::collections::HashMap;

use crate::widgets::flow::{self, Flow};
use crate::widgets::ticked::Ticked;
use bluecosm_core::locale::todo::Entry;
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::widgets::live::Link;
use iced::{
    Alignment, Element, Length, Theme,
    widget::{column, container, row, space},
};
use jiff::{ToSpan as _, civil::Date};

use super::{BODY, FIELD, Message, wide_button, word_button};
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
            Some(fl!("panel-hub-put-back"))
        } else {
            (done > 0).then(|| {
                let shown = self.formats.number(done as i64, 0);
                fl!(
                    "panel-hub-todo-clear-done",
                    count = done,
                    shown = shown.as_str()
                )
            })
        };
        let clear = clear.map(|words| word_button(kit, words, false, BUTTON, Message::ClearDone));
        let placeholder = fl!("panel-hub-todo-placeholder");
        let field = kit
            .input(&placeholder, &self.hub.words)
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
        let mut seen = HashMap::new();
        let entries = entries.map(|(index, entry)| {
            // The same words can be there more than once
            let count = seen.entry(&entry.words).or_insert(0);
            *count += 1;
            let key = flow::key((&entry.words, *count));
            (key, self.entry(kit, index, entry, today))
        });
        let entries = Flow::column(kit.surface_color(), entries);
        column![top, line, kit.scroll_all(entries)].into()
    }

    fn entry<'a>(
        &self,
        kit: Colors,
        index: usize,
        entry: &Entry,
        today: Date,
    ) -> Element<'a, Message> {
        let room = self.panel.hub.room().width - BESIDE;
        let link = Link::default();
        let content = Ticked {
            kit,
            words: kit.fit_in(&entry.words, BODY, room, kit.font()),
            size: BODY,
            apart: SPACING,
            is_done: entry.is_done,
            link: link.clone(),
        };
        let press = wide_button(kit, content, (ROW, 0.0), Message::Tick(index)).with(link);
        let day = entry
            .day()
            .map_or_else(|| fl!("panel-hub-todo-when"), |day| self.day(day, today));
        let day = word_button(kit, day, false, BUTTON, Message::TurnDay(index));
        row![Element::from(press), day]
            .align_y(Alignment::Center)
            .into()
    }

    /// "Today", or "Mon 28"
    pub fn day(&self, day: Date, today: Date) -> String {
        let near = |days: i64| today.checked_add(days.days()).ok() == Some(day);
        if day == today {
            fl!("panel-today")
        } else if near(1) {
            fl!("panel-tomorrow")
        } else if near(-1) {
            fl!("panel-yesterday")
        } else {
            let weekday = self.formats.short_weekday(day.at(0, 0, 0, 0));
            format!("{weekday} {}", day.day())
        }
    }
}
