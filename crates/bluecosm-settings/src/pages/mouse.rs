//! The Mouse & touchpad page, which also has the drawing tablets.

use std::{
    collections::HashMap,
    io,
    time::{Duration, Instant},
};

use crate::controls::pen::Pens;
use bluecosm_core::desktop::pointing::{
    Clicks, Plugged, Pointing, Power, SCROLL_SPEED, SPEED, ScrollBy, Setup, Tablet,
};
use bluecosm_core::hardware::wallpapers::{self, Display};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::hands::{About, Hands, Kind, Screen, TabletPicture};
use bluecosm_ui::widgets::page::{Group, Pill};
use bluecosm_ui::widgets::paper::{Paper, Pen};
use iced::{
    Element, Task, padding,
    widget::{column, container, mouse_area},
};

use crate::{Page, SearchItem};

/// What the search finds
const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Mouse(Tab::Mouse),
        en_name: "Primary button",
        localized: || crate::fl!("settings-mouse-primary"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Mouse),
        en_name: "Mouse speed",
        localized: || crate::fl!("settings-mouse-speed"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Mouse),
        en_name: "Mouse acceleration",
        localized: || crate::fl!("settings-mouse-accel"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Mouse),
        en_name: "Scrolling speed",
        localized: || crate::fl!("settings-mouse-scroll-speed"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Mouse),
        en_name: "Natural scrolling",
        localized: || crate::fl!("settings-mouse-natural"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Tablet),
        en_name: "Drawing tablet",
        localized: || crate::fl!("settings-mouse-tablet"),
    },
];
/// Those are only there with a touchpad
const TOUCHPAD_SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Mouse(Tab::Touchpad),
        en_name: "Touchpad on or off",
        localized: || crate::fl!("settings-mouse-tp-toggle"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Touchpad),
        en_name: "Touchpad speed",
        localized: || crate::fl!("settings-mouse-tp-speed"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Touchpad),
        en_name: "Tap to click",
        localized: || crate::fl!("settings-mouse-tp-tap"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Touchpad),
        en_name: "Tap and drag",
        localized: || crate::fl!("settings-mouse-tp-tap-drag"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Touchpad),
        en_name: "Disable touchpad while typing",
        localized: || crate::fl!("settings-mouse-tp-disable-typing"),
    },
    SearchItem {
        page: Page::Mouse(Tab::Touchpad),
        en_name: "Gestures",
        localized: || crate::fl!("settings-mouse-tp-gestures"),
    },
];
const PILL: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Mouse,
    Touchpad,
    Tablet,
}

/// The two that share most of their settings
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
    Mouse,
    Touchpad,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// Opens the part for drawing tablets
    SetUp,
    Plugged(Plugged),
    Displays(Vec<Display>),
    /// The compositor knows pens
    Pens(&'static Pens),
    /// The pointer is on this setting
    Point(About),
    Leave(About),
    Toggle(List),
    Turn(Power),
    /// Off although there is no mouse
    AskOff,
    KeepOn,
    Set(Device, Change),
    /// The pointer is on this choice of a screen
    PointAt(usize, Option<String>),
    LeaveChoice(Option<String>),
    /// The pointer is on the settings of this tablet
    Look(usize),
    Tablet(usize, TabletChange),
    Pen(Pen),
    Dismiss,
    /// The pill has been there long enough, unless another one came
    Late(u64),
}

#[derive(Debug, Clone, Copy)]
pub enum Change {
    LeftHanded(bool),
    Speed(u32),
    Accelerates,
    ScrollSpeed(u32),
    Natural,
    RestsWhileTyping,
    Clicks(Clicks),
    Tap,
    Drag,
    DragLock,
    ScrollBy(ScrollBy),
}

#[derive(Debug, Clone)]
pub enum TabletChange {
    Power,
    Screen(Option<String>),
    TurnRound,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Mouse(message)
    }
}

/// What slides open under a row
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Touchpad,
    /// The screens for a tablet
    Screens(usize),
}

struct Note {
    words: String,
    action: Option<(String, Message)>,
}

pub struct State {
    /// The part that shows, if the page is open
    tab: Option<Tab>,
    pointing: Pointing,
    plugged: Plugged,
    displays: Vec<Display>,
    about: About,
    /// Since when the picture shows that
    since: Instant,
    shown: Motion,
    /// How far the primary button is to the right, and how awake each device is
    right: [Motion; 2],
    awake: [Motion; 2],
    taps: Motion,
    open: Shown<List>,
    asks: Motion,
    is_asking: bool,

    /// The tablet in the picture, and the screen that is on the choice under the pointer
    tablet: usize,
    pointed: Option<Option<String>>,
    chosen: Shown<String>,
    turned: Motion,
    tablet_awake: Motion,
    /// How far the settings of a tablet that is on are there, by its id
    folds: HashMap<String, Motion>,
    paper: Paper,
    pens: Option<&'static Pens>,

    note: Option<Note>,
    notes: u64,
    pill: Motion,
}

fn gauge(on: bool) -> f32 {
    f32::from(u8::from(on))
}

fn report(saved: io::Result<()>) {
    if let Err(why) = saved {
        eprintln!("The mouse, touchpad or tablet wasn't saved: {why}");
    }
}

impl State {
    pub fn new() -> Self {
        let mut state = Self {
            tab: None,
            pointing: Pointing::read(),
            plugged: Plugged::read(&[]),
            displays: Vec::new(),
            about: About::Nothing,
            since: Instant::now(),
            shown: Motion::new(1.0, 200),
            right: [Motion::new(0.0, 250); 2],
            awake: [Motion::new(1.0, 300); 2],
            taps: Motion::new(1.0, 260),
            open: Shown::new(260),
            asks: Motion::new(0.0, 260),
            is_asking: false,
            tablet: 0,
            pointed: None,
            chosen: Shown::new(250),
            turned: Motion::new(0.0, 500),
            tablet_awake: Motion::new(0.0, 300),
            folds: HashMap::new(),
            paper: Paper::default(),
            pens: None,
            note: None,
            notes: 0,
            pill: Motion::new(0.0, 220),
        };
        state.jump();
        state
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let tab = match page {
            Page::Mouse(tab) => Some(tab),
            _ => None,
        };
        let was = std::mem::replace(&mut self.tab, tab);
        if tab == was {
            return Task::none();
        }
        self.point(About::Nothing, now);
        self.open.show(None, now);
        self.asks.jump(0.0);
        self.is_asking = false;
        self.pointed = None;
        self.lift(now);
        self.pill.go(0.0, now);
        if tab.is_none() || was.is_some() {
            return Task::none();
        }
        self.pointing = Pointing::read();
        // What changed since the last time isn't news any more
        self.plugged = Plugged::read(&self.plugged.tablets);
        self.jump();
        self.chosen.show(self.screen_in_picture(), now);
        Task::perform(wallpapers::displays(), Message::Displays)
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.ask(false, now);
        self.pill.go(0.0, now);
    }

    pub fn refresh(&mut self, now: Instant) -> Task<Message> {
        if self.tab.is_none() {
            return Task::none();
        }
        self.pointing = Pointing::read();
        self.settle(now);
        let known = self.tablets().to_vec();
        let plugged = async move {
            let read = tokio::task::spawn_blocking(move || Plugged::read(&known));
            read.await.unwrap_or_default()
        };
        Task::batch([
            Task::perform(plugged, Message::Plugged),
            Task::perform(wallpapers::displays(), Message::Displays),
        ])
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let motions = self.right.iter().chain(&self.awake);
        let motions = motions.chain(self.folds.values()).chain([
            &self.shown,
            &self.taps,
            &self.asks,
            &self.turned,
            &self.tablet_awake,
            &self.pill,
        ]);
        self.tab.is_some()
            && (motions.into_iter().any(|motion| motion.is_moving(now))
                || self.open.is_moving(now)
                || self.chosen.is_moving(now)
                || self.device().is_some_and(|device| {
                    let hands = self.hands(device, now);
                    hands.is_acting()
                }))
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        (self.open.current().is_some() && self.open.is_moving(now))
            || (self.is_asking && self.asks.is_moving(now))
    }

    // What there is

    fn has_touchpad(&self) -> bool {
        self.plugged.has_touchpad
    }

    fn has_mouse(&self) -> bool {
        self.plugged.has_mouse
    }

    fn tablets(&self) -> &[Tablet] {
        &self.plugged.tablets
    }

    /// The part of the page that shows
    fn tab(&self) -> Tab {
        match self.tab {
            Some(Tab::Touchpad) if !self.has_touchpad() => Tab::Mouse,
            tab => tab.unwrap_or(Tab::Mouse),
        }
    }

    fn device(&self) -> Option<Device> {
        match self.tab() {
            Tab::Mouse => Some(Device::Mouse),
            Tab::Touchpad => Some(Device::Touchpad),
            Tab::Tablet => None,
        }
    }

    fn setup(&self, device: Device) -> &Setup {
        match device {
            Device::Mouse => &self.pointing.mouse,
            Device::Touchpad => &self.pointing.touchpad,
        }
    }

    /// Why the touchpad is off, if it is
    fn touchpad_off(&self) -> Option<String> {
        match self.pointing.touchpad.state {
            Power::Enabled => None,
            Power::Disabled => Some(crate::fl!("settings-mouse-tp-off")),
            Power::DisabledOnExternalMouse => self
                .has_mouse()
                .then(|| crate::fl!("settings-mouse-tp-off-mouse")),
        }
    }

    /// The tablet in the picture, how it is set up, and whether it is on
    fn shown_tablet(&self) -> Option<(&Tablet, Setup, bool)> {
        let tablets = self.tablets();
        let tablet = tablets.get(self.tablet).or(tablets.first())?;
        let setup = self.pointing.device(&tablet.id);
        let is_on = setup.state != Power::Disabled;
        Some((tablet, setup, is_on))
    }

    pub fn settings(&self) -> impl Iterator<Item = &'static SearchItem> {
        let touchpad = if self.has_touchpad() {
            TOUCHPAD_SETTINGS
        } else {
            &[]
        };
        SETTINGS.iter().chain(touchpad)
    }

    // What moves

    /// Lets everything glide to where the settings have it now.
    fn settle(&mut self, now: Instant) {
        self.each_motion(|motion, to| motion.go(to, now));
        self.chosen.show(self.screen_in_picture(), now);
    }

    fn jump(&mut self) {
        self.each_motion(Motion::jump);
    }

    fn each_motion(&mut self, set: impl Fn(&mut Motion, f32)) {
        let [mouse, touchpad] = [&self.pointing.mouse, &self.pointing.touchpad];
        let right = [mouse, touchpad].map(|setup| gauge(setup.is_left_handed()));
        // Only the picture of a computer that has both says that there is no mouse
        let mouse_awake = gauge(self.has_mouse() || !self.has_touchpad());
        let rests = self.about == About::Typing && touchpad.rests_while_typing();
        let awake = [mouse_awake, gauge(!rests)];
        let taps = gauge(touchpad.taps().enabled);
        let shown = self.shown_tablet();
        let turned = shown.as_ref();
        let turned =
            turned.is_some_and(|(tablet, setup, _)| tablet.can_turn && setup.is_left_handed());
        let tablet_awake = shown.is_some_and(|(.., is_on)| is_on);
        let folds: Vec<(String, f32)> = self
            .tablets()
            .iter()
            .map(|tablet| {
                let is_on = self.pointing.device(&tablet.id).state != Power::Disabled;
                (tablet.id.clone(), gauge(is_on))
            })
            .collect();
        for (motion, to) in self.right.iter_mut().zip(right) {
            set(motion, to);
        }
        for (motion, to) in self.awake.iter_mut().zip(awake) {
            set(motion, to);
        }
        set(&mut self.taps, taps);
        set(&mut self.turned, gauge(turned));
        set(&mut self.tablet_awake, gauge(tablet_awake));
        for (id, to) in folds {
            let motion = self.folds.entry(id).or_insert(Motion::new(to, 260));
            set(motion, to);
        }
    }

    /// The screen that the pen is for, or would be with the choice under the pointer
    fn screen_in_picture(&self) -> Option<String> {
        let (_, setup, is_on) = self.shown_tablet()?;
        let screen = self.pointed.clone().unwrap_or(setup.map_to_output);
        screen.filter(|_| is_on)
    }

    fn point(&mut self, about: About, now: Instant) {
        if about == self.about {
            return;
        }
        let same = self.device().is_some_and(|device| {
            let before = self.hands(device, now).beside();
            let mut after = self.hands(device, now);
            after.about = about;
            // The chart stays as it is
            before == after.beside() && device == Device::Mouse
        });
        self.about = about;
        self.since = now;
        if !same {
            self.shown.restart(0.0, 1.0, now);
        }
        self.settle(now);
    }

    fn ask(&mut self, on: bool, now: Instant) {
        self.is_asking = on;
        self.asks.go(gauge(on), now);
    }

    fn lift(&mut self, now: Instant) {
        self.paper.up(now);
        if let Some(pens) = self.pens {
            pens.ask(false);
        }
    }

    fn tell(
        &mut self,
        words: String,
        action: Option<(String, Message)>,
        now: Instant,
    ) -> Task<Message> {
        self.note = Some(Note { words, action });
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(notes))
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            // The window goes there
            Message::SetUp => {}
            Message::Plugged(plugged) => return self.plug(plugged, now),
            Message::Displays(displays) => self.displays = displays,
            Message::Pens(pens) => self.pens = Some(pens),
            Message::Point(about) => self.point(about, now),
            // The pointer may be on the next one already
            Message::Leave(about) if about == self.about => self.point(About::Nothing, now),
            Message::Leave(_) => {}
            Message::Toggle(list) => {
                let opens = self.open.current() != Some(&list);
                self.open.show(opens.then_some(list), now);
                self.ask(false, now);
            }
            Message::Turn(power) => {
                report(self.pointing.turn_touchpad(power));
                self.open.show(None, now);
                self.ask(false, now);
                self.pill.go(0.0, now);
            }
            Message::AskOff => {
                self.open.show(None, now);
                self.ask(true, now);
            }
            Message::KeepOn => self.ask(false, now),
            Message::Set(device, change) => self.set(device, change),
            Message::PointAt(tablet, choice) => {
                self.tablet = tablet;
                self.pointed = Some(choice);
            }
            Message::LeaveChoice(choice) if self.pointed == Some(choice.clone()) => {
                self.pointed = None;
            }
            Message::LeaveChoice(_) => {}
            Message::Look(tablet) => self.tablet = tablet,
            Message::Tablet(tablet, change) => {
                self.tablet = tablet;
                self.pointed = None;
                self.set_tablet(change, now);
            }
            Message::Pen(pen) => self.draw(pen, now),
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Late(_) => {}
        }
        self.settle(now);
        Task::none()
    }

    /// Something may have been plugged in or out.
    fn plug(&mut self, plugged: Plugged, now: Instant) -> Task<Message> {
        if self.tab.is_none() {
            return Task::none();
        }
        let before = std::mem::replace(&mut self.plugged, plugged.clone());
        self.settle(now);
        let set_up = (self.tab != Some(Tab::Tablet))
            .then(|| (crate::fl!("settings-mouse-pill-setup"), Message::SetUp));
        match plugged.tablets.len().cmp(&before.tablets.len()) {
            std::cmp::Ordering::Greater => {
                return self.tell(crate::fl!("settings-mouse-pill-tablet-in"), set_up, now);
            }
            std::cmp::Ordering::Less => {
                self.open.show(None, now);
                self.tablet = 0;
                return self.tell(crate::fl!("settings-mouse-pill-tablet-out"), None, now);
            }
            std::cmp::Ordering::Equal => {}
        }
        if plugged.has_mouse == before.has_mouse || !plugged.has_touchpad {
            return Task::none();
        }
        let turn_on = (
            crate::fl!("settings-mouse-pill-turn-on"),
            Message::Turn(Power::Enabled),
        );
        let (words, action) = match (self.pointing.touchpad.state, plugged.has_mouse) {
            (Power::DisabledOnExternalMouse, true) => {
                (crate::fl!("settings-mouse-pill-plugged-off"), None)
            }
            (Power::DisabledOnExternalMouse, false) => {
                (crate::fl!("settings-mouse-pill-unplugged-on"), None)
            }
            (Power::Disabled, false) => {
                (crate::fl!("settings-mouse-pill-still-off"), Some(turn_on))
            }
            (_, true) => (crate::fl!("settings-mouse-pill-mouse-in"), None),
            (_, false) => (crate::fl!("settings-mouse-pill-mouse-out"), None),
        };
        self.tell(words, action, now)
    }

    fn set(&mut self, device: Device, change: Change) {
        // Something else may have changed the rest since it was read
        self.pointing = Pointing::read();
        let setup = match device {
            Device::Mouse => &mut self.pointing.mouse,
            Device::Touchpad => &mut self.pointing.touchpad,
        };
        match change {
            Change::LeftHanded(on) => setup.set_left_handed(on),
            Change::Speed(speed) => setup.set_speed(speed),
            Change::Accelerates => setup.set_accelerates(!setup.accelerates()),
            Change::ScrollSpeed(speed) => setup.set_scroll_speed(speed),
            Change::Natural => {
                setup.set_natural(!setup.is_natural(device == Device::Touchpad));
            }
            Change::RestsWhileTyping => {
                setup.set_rests_while_typing(!setup.rests_while_typing());
            }
            Change::Clicks(clicks) => setup.set_clicks(clicks),
            Change::Tap => setup.change_taps(|taps| taps.enabled = !taps.enabled),
            Change::Drag => setup.change_taps(|taps| taps.drag = !taps.drag),
            Change::DragLock => setup.change_taps(|taps| taps.drag_lock = !taps.drag_lock),
            Change::ScrollBy(method) => setup.set_scroll_by(method),
        }
        report(match device {
            Device::Mouse => self.pointing.save_mouse(),
            Device::Touchpad => self.pointing.save_touchpad(),
        });
    }

    fn set_tablet(&mut self, change: TabletChange, now: Instant) {
        self.open.show(None, now);
        let Some(id) = self.shown_tablet().map(|(tablet, ..)| tablet.id.clone()) else {
            return;
        };
        report(self.pointing.change_device(&id, |setup| match change {
            TabletChange::Power => {
                setup.state = match setup.state {
                    Power::Disabled => Power::Enabled,
                    _ => Power::Disabled,
                };
            }
            TabletChange::Screen(screen) => setup.map_to_output = screen,
            TabletChange::TurnRound => setup.set_left_handed(!setup.is_left_handed()),
        }));
    }

    fn draw(&mut self, pen: Pen, now: Instant) {
        match pen {
            Pen::Down => {
                self.paper.down(now);
                if let Some(pens) = self.pens {
                    pens.ask(true);
                }
            }
            Pen::Move(place) if self.paper.is_drawing() => {
                let pressure = self.pens.and_then(Pens::pressure);
                self.paper.go(place, pressure);
            }
            Pen::Move(_) => {}
            Pen::Up => self.lift(now),
        }
    }

    // What shows

    /// The parts of the page, next to its title
    pub fn tabs(&self, kit: Colors) -> Element<'_, crate::Message> {
        let shown = self.tab();
        let all = [
            (Tab::Mouse, crate::fl!("settings-mouse-tab-mouse"), true),
            (
                Tab::Touchpad,
                crate::fl!("settings-mouse-tab-touchpad"),
                self.has_touchpad(),
            ),
            (Tab::Tablet, crate::fl!("settings-mouse-tab-tablet"), true),
        ];
        let tabs = all.into_iter().filter(|(.., is_there)| *is_there);
        kit.tabs(
            tabs.map(|(tab, name, _)| (name, tab == shown, crate::Message::Go(Page::Mouse(tab)))),
        )
    }

    fn hands(&self, device: Device, now: Instant) -> Hands<'_> {
        let kind = match device {
            Device::Mouse => Kind::Mouse {
                is_plugged: self.has_mouse() || !self.has_touchpad(),
            },
            Device::Touchpad => Kind::Touchpad {
                off: self.touchpad_off(),
            },
        };
        let place = device as usize;
        Hands {
            kind,
            about: self.about,
            setup: self.setup(device),
            is_vertical: self.pointing.is_vertical,
            clock: now.saturating_duration_since(self.since).as_secs_f32(),
            shown: self.shown.at(now),
            right: self.right[place].at(now),
            awake: self.awake[place].at(now),
        }
    }

    /// The picture above the page, which stays when the page scrolls
    pub fn picture(&self, kit: Colors, width: f32, now: Instant) -> Element<'_, crate::Message> {
        match self.device() {
            Some(device) => kit.hands(&self.hands(device, now), width),
            None => self.tablet_picture(kit, width, now),
        }
    }

    fn tablet_picture(&self, kit: Colors, width: f32, now: Instant) -> Element<'_, crate::Message> {
        let shown = self.shown_tablet();
        let is_on = shown.as_ref().is_some_and(|(.., is_on)| *is_on);
        let screens = self.displays.iter().map(|display| Screen {
            name: if display.is_built_in {
                crate::fl!("settings-mouse-builtin").into()
            } else {
                display.id.as_str().into()
            },
            shape: display.shape,
            is_built_in: display.is_built_in,
            chosen: self.chosen.at(&display.id, now),
            press: is_on.then(|| {
                let choose = TabletChange::Screen(Some(display.id.clone()));
                Message::Tablet(self.tablet, choose).into()
            }),
        });
        let screen = self.screen_in_picture();
        let place = self
            .displays
            .iter()
            .find(|display| Some(&display.id) == screen.as_ref());
        let has_built_in = self.displays.iter().any(|display| display.is_built_in);
        let shape = shown.as_ref().and_then(|(tablet, ..)| tablet.shape);
        let caption = match (&shown, place) {
            (None, _) => crate::fl!("settings-mouse-cap-none"),
            _ if !is_on => crate::fl!("settings-mouse-cap-off"),
            // That is what COSMIC does then
            (_, None) if screen.is_some() && has_built_in => {
                crate::fl!("settings-mouse-cap-gone-builtin")
            }
            (_, None) if screen.is_some() => crate::fl!("settings-mouse-cap-gone"),
            (_, None) if has_built_in => crate::fl!("settings-mouse-cap-none-builtin"),
            (_, None) => crate::fl!("settings-mouse-cap-choose"),
            (_, Some(display)) => match shape.map(|shape| display.shape / shape) {
                Some(1.04..) => crate::fl!("settings-mouse-cap-wide"),
                Some(..=0.96) => crate::fl!("settings-mouse-cap-narrow"),
                Some(_) => crate::fl!("settings-mouse-cap-round"),
                None => crate::fl!("settings-mouse-cap-cover"),
            },
        };
        let picture = TabletPicture {
            shape,
            turned: self.turned.at(now),
            awake: self.tablet_awake.at(now),
            screens: screens.collect(),
            caption: caption.into(),
        };
        kit.tablet(picture, width)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        match self.tab() {
            Tab::Mouse => self.view_mouse(kit),
            Tab::Touchpad => self.view_touchpad(kit, now),
            Tab::Tablet => self.view_tablets(kit, now),
        }
    }

    fn view_mouse(&self, kit: Colors) -> Element<'_, crate::Message> {
        let device = Device::Mouse;
        kit.groups([
            Group {
                title: None,
                rows: vec![
                    self.primary(kit, device, None),
                    self.speed(kit, device, crate::fl!("settings-mouse-speed")),
                    self.acceleration(kit, device, crate::fl!("settings-mouse-enable-accel")),
                ],
            },
            Group {
                title: Some(crate::fl!("settings-mouse-scrolling").into()),
                rows: self.scrolling(kit, device),
            },
        ])
    }

    fn view_touchpad(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let device = Device::Touchpad;
        let setup = self.setup(device);
        let set = |change| Message::Set(device, change).into();
        let pick = |name, on, about, change| over(about, kit.pick(name, on, set(change)));
        let toggle = |name, on, about, change| over(about, kit.toggle(name, None, on, set(change)));
        let taps = setup.taps();
        let mut clicks = vec![
            pick(
                crate::fl!("settings-mouse-tp-click-finger"),
                !setup.has_areas(),
                About::FingerClicks,
                Change::Clicks(Clicks::Clickfinger),
            ),
            pick(
                crate::fl!("settings-mouse-tp-click-area"),
                setup.has_areas(),
                About::AreaClicks,
                Change::Clicks(Clicks::ButtonAreas),
            ),
            toggle(
                crate::fl!("settings-mouse-tp-tap"),
                taps.enabled,
                About::Tap,
                Change::Tap,
            ),
        ];
        let open = self.taps.at(now);
        if open > 0.0 {
            let more = column![
                toggle(
                    crate::fl!("settings-mouse-tp-tap-drag"),
                    taps.drag,
                    About::Drag,
                    Change::Drag,
                ),
                toggle(
                    crate::fl!("settings-mouse-tp-drag-lock"),
                    taps.drag_lock,
                    About::DragLock,
                    Change::DragLock,
                ),
            ];
            clicks.push(kit.slide(more, open, false));
        }
        let mut scrolling = vec![
            pick(
                crate::fl!("settings-mouse-tp-scroll-two"),
                !setup.scrolls_at_edge(),
                About::TwoFingers,
                Change::ScrollBy(ScrollBy::TwoFinger),
            ),
            pick(
                crate::fl!("settings-mouse-tp-scroll-edge"),
                setup.scrolls_at_edge(),
                About::Edge,
                Change::ScrollBy(ScrollBy::Edge),
            ),
        ];
        scrolling.extend(self.scrolling(kit, device));
        let swipe = if self.pointing.is_vertical {
            crate::fl!("settings-mouse-tp-swipe-v")
        } else {
            crate::fl!("settings-mouse-tp-swipe-h")
        };
        let titled = |title: String, rows| Group {
            title: Some(title.into()),
            rows,
        };
        kit.groups([
            Group {
                title: None,
                rows: self.touchpad_power(kit, now),
            },
            Group {
                title: None,
                rows: vec![
                    self.primary(kit, device, Some(crate::fl!("settings-mouse-primary-note"))),
                    self.speed(kit, device, crate::fl!("settings-mouse-tp-speed")),
                    self.acceleration(kit, device, crate::fl!("settings-mouse-tp-enable-accel")),
                    toggle(
                        crate::fl!("settings-mouse-tp-disable-typing-short"),
                        setup.rests_while_typing(),
                        About::Typing,
                        Change::RestsWhileTyping,
                    ),
                ],
            },
            titled(crate::fl!("settings-mouse-tp-click-behavior"), clicks),
            titled(crate::fl!("settings-mouse-scrolling"), scrolling),
            titled(
                crate::fl!("settings-mouse-tp-gestures"),
                vec![over(
                    About::Gesture,
                    kit.told(swipe, crate::fl!("settings-mouse-tp-switch-ws")),
                )],
            ),
        ])
    }

    fn touchpad_power(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let state = self.pointing.touchpad.state;
        let choices = [
            (Power::Enabled, crate::fl!("settings-mouse-tp-on")),
            (
                Power::DisabledOnExternalMouse,
                crate::fl!("settings-mouse-tp-with-mouse"),
            ),
            (Power::Disabled, crate::fl!("settings-mouse-tp-off")),
        ];
        let value = choices.iter().find(|(power, _)| *power == state);
        let value = value.map_or_else(String::new, |(_, name)| name.clone());
        let list = List::Touchpad;
        let open = self.open.at(&list, now);
        let mut rows = vec![kit.unfold(
            crate::fl!("settings-mouse-tab-touchpad"),
            value,
            open,
            Message::Toggle(list).into(),
        )];
        if open > 0.0 {
            let picks = choices.map(|(power, name)| {
                let leaves_none = power == Power::Disabled && !self.has_mouse();
                let message = if leaves_none && state != power {
                    Message::AskOff
                } else {
                    Message::Turn(power)
                };
                (name, power == state, message.into())
            });
            let opens = self.open.current() == Some(&list);
            rows.push(kit.slide(kit.picks(None, picks), open, opens));
        }
        let asks = self.asks.at(now);
        if asks > 0.0 {
            let question = column![
                kit.question(crate::fl!("settings-mouse-tp-ask-title")),
                kit.explain(crate::fl!("settings-mouse-tp-ask-body")),
                kit.answers(vec![
                    kit.pill(
                        crate::fl!("settings-mouse-tp-keep-on"),
                        Pill::Plain,
                        Some(Message::KeepOn.into()),
                    ),
                    kit.pill(
                        crate::fl!("settings-mouse-tp-turn-off"),
                        Pill::Main,
                        Some(Message::Turn(Power::Disabled).into()),
                    ),
                ])
            ];
            rows.push(kit.slide(kit.under(question.spacing(8)), asks, self.is_asking));
        }
        rows
    }

    fn primary<'a>(
        &self,
        kit: Colors,
        device: Device,
        note: Option<String>,
    ) -> Element<'a, crate::Message> {
        let is_left_handed = self.setup(device).is_left_handed();
        let choices = [
            (crate::fl!("settings-mouse-left"), false),
            (crate::fl!("settings-mouse-right"), true),
        ]
        .map(|(name, on)| {
            let set = Message::Set(device, Change::LeftHanded(on));
            (name, on == is_left_handed, set.into())
        });
        over(
            About::Primary,
            kit.either(
                crate::fl!("settings-mouse-primary"),
                note.map(Into::into),
                choices,
            ),
        )
    }

    fn speed<'a>(&self, kit: Colors, device: Device, name: String) -> Element<'a, crate::Message> {
        let set = move |speed| Message::Set(device, Change::Speed(speed)).into();
        let speed = self.setup(device).speed();
        let least = u32::from(device == Device::Touchpad);
        let line = kit.between_ends(
            name,
            [
                crate::fl!("settings-mouse-slow"),
                crate::fl!("settings-mouse-fast"),
            ],
            speed,
            line(least, SPEED),
            set,
        );
        over(About::Speed, line)
    }

    fn acceleration<'a>(
        &self,
        kit: Colors,
        device: Device,
        name: String,
    ) -> Element<'a, crate::Message> {
        let on = self.setup(device).accelerates();
        let set = Message::Set(device, Change::Accelerates).into();
        over(
            About::Acceleration,
            kit.toggle(
                name,
                Some(crate::fl!("settings-mouse-accel-note").into()),
                on,
                set,
            ),
        )
    }

    fn scrolling<'a>(&self, kit: Colors, device: Device) -> Vec<Element<'a, crate::Message>> {
        let setup = self.setup(device);
        let set = move |speed| Message::Set(device, Change::ScrollSpeed(speed)).into();
        let speed = kit.between_ends(
            crate::fl!("settings-mouse-scroll-speed"),
            [
                crate::fl!("settings-mouse-slow"),
                crate::fl!("settings-mouse-fast"),
            ],
            setup.scroll_speed(),
            line(1, SCROLL_SPEED),
            set,
        );
        let on = setup.is_natural(device == Device::Touchpad);
        let natural = Message::Set(device, Change::Natural).into();
        let natural = kit.toggle(
            crate::fl!("settings-mouse-natural"),
            Some(crate::fl!("settings-mouse-natural-note").into()),
            on,
            natural,
        );
        vec![
            over(About::Scrolling, speed),
            over(About::Scrolling, natural),
        ]
    }

    fn view_tablets(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let tablets = self.tablets();
        if tablets.is_empty() {
            return kit.centered(None, crate::fl!("settings-mouse-tablet-none"));
        }
        let mut groups = Vec::new();
        let mut paper = 0.0_f32;
        for (index, tablet) in tablets.iter().enumerate() {
            let open = self.folds.get(&tablet.id).map_or(1.0, |fold| fold.at(now));
            paper = paper.max(open);
            let setup = self.pointing.device(&tablet.id);
            let is_on = setup.state != Power::Disabled;
            let power = Message::Tablet(index, TabletChange::Power);
            let mut rows = vec![kit.toggle(
                crate::fl!("settings-mouse-tablet-enabled"),
                None,
                is_on,
                power.into(),
            )];
            if open > 0.0 {
                let more = self.tablet_settings(kit, now, index, tablet, &setup);
                rows.push(kit.slide(more, open, false));
            }
            let rows = mouse_area(column(rows)).on_enter(Message::Look(index).into());
            groups.push(Group {
                title: Some(tablet.name.as_str().into()),
                rows: vec![rows.into()],
            });
        }
        if paper > 0.0 {
            let paper = kit.slide(
                kit.paper(&self.paper, |pen| Message::Pen(pen).into()),
                paper,
                false,
            );
            groups.push(Group {
                title: None,
                rows: vec![paper],
            });
        }
        kit.groups(groups)
    }

    fn tablet_settings(
        &self,
        kit: Colors,
        now: Instant,
        index: usize,
        tablet: &Tablet,
        setup: &Setup,
    ) -> Element<'_, crate::Message> {
        let chosen = setup.map_to_output.as_ref();
        let label = |display: &Display| {
            if display.name.contains(&display.id) {
                display.name.clone()
            } else {
                format!("{} ({})", display.name, display.id)
            }
        };
        let mut screens = vec![(None, crate::fl!("settings-mouse-tablet-not-set"))];
        screens.extend(
            self.displays
                .iter()
                .map(|display| (Some(display.id.clone()), label(display))),
        );
        let gone = chosen.filter(|id| self.displays.iter().all(|display| display.id != **id));
        if let Some(id) = gone {
            screens.push((
                Some(id.clone()),
                crate::fl!("settings-mouse-tablet-unplugged", id = id.as_str()),
            ));
        }
        let value = screens.iter().find(|(id, _)| id.as_ref() == chosen);
        let value = value.map_or(String::new(), |(_, name)| name.clone());
        let list = List::Screens(index);
        let open = self.open.at(&list, now);
        let toggle = Message::Toggle(list).into();
        let mut content =
            column![kit.unfold(crate::fl!("settings-mouse-tablet-map"), value, open, toggle,)];
        if open > 0.0 {
            let about = gone.is_some().then(|| {
                let words = kit.explain(crate::fl!("settings-mouse-tablet-kept"));
                container(words).padding(padding::horizontal(10).top(2).bottom(6))
            });
            let picks = screens.into_iter().map(|(id, name)| {
                let on = id.as_ref() == chosen;
                let set = Message::Tablet(index, TabletChange::Screen(id.clone()));
                mouse_area(kit.pick_under(name, on, set.into()))
                    .on_enter(Message::PointAt(index, id.clone()).into())
                    .on_exit(Message::LeaveChoice(id).into())
                    .into()
            });
            // In line with the name of the row
            let picks =
                container(column![].push(about).extend(picks)).padding(padding::bottom(6).left(26));
            let opens = self.open.current() == Some(&list);
            content = content.push(kit.slide(picks, open, opens));
        }
        let turn = tablet.can_turn.then(|| {
            kit.toggle(
                crate::fl!("settings-mouse-tablet-turn"),
                Some(crate::fl!("settings-mouse-tablet-turn-note").into()),
                setup.is_left_handed(),
                Message::Tablet(index, TabletChange::TurnRound).into(),
            )
        });
        content.push(turn).into()
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let note = self.note.as_ref().filter(|_| shown > 0.0)?;
        let action = note.action.clone();
        let offer = Offer {
            words: note.words.clone(),
            dot: None,
            action: action.map(|(name, message)| (name.into(), message.into())),
            close: Some(Message::Dismiss.into()),
            left: None,
        };
        Some(kit.offer(offer, shown))
    }
}

/// Shows what a setting is about while the pointer is on it.
fn over(about: About, content: Element<'_, crate::Message>) -> Element<'_, crate::Message> {
    mouse_area(content)
        .on_enter(Message::Point(about).into())
        .on_exit(Message::Leave(about).into())
        .into()
}

fn line(least: u32, usual: u32) -> bluecosm_core::hardware::keyboard::Range {
    bluecosm_core::hardware::keyboard::Range {
        least,
        most: 100,
        step: 1,
        usual,
    }
}
