//! What takes the place of the clock for a moment, and when: news about the computer, and notifications.
//! What it looks like is in the library's `pops`.

use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

use crate::widgets::stretch::{Fit, Stretch};
use bluecosm_core::desktop::panel::{Applet, Edge, Menus, Place};
use bluecosm_core::desktop::pointing;
use bluecosm_core::hardware::banners;
use bluecosm_core::hardware::levels::Level;
use bluecosm_core::hardware::power::{Battery, Flow, Mode};
use bluecosm_core::locale::quiet::{self, Cause};
use bluecosm_shell::fl;
use bluecosm_ui::kit::Icon;
use bluecosm_ui::motion::{Motion, part};
use bluecosm_ui::services::inbox::{Note, Rank};
use bluecosm_ui::services::notify::{Service, Why};
use bluecosm_ui::services::sound::{Direction, SpotKind};
use bluecosm_ui::widgets::pops::{Amount, Banner, Ink, NOTE, Pop};
use iced::{Element, Task, window};
use iced_exwlshell::reexport::{ActivationTokenSink, XdgActivationTokenV1State};
use jiff::SignedDuration;

use super::{Bar, Message as Whole, Opened, Screen};

/// How long news shows, and if there is something to do about it
const SHOWS: Duration = Duration::from_millis(2200);
const OFFERS: Duration = Duration::from_secs(8);
/// How long a notification shows at least, and once somebody has seen it
const LEAST: Duration = Duration::from_millis(1500);
const SEEN: Duration = Duration::from_millis(600);
/// How long it is there again after news that came before it
const AGAIN: Duration = Duration::from_secs(3);
/// How long one takes the place of another, in milliseconds, and the part in which the old one goes
const CHANGE: u64 = 300;
const GOES: f32 = 0.35;
/// How long a line takes to another amount
const AMOUNT: u64 = 180;
/// How long an app has to wait at most for the permission to come to the front
const TOKEN: Duration = Duration::from_millis(400);
/// What a click on a notification itself means to its app
const DEFAULT: &str = "default";

/// What a pop-up is about. The next one about the same takes its place without a change.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Volume,
    Microphone,
    Screen,
    KeyboardLight,
    Layout,
    Charge,
    /// That power is saved from now on
    Saves,
    Quiet,
    Airplane,
    Touchpad,
}

#[derive(Debug, Clone)]
enum Face {
    Clock,
    Pop(Kind, Pop),
    /// And how many others came with it
    Note(Box<Note>, usize),
}

impl Face {
    /// Whether one can turn into the other without a change that somebody sees
    fn goes_with(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Clock, Self::Clock) => true,
            (Self::Pop(kind, pop), Self::Pop(other, next)) => {
                kind == other && (pop.amount.is_some() || pop.words == next.words)
            }
            (Self::Note(note, _), Self::Note(next, _)) => {
                note.id == next.id && note.time == next.time
            }
            _ => false,
        }
    }

    fn looks_like(&self, other: &Self) -> bool {
        self.goes_with(other)
            && match (self, other) {
                (Self::Pop(_, pop), Self::Pop(_, next)) => pop == next,
                (Self::Note(_, more), Self::Note(_, next)) => more == next,
                _ => true,
            }
    }
}

struct Shown<T> {
    what: T,
    /// None is until somebody has seen it
    until: Option<Instant>,
}

/// How everything was when somebody last looked, so that only what changes pops up. None is nobody knows.
#[derive(Default)]
struct Known {
    volume: Option<(u32, bool)>,
    is_deaf: Option<bool>,
    screen: Option<u32>,
    keyboard: Option<u32>,
    layout: Option<usize>,
    is_plugged_in: Option<bool>,
    /// How urgent it is to charge
    is_low: Option<u32>,
    is_quiet: Option<bool>,
    airplane: Option<bool>,
    touchpad_off: Option<bool>,
}

/// Whether it isn't as it was. The first time isn't a change.
fn changes<T: PartialEq>(known: &mut Option<T>, now: T) -> bool {
    let is_change = known.as_ref().is_some_and(|before| *before != now);
    *known = Some(now);
    is_change
}

pub struct Pops {
    pop: Option<Shown<(Kind, Pop)>>,
    note: Option<Shown<(Note, usize)>>,
    /// The one that is open, also while it closes, and those that came since
    pub opened: Option<Note>,
    next: Vec<Note>,
    /// What shows, and what was there before
    face: Face,
    before: Face,
    change: Motion,
    amount: Motion,
    /// Counts the changes, so that the width goes along
    count: u32,
    known: Known,
    /// None while COSMIC receives the notifications, which it then shows itself
    pub service: Option<Service>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Serves(Service),
    Lost,
    Level(Level),
    /// Does what a pop-up offers
    Take,
    /// An action of the notification that is open
    Act(String),
    /// Shows the app of the one that is open, or only closes it
    Show,
    Dismiss,
}

impl Pops {
    pub fn new() -> Self {
        Self {
            pop: None,
            note: None,
            opened: None,
            next: Vec::new(),
            face: Face::Clock,
            before: Face::Clock,
            change: Motion::new(1.0, CHANGE),
            amount: Motion::new(0.0, AMOUNT),
            count: 0,
            known: Known::default(),
            service: None,
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.change.is_moving(now) || self.amount.is_moving(now)
    }

    /// When something has been on screen for long enough
    pub fn until(&self) -> Option<Instant> {
        let pop = self.pop.as_ref().and_then(|pop| pop.until);
        let note = self.note.as_ref().filter(|_| self.opened.is_none());
        // News comes first, and the notification waits for that
        pop.or_else(|| note.and_then(|note| note.until))
    }

    /// Whether there is anything but the clock
    pub fn shows(&self) -> bool {
        self.pop.is_some() || self.note.is_some()
    }

    /// Whether there is news that is worth showing above a window in full screen. Notifications wait in
    /// their list there.
    pub fn shows_news(&self) -> bool {
        self.pop.is_some()
    }

    /// Whether the clock's place belongs to a notification, so that pointing opens that
    pub fn has_note(&self) -> bool {
        matches!(self.face, Face::Note(..))
    }

    /// Whether it has something to click, which would be gone if the hub opened
    pub fn has_offer(&self) -> bool {
        matches!(&self.face, Face::Pop(_, pop) if pop.offer.is_some())
    }

    fn show(&mut self, kind: Kind, pop: Pop, now: Instant) {
        let is_same = matches!(&self.face, Face::Pop(shown, _) if *shown == kind);
        if let Some(Amount::Part(percent)) = pop.amount {
            let part = percent.min(100) as f32 / 100.0;
            if is_same {
                self.amount.go(part, now);
            } else {
                self.amount.jump(part);
            }
        }
        let time = if pop.offer.is_some() { OFFERS } else { SHOWS };
        self.pop = Some(Shown {
            what: (kind, pop),
            until: Some(now + time),
        });
    }

    /// Changes what shows about something, if that does show.
    fn correct(&mut self, kind: Kind, pop: Pop, now: Instant) {
        if let Some(shown) = self.pop.as_mut().filter(|shown| shown.what.0 == kind) {
            if pop.offer.is_some() && shown.what.1.offer.is_none() {
                shown.until = Some(now + OFFERS);
            }
            shown.what.1 = pop;
        }
    }

    /// Lets go of what has been there for long enough. Says which notifications nobody is to keep.
    fn tidy(&mut self, now: Instant) -> Vec<u32> {
        let is_over = |until: Option<Instant>| until.is_some_and(|until| until <= now);
        if self.pop.as_ref().is_some_and(|pop| is_over(pop.until)) {
            self.pop = None;
            if let Some(note) = &mut self.note {
                note.until = note.until.map(|until| until.max(now + AGAIN));
            }
        }
        let is_seen = self.opened.is_none() && self.pop.is_none();
        let note = self
            .note
            .take_if(|note| is_seen && is_over(note.until))
            .map(|note| note.what.0);
        note.into_iter()
            .filter(|note| note.is_brief)
            .map(|note| note.id)
            .collect()
    }

    /// The one that was open has closed, so the next one can come.
    fn let_go(&mut self, now: Instant) {
        if self.opened.take().is_none() {
            return;
        }
        if let Some(note) = &mut self.note {
            note.until = Some(now + SEEN);
        }
        for note in std::mem::take(&mut self.next) {
            self.add(note, now);
        }
    }

    fn add(&mut self, note: Note, now: Instant) {
        let others = self.note.as_ref().map_or(0, |shown| {
            let (before, more) = &shown.what;
            more + usize::from(before.id != note.id)
        });
        let until = time(&note).map(|time| now + time);
        self.note = Some(Shown {
            what: (note, others),
            until,
        });
    }

    /// Puts what is to show into the place of the clock. True if that is something else than before.
    fn turn(&mut self, has_place: bool, now: Instant) -> bool {
        let face = if !has_place {
            Face::Clock
        } else if let Some(note) = &self.opened {
            let more = self.note.as_ref().map_or(0, |shown| shown.what.1);
            Face::Note(Box::new(note.clone()), more)
        } else if let Some(pop) = &self.pop {
            Face::Pop(pop.what.0, pop.what.1.clone())
        } else if let Some(note) = &self.note {
            Face::Note(Box::new(note.what.0.clone()), note.what.1)
        } else {
            Face::Clock
        };
        if face.looks_like(&self.face) {
            return false;
        }
        if !face.goes_with(&self.face) {
            // If the last change has only begun, nobody has seen what it would have brought
            if self.change.at(now) >= GOES {
                self.before = self.face.clone();
                self.change.restart(0.0, 1.0, now);
            }
            self.count += 1;
        }
        self.face = face;
        true
    }

    /// What shows at this moment, and how much of it
    fn on_screen(&self, now: Instant) -> (&Face, f32) {
        let change = self.change.at(now);
        if change < GOES {
            (&self.before, 1.0 - part(change, 0.0, GOES))
        } else {
            (&self.face, part(change, GOES, 1.0))
        }
    }
}

/// How long a notification shows. None is until somebody has seen it.
fn time(note: &Note) -> Option<Duration> {
    let most = match note.rank {
        Rank::Low => banners::LOW,
        Rank::Normal => banners::NORMAL,
        Rank::Urgent => banners::URGENT,
    };
    let most = most.read().map(u64::from);
    let wish = match note.shows {
        0 => None,
        shows => u64::try_from(shows).ok().or(most),
    };
    let time = wish.into_iter().chain(most).min();
    time.map(|time| Duration::from_millis(time).max(LEAST))
}

/// "25 minutes"
fn minutes_with(
    loader: &i18n_embed::fluent::FluentLanguageLoader,
    formats: &bluecosm_core::locale::region::Formats,
    left: Duration,
) -> String {
    match left.as_secs().div_ceil(60) {
        minutes @ ..60 => {
            let shown = formats.number(minutes as i64, 0);
            i18n_embed_fl::fl!(
                loader,
                "panel-pop-minutes",
                count = minutes,
                shown = shown.as_str()
            )
        }
        minutes => {
            let hours = formats.number((minutes / 60) as i64, 0);
            let rest = formats.number((minutes % 60) as i64, 0);
            i18n_embed_fl::fl!(
                loader,
                "panel-duration-hours-min",
                hours = hours.as_str(),
                minutes = rest.as_str()
            )
        }
    }
}

fn minutes(formats: &bluecosm_core::locale::region::Formats, left: Duration) -> String {
    bluecosm_ui::i18n::maybe_pseudo(minutes_with(
        &bluecosm_shell::i18n::LANGUAGE_LOADER,
        formats,
        left,
    ))
}

/// How urgent it is to charge: a higher number each time that less is left
fn urgency(battery: &Battery) -> u32 {
    match battery.percent {
        _ if !battery.is_low() => 0,
        ..=5.0 => 3,
        ..=10.0 => 2,
        _ => 1,
    }
}

impl Bar {
    pub fn update_pops(&mut self, message: Message) -> Task<Whole> {
        let now = self.now;
        match message {
            Message::Serves(service) => self.pops.service = Some(service),
            Message::Lost => self.pops.service = None,
            Message::Level(level) => self.look_at_level(level),
            Message::Take => {
                if self.pops.has_offer() {
                    let words = fl!("panel-pop-power-saver-on");
                    let pop = Pop::words(Icon::Leaf, Ink::Accent, words);
                    self.pops.show(Kind::Saves, pop, now);
                    return self.act(Whole::PowerMode(Mode::Saver));
                }
            }
            Message::Act(action) => {
                if let Some(note) = self.put_away_open() {
                    return self.act_on(note, action);
                }
            }
            Message::Show => {
                if let Some(note) = self.put_away_open() {
                    return self.answer(note);
                }
            }
            Message::Dismiss => {
                if let Some(note) = self.put_away_open() {
                    self.notes.inbox.take(note.id);
                    return self.end_notes(vec![note.id], Why::Dismissed);
                }
            }
        }
        Task::none()
    }

    /// Closes the notification that is open, since somebody did something about it.
    fn put_away_open(&mut self) -> Option<Note> {
        let note = self.pops.opened.clone()?;
        self.close();
        let is_it = |shown: &Shown<(Note, usize)>| shown.what.0.id == note.id;
        self.pops.note.take_if(|shown| is_it(shown));
        Some(note)
    }

    // What there is to tell

    /// Shows news in the place of the clock, unless something that is open shows it already.
    fn pop(&mut self, kind: Kind, pop: Pop) {
        let is_known = match kind {
            Kind::Volume | Kind::Microphone => self.shows(Applet::Sound),
            Kind::Layout => self.shows(Applet::InputSource),
            Kind::Charge | Kind::Saves => self.shows(Applet::Battery),
            Kind::Quiet => self.shows(Applet::Notifications),
            Kind::Airplane => self.shows(Applet::Network),
            Kind::Screen | Kind::KeyboardLight | Kind::Touchpad => false,
        };
        if self.panel.shows_volume && !is_known && !self.shows(Applet::QuickMenu) {
            self.pops.show(kind, pop, self.now);
        }
    }

    pub fn look_at_sound(&mut self) {
        let sound = &self.quick.sound;
        let is_muted = sound.muted(Direction::Output) == Some(true);
        let known = &mut self.pops.known;
        if let Some(volume) = sound.volume()
            && changes(&mut known.volume, (volume, is_muted))
        {
            let spot = sound.spot();
            let spot = spot.filter(|spot| spot.kind == SpotKind::Headphones);
            let icon = match &spot {
                Some(_) if !is_muted => Icon::Headphones,
                _ => Icon::of_volume(volume, is_muted),
            };
            let name = spot.map_or_else(String::new, |spot| spot.short_title().into_owned());
            let volume = if is_muted { 0 } else { volume };
            let mut pop = Pop::amount(icon, Amount::Part(volume), name);
            if is_muted {
                pop.ink = Ink::Quiet;
            }
            self.pop(Kind::Volume, pop);
        }
        let is_deaf = self.quick.sound.muted(Direction::Input);
        if let Some(is_deaf) = is_deaf
            && changes(&mut self.pops.known.is_deaf, is_deaf)
        {
            let pop = if is_deaf {
                Pop::words(Icon::MicrophoneOff, Ink::Danger, fl!("panel-pop-mic-off"))
            } else {
                Pop::words(Icon::Microphone, Ink::Text, fl!("panel-pop-mic-on"))
            };
            self.pop(Kind::Microphone, pop);
        }
    }

    fn look_at_level(&mut self, level: Level) {
        let known = &mut self.pops.known;
        match level {
            Level::Screen(percent) => {
                if changes(&mut known.screen, percent) {
                    let pop = Pop::amount(Icon::Brightness, Amount::Part(percent), "");
                    self.pop(Kind::Screen, pop);
                }
            }
            Level::Keyboard(step, steps) => {
                if changes(&mut known.keyboard, step) {
                    self.pop(Kind::KeyboardLight, light(step, steps));
                }
            }
        }
    }

    pub fn look_at_radios(&mut self) {
        if let Some(airplane) = self.quick.system.airplane()
            && changes(&mut self.pops.known.airplane, airplane)
        {
            let pop = if airplane {
                Pop::words(Icon::Airplane, Ink::Accent, fl!("panel-pop-airplane-on"))
            } else {
                Pop::words(Icon::AirplaneOff, Ink::Quiet, fl!("panel-pop-airplane-off"))
            };
            self.pop(Kind::Airplane, pop);
        }
        // Whether power can be saved may be known only now
        if self.pops.shows()
            && let Some(battery) = self.batteries.own.as_ref().filter(|it| it.is_low())
        {
            let pop = self.charge(battery);
            self.pops.correct(Kind::Charge, pop, self.now);
        }
    }

    pub fn look_at_layout(&mut self, source: usize) -> Task<Whole> {
        if !changes(&mut self.pops.known.layout, source) || self.sources.len() < 2 {
            return Task::none();
        }
        let pop = self.layout_pop(source);
        self.pop(Kind::Layout, pop);
        self.find_layouts()
    }

    /// Once the full names are known
    pub fn name_layout(&mut self) {
        let pop = self.layout_pop(self.source);
        self.pops.correct(Kind::Layout, pop, self.now);
    }

    fn layout_pop(&self, source: usize) -> Pop {
        let name = self.sources.get(source).map(|source| {
            let known = self.layouts.iter().find(|layout| layout.source == *source);
            known.map_or_else(|| source.layout.to_uppercase(), |it| it.name.clone())
        });
        Pop::words(Icon::Languages, Ink::Accent, name.unwrap_or_default())
    }

    pub fn look_at_charge(&mut self) {
        let Some(battery) = &self.batteries.own else {
            return;
        };
        let pop = self.charge(battery);
        let is_plugged_in = battery.is_plugged_in();
        let known = &mut self.pops.known;
        let before = known.is_low;
        let is_lower = changes(&mut known.is_low, urgency(battery)) && known.is_low > before;
        let is_plugged_now = changes(&mut known.is_plugged_in, is_plugged_in) && is_plugged_in;
        if is_plugged_now || is_lower {
            self.pop(Kind::Charge, pop);
        } else if self.pops.known.is_low > Some(0) || is_plugged_in {
            self.pops.correct(Kind::Charge, pop, self.now);
        } else if matches!(&self.pops.pop, Some(shown) if shown.what.0 == Kind::Charge) {
            // It was unplugged again
            self.pops.pop = None;
        }
    }

    fn charge(&self, battery: &Battery) -> Pop {
        let percent = battery.percent.round() as u32;
        if battery.is_plugged_in() {
            let words = match (battery.flow, battery.left) {
                (Flow::Full, _) => fl!("panel-battery-full"),
                (Flow::Charging, Some(left)) => {
                    let left = SignedDuration::try_from(left).unwrap_or_default();
                    let full = self.time.checked_add(left);
                    let full = full.unwrap_or_else(|_| self.time.clone());
                    let time = self.formats.time(full.datetime(), false);
                    fl!("panel-pop-battery-full-at", time = time.as_str())
                }
                (Flow::Waiting, _) => fl!("panel-pop-battery-not-charging"),
                _ => String::new(),
            };
            return Pop::amount(battery.icon(), Amount::Part(percent), words);
        }
        let words = match battery.left {
            Some(left) => {
                let duration = minutes(&self.formats, left);
                fl!("panel-battery-left", duration = duration.as_str())
            }
            None => {
                let shown = self.formats.number(i64::from(percent), 0);
                fl!("panel-pop-battery-percent-left", percent = shown.as_str())
            }
        };
        let power = self.quick.system.power.as_ref();
        let can_save = power
            .is_some_and(|power| power.modes.contains(&Mode::Saver) && power.mode != Mode::Saver);
        Pop {
            offer: can_save.then(|| fl!("panel-pop-save-power")),
            ..Pop::words(battery.icon(), Ink::Danger, words)
        }
    }

    pub fn look_at_quiet(&mut self) {
        let is_quiet = self.quiet.is_on;
        if !changes(&mut self.pops.known.is_quiet, is_quiet) {
            return;
        }
        let pop = if is_quiet {
            let quiet = quiet::look().unwrap_or(self.quiet);
            let until = quiet.until.and_then(|until| i64::try_from(until).ok());
            let until = until.and_then(|until| jiff::Timestamp::from_second(until).ok());
            let words = match (quiet.by, until) {
                (Some(Cause::Sharing), _) => fl!("panel-pop-quiet-sharing"),
                (_, Some(until)) => {
                    let time = self.clock_time(until);
                    fl!("panel-pop-quiet-until", time = time.as_str())
                }
                _ => fl!("panel-pop-dnd-on"),
            };
            Pop::words(Icon::DoNotDisturb, Ink::Accent, words)
        } else {
            Pop::words(Icon::Bell, Ink::Quiet, fl!("panel-pop-dnd-off"))
        };
        self.pop(Kind::Quiet, pop);
    }

    pub fn look_at_touchpad(&mut self) {
        let is_off = pointing::touchpad_is_off();
        if changes(&mut self.pops.known.touchpad_off, is_off) {
            let pop = if is_off {
                Pop::words(Icon::Touchpad, Ink::Danger, fl!("panel-pop-touchpad-off"))
            } else {
                Pop::words(Icon::Touchpad, Ink::Text, fl!("panel-pop-touchpad-on"))
            };
            self.pop(Kind::Touchpad, pop);
        }
    }

    // Notifications

    pub fn note_arrived(&mut self, note: Note) {
        // COSMIC shows those that it receives
        let is_wanted = self.pops.service.is_some() && !self.quiet.is_on;
        if !is_wanted || self.shows(Applet::Notifications) {
            return;
        }
        match &mut self.pops.opened {
            Some(opened) if opened.id == note.id => {
                *opened = note.clone();
                self.pops.add(note, self.now);
                self.draws = true;
            }
            Some(_) => {
                self.pops.next.retain(|next| next.id != note.id);
                self.pops.next.push(note);
            }
            None => self.pops.add(note, self.now),
        }
    }

    /// Its app took it back, or it was cleared in the list.
    pub fn note_gone(&mut self, id: u32) {
        self.pops.next.retain(|note| note.id != id);
        self.pops.note.take_if(|shown| shown.what.0.id == id);
        if self.pops.opened.as_ref().is_some_and(|note| note.id == id) {
            self.close();
        }
    }

    pub fn open_note(&mut self, window: window::Id) {
        let Some(note) = &self.pops.note else {
            return;
        };
        self.pops.opened = Some(note.what.0.clone());
        self.hub.closed();
        let opened = Opened {
            place: Place::Middle,
            applet: Applet::Centre,
        };
        self.unfold(window, opened);
    }

    /// A click on a notification: its app gets to know, or comes to the front.
    pub fn answer(&mut self, note: Note) -> Task<Whole> {
        if self.pops.service.is_some() && note.actions.iter().any(|(id, _)| id == DEFAULT) {
            return self.act_on(note, DEFAULT.to_owned());
        }
        self.notes.inbox.take(note.id);
        let gone = self.end_notes(vec![note.id], Why::Dismissed);
        Task::batch([gone, self.show_app(note)])
    }

    /// Tells the app what was chosen, with the permission to bring its window to the front.
    fn act_on(&mut self, note: Note, action: String) -> Task<Whole> {
        let (Some(service), Some(screen)) = (self.pops.service.clone(), self.screens.first())
        else {
            return Task::none();
        };
        let id = self.pointing.open.map_or(screen.window, |(at, _)| at);
        let (sender, receiver) = tokio::sync::oneshot::channel();
        let sender = Mutex::new(Some(sender));
        let sink = ActivationTokenSink::callback(move |state| {
            let token = match state {
                XdgActivationTokenV1State::Ready(token) => Some(token.token().to_owned()),
                _ => None,
            };
            if let Some(sender) = sender.lock().ok().and_then(|mut sender| sender.take()) {
                // Nobody waits any more if it took too long
                let _ = sender.send(token);
            }
        });
        if !note.stays {
            self.notes.inbox.take(note.id);
        }
        let act = async move {
            let token = tokio::time::timeout(TOKEN, receiver).await;
            let token = token.ok().and_then(Result::ok).flatten();
            service.clone().act(note.id, action, token).await;
            if !note.stays {
                service.end(vec![note.id], Why::Dismissed).await;
            }
        };
        Task::batch([
            Task::done(Whole::RequestActivationToken { id, sink }),
            Task::perform(act, |()| Whole::Nothing),
        ])
    }

    /// Tells the apps of notifications that these are gone.
    pub fn end_notes(&self, ids: Vec<u32>, why: Why) -> Task<Whole> {
        if ids.is_empty() {
            return Task::none();
        }
        match self.pops.service.clone() {
            Some(service) => Task::perform(service.end(ids, why), |()| Whole::Nothing),
            None => Task::perform(banners::close(ids), |()| Whole::Nothing),
        }
    }

    // On screen

    /// Lets go of what has been there for long enough.
    pub fn tidy_pops(&mut self) -> Task<Whole> {
        let over = self.pops.tidy(self.now);
        self.end_notes(over, Why::Over)
    }

    /// Gives the place of the clock to what is next, or back to the clock.
    pub fn turn_pops(&mut self) {
        if !self.is_seen(Applet::Centre) {
            self.pops.let_go(self.now);
        }
        // Above a window in full screen, news leaves as it is
        let leaves = |screen: &Screen| screen.is_raised;
        if !self.pops.shows_news() && self.hub.at.is_none() && self.screens.iter().any(leaves) {
            return;
        }
        let has_place = self.hub.at.is_none() && !self.arranges;
        self.draws |= self.pops.turn(has_place, self.now);
    }

    /// What is in the middle of the panel: the clock, or what has its place now
    pub fn middle(&self, screen: &Screen) -> Element<'_, Whole> {
        let (face, shows) = self.pops.on_screen(self.now);
        let kit = self.kit.faded(shows);
        let content = match face {
            Face::Clock => self.clock(kit, screen),
            Face::Pop(_, pop) => {
                let part = self.pops.amount.at(self.now);
                kit.pop(pop, part, Whole::Pops(Message::Take))
            }
            Face::Note(note, more) => {
                let menu = screen.menu_at(Place::Middle, self.now);
                let is_open = self.pops.opened.is_some();
                let open = menu.filter(|_| is_open).map_or(0.0, |(_, open)| open.wide);
                let about = self.about(note);
                let title = if note.title.is_empty() {
                    &note.app
                } else {
                    &note.title
                };
                let banner = Banner {
                    picture: note.picture.as_ref(),
                    title,
                    words: &note.words,
                    about: &about,
                    more: *more,
                };
                kit.banner(&banner, open)
            }
        };
        // It heads for the width of what comes, also while the old one still shows
        let fit = match (&self.pops.face, face) {
            (Face::Clock, Face::Clock) => Fit::Rest,
            (Face::Clock, _) => Fit::BackToRest,
            (Face::Pop(_, pop), _) => Fit::Wide(kit.pop_width(pop)),
            (Face::Note(..), _) => Fit::Wide(NOTE),
        };
        let content = Stretch::new(content, self.pops.count, fit);
        let press = Whole::Open(screen.window, Place::Middle, Applet::Centre);
        self.kit.hub_clock(content, press)
    }

    /// "9:41 PM"
    fn clock_time(&self, time: jiff::Timestamp) -> String {
        let time = time.to_zoned_datetime(self.time.time_zone().clone());
        self.formats.time(time.datetime(), false)
    }

    /// "Messages · 9:41 PM"
    fn about(&self, note: &Note) -> String {
        let time = jiff::Timestamp::try_from(note.time);
        let time = time.map_or_else(|_| String::new(), |time| self.clock_time(time));
        if note.app.is_empty() || note.title.is_empty() || note.app == note.title {
            time
        } else {
            format!("{} · {time}", note.app)
        }
    }

    /// What is below the line of the notification that is open
    pub fn note_menu(&self, note: &Note) -> (Element<'_, Whole>, f32) {
        let own = note.actions.iter().filter(|(id, _)| id != DEFAULT);
        let own = own.take(3).map(|(id, name)| {
            let act = Whole::Pops(Message::Act(id.clone()));
            (name.clone(), act)
        });
        let mut actions: Vec<_> = own.collect();
        if actions.is_empty() {
            actions = vec![
                (fl!("panel-pop-note-open"), Whole::Pops(Message::Show)),
                (fl!("panel-pop-note-dismiss"), Whole::Pops(Message::Dismiss)),
            ];
        }
        // Next to its line there is room already, unless that is a piece of its own
        let (near, far) = match self.panel.menus {
            Menus::Whole => (2.0, 14.0),
            Menus::Pieces => (12.0, 14.0),
        };
        let room = match self.panel.edge {
            Edge::Top => (near, far),
            Edge::Bottom => (far, near),
        };
        let menu = self.menu_kit.banner_menu(&note.words, actions, room);
        (menu, NOTE + 8.0)
    }
}

/// The steps of a keyboard's light have names if there are only a few
fn light(step: u32, steps: u32) -> Pop {
    let name = match (step, steps) {
        (0, _) => fl!("panel-pop-kbd-off"),
        (_, 1) => fl!("panel-pop-kbd-on"),
        (1, 2 | 3) => fl!("panel-pop-kbd-low"),
        (2, 3) => fl!("panel-pop-kbd-medium"),
        (2, 2) | (3, 3) => fl!("panel-pop-kbd-high"),
        _ => {
            let percent = (step * 100).checked_div(steps).unwrap_or(0);
            return Pop::amount(Icon::KeyboardLight, Amount::Part(percent), "");
        }
    };
    let icon = if step == 0 {
        Icon::KeyboardLightOff
    } else {
        Icon::KeyboardLight
    };
    Pop::amount(icon, Amount::Step(step, steps), name)
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;

    fn note(id: u32) -> Note {
        Note {
            id,
            app: "Mail".to_owned(),
            desktop: None,
            title: String::new(),
            words: String::new(),
            picture: None,
            time: SystemTime::UNIX_EPOCH,
            actions: Vec::new(),
            rank: Rank::Normal,
            shows: 5000,
            is_brief: id == 9,
            stays: false,
        }
    }

    #[test]
    fn the_first_time_is_no_change() {
        let mut known = None;
        assert!(!changes(&mut known, 40));
        assert!(!changes(&mut known, 40));
        assert!(changes(&mut known, 45));
    }

    #[test]
    fn news_comes_before_a_notification_and_then_that_is_back() {
        let mut pops = Pops::new();
        let now = Instant::now();
        pops.add(note(1), now);
        assert!(pops.turn(true, now) && pops.has_note());
        pops.show(Kind::Touchpad, light(1, 3), now);
        assert!(pops.turn(true, now) && !pops.has_note());
        let later = now + SHOWS;
        assert!(pops.tidy(later).is_empty());
        assert!(pops.turn(true, later) && pops.has_note());
        // It has at least some time left
        assert!(pops.until() >= Some(later + AGAIN));
    }

    #[test]
    fn those_that_come_together_are_counted_once() {
        let mut pops = Pops::new();
        let now = Instant::now();
        for id in [1, 2, 2, 3] {
            pops.add(note(id), now);
        }
        assert_eq!(pops.note.as_ref().map(|shown| shown.what.1), Some(2));
    }

    #[test]
    fn what_comes_while_one_is_open_waits() {
        let mut pops = Pops::new();
        let now = Instant::now();
        pops.add(note(1), now);
        pops.opened = Some(note(1));
        pops.next.push(note(2));
        let long = now + Duration::from_secs(60);
        assert!(pops.tidy(long).is_empty() && pops.opened.is_some());
        pops.let_go(long);
        assert_eq!(pops.note.as_ref().map(|shown| shown.what.0.id), Some(2));
    }

    #[test]
    fn brief_ones_are_not_kept() {
        let mut pops = Pops::new();
        let now = Instant::now();
        pops.add(note(9), now);
        assert_eq!(pops.tidy(now + Duration::from_secs(60)), [9]);
    }

    #[test]
    fn time_left_reads_like_words() {
        let en = bluecosm_shell::i18n::loader_for("en");
        let en_fmt = bluecosm_core::locale::region::Formats::of("en_US", None);
        assert_eq!(
            minutes_with(&en, &en_fmt, Duration::from_secs(25 * 60)),
            "25 minutes"
        );
        assert_eq!(
            minutes_with(&en, &en_fmt, Duration::from_secs(50)),
            "1 minute"
        );
        assert_eq!(
            minutes_with(&en, &en_fmt, Duration::from_secs(80 * 60)),
            "1 h 20 min"
        );

        let de = bluecosm_shell::i18n::loader_for("de");
        let de_fmt = bluecosm_core::locale::region::Formats::of("de_DE", None);
        assert_eq!(
            minutes_with(&de, &de_fmt, Duration::from_secs(25 * 60)),
            "25 Minuten"
        );
        assert_eq!(
            minutes_with(&de, &de_fmt, Duration::from_secs(50)),
            "1 Minute"
        );
        assert_eq!(
            minutes_with(&de, &de_fmt, Duration::from_secs(80 * 60)),
            "1 h 20 min"
        );
    }
}
