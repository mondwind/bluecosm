//! The hub: when it opens and closes, and the tabs that are in it.
//!
//! Opened by pointing, it closes once the pointer has left, and other windows keep the keyboard. After a
//! click in it, or if a key opened it, it stays until Escape or a click somewhere else.

mod month;
mod music;
mod timer;
mod todo;
mod weather;

use std::time::{Duration, Instant};

use bluecosm_shell::{
    hub::{Action, First, HEIGHT, Setup, Spot, Tab, Tabs},
    islands::{self, Middle},
    kit::{Colors, Icon},
    motion::{Motion, Slide},
    panel::{Applet, Edge, Place},
    players::{self, Song, Wish},
    timer::{Stopwatch, Timer},
    todo::Todo,
    weather::{Forecast, Place as Somewhere},
};
use iced::{
    Alignment, Element, Length, Task, Theme, border,
    widget::{button, column, container},
    window,
};
use jiff::{Timestamp, civil::Date};

use super::{Bar, Opened};

/// How long the pointer is on the clock before the hub opens, and gone before it closes
const OPENS: Duration = Duration::from_millis(130);
const CLOSES: Duration = Duration::from_millis(320);
/// How long it shows that the time is up if nobody points at it
const SHOWS: Duration = Duration::from_secs(10);
/// How long a tab takes to come in, in milliseconds, and from how far beside
const TURN: u64 = 380;
const ASIDE: f32 = 36.0;
/// From the edge of the hub to what is in it
const INSET: f32 = 28.0;
/// The field for a new entry of the to-do list, or for a town
const FIELD: &str = "hub-to-do";

const BODY: f32 = 13.0;
const SMALL: f32 = 12.0;

pub struct Hub {
    pub tab: Tab,
    /// The display that it is open on
    pub at: Option<window::Id>,
    /// Whether it stays when the pointer leaves
    pub is_held: bool,
    /// Whether pointing opened it and the clock wasn't clicked since
    is_fresh: bool,
    /// Whether somebody has seen it since it opened. It also opens by itself when the time is up.
    is_seen: bool,
    /// Counts what it waits for, so that only the last one happens
    waits: u32,
    /// What the pointer is on
    pub spot: Option<Spot>,
    turn: Motion,
    from_right: bool,
    pub song: Option<Song>,
    pub timer: Timer,
    watch: Stopwatch,
    /// Whether the stopwatch shows instead of the timer
    shows_watch: bool,
    todo: Todo,
    words: String,
    /// The first day of the month that shows, and the day that is chosen. None is today.
    month: Option<Date>,
    day: Option<Date>,
    pub weather: weather::Weather,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Key {
    Left,
    Right,
    Down,
    Space,
}

#[derive(Debug, Clone)]
pub enum Message {
    Middle(window::Id, Middle),
    /// The time to open or close has come, if nothing else happened since
    Open(window::Id, u32),
    Close(u32),
    Tabs(Action),
    Key(Key),
    /// Opens it, or closes it if it is open
    Toggle,
    Song(Option<Song>),
    Ask(Wish),
    Press,
    Minutes(u32),
    Cancel,
    ShowWatch(bool),
    PressWatch,
    LapOrClear,
    TimeIsUp,
    Type(String),
    Add,
    Tick(usize),
    TurnDay(usize),
    ClearDone,
    Month(i32),
    Day(Option<Date>),
    Forecast(Result<Forecast, String>),
    /// The hour that the pointer is on
    Hour(usize),
    ChangePlace,
    KeepPlace,
    TypePlace(String),
    FindPlace,
    Places(Result<Vec<Somewhere>, String>),
    ChoosePlace(usize),
}

impl Hub {
    pub fn new() -> Self {
        Self {
            tab: Tab::Calendar,
            at: None,
            is_held: false,
            is_fresh: false,
            is_seen: false,
            waits: 0,
            spot: None,
            turn: Motion::new(1.0, TURN),
            from_right: true,
            song: None,
            timer: Timer::default(),
            watch: Stopwatch::default(),
            shows_watch: false,
            todo: Todo::read(),
            words: String::new(),
            month: None,
            day: None,
            weather: weather::Weather::default(),
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.at.is_some() && self.turn.is_moving(now)
    }

    fn wait(
        &mut self,
        time: Duration,
        message: impl FnOnce(u32) -> Message,
    ) -> Task<super::Message> {
        self.waits += 1;
        let message = super::Message::Hub(message(self.waits));
        Task::perform(tokio::time::sleep(time), move |()| message)
    }

    fn first(&self, setup: &Setup) -> Option<Tab> {
        let tabs = setup.tabs();
        let going_on = || {
            if self.timer.is_on() || self.timer.is_done() || self.watch.runs() {
                Tab::Timer
            } else if self.song.as_ref().is_some_and(|song| song.is_playing) {
                Tab::Music
            } else {
                Tab::Calendar
            }
        };
        let wanted = match setup.first {
            First::GoingOn => going_on(),
            First::LastUsed => self.tab,
            First::Always(tab) => tab,
        };
        let found = tabs.iter().find(|tab| **tab == wanted);
        found.or(tabs.first()).copied()
    }

    /// Whether seconds that go by can be seen
    pub fn counts(&self, setup: &Setup) -> bool {
        let is_shown =
            setup.has(Tab::Timer) && (setup.timer || self.at.is_some() && self.tab == Tab::Timer);
        is_shown && (self.timer.runs() || self.watch.runs())
    }

    /// What the closed hub shows of the timer or the stopwatch
    pub fn glance(&self) -> Option<String> {
        use bluecosm_shell::timer::clock;
        let now = Timestamp::now();
        if self.timer.is_done() {
            Some("Done".to_owned())
        } else if self.timer.is_on() {
            Some(clock(self.timer.left(now), true))
        } else {
            let passed = || clock(self.watch.passed(now), false);
            self.watch.runs().then(passed)
        }
    }

    pub fn closed(&mut self) {
        if self.at.take().is_none() {
            return;
        }
        self.waits += 1;
        self.is_held = false;
        self.is_fresh = false;
        self.spot = None;
        self.todo.forget();
        self.weather.closed();
        if self.is_seen && self.timer.is_done() && self.tab == Tab::Timer {
            self.timer.cancel();
        }
    }
}

/// What changes nothing that can be seen, or says so itself
pub fn is_quiet(message: &Message) -> bool {
    matches!(
        message,
        Message::Middle(..)
            | Message::Open(..)
            | Message::Close(_)
            | Message::Key(_)
            | Message::Song(_)
    )
}

impl Bar {
    fn open_hub(&mut self, window: window::Id, tab: Option<Tab>) {
        let setup = &self.panel.hub;
        let Some(tab) = tab
            .filter(|tab| setup.has(*tab))
            .or_else(|| self.hub.first(setup))
        else {
            return;
        };
        let now = self.now;
        let opened = Opened {
            place: Place::Middle,
            applet: Applet::Centre,
        };
        for screen in &mut self.screens {
            if screen.window != window {
                screen.open.go(0.0, now);
                continue;
            }
            if screen.menu != Some(opened) {
                screen.open.jump(0.0);
            }
            screen.menu = Some(opened);
            screen.open.go(1.0, now);
        }
        self.quick.tidy();
        self.hub.tab = tab;
        self.hub.turn.jump(1.0);
        self.hub.at = Some(window);
        self.hub.is_seen = true;
        self.hub.spot = None;
        (self.hub.month, self.hub.day) = (None, None);
        self.draws = true;
    }

    fn turn_to(&mut self, tab: Tab) {
        if tab != self.hub.tab {
            self.hub.from_right = self.panel.hub.is_after(tab, self.hub.tab);
            self.hub.tab = tab;
            self.hub.turn.restart(0.0, 1.0, self.now);
            self.draws = true;
        }
    }

    /// The display with the window in use
    fn window_in_use(&self) -> Option<window::Id> {
        let in_use = self.desk.windows.iter().find(|window| window.is_active);
        let has_it =
            |display: &str| in_use.is_some_and(|window| window.areas.contains_key(display));
        let screen = self.screens.iter().find(|screen| has_it(&screen.display));
        Some(screen.or(self.screens.first())?.window)
    }

    /// The first click after pointing opened it keeps it open, since many people point and click in one go.
    pub fn click_clock(&mut self, window: window::Id) {
        self.hub.waits += 1;
        if self.hub.at != Some(window) {
            self.open_hub(window, None);
            self.hub.is_held = true;
        } else if self.hub.is_fresh {
            self.hub.is_fresh = false;
            self.hub.is_held = true;
        } else {
            self.close();
        }
    }

    pub fn update_hub(&mut self, message: Message) -> Task<super::Message> {
        let now = self.now;
        let time = Timestamp::now();
        let today = self.time.date();
        match message {
            Message::Middle(window, Middle::Enter) => {
                self.hub.waits += 1;
                self.hub.is_seen = true;
                let opens = self.panel.hub.opens_by_pointing && !self.arranges;
                if opens && !self.has_open_menu() {
                    return self.hub.wait(OPENS, |wait| Message::Open(window, wait));
                }
            }
            Message::Middle(window, Middle::Leave) => {
                self.hub.waits += 1;
                if self.hub.at == Some(window) && !self.hub.is_held {
                    return self.hub.wait(CLOSES, Message::Close);
                }
            }
            Message::Middle(_, Middle::Press) => {
                if self.hub.at.is_some() {
                    self.hub.is_held = true;
                    self.hub.is_fresh = false;
                }
            }
            Message::Open(window, wait) => {
                if wait == self.hub.waits && !self.has_open_menu() && !self.arranges {
                    self.open_hub(window, None);
                    self.hub.is_fresh = true;
                }
            }
            Message::Close(wait) => {
                if wait == self.hub.waits && !self.hub.is_held {
                    self.close();
                }
            }
            Message::Tabs(Action::Point(spot)) => self.hub.spot = spot,
            Message::Tabs(Action::Open(Spot::Tab(tab))) => self.turn_to(tab),
            Message::Tabs(Action::Open(Spot::Settings)) => {
                return self.act(super::Message::Settings("panel"));
            }
            Message::Key(key) => return self.press_key(key),
            Message::Toggle => {
                if self.hub.at.is_some() {
                    self.close();
                } else if let Some(window) = self.window_in_use().filter(|_| !self.arranges) {
                    self.open_hub(window, None);
                    self.hub.is_held = true;
                    self.hub.spot = Some(Spot::Tab(self.hub.tab));
                }
            }
            Message::Song(song) => {
                let is_open = self.hub.at.is_some() && self.hub.tab == Tab::Music;
                let glance = |song: &Option<Song>| {
                    let playing = song.as_ref().filter(|song| song.is_playing);
                    playing.map(|song| song.title.clone())
                };
                self.draws = is_open || glance(&song) != glance(&self.hub.song);
                self.hub.song = song;
            }
            Message::Ask(wish) => {
                if let Some(song) = &mut self.hub.song {
                    let asked = song.clone();
                    song.expect(&wish, now);
                    return Task::perform(players::ask(asked, wish), super::text_of);
                }
            }
            Message::Press => {
                self.hub.timer.press(time);
                return self.follow_timer();
            }
            Message::Minutes(minutes) => {
                self.hub.timer.set(minutes, time);
                return self.follow_timer();
            }
            Message::Cancel => self.hub.timer.cancel(),
            Message::ShowWatch(shows) => self.hub.shows_watch = shows,
            Message::PressWatch => self.hub.watch.press(time),
            Message::LapOrClear => self.hub.watch.lap_or_clear(time),
            Message::TimeIsUp => return self.look_at_timer(),
            Message::Type(words) => self.hub.words = words,
            Message::Add => {
                if self.hub.todo.add(&self.hub.words, today) {
                    self.hub.words.clear();
                    self.write_todo();
                }
            }
            Message::Tick(index) => {
                self.hub.todo.tick(index);
                self.write_todo();
            }
            Message::TurnDay(index) => {
                self.hub.todo.turn_day(index, today);
                self.write_todo();
            }
            Message::ClearDone => {
                self.hub.todo.clear_or_undo();
                self.write_todo();
            }
            Message::Month(by) => self.turn_month(by),
            Message::Forecast(answer) => self.take_forecast(answer),
            Message::Hour(hour) => self.hub.weather.hour = hour,
            Message::ChangePlace => {
                self.hub.weather.closed();
                self.hub.weather.chooses = true;
                return iced::widget::operation::focus(FIELD);
            }
            Message::KeepPlace => self.hub.weather.chooses = false,
            Message::TypePlace(words) => self.hub.weather.words = words,
            Message::FindPlace => return self.find_place(),
            Message::Places(answer) => self.take_places(answer),
            Message::ChoosePlace(index) => self.choose_place(index),
            Message::Day(day) => {
                self.hub.day = day;
                self.hub.month = day.map(Date::first_of_month);
            }
        }
        Task::none()
    }

    fn press_key(&mut self, key: Key) -> Task<super::Message> {
        if self.hub.at.is_none() {
            return Task::none();
        }
        match key {
            Key::Left | Key::Right => {
                self.turn_to(self.panel.hub.beside(self.hub.tab, key == Key::Right));
                // Nobody points at it, so it says its name by itself
                self.hub.spot = Some(Spot::Tab(self.hub.tab));
                self.draws = true;
            }
            Key::Down if matches!(self.hub.tab, Tab::Todo | Tab::Weather) => {
                return iced::widget::operation::focus(FIELD);
            }
            Key::Space if self.hub.tab == Tab::Music => {
                self.draws = true;
                return self.update_hub(Message::Ask(Wish::PlayOrPause));
            }
            Key::Space if self.hub.tab == Tab::Timer => {
                self.draws = true;
                return self.update_hub(if self.hub.shows_watch {
                    Message::PressWatch
                } else {
                    Message::Press
                });
            }
            Key::Down | Key::Space => {}
        }
        Task::none()
    }

    fn write_todo(&self) {
        if let Err(why) = self.hub.todo.write() {
            eprintln!("The to-do list can't be kept: {why}");
        }
    }

    /// Comes back when the time is up.
    fn follow_timer(&self) -> Task<super::Message> {
        if !self.hub.timer.runs() {
            return Task::none();
        }
        let left = self.hub.timer.left(Timestamp::now());
        Task::perform(tokio::time::sleep(left), |()| {
            super::Message::Hub(Message::TimeIsUp)
        })
    }

    /// Shows that the time is up, if it is. It may have been changed since, or the computer slept.
    pub fn look_at_timer(&mut self) -> Task<super::Message> {
        if !self.hub.timer.finish(Timestamp::now()) {
            return Task::none();
        }
        ring();
        self.draws = true;
        self.hub.shows_watch = false;
        if !self.panel.hub.has(Tab::Timer) {
            return Task::none();
        }
        if self.hub.at.is_some() {
            // Something else may be in use there
            if !self.hub.is_held {
                self.turn_to(Tab::Timer);
            }
        } else if !self.has_open_menu()
            && !self.arranges
            && let Some(window) = self.window_in_use()
        {
            self.open_hub(window, Some(Tab::Timer));
            self.hub.is_seen = false;
            return self.hub.wait(SHOWS, Message::Close);
        }
        Task::none()
    }

    pub fn hub_kit(&self) -> Colors {
        self.hub_kit
    }

    /// Everything that opens: the tabs beside the clock, and the one that is open
    pub fn hub(&self, open: f32) -> (Element<'_, super::Message>, f32) {
        let kit = self.hub_kit;
        let setup = &self.panel.hub;
        let tabs = Tabs {
            kit,
            setup,
            tab: self.hub.tab,
            open,
            on: |action| super::Message::Hub(Message::Tabs(action)),
        };
        let content = match self.hub.tab {
            Tab::Music => self.music(kit),
            Tab::Timer => self.timer(kit),
            Tab::Todo => self.todo(kit),
            Tab::Weather => self.weather(kit),
            Tab::Calendar | Tab::Shelf => self.month(kit),
        };
        let (top, bottom) = match self.panel.edge {
            Edge::Top => (14, 22),
            Edge::Bottom => (22, 14),
        };
        let content = container(content.map(super::Message::Hub))
            .padding(
                iced::padding::top(top)
                    .bottom(bottom)
                    .left(INSET)
                    .right(INSET),
            )
            .width(Length::Fill)
            .height(HEIGHT - islands::HEIGHT);
        let aside = if self.hub.from_right { ASIDE } else { -ASIDE };
        let progress = self.hub.turn.at(self.now);
        let content = Slide::new(content, progress, kit.surface_color()).aside(aside);
        let all = match self.panel.edge {
            Edge::Top => column![Element::from(tabs), Element::from(content)],
            Edge::Bottom => column![Element::from(content), Element::from(tabs)],
        };
        (all.into(), setup.width())
    }
}

/// A soft sound, if the usual ones are there
fn ring() {
    const BELL: &str = "/usr/share/sounds/freedesktop/stereo/complete.oga";
    tokio::spawn(async {
        let ring = tokio::process::Command::new("pw-play").arg(BELL).status();
        if let Err(why) = ring.await {
            eprintln!("The timer can't ring: {why}");
        }
    });
}

/// A round button with a symbol
fn round_button<'a>(
    kit: Colors,
    icon: Icon,
    (size, symbol): (f32, f32),
    message: Option<Message>,
) -> Element<'a, Message> {
    let is_on = message.is_some();
    let ink = if is_on { kit.text() } else { kit.dots_color() };
    button(container(kit.sized(icon, ink, symbol)).center(Length::Fill))
        .on_press_maybe(message)
        .padding(0)
        .width(size)
        .height(size)
        .style(move |_: &Theme, status| button::Style {
            background: matches!(status, button::Status::Hovered | button::Status::Pressed)
                .then(|| kit.hover_color().into()),
            border: border::rounded(size / 2.0),
            ..button::Style::default()
        })
        .into()
}

/// A quiet button with words, which are in the accent colour if they are what is chosen
fn word_button<'a>(
    kit: Colors,
    words: impl Into<String>,
    is_on: bool,
    (height, inset): (f32, f32),
    message: Message,
) -> Element<'a, Message> {
    let words = iced::widget::text(words.into())
        .size(if height > 28.0 { BODY } else { SMALL })
        .font(kit.font())
        .wrapping(iced::widget::text::Wrapping::None);
    button(container(words).center_y(Length::Fill))
        .on_press(message)
        .padding([0.0, inset])
        .height(height)
        .style(move |_: &Theme, status| {
            let is_pointed = matches!(status, button::Status::Hovered | button::Status::Pressed);
            button::Style {
                background: is_pointed.then(|| kit.hover_color().into()),
                border: border::rounded(height / 2.0),
                text_color: match is_on {
                    true => kit.accent_color(),
                    false if is_pointed => kit.text(),
                    false => kit.quiet_color(),
                },
                ..button::Style::default()
            }
        })
        .into()
}

/// Strong words, such as the name of a song
fn strong<'a>(kit: Colors, words: String, size: f32) -> Element<'a, Message> {
    iced::widget::text(words)
        .size(size)
        .font(kit.strong())
        .color(kit.text())
        .wrapping(iced::widget::text::Wrapping::None)
        .into()
}

/// What a tab says when there is nothing in it
fn nothing<'a>(kit: Colors, title: &'static str, words: &'static str) -> Element<'a, Message> {
    let words = column![
        strong(kit, title.to_owned(), 15.0),
        kit.words(words, BODY, kit.quiet_color())
    ];
    container(words.spacing(4).align_x(Alignment::Center))
        .center(Length::Fill)
        .into()
}
