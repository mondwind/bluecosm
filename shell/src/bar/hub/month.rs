//! A month, and what is planned on the day that is chosen.

use bluecosm_shell::kit::{Colors, Icon};
use iced::{
    Alignment, Element, Length, Theme, border,
    widget::{button, column, container, row, space, stack, text},
};
use jiff::{ToSpan as _, civil::Date};

use super::{BODY, Message, SMALL, round_button, strong, word_button};
use crate::{Bar, menus::DAYS};

const DAY: iced::Size = iced::Size::new(32.0, 24.0);
/// All weeks together, however many the month has
const WEEKS: f32 = 124.0;
/// How long the plans may be before they are cut off
const PLAN: f32 = 270.0;

impl Bar {
    pub fn turn_month(&mut self, by: i32) {
        let today = self.time.date();
        let month = self.hub.month.unwrap_or(today.first_of_month());
        let month = month.checked_add(by.months()).unwrap_or(month);
        let is_now = month == today.first_of_month();
        self.hub.month = (!is_now).then_some(month);
        self.hub.day = (!is_now).then_some(month);
    }

    pub fn month(&self, kit: Colors) -> Element<'_, Message> {
        let today = self.time.date();
        let chosen = self.hub.day.unwrap_or(today);
        let first = self.hub.month.unwrap_or(today.first_of_month());

        let name = if first.year() == today.year() {
            first.strftime("%B").to_string()
        } else {
            first.strftime("%B %Y").to_string()
        };
        let back = || word_button(kit, "Today", false, (24.0, 8.0), Message::Day(None));
        let turn = |icon, by| round_button(kit, icon, (28.0, 15.0), Some(Message::Month(by)));
        let top = row![
            container(strong(kit, name, BODY))
                .padding(iced::padding::left(8))
                .width(Length::Fill)
        ]
        .push((chosen != today).then(back))
        .push(turn(Icon::ChevronLeft, -1))
        .push(turn(Icon::ChevronRight, 1))
        .height(28)
        .align_y(Alignment::Center);

        let names = (0..7).map(|index| {
            let name = DAYS[(self.first_day + index) % 7];
            container(kit.words(name, 11.0, kit.quiet_color()))
                .center_x(DAY.width)
                .into()
        });
        let names = row(names).spacing(2).height(20).align_y(Alignment::Center);

        let before = first.weekday().to_monday_zero_offset() as usize;
        let before = (before + 7 - self.first_day) % 7;
        let weeks = (before + first.days_in_month() as usize).div_ceil(7);
        let height = DAY.height.min(WEEKS / weeks as f32);
        let gap = (WEEKS - height * weeks as f32) / (weeks - 1).max(1) as f32;
        let start = first.checked_sub((before as i64).days()).unwrap_or(first);
        let days = (0..weeks).map(|week| {
            let days = (0..7).filter_map(|place| {
                let away = (week * 7 + place) as i64;
                let day = start.checked_add(away.days()).ok()?;
                let is_outside = day.month() != first.month();
                Some(self.month_day(kit, day, (today, chosen), (is_outside, height)))
            });
            row(days).spacing(2).into()
        });
        let month = column![top, names, column(days).spacing(gap.max(0.0))].width(236);
        row![month, self.plans(kit, chosen, today)]
            .spacing(36)
            .into()
    }

    fn month_day<'a>(
        &self,
        kit: Colors,
        day: Date,
        (today, chosen): (Date, Date),
        (is_outside, height): (bool, f32),
    ) -> Element<'a, Message> {
        let is_chosen = day == chosen;
        let ink = if is_chosen {
            kit.on_accent()
        } else if day == today {
            kit.accent_color()
        } else if is_outside {
            kit.dots_color().scale_alpha(0.7)
        } else {
            kit.text()
        };
        let font = if is_chosen || day == today {
            kit.strong()
        } else {
            kit.font()
        };
        let number = text(day.day().to_string()).size(12.5).font(font).color(ink);
        let number = container(number).center(Length::Fill);
        let is_planned = self.hub.todo.all().iter();
        let is_planned = is_planned
            .filter(|it| !it.is_done)
            .any(|it| it.day() == Some(day));
        let dot = is_planned.then(|| {
            let color = if is_chosen {
                kit.on_accent()
            } else {
                kit.dots_color()
            };
            let dot = container(space().width(3).height(3)).style(move |_: &Theme| {
                container::Style::default()
                    .background(color)
                    .border(border::rounded(1.5))
            });
            container(dot)
                .center_x(Length::Fill)
                .align_bottom(Length::Fill)
                .padding(iced::padding::bottom(1))
        });
        button(stack![number].push(dot))
            .on_press(Message::Day(Some(day).filter(|day| *day != today)))
            .padding(0)
            .width(DAY.width)
            .height(height)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    _ if is_chosen => Some(kit.accent_color().into()),
                    button::Status::Hovered | button::Status::Pressed => {
                        Some(kit.hover_color().into())
                    }
                    _ => None,
                },
                border: border::rounded(height / 2.0),
                ..button::Style::default()
            })
            .into()
    }

    /// What is to do on the day that is chosen, and after it
    fn plans(&self, kit: Colors, chosen: Date, today: Date) -> Element<'_, Message> {
        let open = self.hub.todo.all().iter().filter(|entry| !entry.is_done);
        let mut planned: Vec<_> = open.filter_map(|it| Some((it.day()?, &it.words))).collect();
        planned.sort_by_key(|(day, _)| *day);
        let short = |words: &str| kit.fit_in(words, BODY, PLAN, kit.font());

        let title = self.formats.day_of_week(chosen.at(0, 0, 0, 0));
        let title = container(strong(kit, title, BODY)).center_y(28);
        let mut rows = column![title];
        let on_day: Vec<_> = planned.iter().filter(|(day, _)| *day == chosen).collect();
        for (_, words) in on_day.iter().take(3) {
            let mark = container(space().width(3).height(16)).style(move |_: &Theme| {
                container::Style::default()
                    .background(kit.accent_color())
                    .border(border::rounded(2))
            });
            let words = kit.words(short(words), BODY, kit.text());
            let plan = row![mark, words].spacing(14).align_y(Alignment::Center);
            rows = rows.push(container(plan).center_y(26));
        }
        if on_day.is_empty() {
            let words = kit.words("Nothing to do", BODY, kit.quiet_color());
            rows = rows.push(container(words).center_y(32));
        }
        let later = planned
            .iter()
            .filter(|(day, _)| *day > chosen && *day > today);
        let later: Vec<_> = later.take(if on_day.len() > 1 { 2 } else { 3 }).collect();
        if !later.is_empty() {
            let words = kit.words("Coming up", SMALL, kit.quiet_color());
            rows = rows.push(container(words).center_y(28));
        }
        for (day, words) in later {
            let when = kit.words(self.day(*day, today), SMALL, kit.quiet_color());
            let words = kit.words(short(words), 12.5, kit.text());
            let plan = row![container(when).width(66), words].align_y(Alignment::Center);
            let go = button(container(plan).center_y(Length::Fill))
                .on_press(Message::Day(Some(*day)))
                .padding(0)
                .height(24)
                .style(|_: &Theme, _| button::Style::default());
            rows = rows.push(go);
        }
        rows.into()
    }
}
