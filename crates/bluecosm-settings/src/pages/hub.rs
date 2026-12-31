//! The Hub tab: which tabs the hub has, what shows while it is closed, and how it opens. It is part of
//! the same file as the panel.

use std::{
    io,
    time::{Duration, Instant, SystemTime},
};

use bluecosm_core::desktop::panel::Panel;
use bluecosm_core::locale::calendars::{self, Calendar};
use bluecosm_core::locale::clock;
use bluecosm_core::locale::region::{Formats, Languages};
use bluecosm_core::locale::weather::{self, Place};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::hub::{Bell, First, HubSize, Keep, Setup, Side, Tab};
use bluecosm_ui::widgets::lanes::{Act, Chip, Lane, Sign};
use bluecosm_ui::widgets::page::Group;
use bluecosm_ui::widgets::reveal::reveal;
use iced::{Element, Task, widget::column};

use crate::{Page, SearchItem, panel};

/// How long the pill at the bottom stays
const PILL: Duration = Duration::from_secs(6);

const HERE: Page = Page::Panel(panel::Tab::Hub);
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: HERE,
        en_name: "Size of the hub",
        localized: || crate::fl!("settings-hub-search-size"),
    },
    SearchItem {
        page: HERE,
        en_name: "Tabs of the hub",
        localized: || crate::fl!("settings-hub-search-tabs"),
    },
    SearchItem {
        page: HERE,
        en_name: "Place for the weather",
        localized: || crate::fl!("settings-hub-search-place"),
    },
    SearchItem {
        page: HERE,
        en_name: "Celsius or Fahrenheit",
        localized: || crate::fl!("settings-hub-search-unit"),
    },
    SearchItem {
        page: HERE,
        en_name: "Sound of the timer",
        localized: || crate::fl!("settings-hub-search-bell"),
    },
    SearchItem {
        page: HERE,
        en_name: "Keep things on the shelf",
        localized: || crate::fl!("settings-hub-search-keep"),
    },
    SearchItem {
        page: HERE,
        en_name: "Weeks start on",
        localized: || crate::fl!("settings-hub-weeks-start"),
    },
    SearchItem {
        page: HERE,
        en_name: "Add a calendar",
        localized: || crate::fl!("settings-hub-add-calendar"),
    },
    SearchItem {
        page: HERE,
        en_name: "Date, time, song and timer in the panel",
        localized: || crate::fl!("settings-hub-search-shows"),
    },
    SearchItem {
        page: HERE,
        en_name: "Change tabs by pointing at them",
        localized: || crate::fl!("settings-hub-pointing"),
    },
    SearchItem {
        page: HERE,
        en_name: "Open the hub with",
        localized: || crate::fl!("settings-hub-opens"),
    },
];

fn side_label(side: Side) -> String {
    match side {
        Side::Left => crate::fl!("settings-hub-side-left"),
        Side::Right => crate::fl!("settings-hub-side-right"),
        Side::Out => crate::fl!("settings-hub-side-out"),
    }
}

fn bell_label(bell: Bell) -> String {
    match bell {
        Bell::Soft => crate::fl!("settings-hub-bell-soft"),
        Bell::Knocks => crate::fl!("settings-hub-bell-knocks"),
        Bell::None => crate::fl!("settings-none"),
    }
}

fn keep_label(keep: Keep) -> String {
    match keep {
        Keep::Hour => crate::fl!("settings-hub-keep-hour"),
        Keep::Day => crate::fl!("settings-hub-keep-day"),
        Keep::Always => crate::fl!("settings-hub-keep-always"),
    }
}

fn tab_label(tab: Tab) -> String {
    match tab {
        Tab::Music => crate::fl!("settings-hub-tab-music"),
        Tab::Weather => crate::fl!("settings-hub-tab-weather"),
        Tab::Timer => crate::fl!("settings-hub-tab-timer"),
        Tab::Todo => crate::fl!("settings-hub-tab-todo"),
        Tab::Shelf => crate::fl!("settings-hub-tab-shelf"),
        Tab::Bluetooth => crate::fl!("settings-hub-tab-bluetooth"),
        Tab::Calendar => crate::fl!("settings-hub-tab-calendar"),
    }
}

fn size_label(size: HubSize) -> String {
    match size {
        HubSize::Small => crate::fl!("settings-panel-size-small"),
        HubSize::Medium => crate::fl!("settings-panel-size-medium"),
        HubSize::Large => crate::fl!("settings-panel-size-large"),
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Languages(Languages),
    Toggle(Fold),
    Act(Tab, Act<Side>),
    Set(Change),
    FirstDay(usize),
    /// What is typed to look for a place
    Type(String),
    Find,
    Found(Result<Vec<Place>, String>),
    Rang,
    TypeAddress(String),
    AddCalendar,
    /// The name that the calendar has for itself, if it has one
    Looked(String, Result<Option<String>, String>),
    RemoveCalendar(usize),
    Reset,
    Undo,
    Dismiss(u64),
}

/// A setting that has a new value
#[derive(Debug, Clone)]
pub enum Change {
    Size(HubSize),
    Date,
    Time,
    Song,
    Timer,
    Pointing,
    First(First),
    Fahrenheit(bool),
    Bell(Bell),
    Keep(Keep),
    Place(Place),
}

/// What can be open on the page
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Fold {
    Tab(Tab),
    First,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Hub(message)
    }
}

/// The search for a place
#[derive(Default)]
struct Search {
    words: String,
    asks: bool,
    found: Option<Result<Vec<Place>, String>>,
}

/// A calendar that is being added
#[derive(Default)]
struct New {
    address: String,
    asks: bool,
    failed: bool,
}

/// How something was, to go back to
enum Before {
    Hub(Box<Setup>),
    Calendars(Vec<Calendar>),
}

pub struct State {
    is_here: bool,
    panel: Panel,
    /// When the file was as it is here
    changed: Option<SystemTime>,
    languages: Languages,
    formats: Formats,
    first_day: usize,
    open: Shown<Fold>,
    search: Search,
    calendars: Vec<Calendar>,
    new: New,

    note: String,
    before: Option<Before>,
    since: Instant,
    notes: u64,
    pill: Motion,
}

impl State {
    pub fn new() -> Self {
        Self {
            is_here: false,
            panel: Panel::default(),
            changed: None,
            languages: Languages::default(),
            formats: Formats::of("en_US", None),
            first_day: 0,
            open: Shown::new(240),
            search: Search::default(),
            calendars: Vec::new(),
            new: New::default(),
            note: String::new(),
            before: None,
            since: Instant::now(),
            notes: 0,
            pill: Motion::new(0.0, 220),
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.reset(now);
        self.is_here = page == HERE;
        if !self.is_here {
            return Task::none();
        }
        self.read();
        Task::perform(Languages::read(), Message::Languages)
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.search = Search::default();
        self.new = New::default();
        self.pill.go(0.0, now);
    }

    fn read(&mut self) {
        self.changed = Panel::changed();
        self.panel = Panel::read();
        self.calendars = calendars::read();
        self.read_formats();
    }

    fn read_formats(&mut self) {
        self.formats = Formats::of(&self.languages.region, clock::has_24_hours());
        let usual = || self.formats.usual_first_day();
        self.first_day = clock::first_day().unwrap_or_else(usual);
    }

    /// Follows the file, since the hub changes it too.
    pub fn refresh(&mut self) {
        if self.is_here && Panel::changed() != self.changed {
            self.read();
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.is_here
            && (self.open.is_moving(now) || self.pill.is_moving(now) || self.pill.at(now) > 0.0)
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    fn change(&mut self, change: impl FnOnce(&mut Setup)) {
        // What the panel itself changed meanwhile stays
        self.refresh();
        change(&mut self.panel.hub);
        report(self.panel.write());
        // What is on screen is what got saved
        self.read();
    }

    fn write_calendars(&mut self, calendars: &[Calendar]) {
        report(calendars::write(calendars));
        // What is on screen is what got saved
        self.calendars = calendars::read();
    }

    /// Says what happened, with a way back
    fn tell(&mut self, note: String, before: Before, now: Instant) -> Task<Message> {
        self.note = note;
        self.before = Some(before);
        self.since = now;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Dismiss(notes))
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Languages(languages) => {
                self.languages = languages;
                self.read_formats();
            }
            Message::Toggle(fold) => {
                let opens = self.open.current() != Some(&fold);
                self.open.show(opens.then_some(fold), now);
                self.search = Search::default();
                self.new = New::default();
            }
            Message::Act(tab, Act::Press) => {
                return self.update(Message::Toggle(Fold::Tab(tab)), now);
            }
            Message::Act(tab, Act::Drop(side, index)) => {
                self.change(|hub| hub.put(tab, side, index));
            }
            Message::Act(tab, Act::Shift(on)) => {
                self.change(|hub| hub.shift(tab, on));
                return reveal();
            }
            Message::Act(tab, Act::Remove) => {
                if self.panel.hub.has(tab) {
                    let before = Before::Hub(Box::new(self.panel.hub.clone()));
                    self.open.show(None, now);
                    self.change(|hub| hub.put(tab, Side::Out, 0));
                    let name = tab_label(tab);
                    return self.tell(
                        crate::fl!("settings-removed-item", name = name.as_str()),
                        before,
                        now,
                    );
                }
            }
            Message::Set(change) => {
                let bell = match &change {
                    Change::Bell(bell) => Some(*bell),
                    _ => None,
                };
                if matches!(change, Change::Place(_)) {
                    self.search = Search::default();
                }
                self.change(|hub| change.apply(hub));
                // To hear what was chosen
                if let Some(bell) = bell {
                    return Task::perform(bell.ring(), |()| Message::Rang);
                }
            }
            Message::Rang => {}
            Message::FirstDay(day) => {
                report(clock::set_first_day(day));
                self.read_formats();
            }
            Message::Type(words) => {
                self.search.words = words;
                self.search.found = None;
            }
            Message::Find => {
                let name = self.search.words.trim().to_owned();
                if name.is_empty() || self.search.asks {
                    return Task::none();
                }
                self.search.asks = true;
                let language = self.languages.region.split(['_', '.']).next();
                let language = language.unwrap_or("en").to_owned();
                return Task::perform(weather::find(name, language), Message::Found);
            }
            Message::Found(found) => {
                self.search.asks = false;
                self.search.found = Some(found);
            }
            Message::TypeAddress(address) => {
                self.new.address = address;
                self.new.failed = false;
            }
            Message::AddCalendar => {
                let address = self.new.address.trim().to_owned();
                if address.is_empty() || self.new.asks {
                    return Task::none();
                }
                self.new.asks = true;
                self.new.failed = false;
                return Task::perform(calendars::look(address.clone()), move |answer| {
                    Message::Looked(address.clone(), answer.map(|(name, _)| name))
                });
            }
            Message::Looked(address, answer) => {
                self.new.asks = false;
                // Something else may have been typed since
                if self.new.address.trim() != address {
                    return Task::none();
                }
                match answer {
                    Ok(name) => {
                        let name = name.unwrap_or_else(|| calendars::name_of(&address));
                        let mut calendars = calendars::read();
                        if calendars.iter().all(|it| it.address != address) {
                            calendars.push(Calendar { name, address });
                        }
                        self.write_calendars(&calendars);
                        self.new = New::default();
                    }
                    Err(why) => {
                        eprintln!("The calendar can't be read: {why}");
                        self.new.failed = true;
                    }
                }
            }
            Message::RemoveCalendar(index) => {
                let before = calendars::read();
                if let Some(gone) = before.get(index) {
                    let note = crate::fl!("settings-removed-item", name = gone.name.as_str());
                    let mut calendars = before.clone();
                    calendars.remove(index);
                    self.write_calendars(&calendars);
                    return self.tell(note, Before::Calendars(before), now);
                }
            }
            Message::Reset => {
                let before = Before::Hub(Box::new(self.panel.hub.clone()));
                self.open.show(None, now);
                self.change(|hub| {
                    *hub = Setup {
                        place: hub.place.take(),
                        ..Setup::default()
                    };
                });
                let note = crate::fl!("settings-reset-bluecosm-default");
                return self.tell(note, before, now);
            }
            Message::Undo => {
                self.pill.go(0.0, now);
                match self.before.take() {
                    Some(Before::Hub(before)) => self.change(|hub| *hub = *before),
                    Some(Before::Calendars(before)) => self.write_calendars(&before),
                    None => {}
                }
            }
            Message::Dismiss(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Dismiss(_) => {}
        }
        Task::none()
    }

    // What shows

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let hub = &self.panel.hub;
        let set = |change| Message::Set(change).into();

        let lanes = [Side::Left, Side::Right, Side::Out]
            .map(|side| self.lane(kit, side, side_label(side), now));
        let chosen = match self.open.current() {
            Some(Fold::Tab(tab)) => Some(*tab),
            _ => None,
        };
        let on_act = |tab, act| Message::Act(tab, act).into();
        let tabs = vec![kit.lanes(lanes.into(), chosen, on_act)];

        let shows = vec![
            kit.toggle(
                crate::fl!("settings-hub-date"),
                None,
                hub.date,
                set(Change::Date),
            ),
            kit.toggle(
                crate::fl!("settings-hub-time"),
                Some(crate::fl!("settings-hub-time-note").into()),
                hub.time,
                set(Change::Time),
            ),
            kit.toggle(
                crate::fl!("settings-hub-song"),
                Some(crate::fl!("settings-hub-song-note").into()),
                hub.song,
                set(Change::Song),
            ),
            kit.toggle(
                crate::fl!("settings-hub-timer"),
                Some(crate::fl!("settings-hub-timer-note").into()),
                hub.timer,
                set(Change::Timer),
            ),
        ];

        let firsts = [
            (First::GoingOn, crate::fl!("settings-hub-first-going-on")),
            (First::LastUsed, crate::fl!("settings-hub-first-last-used")),
        ];
        let always = hub.tabs().into_iter();
        let firsts: Vec<_> = firsts
            .into_iter()
            .chain(always.map(|tab| (First::Always(tab), tab_label(tab))))
            .collect();
        let used = firsts.iter().find(|(first, _)| *first == hub.first);
        // A tab that was taken out can't open
        let (used, value) = used
            .map(|(first, name)| (*first, name.clone()))
            .unwrap_or_else(|| (firsts[0].0, firsts[0].1.clone()));
        let open = self.open.at(&Fold::First, now);
        let size = HubSize::ALL.iter().position(|size| *size == hub.size);
        let places = [size.unwrap_or_default(), HubSize::ALL.len() - 1].map(|at| at as u32);
        let size = kit.amount(
            crate::fl!("settings-size"),
            size_label(hub.size),
            places,
            None,
            |at| {
                let size = HubSize::ALL.get(at as usize).copied();
                Message::Set(Change::Size(size.unwrap_or_default())).into()
            },
        );
        let mut opening = vec![
            size,
            kit.toggle(
                crate::fl!("settings-hub-pointing"),
                None,
                hub.turns_by_pointing,
                set(Change::Pointing),
            ),
            kit.unfold(
                crate::fl!("settings-hub-opens"),
                value,
                open,
                Message::Toggle(Fold::First).into(),
            ),
        ];
        opening.extend(self.fold(kit, Fold::First, now, || {
            let picks = firsts
                .into_iter()
                .map(|(first, name)| (name, first == used, set(Change::First(first))));
            kit.picks(Some(crate::fl!("settings-hub-first-note").into()), picks)
        }));

        let usual = Setup {
            place: hub.place.clone(),
            ..Setup::default()
        };
        let mut end = Vec::new();
        if *hub != usual {
            end.push(kit.reset_row(crate::fl!("settings-reset-default"), Message::Reset.into()));
        }
        let group = |title: Option<String>, rows| Group {
            title: title.map(Into::into),
            rows,
        };
        kit.groups([
            group(Some(crate::fl!("settings-hub-tabs")), tabs),
            group(Some(crate::fl!("settings-hub-group-closed")), shows),
            group(Some(crate::fl!("settings-hub-group-open")), opening),
            group(
                Some(crate::fl!("settings-hub-group-calendar")),
                self.view_calendars(kit),
            ),
            group(None, end),
        ])
    }

    /// What is open on the page, as far as it is
    fn fold<'a>(
        &self,
        kit: Colors,
        fold: Fold,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.open.at(&fold, now);
        let opens = self.open.current() == Some(&fold);
        (opens || open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    fn lane(
        &self,
        kit: Colors,
        side: Side,
        name: String,
        now: Instant,
    ) -> Lane<'_, crate::Message, Side, Tab> {
        let tabs = self.panel.hub.at(side);
        let mut shown = tabs
            .iter()
            .filter_map(|tab| self.fold(kit, Fold::Tab(*tab), now, || self.view_tab(kit, *tab)));
        let first = shown.next();
        let more = match (first, shown.next()) {
            // One closes while another one opens
            (Some(one), Some(other)) => Some(column![one, other].into()),
            (one, _) => one,
        };
        let chips = tabs.iter().map(|tab| Chip {
            it: *tab,
            name: tab_label(*tab),
            sign: Sign::Icon(tab.icon()),
            is_fixed: false,
        });
        Lane {
            place: side,
            name: name.into(),
            chips: chips.collect(),
            empty: crate::fl!("settings-empty").into(),
            takes_after: Some(0),
            more,
        }
    }

    /// What can be chosen for a tab
    fn view_tab(&self, kit: Colors, tab: Tab) -> Element<'_, crate::Message> {
        let hub = &self.panel.hub;
        let set = |change| Message::Set(change).into();
        let mut rows = Vec::new();
        let side = hub.side_of(tab);
        let sides = [Side::Left, Side::Right, Side::Out].map(|it| {
            let put = Message::Act(tab, Act::Drop(it, usize::MAX));
            (side_label(it), it == side, put.into())
        });
        rows.push(kit.places(sides));
        match tab {
            Tab::Weather => {
                rows.extend(self.view_place(kit));
                let region = || self.formats.units().uses_fahrenheit();
                let fahrenheit = hub.fahrenheit.unwrap_or_else(region);
                let units = [(false, "°C"), (true, "°F")].map(|(unit, name)| {
                    let change = Change::Fahrenheit(unit);
                    (name, unit == fahrenheit, set(change))
                });
                rows.push(kit.steps(crate::fl!("settings-hub-unit"), "", units));
            }
            Tab::Timer => {
                let bells = [Bell::Soft, Bell::Knocks, Bell::None]
                    .map(|bell| (bell_label(bell), bell == hub.bell, set(Change::Bell(bell))));
                rows.push(kit.steps(crate::fl!("settings-hub-bell"), "", bells));
            }
            Tab::Shelf => {
                let keeps = [Keep::Hour, Keep::Day, Keep::Always]
                    .map(|keep| (keep_label(keep), keep == hub.keep, set(Change::Keep(keep))));
                rows.push(kit.steps(crate::fl!("settings-hub-keep"), "", keeps));
            }
            // The calendar isn't among them
            Tab::Music | Tab::Todo | Tab::Bluetooth | Tab::Calendar => {}
        }
        if hub.has(tab) {
            let remove = (
                crate::fl!("settings-hub-remove-tab").into(),
                Message::Act(tab, Act::Remove).into(),
            );
            rows.push(kit.applet_end(None, Some(remove)));
        }
        column(rows).into()
    }

    /// Where the weather is from, and a search for another place
    fn view_place(&self, kit: Colors) -> Vec<Element<'_, crate::Message>> {
        let hint = match &self.panel.hub.place {
            Some(place) => place.name.clone(),
            None => crate::fl!("settings-hub-which-town"),
        };
        let field = kit
            .field(&hint, &self.search.words)
            .on_change(|words| Message::Type(words).into())
            .on_submit(Message::Find.into());
        let found = self.search.found.as_ref();
        let wrong = match found {
            Some(Err(_)) => Some(crate::fl!("settings-hub-place-error")),
            Some(Ok(places)) if places.is_empty() => Some(crate::fl!("settings-hub-place-empty")),
            _ => None,
        };
        let has_wrong = wrong.is_some();
        let note = if self.search.asks {
            crate::fl!("settings-hub-place-loading")
        } else {
            crate::fl!("settings-hub-place-note")
        };
        let mut rows = vec![kit.named_field(
            crate::fl!("settings-hub-place"),
            note,
            wrong.map(Into::into),
            field,
        )];
        if let Some(Ok(places)) = found.filter(|_| !has_wrong) {
            let used = self.panel.hub.place.as_ref();
            let picks = places.iter().map(|place| {
                let name = format!("{}, {}", place.name, place.region);
                let choose = Message::Set(Change::Place(place.clone()));
                kit.pick_under(name, used == Some(place), choose.into())
            });
            rows.push(kit.picks_in_line(picks.collect()));
        }
        rows
    }

    /// The day that weeks start on, the calendars that the hub shows, and a field to add one
    fn view_calendars(&self, kit: Colors) -> Vec<Element<'_, crate::Message>> {
        let day_names = self.formats.short_weekdays(0);
        let days = [4, 5, 6, 0].map(|day| {
            let choose = Message::FirstDay(day).into();
            (day_names[day].clone(), self.first_day == day, choose)
        });
        let calendars = self.calendars.iter().enumerate();
        let rows = calendars.map(|(index, calendar)| {
            let remove = Message::RemoveCalendar(index).into();
            kit.named_end(&calendar.name, (crate::fl!("settings-remove"), remove))
        });
        let mut rows: Vec<_> = [kit.steps_owned(crate::fl!("settings-hub-weeks-start"), "", days)]
            .into_iter()
            .chain(rows)
            .collect();
        let field = kit
            .field("https://… or ~/file.ics", &self.new.address)
            .on_change(|words| Message::TypeAddress(words).into())
            .on_submit(Message::AddCalendar.into());
        let wrong = self
            .new
            .failed
            .then(|| crate::fl!("settings-hub-calendar-error").into());
        let note = if self.new.asks {
            crate::fl!("settings-hub-calendar-loading")
        } else {
            crate::fl!("settings-hub-calendar-note")
        };
        rows.push(kit.named_field(crate::fl!("settings-hub-add-calendar"), note, wrong, field));
        rows.push(kit.under_note(crate::fl!("settings-hub-calendar-explain")));
        rows
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let passed = now.saturating_duration_since(self.since).as_secs_f32();
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: Some((crate::fl!("settings-undo").into(), Message::Undo.into())),
            close: None,
            left: Some((1.0 - passed / PILL.as_secs_f32()).max(0.0)),
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}

impl Change {
    fn apply(self, hub: &mut Setup) {
        match self {
            Self::Size(size) => hub.size = size,
            Self::Date => hub.date = !hub.date,
            Self::Time => hub.time = !hub.time,
            Self::Song => hub.song = !hub.song,
            Self::Timer => hub.timer = !hub.timer,
            Self::Pointing => hub.turns_by_pointing = !hub.turns_by_pointing,
            Self::First(first) => hub.first = first,
            Self::Fahrenheit(fahrenheit) => hub.fahrenheit = Some(fahrenheit),
            Self::Bell(bell) => hub.bell = bell,
            Self::Keep(keep) => hub.keep = keep,
            Self::Place(place) => hub.place = Some(place),
        }
    }
}

fn report(done: io::Result<()>) {
    if let Err(why) = done {
        eprintln!("The hub wasn't saved: {why}");
    }
}
