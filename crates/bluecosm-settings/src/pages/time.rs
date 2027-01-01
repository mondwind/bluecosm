//! The Time & language page: the clock and its time zone, other places, languages and the region.

use std::time::{Duration, Instant};

use bluecosm_core::locale::clock::{self, Clock};
use bluecosm_core::locale::place;
use bluecosm_core::locale::region::{self, Formats, Languages};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::almanac::{Elsewhere, Entry, LIST, LanguageRow, LongList, Month};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::page::Group;
use iced::{
    Element, Subscription, Task,
    widget::operation::{self, RelativeOffset},
};
use jiff::{Timestamp, ToSpan as _, ZonedDateTime, civil::DateTime, tz::TimeZone};

use crate::{Page, SearchItem};

const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "Set date and time automatically",
        localized: || crate::fl!("settings-time-auto"),
    },
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "Time zone",
        localized: || crate::fl!("settings-time-zone"),
    },
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "Automatic time zone",
        localized: || crate::fl!("settings-time-auto-zone"),
    },
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "Time in other places",
        localized: || crate::fl!("settings-time-other-places"),
    },
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "24-hour time",
        localized: || crate::fl!("settings-time-24h"),
    },
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "First day of week",
        localized: || crate::fl!("settings-time-first-day"),
    },
    SearchItem {
        page: Page::Time(Tab::Date),
        en_name: "Date & time applet settings",
        localized: || crate::fl!("settings-time-applet"),
    },
    SearchItem {
        page: Page::Time(Tab::Region),
        en_name: "Preferred languages",
        localized: || crate::fl!("settings-time-languages"),
    },
    SearchItem {
        page: Page::Time(Tab::Region),
        en_name: "Region and formats",
        localized: || crate::fl!("settings-time-region-formats"),
    },
];
const PILL: Duration = Duration::from_secs(7);
/// How long the clock waits for more changes before it moves
const REST: Duration = Duration::from_millis(900);
const SEARCH: &str = "time-search";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Tab {
    Date,
    Region,
}

#[derive(Debug, Clone)]
pub enum Message {
    Clock(Clock),
    /// A second went by
    Tick,
    Zones(Vec<String>),
    Languages(Languages),
    Toggle(List),
    Search(String),
    Scrolled(f32),

    SetAutomatic,
    /// Whether the system did what it was asked
    Done(Result<(), String>),
    /// Months to go forward
    Turn(i32),
    Day(i8),
    Hour(u32),
    Minute(u32),
    /// Nothing changed for a while since this change
    Rested(u64),
    Moved(bool),

    ByPlace,
    Located(Result<(), String>),
    Zone(String),
    AddPlace(String),
    RemovePlace(String),

    Hours,
    FirstDay(usize),
    ShowDate,
    ShowWeekday,
    ShowSeconds,

    AddLanguage(String),
    MoveLanguage(usize, usize),
    RemoveLanguage(usize),
    Region(String),
    AskToLeave(bool),
    Leave,

    Undo,
    Dismiss,
    /// The pill has been there long enough, unless another one came
    Late(u64),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Time(message)
    }
}

/// What slides open under a row
#[derive(Debug, Clone, PartialEq)]
pub enum List {
    Calendar,
    Zone,
    Place,
    Applet,
    Language(String),
    NewLanguage,
    Region,
}

/// How something was before a change
enum Before {
    Places(Vec<String>),
    Languages(Vec<String>),
    /// 24 hours or not, and the first day
    Habits(bool, usize),
}

pub struct State {
    tab: Option<Tab>,
    clock: Clock,
    zones: Vec<String>,
    languages: Languages,
    formats: Formats,
    first_day: usize,
    seconds: bool,
    weekday: bool,
    date: bool,
    places: Vec<String>,

    by_place: bool,
    looks: Option<iced::task::Handle>,

    /// How many seconds the clock will move, and which change asked for that last
    moves: i64,
    changes: u64,
    /// How many months after the current one the calendar shows
    month: i32,
    by_hand: Motion,

    open: Shown<List>,
    query: String,
    scrolled: f32,
    is_asking: bool,
    asks: Motion,

    note: String,
    before: Option<Before>,
    notes: u64,
    pill: Motion,
}

fn gauge(on: bool) -> f32 {
    f32::from(u8::from(on))
}

fn report<T, E: std::fmt::Display>(result: Result<T, E>) -> Option<T> {
    result
        .inspect_err(|why| eprintln!("The change to the time or language didn't work: {why}"))
        .ok()
}

/// Asks the system for something, and says this if it doesn't do it
fn ask(
    asked: impl Future<Output = Result<(), impl std::fmt::Display>> + Send + 'static,
    failed: String,
) -> Task<Message> {
    let done = async move { report(asked.await).ok_or(failed) };
    Task::perform(done, Message::Done)
}

impl State {
    pub fn new() -> Self {
        let mut state = Self {
            tab: None,
            clock: Clock::default(),
            zones: Vec::new(),
            languages: Languages::default(),
            formats: Formats::of("en_US", None),
            first_day: 0,
            seconds: false,
            weekday: false,
            date: true,
            places: Vec::new(),
            by_place: false,
            looks: None,
            moves: 0,
            changes: 0,
            month: 0,
            by_hand: Motion::new(0.0, 260),
            open: Shown::new(260),
            query: String::new(),
            scrolled: 0.0,
            is_asking: false,
            asks: Motion::new(0.0, 260),
            note: String::new(),
            before: None,
            notes: 0,
            pill: Motion::new(0.0, 220),
        };
        state.read();
        state
    }

    fn read(&mut self) {
        self.formats = Formats::of(&self.languages.region, clock::has_24_hours());
        let usual = || self.formats.usual_first_day();
        self.first_day = clock::first_day().unwrap_or_else(usual);
        self.seconds = clock::SECONDS.read();
        self.weekday = clock::WEEKDAY.read();
        self.date = clock::DATE.read();
        self.by_place = clock::BY_PLACE.read();
        self.places = clock::places();
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let tab = match page {
            Page::Time(tab) => Some(tab),
            _ => None,
        };
        let was = std::mem::replace(&mut self.tab, tab);
        if tab == was {
            return Task::none();
        }
        self.reset(now);
        if tab.is_none() || was.is_some() {
            return Task::none();
        }
        self.pill.jump(0.0);
        self.read();
        Task::batch([
            Task::perform(clock::zones(), Message::Zones),
            Task::perform(Languages::read(), Message::Languages),
        ])
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.leave(false, now);
        self.pill.go(0.0, now);
    }

    pub fn refresh(&mut self) {
        if self.tab.is_some() {
            self.read();
        }
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if self.tab.is_none() {
            return Subscription::none();
        }
        Subscription::batch([
            Subscription::run(clock::watch).map(Message::Clock),
            Subscription::run_with(true, clock::ticks).map(|()| Message::Tick),
        ])
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let mut motions = [&self.by_hand, &self.asks, &self.pill].into_iter();
        self.tab.is_some()
            && (motions.any(|motion| motion.is_moving(now)) || self.open.is_moving(now))
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        (self.open.current().is_some() && self.open.is_moving(now))
            || (self.is_asking && self.asks.is_moving(now))
    }

    pub fn settings() -> impl Iterator<Item = &'static SearchItem> {
        SETTINGS.iter()
    }

    // What there is

    /// The time as the page shows it, which is ahead of the clock while somebody sets it
    fn now(&self) -> ZonedDateTime {
        let zone = TimeZone::get(&self.clock.zone).unwrap_or_else(|_| TimeZone::system());
        let now = Timestamp::now();
        let now = now.checked_add(self.moves.seconds()).unwrap_or(now);
        now.to_zoned_datetime(zone)
    }

    /// Whether the name of something is what somebody looks for
    fn is_wanted(&self, name: &str) -> bool {
        let query = self.query.trim().to_lowercase();
        // Time zones are written with lines in their names
        let name = name.to_lowercase();
        name.contains(&query) || name.replace('_', " ").contains(&query)
    }

    fn is_by_hand(&self) -> bool {
        !self.clock.is_automatic && !self.clock.zone.is_empty()
    }

    fn tell(&mut self, note: String, before: Option<Before>, now: Instant) -> Task<Message> {
        self.note = note;
        self.before = before;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(notes))
    }

    fn leave(&mut self, asks: bool, now: Instant) {
        self.is_asking = asks;
        self.asks.go(gauge(asks), now);
    }

    /// Moves the clock on the page to another time today or on another day
    fn set_clock(&mut self, wanted: Option<DateTime>) -> Task<Message> {
        let now = self.now();
        let Some(more) = wanted.and_then(|wanted| clock::seconds_until(wanted, &now)) else {
            return Task::none();
        };
        self.moves += more;
        self.changes += 1;
        let changes = self.changes;
        Task::perform(tokio::time::sleep(REST), move |()| Message::Rested(changes))
    }

    fn set_languages(&mut self, codes: Vec<String>) -> Task<Message> {
        self.languages.chosen.clone_from(&codes);
        let region = self.languages.region.clone();
        ask(
            region::set_languages(codes, region),
            crate::fl!("settings-time-err-languages"),
        )
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            // The window goes there
            Message::Tick => {}
            Message::Clock(clock) => {
                let is_first = self.clock.zone.is_empty();
                self.clock = clock;
                let by_hand = gauge(self.is_by_hand());
                if is_first {
                    self.by_hand.jump(by_hand);
                } else {
                    self.by_hand.go(by_hand, now);
                }
            }
            Message::Zones(zones) => self.zones = zones,
            Message::Languages(languages) => {
                self.languages = languages;
                self.read();
            }
            Message::Toggle(list) => {
                let opens = self.open.current() != Some(&list);
                let searches = !matches!(list, List::Applet | List::Calendar | List::Language(_));
                self.query.clear();
                self.scrolled = 0.0;
                self.month = 0;
                self.leave(false, now);
                self.open.show(opens.then_some(list), now);
                if opens && searches {
                    return operation::focus(SEARCH);
                }
            }
            Message::Search(query) => {
                self.query = query;
                self.scrolled = 0.0;
                return operation::snap_to(LIST, RelativeOffset::START);
            }
            Message::Scrolled(to) => self.scrolled = to,

            Message::SetAutomatic => {
                let on = !self.clock.is_automatic;
                self.clock.is_automatic = on;
                self.moves = 0;
                self.open.show(None, now);
                self.by_hand.go(gauge(self.is_by_hand()), now);
                return ask(
                    clock::set_automatic(on),
                    crate::fl!("settings-time-err-clock-setting"),
                );
            }
            Message::Done(Ok(())) => {}
            Message::Done(Err(failed)) => {
                let tell = self.tell(failed, None, now);
                // The page showed the change already
                let clock = async {
                    let mut clocks = std::pin::pin!(clock::watch());
                    futures::StreamExt::next(&mut clocks).await
                };
                return Task::batch([
                    tell,
                    Task::future(clock).and_then(|clock| Task::done(Message::Clock(clock))),
                    Task::perform(Languages::read(), Message::Languages),
                ]);
            }
            Message::Turn(months) => self.month += months,
            Message::Day(day) => {
                let shown = self.shown_month();
                self.month = 0;
                let day = shown.with().day(day).build().ok();
                let time = self.now().datetime().time();
                return self.set_clock(day.map(|day| day.to_datetime(time)));
            }
            Message::Hour(hour) => {
                let time = self.now().datetime();
                return self.set_clock(time.with().hour(hour as i8).build().ok());
            }
            Message::Minute(minute) => {
                let time = self.now().datetime().with().minute(minute as i8).second(0);
                return self.set_clock(time.build().ok());
            }
            Message::Rested(changes) if changes == self.changes && self.moves != 0 => {
                let moves = self.moves;
                let moved = async move { report(clock::move_by(moves).await).is_some() };
                return Task::perform(moved, Message::Moved);
            }
            Message::Rested(_) => {}
            Message::Moved(is_done) => {
                self.moves = 0;
                if !is_done {
                    return self.tell(crate::fl!("settings-time-err-clock"), None, now);
                }
            }

            Message::ByPlace => {
                self.by_place = !self.by_place;
                self.open.show(None, now);
                report(clock::BY_PLACE.write(self.by_place));
                self.looks = None;
                if self.by_place {
                    let err_location = crate::fl!("settings-time-err-location");
                    let err_zone = crate::fl!("settings-time-err-zone");
                    let find = async move {
                        let zone = place::zone().await;
                        let zone = report(zone).ok_or(err_location)?;
                        let moved = place::move_to(&zone, true).await;
                        report(moved).ok_or(err_zone)
                    };
                    let (find, looks) = Task::perform(find, Message::Located).abortable();
                    self.looks = Some(looks.abort_on_drop());
                    return find;
                }
            }
            Message::Located(moved) => {
                self.looks = None;
                if let Err(why) = moved {
                    // It would say something that isn't true
                    self.by_place = false;
                    report(clock::BY_PLACE.write(false));
                    return self.tell(why, None, now);
                }
            }
            Message::Zone(zone) => {
                self.open.show(None, now);
                self.clock.zone.clone_from(&zone);
                let set = async move { clock::set_zone(&zone, true).await };
                return ask(set, crate::fl!("settings-time-err-zone"));
            }
            Message::AddPlace(zone) => {
                self.open.show(None, now);
                self.places.push(zone);
                report(clock::set_places(&self.places));
            }
            Message::RemovePlace(zone) => {
                let before = self.places.clone();
                self.places.retain(|place| *place != zone);
                report(clock::set_places(&self.places));
                let city = clock::city(&zone);
                let note = crate::fl!("settings-time-removed", name = city.as_str());
                return self.tell(note, Some(Before::Places(before)), now);
            }

            Message::Hours => {
                report(clock::set_24_hours(!self.formats.has_24_hours()));
                self.read();
            }
            Message::FirstDay(day) => {
                report(clock::set_first_day(day));
                self.read();
            }
            Message::ShowDate => {
                self.date = !self.date;
                report(clock::DATE.write(self.date));
            }
            Message::ShowWeekday => {
                self.weekday = !self.weekday;
                report(clock::WEEKDAY.write(self.weekday));
            }
            Message::ShowSeconds => {
                self.seconds = !self.seconds;
                report(clock::SECONDS.write(self.seconds));
            }

            Message::AddLanguage(code) => {
                self.open.show(None, now);
                let mut codes = self.languages.chosen.clone();
                codes.push(code);
                return self.set_languages(codes);
            }
            Message::MoveLanguage(from, to) => {
                self.open.show(None, now);
                let mut codes = self.languages.chosen.clone();
                let code = codes.remove(from);
                codes.insert(to, code);
                return self.set_languages(codes);
            }
            Message::RemoveLanguage(place) => {
                self.open.show(None, now);
                let before = self.languages.chosen.clone();
                let mut codes = before.clone();
                let code = codes.remove(place);
                let name = self.languages.find(&code);
                let note = crate::fl!(
                    "settings-time-removed",
                    name = name.map_or(code.as_str(), |found| found.name.as_str())
                );
                let tell = self.tell(note, Some(Before::Languages(before)), now);
                return Task::batch([tell, self.set_languages(codes)]);
            }
            Message::Region(code) => {
                self.open.show(None, now);
                let before = (self.formats.has_24_hours(), self.first_day);
                let usual = Formats::of(&code, None);
                let after = (usual.has_24_hours(), usual.usual_first_day());
                report(clock::set_24_hours(after.0));
                report(clock::set_first_day(after.1));
                self.languages.region.clone_from(&code);
                self.read();
                let first = self.languages.chosen.first().cloned();
                let language = first.unwrap_or_else(|| code.clone());
                let set = async move { region::set_locale(&language, &code).await };
                let set = ask(set, crate::fl!("settings-time-err-region"));
                if before == after {
                    return set;
                }
                let hours = if after.0 { 24 } else { 12 };
                let day = usual.long_weekday(after.1);
                let note = crate::fl!("settings-time-summary", hours = hours, day = day);
                let before = Before::Habits(before.0, before.1);
                return Task::batch([set, self.tell(note, Some(before), now)]);
            }
            Message::AskToLeave(asks) => {
                self.open.show(None, now);
                self.leave(asks, now);
            }
            Message::Leave => {
                self.leave(false, now);
                return ask(region::log_out(), crate::fl!("settings-time-err-logout"));
            }

            Message::Undo => {
                self.pill.go(0.0, now);
                match self.before.take() {
                    Some(Before::Places(places)) => {
                        report(clock::set_places(&places));
                        self.places = places;
                    }
                    Some(Before::Languages(codes)) => return self.set_languages(codes),
                    Some(Before::Habits(hours, day)) => {
                        report(clock::set_24_hours(hours));
                        report(clock::set_first_day(day));
                        self.read();
                    }
                    None => {}
                }
            }
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Late(_) => {}
        }
        Task::none()
    }

    // What shows

    pub fn tabs(&self) -> Vec<(String, bool, crate::Message)> {
        let names = [
            (Tab::Date, crate::fl!("settings-time-tab-date")),
            (Tab::Region, crate::fl!("settings-time-tab-region")),
        ];
        names
            .into_iter()
            .map(|(tab, name)| {
                (
                    name,
                    self.tab == Some(tab),
                    crate::Message::Go(Page::Time(tab)),
                )
            })
            .collect()
    }

    /// The picture above the settings
    pub fn picture(&self, kit: Colors, width: f32) -> Element<'_, crate::Message> {
        let now = self.now();
        let time = now.datetime();
        if self.tab == Some(Tab::Region) {
            let words = region::words(self.languages.chosen.first().map_or("", |code| code));
            let saved = format!(
                "{} {}, {} · {} {}",
                words.saved,
                self.formats.day(time),
                self.formats.time(time, false),
                self.formats.number(12480, 0),
                words.words
            );
            return kit.sample(&words, saved, width);
        }
        let clock = self.formats.time(time, self.seconds);
        let day = self.formats.day_of_week(time);
        let day = if clock::has_place(&self.clock.zone) {
            format!("{day} · {}", clock::city(&self.clock.zone))
        } else {
            day
        };
        let weekday = self.weekday.then(|| self.formats.short_weekday(time));
        let date = self.date.then(|| self.formats.short_day(time));
        let parts = weekday.into_iter().chain(date).chain([clock.clone()]);
        let bar = parts.collect::<Vec<_>>().join("  ");
        kit.big_clock(&clock, day, bar, width)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let group = |title: String, rows| Group {
            title: Some(title.into()),
            rows,
        };
        if self.tab == Some(Tab::Region) {
            return kit.groups([
                group(
                    crate::fl!("settings-time-languages"),
                    self.view_languages(kit, now),
                ),
                group(
                    crate::fl!("settings-time-formatting"),
                    self.view_formats(kit, now),
                ),
            ]);
        }
        kit.groups([
            group(
                crate::fl!("settings-time-tab-date"),
                self.view_clock(kit, now),
            ),
            group(crate::fl!("settings-time-zone"), self.view_zone(kit, now)),
            group(
                crate::fl!("settings-time-other-places-group"),
                self.view_places(kit, now),
            ),
            group(
                crate::fl!("settings-time-format-group"),
                self.view_habits(kit, now),
            ),
        ])
    }

    /// What is open under a row, or on its way
    fn slide<'a>(
        &self,
        kit: Colors,
        list: &List,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.open.at(list, now);
        let opens = self.open.current() == Some(list);
        // It is there from the start, so that its field can be ready for typing
        (opens || open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    fn search<'a>(
        &'a self,
        kit: Colors,
        hint: String,
        list: LongList<'a, '_, crate::Message>,
    ) -> Element<'a, crate::Message> {
        let field = kit
            .field(hint, &self.query)
            .on_change(|words| Message::Search(words).into())
            .id(SEARCH);
        let first = (list.count > 0 && !self.query.is_empty()).then(|| (list.entry)(0).press);
        let field = match first {
            Some(choose) => field.on_submit(choose),
            None => field,
        };
        kit.long_rows(field, list)
    }

    fn view_clock(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let time = self.now().datetime();
        let mut rows = Vec::new();
        if self.clock.can_be_automatic {
            rows.push(kit.toggle(
                crate::fl!("settings-time-auto-short"),
                Some(crate::fl!("settings-time-auto-note").into()),
                self.clock.is_automatic,
                Message::SetAutomatic.into(),
            ));
        }
        let by_hand = self.by_hand.at(now);
        if by_hand > 0.0 {
            let calendar = List::Calendar;
            let open = self.open.at(&calendar, now);
            let date = kit.unfold(
                crate::fl!("settings-time-date"),
                self.formats.day(time),
                open,
                Message::Toggle(calendar.clone()).into(),
            );
            let month = self.slide(kit, &calendar, now, || self.view_month(kit));
            let line = |name: String, value: i8, most, change: fn(u32) -> Message| {
                let at = value as u32;
                let words = format!("{value:02}");
                kit.amount(name, words, [at, most], None, move |to| change(to).into())
            };
            let all = iced::widget::column![date]
                .push(month)
                .push(line(
                    crate::fl!("settings-time-hour"),
                    time.hour(),
                    23,
                    Message::Hour,
                ))
                .push(line(
                    crate::fl!("settings-time-minute"),
                    time.minute(),
                    59,
                    Message::Minute,
                ));
            rows.push(kit.slide(all, by_hand, false));
        }
        rows
    }

    /// The first day of the month in the calendar
    fn shown_month(&self) -> jiff::civil::Date {
        let first = self.now().date().first_of_month();
        first.checked_add(self.month.months()).unwrap_or(first)
    }

    fn view_month(&self, kit: Colors) -> Element<'_, crate::Message> {
        let first = self.shown_month();
        let today = self.now().date();
        let before = first.weekday().to_monday_zero_offset() as usize;
        let names = self.formats.short_weekdays(self.first_day);
        kit.month(Month {
            name: self.formats.month_year(first),
            days: names,
            before: (before + 7 - self.first_day) % 7,
            length: first.days_in_month() as usize,
            chosen: (today.first_of_month() == first).then_some(today.day() as usize),
            earlier: Message::Turn(-1).into(),
            later: Message::Turn(1).into(),
            pick: |day| Message::Day(day).into(),
        })
    }

    fn view_zone(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let mut rows = vec![kit.toggle(
            crate::fl!("settings-time-auto-zone"),
            Some(crate::fl!("settings-time-auto-zone-note").into()),
            self.by_place,
            Message::ByPlace.into(),
        )];
        let name = crate::fl!("settings-time-zone");
        if self.looks.is_some() {
            rows.push(kit.told(name, crate::fl!("settings-time-locating")));
            return rows;
        }
        if self.by_place {
            let value = if kit.narrow_words() {
                self.clock.zone.clone()
            } else {
                crate::fl!(
                    "settings-time-found-by-location",
                    zone = self.clock.zone.as_str()
                )
            };
            rows.push(kit.told(name, value));
            return rows;
        }
        let list = List::Zone;
        let open = self.open.at(&list, now);
        let toggle = Message::Toggle(list.clone()).into();
        rows.push(kit.unfold(name, self.clock.zone.as_str(), open, toggle));
        rows.extend(self.slide(kit, &list, now, || {
            let here = self.now();
            let zones = self.zones.iter().filter(|zone| self.is_wanted(zone));
            let zones: Vec<&String> = zones.collect();
            self.search(
                kit,
                crate::fl!("settings-time-search-zones"),
                LongList {
                    count: zones.len(),
                    scrolled: self.scrolled,
                    scroll: |to| Message::Scrolled(to).into(),
                    adds: false,
                    empty: crate::fl!("settings-time-zones-empty").into(),
                    entry: &|index| {
                        let zone = zones[index];
                        Entry {
                            name: zone.as_str().into(),
                            note: self.time_there(zone, &here),
                            on: *zone == self.clock.zone,
                            press: Message::Zone(zone.clone()).into(),
                        }
                    },
                },
            )
        }));
        rows
    }

    /// "+8 h · 09:21"
    fn time_there(&self, zone: &str, here: &ZonedDateTime) -> String {
        let Some(there) = clock::time_in(zone, here.timestamp()) else {
            return String::new();
        };
        let time = self.formats.time(there.datetime(), false);
        match clock::difference(&there, here) {
            Some(difference) => format!("{difference} · {time}"),
            None => time,
        }
    }

    fn view_places(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let here = self.now();
        let mut rows = Vec::new();
        for zone in &self.places {
            let Some(there) = clock::time_in(zone, here.timestamp()) else {
                continue;
            };
            let difference = clock::difference(&there, &here);
            rows.push(kit.elsewhere_now(Elsewhere {
                name: clock::city(zone),
                time: self.formats.time(there.datetime(), false),
                difference: difference.unwrap_or_else(|| crate::fl!("settings-time-same")),
                light: clock::light(zone, &there),
                now: clock::part_of_day(&there),
                remove: Message::RemovePlace(zone.clone()).into(),
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-time-places-empty")));
        }
        let list = List::Place;
        rows.push(kit.add_row(
            crate::fl!("settings-time-add-place"),
            Message::Toggle(list.clone()).into(),
        ));
        rows.extend(self.slide(kit, &list, now, || {
            let zones = self.zones.iter().filter(|zone| {
                clock::has_place(zone)
                    && **zone != self.clock.zone
                    && !self.places.contains(zone)
                    && self.is_wanted(&clock::city(zone))
            });
            let mut cities: Vec<(String, &String)> =
                zones.map(|zone| (clock::city(zone), zone)).collect();
            cities.sort();
            self.search(
                kit,
                crate::fl!("settings-time-search-cities"),
                LongList {
                    count: cities.len(),
                    scrolled: self.scrolled,
                    scroll: |to| Message::Scrolled(to).into(),
                    adds: true,
                    empty: crate::fl!("settings-time-cities-empty").into(),
                    entry: &|index| {
                        let (city, zone) = &cities[index];
                        let there = clock::time_in(zone, here.timestamp());
                        let time = there.map(|there| self.formats.time(there.datetime(), false));
                        Entry {
                            name: city.clone().into(),
                            note: time.unwrap_or_default(),
                            on: false,
                            press: Message::AddPlace((*zone).clone()).into(),
                        }
                    },
                },
            )
        }));
        rows
    }

    fn view_habits(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let hours = self.formats.has_24_hours();
        let today = self.now().weekday().to_monday_zero_offset() as usize;
        let day_names = self.formats.short_weekdays(0);
        let firsts = [4, 5, 6, 0].map(|day| {
            let choose = Message::FirstDay(day).into();
            (day_names[day].clone(), self.first_day == day, choose)
        });
        let week = std::array::from_fn(|index| {
            let day = (self.first_day + index) % 7;
            (day_names[day].clone(), day == today, day >= 5)
        });
        let shown = [
            (crate::fl!("settings-time-applet-date"), self.date),
            (crate::fl!("settings-time-applet-weekday"), self.weekday),
            (crate::fl!("settings-time-applet-seconds"), self.seconds),
        ];
        let names = shown
            .iter()
            .filter(|(_, on)| *on)
            .map(|(name, _)| name.as_str());
        let names = names.collect::<Vec<_>>().join(", ");
        let names = if names.is_empty() {
            crate::fl!("settings-time-applet-none")
        } else if kit.narrow_words() {
            // There is no room for them next to the name
            String::new()
        } else {
            names
        };
        let list = List::Applet;
        let open = self.open.at(&list, now);
        let applet = kit.unfold(
            crate::fl!("settings-time-applet"),
            names,
            open,
            Message::Toggle(list.clone()).into(),
        );
        let mut rows = vec![
            kit.toggle(
                crate::fl!("settings-time-24h"),
                None,
                hours,
                Message::Hours.into(),
            ),
            kit.steps_owned(crate::fl!("settings-time-first-day"), "", firsts),
            kit.week(week),
            applet,
        ];
        rows.extend(self.slide(kit, &list, now, || {
            let messages = [
                Message::ShowDate,
                Message::ShowWeekday,
                Message::ShowSeconds,
            ];
            let parts = shown.into_iter().zip(messages);
            kit.small_switches(parts.map(|((name, on), message)| (name.into(), on, message.into())))
        }));
        rows
    }

    fn view_languages(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let mut rows = vec![kit.remark(crate::fl!("settings-time-languages-note"))];
        let count = self.languages.chosen.len();
        let in_use = self.languages.in_use().map(|language| &language.code);
        let is_in_use = |code: &str| {
            let language = self.languages.find(code).map(|language| &language.code);
            language.is_some() && language == in_use
        };
        for (index, code) in self.languages.chosen.iter().enumerate() {
            let language = self.languages.find(code);
            let list = List::Language(code.clone());
            let open = self.open.at(&list, now);
            rows.push(kit.language(LanguageRow {
                number: index + 1,
                name: language.map_or(code, |language| &language.name),
                value: match index {
                    _ if is_in_use(code) => crate::fl!("settings-time-in-use").into(),
                    0 if in_use.is_some() => crate::fl!("settings-time-next-login").into(),
                    _ => "".into(),
                },
                open: (count > 1).then(|| (open, Message::Toggle(list.clone()).into())),
            }));
            rows.extend(self.slide(kit, &list, now, || {
                let to = |place| Message::MoveLanguage(index, place).into();
                let actions = [
                    (index > 1)
                        .then(|| (crate::fl!("settings-time-move-top").into(), false, to(0))),
                    (index > 0).then(|| {
                        (
                            crate::fl!("settings-time-move-up").into(),
                            false,
                            to(index.saturating_sub(1)),
                        )
                    }),
                    (index + 1 < count).then(|| {
                        (
                            crate::fl!("settings-time-move-down").into(),
                            false,
                            to(index + 1),
                        )
                    }),
                    (count > 1).then(|| {
                        (
                            crate::fl!("settings-time-remove").into(),
                            true,
                            Message::RemoveLanguage(index).into(),
                        )
                    }),
                ];
                kit.language_actions(actions.into_iter().flatten())
            }));
        }
        let first = self.languages.chosen.first();
        let next = first.filter(|code| in_use.is_some() && !is_in_use(code));
        if let Some(language) = next.and_then(|code| self.languages.find(code)) {
            let words = crate::fl!(
                "settings-time-applies-next",
                language = language.name.as_str()
            );
            rows.push(kit.news(
                words,
                (
                    crate::fl!("settings-time-log-out").into(),
                    Message::AskToLeave(true).into(),
                ),
            ));
        }
        let asks = self.asks.at(now);
        if asks > 0.0 {
            let stay = Message::AskToLeave(false).into();
            let question = kit.ask_to_leave(stay, Message::Leave.into());
            rows.push(kit.slide(question, asks, self.is_asking));
        }
        let list = List::NewLanguage;
        rows.push(kit.add_row(
            crate::fl!("settings-time-add-language"),
            Message::Toggle(list.clone()).into(),
        ));
        rows.extend(self.slide(kit, &list, now, || {
            let all = self.languages.all.iter().filter(|language| {
                let mut chosen = self.languages.chosen.iter();
                let is_chosen = chosen.any(|code| self.languages.find(code) == Some(language));
                !is_chosen && self.is_wanted(&language.name)
            });
            let all: Vec<_> = all.collect();
            self.search(
                kit,
                crate::fl!("settings-time-search-languages"),
                LongList {
                    count: all.len(),
                    scrolled: self.scrolled,
                    scroll: |to| Message::Scrolled(to).into(),
                    adds: true,
                    empty: crate::fl!("settings-time-languages-empty").into(),
                    entry: &|index| Entry {
                        name: all[index].name.as_str().into(),
                        note: String::new(),
                        on: false,
                        press: Message::AddLanguage(all[index].code.clone()).into(),
                    },
                },
            )
        }));
        rows
    }

    fn view_formats(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let time = self.now().datetime();
        let region = self.languages.find(&self.languages.region);
        let name = region.map_or(self.languages.region.as_str(), |region| &region.region);
        let list = List::Region;
        let open = self.open.at(&list, now);
        let toggle = Message::Toggle(list.clone()).into();
        let mut rows = vec![kit.unfold(crate::fl!("settings-time-region"), name, open, toggle)];
        rows.extend(self.slide(kit, &list, now, || {
            let all = self.languages.all.iter();
            let mut all: Vec<_> = all.filter(|one| self.is_wanted(&one.region)).collect();
            all.sort_by(|one, other| one.region.cmp(&other.region));
            self.search(
                kit,
                crate::fl!("settings-time-search-regions"),
                LongList {
                    count: all.len(),
                    scrolled: self.scrolled,
                    scroll: |to| Message::Scrolled(to).into(),
                    adds: false,
                    empty: crate::fl!("settings-time-regions-empty").into(),
                    entry: &|index| Entry {
                        name: all[index].region.as_str().into(),
                        note: Formats::of(&all[index].code, None).day(time),
                        on: Some(all[index]) == region,
                        press: Message::Region(all[index].code.clone()).into(),
                    },
                },
            )
        }));
        let formats = &self.formats;
        let clock = formats.time(time, false);
        rows.extend([
            kit.told(crate::fl!("settings-time-dates"), formats.day(time)),
            kit.told(crate::fl!("settings-time-time"), formats.time(time, true)),
            kit.told(
                crate::fl!("settings-time-tab-date"),
                format!("{}, {clock}", formats.long_day(time)),
            ),
            kit.told(
                crate::fl!("settings-time-numbers"),
                formats.number(123_456_789, 2),
            ),
            kit.told(
                crate::fl!("settings-time-measurement"),
                bluecosm_ui::i18n::units_label(formats.units()),
            ),
            kit.told(
                crate::fl!("settings-time-paper"),
                bluecosm_ui::i18n::paper_label(formats.paper()),
            ),
        ]);
        rows
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let action = self.before.as_ref().map(|before| match before {
            Before::Habits(..) => crate::fl!("settings-time-keep-mine"),
            _ => crate::fl!("settings-time-undo"),
        });
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: action.map(|name| (name.into(), Message::Undo.into())),
            close: Some(Message::Dismiss.into()),
            left: None,
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}
