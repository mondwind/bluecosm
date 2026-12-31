//! A month, and what is planned on the day that is chosen: what is to do, and what happens in the
//! calendars.

use bluecosm_ui::widgets::hub::SetupExt as _;
use std::{
    collections::{HashMap, HashSet},
    time::SystemTime,
};

use crate::widgets::flow;
use crate::widgets::spotlight::Spotlight;
use bluecosm_core::locale::calendars::{self, Calendar, Happening};
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::widgets::hub::{HubSize, Tab};
use bluecosm_ui::widgets::press::Press;
use iced::{
    Alignment, Color, Element, Length, Point, Rectangle, Size, Task, Theme, border,
    widget::{column, container, row, space, stack, text},
};
use jiff::{SignedDuration, Timestamp, ToSpan as _, civil::Date};

use super::{BODY, Message, SMALL, round_button, strong, word_button};
use crate::Bar;

/// The most that a day is high
const DAY: f32 = 24.0;
/// Between two days, and the height of the title and of the names of the days
const APART: f32 = 2.0;
const TITLE: f32 = 26.0;
const NAMES: f32 = 18.0;
/// The bar and the time or the day in front of a plan
const MARK: f32 = 17.0;
const WHEN: f32 = 66.0;
/// How long a calendar from the web is good for, in minutes
const FRESH: i64 = 30;
/// Around the bar in front of a plan
const BAR: f32 = 3.0;

/// The calendars, and what happens in them
#[derive(Default)]
pub struct Dates {
    calendars: Vec<Calendar>,
    /// When the list was as it is here
    changed: Option<SystemTime>,
    /// Whether they were looked at since the hub opened
    is_seen: bool,
    /// By the address, with the time of the answer
    known: HashMap<String, (Timestamp, Vec<Happening>)>,
    asked: HashSet<String>,
    /// The days with something on them
    busy: HashSet<Date>,
}

impl Dates {
    pub fn closed(&mut self) {
        self.is_seen = false;
    }

    fn all(&self) -> impl Iterator<Item = &Happening> {
        self.known.values().flat_map(|(_, all)| all)
    }

    fn count(&mut self) {
        let mut busy = HashSet::new();
        for happening in self.all() {
            let days = happening.start.date().series(1.day());
            busy.extend(days.take_while(|day| *day <= happening.last_day()));
        }
        self.busy = busy;
    }
}

/// Something on a day
struct Plan<'a> {
    words: &'a str,
    /// The day, and the time to put it in order
    at: jiff::civil::DateTime,
    /// None if it is something to do
    happening: Option<&'a Happening>,
}

impl Bar {
    /// Reads the calendars, if somebody looks at them and what is known is old.
    pub fn look_at_calendars(&mut self) -> Task<crate::Message> {
        let dates = &mut self.hub.dates;
        if self.hub.at.is_none() || self.hub.tab != Tab::Calendar || dates.is_seen {
            return Task::none();
        }
        dates.is_seen = true;
        let changed = calendars::changed();
        if changed != dates.changed {
            dates.changed = changed;
            dates.calendars = calendars::read();
            let has = |address: &String| dates.calendars.iter().any(|it| it.address == *address);
            dates.known.retain(|address, _| has(address));
            dates.count();
        }
        let now = Timestamp::now();
        let is_fresh = |address: &str| {
            let known = dates.known.get(address);
            calendars::local(address).is_none()
                && known.is_some_and(|(at, _)| {
                    now.duration_since(*at) < SignedDuration::from_mins(FRESH)
                })
        };
        let old = dates.calendars.iter().map(|it| it.address.clone());
        let old: Vec<_> = old.filter(|address| !is_fresh(address)).collect();
        let old = old.into_iter();
        let tasks = old.filter(|address| dates.asked.insert(address.clone()));
        Task::batch(tasks.map(|address| {
            Task::perform(calendars::look(address.clone()), move |answer| {
                let answer = answer.map(|(_, all)| all);
                crate::Message::Hub(Message::Happenings(address.clone(), answer))
            })
        }))
    }

    pub fn take_happenings(&mut self, address: String, answer: Result<Vec<Happening>, String>) {
        let dates = &mut self.hub.dates;
        dates.asked.remove(&address);
        let Some(calendar) = dates.calendars.iter().find(|it| it.address == address) else {
            return;
        };
        match answer {
            Ok(all) => {
                dates.known.insert(address, (Timestamp::now(), all));
                dates.count();
            }
            // What was known stays
            Err(why) => eprintln!("The calendar {} can't be read: {why}", calendar.name),
        }
    }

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
        // How wide a day is, and the room beside the month
        let (day_width, beside) = match self.panel.hub.size {
            HubSize::Small => (28.0, 24.0),
            HubSize::Medium => (30.0, 28.0),
            HubSize::Large => (32.0, 36.0),
        };
        let room = self.panel.hub.room();
        let width = 7.0 * day_width + 6.0 * APART;

        let name = if first.year() == today.year() {
            self.formats.month(first)
        } else {
            self.formats.month_year(first)
        };
        let back_label = fl!("panel-today");
        let back = || word_button(kit, back_label, false, (24.0, 8.0), Message::Day(None));
        let turn = |icon, by| round_button(kit, icon, (TITLE, 15.0), Some(Message::Month(by)));
        let top = row![
            container(strong(kit, name, BODY))
                .padding(iced::padding::left(8))
                .width(Length::Fill)
        ]
        // Something is always there, so that the arrows stay the ones that they are
        .push(if chosen == today {
            space().into()
        } else {
            back()
        })
        .push(turn(Icon::ChevronLeft, -1))
        .push(turn(Icon::ChevronRight, 1))
        .height(TITLE)
        .align_y(Alignment::Center);

        let day_names = self.formats.short_weekdays(self.first_day);
        let names = day_names.into_iter().map(|name| {
            container(kit.words(name, 11.0, kit.quiet_color()))
                .center_x(day_width)
                .into()
        });
        let names = row(names)
            .spacing(APART)
            .height(NAMES)
            .align_y(Alignment::Center);

        let before = first.weekday().to_monday_zero_offset() as usize;
        let before = (before + 7 - self.first_day) % 7;
        let weeks = (before + first.days_in_month() as usize).div_ceil(7);
        // They take the same room however many the month has
        let all = room.height - TITLE - NAMES;
        let height = DAY.min(all / weeks as f32);
        let gap = (all - height * weeks as f32) / (weeks - 1).max(1) as f32;
        let start = first.checked_sub((before as i64).days()).unwrap_or(first);
        let day_at = |index: i64| start.checked_add(index.days()).ok();
        let grid = |is_lit| {
            let days = (0..weeks as i64).map(|week| {
                let days = (0..7).filter_map(|place| {
                    let day = day_at(week * 7 + place)?;
                    let is_outside = day.month() != first.month();
                    let look = (is_lit, day == today, is_outside);
                    Some(self.month_day(kit, day, look, Size::new(day_width, height)))
                });
                row(days).spacing(APART).into()
            });
            column(days).spacing(gap.max(0.0)).into()
        };
        let index = (chosen - start).get_days();
        let (week, place) = ((index / 7) as f32, (index % 7) as f32);
        let corner = Point::new(place * (day_width + APART), week * (height + gap.max(0.0)));
        let days = Spotlight {
            below: grid(false),
            above: grid(true),
            at: Rectangle::new(corner, Size::new(day_width, height)),
            radius: height / 2.0,
            color: kit.accent_color(),
            page: flow::key(first),
        };
        let days = self.hub.month_turn.slide(kit, days, self.now);
        let month = column![top, names, days].width(width);
        let plans = self.plans(kit, (chosen, today), room.width - width - beside);
        let plans = self.hub.day_turn.slide(kit, plans, self.now);
        row![month, plans].spacing(beside).into()
    }

    /// The day that is chosen, and the first one of the month that shows
    pub fn shown_day(&self) -> (Date, Date) {
        let today = self.time.date();
        let month = self.hub.month.unwrap_or(today.first_of_month());
        (month, self.hub.day.unwrap_or(today))
    }

    /// Lets the month and what is planned come in from the side where they are, if they are others than
    /// these.
    pub fn turn_from(&mut self, (month, day): (Date, Date)) {
        let (new_month, new_day) = self.shown_day();
        if new_month != month {
            self.hub.month_turn.go(new_month > month, self.now);
        }
        if new_day != day {
            self.hub.day_turn.go(new_day > day, self.now);
        }
    }

    /// A day as it looks usually, or in the light that is on the one that is chosen
    fn month_day<'a>(
        &self,
        kit: Colors,
        day: Date,
        (is_lit, is_today, is_outside): (bool, bool, bool),
        size: Size,
    ) -> Element<'a, Message> {
        let ink = if is_lit {
            kit.on_accent()
        } else if is_today {
            kit.accent_color()
        } else if is_outside {
            kit.dots_color().scale_alpha(0.7)
        } else {
            kit.text()
        };
        let font = if is_lit || is_today {
            kit.strong()
        } else {
            kit.font()
        };
        let number = text(day.day().to_string()).size(12.5).font(font).color(ink);
        let number = container(number).center(Length::Fill);
        let is_planned = self.hub.todo.all().iter();
        let is_planned = is_planned
            .filter(|it| !it.is_done)
            .any(|it| it.day() == Some(day))
            || self.hub.dates.busy.contains(&day);
        let dot = is_planned.then(|| {
            let color = if is_lit {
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
        let content = container(stack![number].push(dot));
        let content = content.width(size.width).height(size.height);
        if is_lit {
            return content.into();
        }
        Press::new(content, Message::Day((!is_today).then_some(day)))
            .back(size.height / 2.0, Color::TRANSPARENT)
            .lit(kit.hover_color())
            .into()
    }

    /// What is planned on the day that is chosen, and after it
    fn plans(&self, kit: Colors, (chosen, today): (Date, Date), room: f32) -> Element<'_, Message> {
        let open = self.hub.todo.all().iter().filter(|entry| !entry.is_done);
        let mut plans: Vec<_> = open
            .filter_map(|entry| {
                Some(Plan {
                    words: &entry.words,
                    // After all that has a time
                    at: entry.day()?.at(23, 59, 59, 0),
                    happening: None,
                })
            })
            .collect();
        let happenings = self.hub.dates.all();
        plans.extend(happenings.map(|happening| Plan {
            words: &happening.name,
            at: happening.start,
            happening: Some(happening),
        }));
        plans.sort_by_key(|plan| plan.at);

        let title = self.formats.day_of_week(chosen.at(0, 0, 0, 0));
        let title = kit.fit_in(&title, BODY, room, kit.strong());
        let title = container(strong(kit, title, BODY)).center_y(TITLE);
        let mut rows = column![];
        let is_on_day = |plan: &&Plan<'_>| match plan.happening {
            Some(happening) => happening.is_on(chosen),
            None => plan.at.date() == chosen,
        };
        let on_day: Vec<_> = plans.iter().filter(is_on_day).collect();
        for plan in &on_day {
            let mark = container(space().width(BAR).height(28)).style(move |_: &Theme| {
                container::Style::default()
                    .background(kit.accent_color())
                    .border(border::rounded(BAR / 2.0))
            });
            let when = plan.happening.map_or_else(
                || fl!("panel-hub-calendar-todo"),
                |it| self.when(it, chosen, today),
            );
            let words = column![
                kit.words(
                    kit.fit_in(plan.words, BODY, room - MARK, kit.font()),
                    BODY,
                    kit.text()
                ),
                kit.words(when, SMALL, kit.quiet_color()),
            ];
            let plan = row![mark, words]
                .spacing(MARK - BAR)
                .align_y(Alignment::Center);
            rows = rows.push(container(plan).center_y(38));
        }
        if on_day.is_empty() {
            let words = kit.words(fl!("panel-hub-calendar-nothing"), BODY, kit.quiet_color());
            rows = rows.push(container(words).center_y(32));
        }
        let later = plans.iter().filter(|plan| {
            let day = plan.at.date();
            day > chosen && day > today
        });
        // As many as there is room for, but at least one
        let count = 4_usize.saturating_sub(on_day.len()).clamp(1, 3);
        let later: Vec<_> = later.take(count).collect();
        if !later.is_empty() {
            let words = kit.words(
                fl!("panel-hub-calendar-coming-up"),
                SMALL,
                kit.quiet_color(),
            );
            rows = rows.push(container(words).center_y(28));
        }
        for plan in later {
            let day = plan.at.date();
            // The day lights up, since that is what a click goes to
            let when = text(self.day(day, today)).size(SMALL).font(kit.font());
            let words = kit.fit_in(plan.words, 12.5, room - WHEN, kit.font());
            let words = kit.words(words, 12.5, kit.text());
            let plan = row![container(when).width(WHEN), words].align_y(Alignment::Center);
            let go = container(plan).center_y(24).width(Length::Fill);
            let go =
                Press::new(go, Message::Day(Some(day))).ink(kit.quiet_color(), kit.accent_color());
            rows = rows.push(go);
        }
        column![title, kit.scroll(rows.width(Length::Fill))].into()
    }

    /// "10:00 to 10:30", or until which day it goes on
    fn when(&self, happening: &Happening, day: Date, today: Date) -> String {
        let (first, last) = (happening.start.date(), happening.last_day());
        let time = |time| self.formats.time(time, false);
        let (start, end) = (time(happening.start), time(happening.end));
        let last_name = if today.tomorrow().is_ok_and(|day| day == last) {
            fl!("panel-hub-tomorrow-inline")
        } else {
            self.day(last, today)
        };
        match (happening.is_all_day, last > day) {
            (true, true) => fl!("panel-hub-calendar-until", when = last_name.as_str()),
            (true, false) => fl!("panel-hub-calendar-all-day"),
            (false, true) if first == day => fl!(
                "panel-hub-calendar-range",
                start = start.as_str(),
                end = last_name.as_str()
            ),
            (false, true) => fl!("panel-hub-calendar-until", when = last_name.as_str()),
            (false, false) if first < day => fl!("panel-hub-calendar-until", when = end.as_str()),
            (false, false) if happening.start == happening.end => start,
            (false, false) => fl!(
                "panel-hub-calendar-range",
                start = start.as_str(),
                end = end.as_str()
            ),
        }
    }
}
