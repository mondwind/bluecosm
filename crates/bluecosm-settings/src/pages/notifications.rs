//! The Notifications page: when it is quiet, and how banners show.

use std::{
    io,
    time::{Duration, Instant},
};

use bluecosm_core::config::Setting;
use bluecosm_core::hardware::banners::{self, NO_LIMIT, Place};
use bluecosm_core::locale::quiet::{self, Cause, Length, Quiet};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::Motion;
use bluecosm_ui::services::notify;
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::notices::{self, Banner, Notices};
use bluecosm_ui::widgets::page::Group;
use iced::{Element, Subscription, Task};

use crate::{Page, SearchItem};

/// What the search finds
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Notifications,
        en_name: "Do Not Disturb",
        localized: || crate::fl!("settings-notifications-dnd"),
    },
    SearchItem {
        page: Page::Notifications,
        en_name: "Quiet hours",
        localized: || crate::fl!("settings-notifications-hours"),
    },
    SearchItem {
        page: Page::Notifications,
        en_name: "Quiet while the screen is shared",
        localized: || crate::fl!("settings-notifications-shared"),
    },
    SearchItem {
        page: Page::Notifications,
        en_name: "Longest a banner stays",
        localized: || crate::fl!("settings-notifications-longest"),
    },
    SearchItem {
        page: Page::Notifications,
        en_name: "Banners on screen at once",
        localized: || crate::fl!("settings-notifications-at-once"),
    },
];
const LENGTHS: [Length; 3] = [Length::Hour, Length::Morning, Length::Open];

fn length_label(length: Length, formats: &Formats) -> String {
    match length {
        Length::Hour => crate::fl!(
            "settings-notifications-for-hour",
            hours = formats.number(1, 0)
        ),
        Length::Morning => crate::fl!("settings-notifications-until-morning"),
        Length::Open => crate::fl!("settings-notifications-until-off"),
    }
}

fn kind_label(kind: Kind) -> String {
    match kind {
        Kind::Low => crate::fl!("settings-notifications-low"),
        Kind::Normal => crate::fl!("settings-notifications-normal"),
        Kind::Urgent => crate::fl!("settings-notifications-urgent"),
    }
}

fn place_words(place: Place) -> String {
    match (place.across, place.down) {
        (0, 0) => crate::fl!("settings-notifications-place-tl"),
        (1, 0) => crate::fl!("settings-notifications-place-t"),
        (_, 0) => crate::fl!("settings-notifications-place-tr"),
        (0, 1) => crate::fl!("settings-notifications-place-l"),
        (1, 1) => crate::fl!("settings-notifications-place-c"),
        (_, 1) => crate::fl!("settings-notifications-place-r"),
        (0, _) => crate::fl!("settings-notifications-place-bl"),
        (1, _) => crate::fl!("settings-notifications-place-b"),
        (_, _) => crate::fl!("settings-notifications-place-br"),
    }
}
const PILL: Duration = Duration::from_secs(6);
/// At most this many banners
const MANY: u32 = 6;

#[derive(Debug, Clone)]
pub enum Message {
    DoNotDisturb,
    For(Length),
    Hours,
    /// From one half hour after noon to another
    Between(u32, u32),
    WhileShared,
    Time(Kind, u32),
    Most(u32),
    MostPerApp(u32),
    /// Whether they show in the clock of Bluecosm's panel
    InClock(bool),
    Test,
    /// A test banner is there, with this number
    Sent(Option<u32>),
    Closed(u32),
    Dismiss,
    /// The pill has been there long enough, unless another one came
    Late(u64),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Notifications(message)
    }
}

/// How much a notification matters
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Low,
    Normal,
    Urgent,
}

const KINDS: [(Kind, Setting<Option<u32>>); 3] = [
    (Kind::Low, banners::LOW),
    (Kind::Normal, banners::NORMAL),
    (Kind::Urgent, banners::URGENT),
];

/// A banner that was sent to try it
struct Test {
    id: u32,
    start: Instant,
    stays: Option<Duration>,
    /// Where it is in the row
    place: Motion,
    shown: Motion,
}

impl Test {
    /// How much of its time is left. None if it has no end.
    fn left(&self, now: Instant) -> Option<f32> {
        let stays = self.stays?.as_secs_f32();
        let passed = now.saturating_duration_since(self.start).as_secs_f32();
        Some((1.0 - passed / stays).max(0.0))
    }
}

pub struct State {
    formats: Formats,
    here: bool,
    quiet: Quiet,
    /// What it was when it was on, for the words that slide away
    shown_quiet: Quiet,
    hours: bool,
    between: (u32, u32),
    while_shared: bool,
    times: [Option<u32>; 3],
    most: u32,
    most_per_app: u32,
    place: Place,
    in_clock: bool,

    quiet_shown: Motion,
    hours_shown: Motion,
    /// How far the lengths to choose from are there. Only a person can choose one.
    lengths_shown: Motion,
    tests: Vec<Test>,

    note: String,
    notes: u64,
    pill: Motion,
}

fn gauge(on: bool) -> f32 {
    f32::from(u8::from(on))
}

fn report<T>(result: io::Result<T>) -> Option<T> {
    result
        .inspect_err(|why| eprintln!("The notifications weren't changed: {why}"))
        .ok()
}

impl State {
    pub fn new() -> Self {
        let mut state = Self {
            formats: Formats::of_env(),
            here: false,
            quiet: Quiet::default(),
            shown_quiet: Quiet::default(),
            hours: false,
            between: (0, 0),
            while_shared: false,
            times: [None; 3],
            most: 0,
            most_per_app: 0,
            place: Place::read(),
            in_clock: false,
            quiet_shown: Motion::new(0.0, 260),
            hours_shown: Motion::new(0.0, 260),
            lengths_shown: Motion::new(0.0, 260),
            tests: Vec::new(),
            note: String::new(),
            notes: 0,
            pill: Motion::new(0.0, 220),
        };
        state.read();
        state
    }

    fn read(&mut self) {
        self.hours = quiet::HOURS.read();
        self.between = quiet::BETWEEN.read();
        self.while_shared = quiet::WHILE_SHARED.read();
        self.times = KINDS.map(|(_, time)| time.read());
        self.most = banners::MOST.read();
        self.most_per_app = banners::MOST_PER_APP.read();
        self.place = if self.in_clock {
            Place::of_clock()
        } else {
            Place::read()
        };
    }

    /// Finds out who shows them.
    fn ask() -> Task<Message> {
        Task::perform(notify::is_own(), Message::InClock)
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let here = page == Page::Notifications;
        if here == std::mem::replace(&mut self.here, here) {
            return Task::none();
        }
        self.pill.go(0.0, now);
        if !here {
            let ids = self.tests.drain(..).map(|test| test.id).collect();
            return Task::future(banners::close(ids)).discard();
        }
        self.read();
        if let Some(quiet) = report(quiet::look()) {
            self.quiet = quiet;
            self.shown_quiet = quiet;
        }
        let [is_on, hours, lengths] = self.folds();
        self.quiet_shown.jump(is_on);
        self.hours_shown.jump(hours);
        self.lengths_shown.jump(lengths);
        Self::ask()
    }

    pub fn reset(&mut self, now: Instant) {
        self.pill.go(0.0, now);
    }

    pub fn refresh(&mut self, now: Instant) -> Task<Message> {
        if !self.here {
            return Task::none();
        }
        self.read();
        self.settle(now);
        // The service for this may not run, but on this page it always works
        Task::batch([self.take(report(quiet::look()), now), Self::ask()])
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if self.tests.is_empty() {
            Subscription::none()
        } else {
            Subscription::run(banners::closed).map(Message::Closed)
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let motions = [
            &self.quiet_shown,
            &self.hours_shown,
            &self.lengths_shown,
            &self.pill,
        ];
        let tests = self.tests.iter();
        self.here
            && (motions.into_iter().any(|motion| motion.is_moving(now))
                || tests.into_iter().any(|test| {
                    test.place.is_moving(now)
                        || test.shown.is_moving(now)
                        || test.left(now).is_some_and(|left| left > 0.0)
                }))
    }

    /// How far what is under Do Not Disturb, quiet hours and the first one's lengths slides open
    fn folds(&self) -> [f32; 3] {
        let quiet = self.quiet;
        [
            gauge(quiet.is_on),
            gauge(self.hours),
            gauge(quiet.is_on && quiet.by.is_none()),
        ]
    }

    fn settle(&mut self, now: Instant) {
        let [is_on, hours, lengths] = self.folds();
        self.quiet_shown.go(is_on, now);
        self.hours_shown.go(hours, now);
        self.lengths_shown.go(lengths, now);
        let count = self.tests.len();
        for (index, test) in self.tests.iter_mut().enumerate() {
            // The newest one is next to the edge
            test.place.go((count - 1 - index) as f32, now);
        }
    }

    /// Shows how it is now, and says what arrived meanwhile if it isn't quiet any more.
    fn take(&mut self, quiet: Option<Quiet>, now: Instant) -> Task<Message> {
        let Some(quiet) = quiet else {
            return Task::none();
        };
        let before = std::mem::replace(&mut self.quiet, quiet);
        if quiet.is_on {
            self.shown_quiet = quiet;
            // COSMIC takes them away
            self.tests.clear();
            self.pill.go(0.0, now);
        }
        self.settle(now);
        if !before.is_on || quiet.is_on || quiet.held == 0 {
            return Task::none();
        }
        let count = u64::from(quiet.held);
        let shown = self.formats.number(i64::from(quiet.held), 0);
        self.note = crate::fl!(
            "settings-notifications-arrived",
            count = count,
            shown = shown.as_str()
        );
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(notes))
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::DoNotDisturb => {
                let length = (!self.quiet.is_on).then_some(Length::Open);
                return self.take(report(quiet::turn(length)), now);
            }
            Message::For(length) => return self.take(report(quiet::turn(Some(length))), now),
            Message::Hours => {
                self.hours = !self.hours;
                report(quiet::HOURS.write(self.hours));
                return self.take(report(quiet::look()), now);
            }
            Message::Between(from, to) => {
                self.between = (notices::minute_of(from), notices::minute_of(to));
                report(quiet::BETWEEN.write(self.between));
                return self.take(report(quiet::look()), now);
            }
            Message::WhileShared => {
                self.while_shared = !self.while_shared;
                report(quiet::WHILE_SHARED.write(self.while_shared));
                return self.take(report(quiet::look()), now);
            }
            Message::Time(kind, place) => {
                let time = banners::time_at(place);
                self.times[kind as usize] = time;
                report(KINDS[kind as usize].1.write(time));
            }
            Message::Most(most) => {
                self.most = most;
                report(banners::MOST.write(most));
            }
            Message::MostPerApp(most) => {
                self.most_per_app = most;
                report(banners::MOST_PER_APP.write(most));
            }
            Message::InClock(in_clock) => {
                self.in_clock = in_clock;
                self.read();
            }
            Message::Test => {
                let sent = async {
                    let sent = banners::send_test().await;
                    sent.inspect_err(|why| eprintln!("The test wasn't sent: {why}"))
                        .ok()
                };
                return Task::perform(sent, Message::Sent);
            }
            Message::Sent(Some(id)) if self.here && !self.quiet.is_on => {
                let stays = self.times[Kind::Normal as usize];
                let mut test = Test {
                    id,
                    start: now,
                    stays: stays.map(|time| Duration::from_millis(time.into())),
                    place: Motion::new(0.0, 250),
                    shown: Motion::new(0.0, 250),
                };
                test.shown.go(1.0, now);
                self.tests.push(test);
                self.settle(now);
            }
            Message::Sent(_) => {}
            Message::Closed(id) => {
                self.tests.retain(|test| test.id != id);
                self.settle(now);
            }
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Late(_) => {}
        }
        Task::none()
    }

    // What shows

    pub fn picture(&self, kit: Colors, width: f32, now: Instant) -> Element<'_, crate::Message> {
        // The oldest ones make room, but COSMIC still has them
        let first = self.tests.len().saturating_sub(self.most as usize);
        let banners: Vec<Banner> = self.tests[first..]
            .iter()
            .filter(|test| test.left(now) != Some(0.0))
            .map(|test| Banner {
                place: test.place.at(now),
                left: test.left(now),
                shown: test.shown.at(now),
            })
            .collect();
        let quiet = self.quiet;
        let caption = match (quiet.is_on, quiet.by) {
            (true, None) => crate::fl!("settings-notifications-caption-dnd"),
            (true, Some(Cause::Hours)) => crate::fl!("settings-notifications-caption-hours"),
            (true, Some(Cause::Sharing)) => crate::fl!("settings-notifications-caption-sharing"),
            (false, _) if self.in_clock => crate::fl!("settings-notifications-caption-clock"),
            (false, _) => {
                let place = place_words(self.place);
                if self.place.by_bell {
                    crate::fl!(
                        "settings-notifications-caption-place-bell",
                        place = place.as_str()
                    )
                } else {
                    crate::fl!(
                        "settings-notifications-caption-place",
                        place = place.as_str()
                    )
                }
            }
        };
        let notices = Notices {
            place: self.place,
            banners: &banners,
            most: if self.in_clock { 1 } else { self.most },
            quiet: self.quiet_shown.at(now),
            held: match self.shown_quiet.held {
                0 => crate::fl!("settings-notifications-quiet"),
                held => {
                    let shown = self.formats.number(i64::from(held), 0);
                    crate::fl!("settings-notifications-held", shown = shown.as_str())
                }
            },
            caption,
        };
        kit.notices(&notices, Message::Test.into(), width)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let press = Message::DoNotDisturb.into();
        let mut quiet = vec![kit.toggle(
            crate::fl!("settings-notifications-dnd"),
            None,
            self.quiet.is_on,
            press,
        )];
        let open = self.quiet_shown.at(now);
        if open > 0.0 {
            let shown = self.shown_quiet;
            let lengths = self.lengths_shown.at(now);
            let chips = (lengths > 0.0).then(|| {
                let chips = LENGTHS.map(|length| {
                    let press = Message::For(length).into();
                    (
                        length_label(length, &self.formats),
                        shown.length() == length,
                        press,
                    )
                });
                let opens = self.quiet.is_on && self.quiet.by.is_none();
                kit.slide(kit.chips(chips), lengths, opens)
            });
            let below = kit.below(words(shown, &self.formats), chips);
            quiet.push(kit.slide(below, open, self.quiet.is_on));
        }

        let mut by_itself = vec![kit.toggle(
            crate::fl!("settings-notifications-hours"),
            None,
            self.hours,
            Message::Hours.into(),
        )];
        let open = self.hours_shown.at(now);
        if open > 0.0 {
            let (from, to) = self.between;
            let clock = |minutes: u32| bluecosm_core::locale::day::clock(minutes as f32);
            let from_text = clock(from);
            let to_text = clock(to);
            let words = crate::fl!(
                "settings-notifications-between",
                from = from_text.as_str(),
                to = to_text.as_str()
            );
            let from = notices::half_of(from, false).min(notices::HALVES - 1);
            let to = notices::half_of(to, true).max(from + 1);
            let line = kit.night(words, (from, to), |from, to| {
                Message::Between(from, to).into()
            });
            by_itself.push(kit.slide(line, open, self.hours));
        }
        by_itself.push(kit.toggle(
            crate::fl!("settings-notifications-shared"),
            None,
            self.while_shared,
            Message::WhileShared.into(),
        ));

        let times = KINDS.map(|(kind, setting)| {
            let place = banners::time_place(self.times[kind as usize]);
            let usual = banners::time_place(setting.usual());
            let set = move |place| Message::Time(kind, place).into();
            let value = match banners::time_at(place) {
                Some(ms) => {
                    let seconds = self.formats.number(i64::from(ms / 1000), 0);
                    crate::fl!("settings-notifications-seconds", seconds = seconds.as_str())
                }
                None => crate::fl!("settings-notifications-no-limit"),
            };
            kit.amount(kind_label(kind), value, [place, NO_LIMIT], Some(usual), set)
        });
        let count = |name: String, value: u32, usual: u32, set: fn(u32) -> Message| {
            let places = [value.saturating_sub(1), MANY - 1];
            let shown = self.formats.number(i64::from(value), 0);
            kit.amount(name, shown, places, Some(usual - 1), move |place| {
                set(place + 1).into()
            })
        };
        let counts = vec![
            count(
                crate::fl!("settings-notifications-on-screen"),
                self.most,
                banners::MOST.usual(),
                Message::Most,
            ),
            count(
                crate::fl!("settings-notifications-from-one-app"),
                self.most_per_app,
                banners::MOST_PER_APP.usual(),
                Message::MostPerApp,
            ),
        ];
        let group = |title: String, rows| Group {
            title: Some(title.into()),
            rows,
        };
        let mut groups = vec![
            Group {
                title: None,
                rows: quiet,
            },
            group(crate::fl!("settings-notifications-auto-group"), by_itself),
            group(crate::fl!("settings-notifications-longest"), times.into()),
        ];
        // The clock shows one at a time
        if !self.in_clock {
            groups.push(group(crate::fl!("settings-notifications-at-most"), counts));
        }
        kit.groups(groups)
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: None,
            close: Some(Message::Dismiss.into()),
            left: None,
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}

/// How long it is quiet
fn words(quiet: Quiet, formats: &Formats) -> String {
    let until = quiet.until.map(|ts| quiet::clock(ts, formats));
    match (quiet.by, until) {
        (Some(Cause::Hours), Some(until)) => {
            crate::fl!(
                "settings-notifications-state-hours-until",
                until = until.as_str()
            )
        }
        (Some(Cause::Hours), None) => crate::fl!("settings-notifications-state-hours"),
        (Some(Cause::Sharing), _) => crate::fl!("settings-notifications-state-sharing"),
        (None, Some(until)) => {
            crate::fl!("settings-notifications-state-until", until = until.as_str())
        }
        (None, None) => crate::fl!("settings-notifications-state-open"),
    }
}
