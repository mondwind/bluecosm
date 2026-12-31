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

use crate::{Found, Page};

const ACCELERATION: &str = "Automatically adjusts tracking sensitivity based on speed";
const NATURAL: &str = "Scroll the content, instead of the view";
const FINGER_CLICKS: &str = "Secondary click with two fingers and middle-click with three fingers";
const AREA_CLICKS: &str =
    "Secondary click in bottom right corner and middle-click in bottom center";
const NONE: &str = "No drawing tablets or pen devices detected";
const WITH_MOUSE: &str = "Off while a mouse is plugged in";
/// What the search finds
const SETTINGS: &[Found] = &[
    Found(Page::Mouse(Tab::Mouse), "Primary button"),
    Found(Page::Mouse(Tab::Mouse), "Mouse speed"),
    Found(Page::Mouse(Tab::Mouse), "Mouse acceleration"),
    Found(Page::Mouse(Tab::Mouse), "Scrolling speed"),
    Found(Page::Mouse(Tab::Mouse), "Natural scrolling"),
    Found(Page::Mouse(Tab::Tablet), "Drawing tablet"),
];
/// Those are only there with a touchpad
const TOUCHPAD_SETTINGS: &[Found] = &[
    Found(Page::Mouse(Tab::Touchpad), "Touchpad on or off"),
    Found(Page::Mouse(Tab::Touchpad), "Touchpad speed"),
    Found(Page::Mouse(Tab::Touchpad), "Tap to click"),
    Found(Page::Mouse(Tab::Touchpad), "Tap and drag"),
    Found(Page::Mouse(Tab::Touchpad), "Disable touchpad while typing"),
    Found(Page::Mouse(Tab::Touchpad), "Gestures"),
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
    words: &'static str,
    action: Option<(&'static str, Message)>,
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
    fn touchpad_off(&self) -> Option<&'static str> {
        match self.pointing.touchpad.state {
            Power::Enabled => None,
            Power::Disabled => Some("Off"),
            Power::DisabledOnExternalMouse => {
                self.has_mouse().then_some("Off while the mouse is in")
            }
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

    pub fn settings(&self) -> impl Iterator<Item = &'static Found> {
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
        words: &'static str,
        action: Option<(&'static str, Message)>,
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
        let set_up = (self.tab != Some(Tab::Tablet)).then_some(("Set up", Message::SetUp));
        match plugged.tablets.len().cmp(&before.tablets.len()) {
            std::cmp::Ordering::Greater => {
                return self.tell("Drawing tablet plugged in", set_up, now);
            }
            std::cmp::Ordering::Less => {
                self.open.show(None, now);
                self.tablet = 0;
                return self.tell("Drawing tablet unplugged", None, now);
            }
            std::cmp::Ordering::Equal => {}
        }
        if plugged.has_mouse == before.has_mouse || !plugged.has_touchpad {
            return Task::none();
        }
        let turn_on = ("Turn on", Message::Turn(Power::Enabled));
        let (words, action) = match (self.pointing.touchpad.state, plugged.has_mouse) {
            (Power::DisabledOnExternalMouse, true) => ("Mouse plugged in. Touchpad is off", None),
            (Power::DisabledOnExternalMouse, false) => {
                ("Mouse unplugged. Touchpad is back on", None)
            }
            (Power::Disabled, false) => ("The touchpad is still off", Some(turn_on)),
            (_, true) => ("Mouse plugged in", None),
            (_, false) => ("Mouse unplugged", None),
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
            (Tab::Mouse, "Mouse", true),
            (Tab::Touchpad, "Touchpad", self.has_touchpad()),
            (Tab::Tablet, "Tablet", true),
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
                "Built-in"
            } else {
                &display.id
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
            (None, _) => "No tablet plugged in",
            _ if !is_on => "The tablet is off",
            // That is what COSMIC does then
            (_, None) if screen.is_some() && has_built_in => {
                "The chosen screen is unplugged, so the pen is on the built-in one"
            }
            (_, None) if screen.is_some() => "The chosen screen is unplugged",
            (_, None) if has_built_in => "No screen chosen, so the pen is on the built-in one",
            (_, None) => "Choose a screen for the pen",
            (_, Some(display)) => match shape.map(|shape| display.shape / shape) {
                Some(1.04..) => "A circle on the tablet comes out a little wide",
                Some(..=0.96) => "A circle on the tablet comes out a little narrow",
                Some(_) => "A circle on the tablet comes out round",
                None => "The whole tablet covers this screen",
            },
        };
        let picture = TabletPicture {
            shape,
            turned: self.turned.at(now),
            awake: self.tablet_awake.at(now),
            screens: screens.collect(),
            caption,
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
                    self.speed(kit, device, "Mouse speed"),
                    self.acceleration(kit, device, "Enable mouse acceleration"),
                ],
            },
            Group {
                title: Some("Scrolling".into()),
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
                FINGER_CLICKS,
                !setup.has_areas(),
                About::FingerClicks,
                Change::Clicks(Clicks::Clickfinger),
            ),
            pick(
                AREA_CLICKS,
                setup.has_areas(),
                About::AreaClicks,
                Change::Clicks(Clicks::ButtonAreas),
            ),
            toggle("Tap to click", taps.enabled, About::Tap, Change::Tap),
        ];
        let open = self.taps.at(now);
        if open > 0.0 {
            let more = column![
                toggle("Tap and drag", taps.drag, About::Drag, Change::Drag),
                toggle(
                    "Drag lock",
                    taps.drag_lock,
                    About::DragLock,
                    Change::DragLock
                ),
            ];
            clicks.push(kit.slide(more, open, false));
        }
        let mut scrolling = vec![
            pick(
                "Scroll with two fingers",
                !setup.scrolls_at_edge(),
                About::TwoFingers,
                Change::ScrollBy(ScrollBy::TwoFinger),
            ),
            pick(
                "Scroll along the edge with one finger",
                setup.scrolls_at_edge(),
                About::Edge,
                Change::ScrollBy(ScrollBy::Edge),
            ),
        ];
        scrolling.extend(self.scrolling(kit, device));
        let swipe = if self.pointing.is_vertical {
            "Four-finger swipe up/down"
        } else {
            "Four-finger swipe left/right"
        };
        let titled = |title: &'static str, rows| Group {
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
                    self.primary(kit, device, Some("Sets the order of physical buttons")),
                    self.speed(kit, device, "Touchpad speed"),
                    self.acceleration(kit, device, "Enable touchpad acceleration"),
                    toggle(
                        "Disable while typing",
                        setup.rests_while_typing(),
                        About::Typing,
                        Change::RestsWhileTyping,
                    ),
                ],
            },
            titled("Click Behavior", clicks),
            titled("Scrolling", scrolling),
            titled(
                "Gestures",
                vec![over(About::Gesture, kit.told(swipe, "Switch workspaces"))],
            ),
        ])
    }

    fn touchpad_power(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let state = self.pointing.touchpad.state;
        let choices = [
            (Power::Enabled, "On"),
            (Power::DisabledOnExternalMouse, WITH_MOUSE),
            (Power::Disabled, "Off"),
        ];
        let value = choices.iter().find(|(power, _)| *power == state);
        let value = value.map_or("", |(_, name)| name);
        let list = List::Touchpad;
        let open = self.open.at(&list, now);
        let mut rows = vec![kit.unfold("Touchpad", value, open, Message::Toggle(list).into())];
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
                kit.question("Turn the touchpad off?"),
                kit.explain("No mouse is plugged in, so you would have no pointer."),
                kit.answers(vec![
                    kit.pill("Keep it on", Pill::Plain, Some(Message::KeepOn.into())),
                    kit.pill(
                        "Turn off",
                        Pill::Main,
                        Some(Message::Turn(Power::Disabled).into())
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
        note: Option<&'a str>,
    ) -> Element<'a, crate::Message> {
        let is_left_handed = self.setup(device).is_left_handed();
        let choices = [("Left", false), ("Right", true)].map(|(name, on)| {
            let set = Message::Set(device, Change::LeftHanded(on));
            (name, on == is_left_handed, set.into())
        });
        over(
            About::Primary,
            kit.either("Primary button", note.map(Into::into), choices),
        )
    }

    fn speed<'a>(&self, kit: Colors, device: Device, name: &'a str) -> Element<'a, crate::Message> {
        let set = move |speed| Message::Set(device, Change::Speed(speed)).into();
        let speed = self.setup(device).speed();
        let least = u32::from(device == Device::Touchpad);
        let line = kit.between_ends(name, ["Slow", "Fast"], speed, line(least, SPEED), set);
        over(About::Speed, line)
    }

    fn acceleration<'a>(
        &self,
        kit: Colors,
        device: Device,
        name: &'a str,
    ) -> Element<'a, crate::Message> {
        let on = self.setup(device).accelerates();
        let set = Message::Set(device, Change::Accelerates).into();
        over(
            About::Acceleration,
            kit.toggle(name, Some(ACCELERATION.into()), on, set),
        )
    }

    fn scrolling<'a>(&self, kit: Colors, device: Device) -> Vec<Element<'a, crate::Message>> {
        let setup = self.setup(device);
        let set = move |speed| Message::Set(device, Change::ScrollSpeed(speed)).into();
        let speed = kit.between_ends(
            "Scrolling speed",
            ["Slow", "Fast"],
            setup.scroll_speed(),
            line(1, SCROLL_SPEED),
            set,
        );
        let on = setup.is_natural(device == Device::Touchpad);
        let natural = Message::Set(device, Change::Natural).into();
        let natural = kit.toggle("Natural scrolling", Some(NATURAL.into()), on, natural);
        vec![
            over(About::Scrolling, speed),
            over(About::Scrolling, natural),
        ]
    }

    fn view_tablets(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let tablets = self.tablets();
        if tablets.is_empty() {
            return kit.centered(None, NONE);
        }
        let mut groups = Vec::new();
        let mut paper = 0.0_f32;
        for (index, tablet) in tablets.iter().enumerate() {
            let open = self.folds.get(&tablet.id).map_or(1.0, |fold| fold.at(now));
            paper = paper.max(open);
            let setup = self.pointing.device(&tablet.id);
            let is_on = setup.state != Power::Disabled;
            let power = Message::Tablet(index, TabletChange::Power);
            let mut rows = vec![kit.toggle("Enabled", None, is_on, power.into())];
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
        let mut screens = vec![(None, "Not Set".to_owned())];
        screens.extend(
            self.displays
                .iter()
                .map(|display| (Some(display.id.clone()), label(display))),
        );
        let gone = chosen.filter(|id| self.displays.iter().all(|display| display.id != **id));
        if let Some(id) = gone {
            screens.push((Some(id.clone()), format!("{id}, unplugged")));
        }
        let value = screens.iter().find(|(id, _)| id.as_ref() == chosen);
        let value = value.map_or(String::new(), |(_, name)| name.clone());
        let list = List::Screens(index);
        let open = self.open.at(&list, now);
        let toggle = Message::Toggle(list).into();
        let mut content = column![kit.unfold("Map to display", value, open, toggle)];
        if open > 0.0 {
            let about = gone.is_some().then(|| {
                let words = kit.explain("The choice is kept for when the screen is back.");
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
                "Turn it round for the left hand",
                Some("The tablet lies upside down, buttons on the right".into()),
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
            words: note.words.to_owned(),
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
