//! The hub: the tabs that are in it, and what they do. `pointing` is about when it opens and closes.

#[path = "hub/bluetooth.rs"]
mod bluetooth;
#[path = "hub/month.rs"]
mod month;
#[path = "hub/music.rs"]
mod music;
#[path = "hub/shelf.rs"]
pub mod shelf;
#[path = "hub/timer.rs"]
mod timer;
#[path = "hub/todo.rs"]
mod todo;
#[path = "hub/weather.rs"]
mod weather;

use std::time::{Duration, Instant};

use bluecosm_core::desktop::panel::{Applet, Edge, Menus, Place};
use bluecosm_core::hardware::system::Change;
use bluecosm_core::locale::calendars::Happening;
use bluecosm_core::locale::timer::{Stopwatch, Timer};
use bluecosm_core::locale::todo::Todo;
use bluecosm_core::locale::weather::{Forecast, Place as Somewhere};
use bluecosm_shell::fl;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, Pull, Slide, Spring, part};
use bluecosm_ui::services::players::{self, Song, Wish};
use bluecosm_ui::widgets::hub::{Action, First, Setup, Spot, Tab, Tabs};
use bluecosm_ui::widgets::islands;
use bluecosm_ui::widgets::press::Press;
use iced::{
    Alignment, Color, Element, Length, Task,
    widget::{column, container, row, space},
    window,
};
use jiff::{Timestamp, civil::Date};
use zbus::OwnedObjectPath;

use super::{Bar, Opened};

/// How long it shows that the time is up if nobody points at it
const SHOWS: Duration = Duration::from_secs(10);
/// How a tab comes in, and from how far beside
const TURN: Pull = Pull::firm(0.36);
const ASIDE: f32 = 36.0;
/// The part of that in which the one before it goes, and how far that moves
const GOES: f32 = 0.2;
const AWAY: f32 = 12.0;
/// The corners of the hub
const CORNERS: f32 = 24.0;
/// How far beside its place a part of a tab comes in, and how much of its way is behind it at the start, so
/// that there is something to see all the time
const NEAR: f32 = 18.0;
const AHEAD: f32 = 0.35;
/// How long the minutes count to others, in milliseconds. The same as the line below them.
const COUNT: u64 = 450;
/// The field for a new entry of the to-do list, or for a town
const FIELD: &str = "hub-to-do";

/// The corners of a row to press
const ROUND: f32 = 12.0;

const BODY: f32 = 13.0;
const SMALL: f32 = 12.0;
/// The title of a part of a tab
const HEAD: f32 = 20.0;

/// A part of a tab that makes way for another one, from the side where that belongs
struct Turn {
    way: Spring,
    from_right: bool,
}

impl Turn {
    fn new() -> Self {
        Self {
            way: Spring::new(1.0, TURN),
            from_right: true,
        }
    }

    fn go(&mut self, from_right: bool, now: Instant) {
        self.from_right = from_right;
        self.way.jump(AHEAD);
        self.way.go(1.0, now);
    }

    fn slide<'a>(
        &self,
        kit: Colors,
        content: impl Into<Element<'a, Message>>,
        now: Instant,
    ) -> Element<'a, Message> {
        let from = if self.from_right { NEAR } else { -NEAR };
        let way = self.way.at(now).clamp(0.0, 1.0);
        let slide = Slide::new(content, way, kit.glass_surface());
        slide.aside(from, 0.0).into()
    }
}

pub struct Hub {
    pub tab: Tab,
    /// The display that it is open on
    pub at: Option<window::Id>,
    /// Whether somebody has seen it since it opened. It also opens by itself when the time is up.
    pub is_seen: bool,
    /// What the pointer is on
    pub spot: Option<Spot>,
    turn: Spring,
    /// The tab before this one
    before: Tab,
    from_right: bool,
    pub song: Option<Song>,
    pub timer: Timer,
    watch: Stopwatch,
    /// Whether the stopwatch shows instead of the timer
    shows_watch: bool,
    watch_turn: Turn,
    /// The minutes that show on the way to others that were chosen
    count: Motion,
    todo: Todo,
    words: String,
    /// The first day of the month that shows, and the day that is chosen. None is today.
    month: Option<Date>,
    day: Option<Date>,
    month_turn: Turn,
    day_turn: Turn,
    pub weather: weather::Weather,
    pub dates: month::Dates,
    pub shelf: shelf::Shelf,
    /// The Bluetooth device that the pointer is on, and the one that is being connected or disconnected
    device: Option<OwnedObjectPath>,
    pub busy: Option<OwnedObjectPath>,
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
    Tabs(Action),
    Key(Key),
    /// Opens it, or closes it if it is open
    Toggle,
    Song(Option<Song>),
    Ask(Wish),
    Press,
    Minutes(u32),
    /// The same all at once, so the clock counts to them
    Preset(u32),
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
    /// What happens in the calendar with this address
    Happenings(String, Result<Vec<Happening>, String>),
    /// The hour that the pointer is on
    Hour(usize),
    ChangePlace,
    KeepPlace,
    TypePlace(String),
    FindPlace,
    Places(Result<Vec<Somewhere>, String>),
    ChoosePlace(usize),
    Shelf(shelf::Do),
    PointDevice(Option<OwnedObjectPath>),
    Change(Change),
    /// Opens this page of the settings
    Settings(&'static str),
}

impl Hub {
    pub fn new() -> Self {
        Self {
            tab: Tab::Calendar,
            at: None,
            is_seen: false,
            spot: None,
            turn: Spring::new(1.0, TURN),
            before: Tab::Calendar,
            from_right: true,
            song: None,
            timer: Timer::default(),
            watch: Stopwatch::default(),
            shows_watch: false,
            watch_turn: Turn::new(),
            count: Motion::new(0.0, COUNT),
            todo: Todo::read(),
            words: String::new(),
            month: None,
            day: None,
            month_turn: Turn::new(),
            day_turn: Turn::new(),
            weather: weather::Weather::default(),
            dates: month::Dates::default(),
            shelf: shelf::Shelf::new(),
            device: None,
            busy: None,
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let turns = [&self.watch_turn, &self.month_turn, &self.day_turn];
        let mut ways = turns.iter().map(|turn| turn.way).chain([self.turn]);
        self.at.is_some()
            && (ways.any(|way| way.is_moving(now))
                || self.count.is_moving(now)
                || self.shelf.is_moving(now))
    }

    /// How much this tab shows while another one comes in, from 0 to 1
    pub fn shows(&self, tab: Tab, now: Instant) -> f32 {
        let turn = self.turn.at(now).clamp(0.0, 1.0);
        let comes = if tab == self.tab { turn } else { 0.0 };
        let goes = if tab == self.before { 1.0 - turn } else { 0.0 };
        comes + goes
    }

    fn first(&self, setup: &Setup) -> Tab {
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
        // It may have been taken out
        Some(wanted)
            .filter(|tab| setup.has(*tab))
            .unwrap_or(Tab::Calendar)
    }

    /// Whether seconds that go by can be seen
    pub fn counts(&self, setup: &Setup) -> bool {
        let is_shown =
            setup.has(Tab::Timer) && (setup.timer || self.at.is_some() && self.tab == Tab::Timer);
        is_shown && (self.timer.runs() || self.watch.runs())
    }

    /// What the closed hub shows of the timer or the stopwatch
    pub fn glance(&self) -> Option<String> {
        use bluecosm_core::locale::timer::clock;
        let now = Timestamp::now();
        if self.timer.is_done() {
            Some(fl!("panel-hub-timer-done-glance"))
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
        self.spot = None;
        self.device = None;
        self.todo.forget();
        self.weather.closed();
        self.dates.closed();
        self.shelf.closed();
        if self.is_seen && self.timer.is_done() && self.tab == Tab::Timer {
            self.timer.cancel();
        }
    }
}

/// What changes nothing that can be seen, or says so itself
pub fn is_quiet(message: &Message) -> bool {
    use shelf::Do;
    matches!(
        message,
        Message::Key(_) | Message::Song(_) | Message::Shelf(Do::Drag(_))
    )
}

impl Bar {
    pub fn open_hub(&mut self, window: window::Id, tab: Option<Tab>) {
        let setup = &self.panel.hub;
        let tab = tab.filter(|tab| setup.has(*tab));
        let tab = tab.unwrap_or_else(|| self.hub.first(setup));
        let opened = Opened {
            place: Place::Middle,
            applet: Applet::Centre,
        };
        self.pops.opened = None;
        self.unfold(window, opened);
        self.hub.tab = tab;
        self.hub.turn.jump(1.0);
        self.hub.at = Some(window);
        self.hub.shelf.opened();
        self.hub.is_seen = true;
        self.hub.spot = None;
        (self.hub.month, self.hub.day) = (None, None);
        self.draws = true;
    }

    pub fn turn_to(&mut self, tab: Tab) {
        if tab != self.hub.tab {
            self.hub.from_right = self.panel.hub.is_after(tab, self.hub.tab);
            if self.hub.turn.at(self.now) >= GOES {
                // Otherwise nobody has seen the one that would have come
                self.hub.before = self.hub.tab;
            }
            self.hub.tab = tab;
            self.hub.turn.jump(0.0);
            self.hub.turn.go(1.0, self.now);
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

    pub fn update_hub(&mut self, message: Message) -> Task<super::Message> {
        let now = self.now;
        let time = Timestamp::now();
        let today = self.time.date();
        match message {
            Message::Tabs(Action::Point(spot)) => self.hub.spot = spot,
            Message::Tabs(Action::Open(Spot::Tab(tab))) => {
                // Many people point at the clock and click in one go, so that doesn't close it
                self.pointing.is_fresh |= tab == Tab::Calendar && self.hub.tab != tab;
                self.turn_to(tab);
            }
            Message::Tabs(Action::Open(Spot::Settings)) => {
                return self.act(super::Message::Settings("hub"));
            }
            Message::Settings(page) => return self.act(super::Message::Settings(page)),
            Message::PointDevice(device) => self.hub.device = device,
            Message::Change(change) => return self.ask_bluetooth(change),
            Message::Key(key) => return self.press_key(key),
            Message::Toggle => {
                if self.hub.at.is_some() {
                    self.close();
                } else if let Some(window) = self.window_in_use().filter(|_| !self.arranges) {
                    self.open_hub(window, None);
                    self.pointing.hold();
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
            Message::Preset(minutes) => {
                let left = self.hub.timer.left(time).as_secs_f32() / 60.0;
                self.hub.count.restart(left, minutes as f32, now);
                return self.update_hub(Message::Minutes(minutes));
            }
            Message::Cancel => self.hub.timer.cancel(),
            Message::ShowWatch(shows) => {
                if self.hub.shows_watch != shows {
                    self.hub.shows_watch = shows;
                    self.hub.watch_turn.go(shows, now);
                }
            }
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
            Message::Month(by) => {
                let before = self.shown_day();
                self.turn_month(by);
                self.turn_from(before);
            }
            Message::Forecast(answer) => self.take_forecast(answer),
            Message::Happenings(address, answer) => self.take_happenings(address, answer),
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
            Message::Shelf(wish) => return self.update_shelf(wish),
            Message::Day(day) => {
                let before = self.shown_day();
                self.hub.day = day;
                self.hub.month = day.map(Date::first_of_month);
                self.turn_from(before);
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
        tokio::spawn(self.panel.hub.bell.ring());
        self.draws = true;
        self.hub.shows_watch = false;
        if !self.panel.hub.has(Tab::Timer) {
            return Task::none();
        }
        if self.hub.at.is_some() {
            // Something else may be in use there
            if !self.pointing.is_held {
                self.turn_to(Tab::Timer);
            }
        } else if !self.has_open_menu()
            && !self.arranges
            && let Some(window) = self.window_in_use()
        {
            self.open_hub(window, Some(Tab::Timer));
            self.hub.is_seen = false;
            return self.pointing.wait(SHOWS, super::pointing::Message::Close);
        }
        Task::none()
    }

    /// Everything that opens: the tabs beside the clock, and the one that is open
    pub fn hub(&self, open: f32) -> (Element<'_, super::Message>, f32) {
        let kit = self.menu_kit;
        let tabs_kit = if self.panel.menus == Menus::Pieces {
            self.kit
        } else {
            kit
        };
        let setup = &self.panel.hub;
        let tabs = Tabs {
            kit: tabs_kit,
            setup,
            tab: self.hub.tab,
            is_whole: self.panel.menus == Menus::Whole,
            open,
            on: |action| super::Message::Hub(Message::Tabs(action)),
        };
        let turn = self.hub.turn.at(self.now).clamp(0.0, 1.0);
        let side = if self.hub.from_right { 1.0 } else { -1.0 };
        // The one before goes quickly, to make room
        let (tab, progress, aside) = if turn < GOES {
            (self.hub.before, 1.0 - part(turn, 0.0, GOES), -AWAY * side)
        } else {
            (self.hub.tab, part(turn, GOES, 1.0), ASIDE * side)
        };
        let content = match tab {
            Tab::Music => self.music(kit),
            Tab::Timer => self.timer(kit),
            Tab::Todo => self.todo(kit),
            Tab::Weather => self.weather(kit),
            Tab::Shelf => self.shelf(kit),
            Tab::Bluetooth => self.bluetooth(kit),
            Tab::Calendar => self.month(kit),
        };
        let (side, near, far) = setup.size.insets();
        let (top, bottom) = match self.panel.edge {
            Edge::Top => (near, far),
            Edge::Bottom => (far, near),
        };
        // Its rows go on to the edge of the hub
        let side = if tab == Tab::Shelf { shelf::EDGE } else { side };
        let content = container(content.map(super::Message::Hub))
            .padding(
                iced::padding::top(top)
                    .bottom(bottom)
                    .left(side)
                    .right(side),
            )
            .width(Length::Fill)
            .height(setup.height() - islands::HEIGHT);
        let content = Slide::new(content, progress, kit.glass_surface()).aside(aside, CORNERS);
        let all = match self.panel.edge {
            Edge::Top => column![Element::from(tabs), Element::from(content)],
            Edge::Bottom => column![Element::from(content), Element::from(tabs)],
        };
        let apart = match self.panel.menus {
            Menus::Whole => 0.0,
            Menus::Pieces => islands::APART,
        };
        (all.spacing(apart).into(), setup.width())
    }
}

/// A round button with a symbol
fn round_button<'a>(
    kit: Colors,
    icon: Icon,
    size: (f32, f32),
    message: Option<Message>,
) -> Element<'a, Message> {
    let is_on = message.is_some();
    let ink = if is_on { kit.text() } else { kit.dots_color() };
    Press::round(kit, icon, (ink, ink), size, message).into()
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
    let words = container(words).center_y(height).padding([0.0, inset]);
    let (ink, lit) = if is_on {
        (kit.accent_color(), kit.accent_color())
    } else {
        (kit.quiet_color(), kit.text())
    };
    Press::new(words, message)
        .back(height / 2.0, Color::TRANSPARENT)
        .lit(kit.hover_color())
        .ink(ink, lit)
        .into()
}

/// A row to press, as wide as there is room
fn wide_button<'a>(
    kit: Colors,
    content: impl Into<Element<'a, Message>>,
    (height, inset): (f32, f32),
    message: Message,
) -> Press<'a, Message> {
    let content = container(content).padding([0.0, inset]);
    let content = content.center_y(height).width(Length::Fill);
    let press = Press::new(content, message).back(ROUND, Color::TRANSPARENT);
    press.lit(kit.hover_color())
}

/// The title of a part of a tab, with something right after it and something at its end
fn head<'a>(
    kit: Colors,
    name: impl Into<String>,
    sign: Option<Element<'a, Message>>,
    end: Option<Element<'a, Message>>,
) -> Element<'a, Message> {
    let name = strong(kit, name.into(), 12.5);
    row![name]
        .push(sign)
        .push(space().width(Length::Fill))
        .push(end)
        .spacing(7)
        .height(HEAD)
        .align_y(Alignment::Center)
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
fn nothing<'a>(
    kit: Colors,
    title: impl Into<String>,
    words: impl Into<String>,
) -> Element<'a, Message> {
    let words = column![
        strong(kit, title.into(), 15.0),
        kit.words(words.into(), BODY, kit.quiet_color())
    ];
    container(words.spacing(4).align_x(Alignment::Center))
        .center(Length::Fill)
        .into()
}
