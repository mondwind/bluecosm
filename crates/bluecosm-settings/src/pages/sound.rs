//! The Sound page: volumes, devices and the balance, and inside it the apps that play and the
//! profiles of sound cards.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use bluecosm_core::locale::region::Formats;
use bluecosm_ui::apps::{self, Picture};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::services::listen::{self, Side};
use bluecosm_ui::services::sound::{self, App, Command, Direction, Sound, Spot, Update};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::mixer::{AppVolume, Balance, Volume};
use bluecosm_ui::widgets::page::Group;
use iced::{Element, Subscription, Task, event, widget::column, window};

use crate::{Page, SearchItem};

/// What the search finds
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Sound,
        en_name: "Output volume",
        localized: || crate::fl!("settings-sound-output-volume"),
    },
    SearchItem {
        page: Page::Sound,
        en_name: "Output device",
        localized: || crate::fl!("settings-sound-output-device"),
    },
    SearchItem {
        page: Page::Sound,
        en_name: "Balance",
        localized: || crate::fl!("settings-sound-balance"),
    },
    SearchItem {
        page: Page::Sound,
        en_name: "Input volume",
        localized: || crate::fl!("settings-sound-input-volume"),
    },
    SearchItem {
        page: Page::Sound,
        en_name: "Input device",
        localized: || crate::fl!("settings-sound-input-device"),
    },
    SearchItem {
        page: Page::Sound,
        en_name: "Amplification",
        localized: || crate::fl!("settings-sound-amplification"),
    },
    SearchItem {
        page: Page::SoundApps,
        en_name: "Volume of applications",
        localized: || crate::fl!("settings-sound-apps-volume"),
    },
    SearchItem {
        page: Page::SoundCards,
        en_name: "Profiles of sound cards",
        localized: || crate::fl!("settings-sound-cards-profiles"),
    },
];
/// How long the sound may take to settle after something is plugged in
const SETTLE: Duration = Duration::from_millis(400);
/// After a choice made here, sound comes from somewhere else because of that.
const CHOICE: Duration = Duration::from_secs(2);
/// How long a pill says where the sound went
const TOLD: Duration = Duration::from_secs(7);
/// How long the word for a side stays lit
const TEST: Duration = Duration::from_millis(1100);
/// How much of the level is gone by the next one
const FALL: f32 = 0.05;
/// How many apps the row shows
const MOST: usize = 5;

#[derive(Debug, Clone)]
pub enum Message {
    Heard(Update),
    /// How loud the microphone hears
    Level(f32),
    /// Whether the window is in use
    Focus(bool),
    Do(Command),
    Amplify(Direction),
    /// The pointer is on a line, or left it
    Point(Line, bool),
    Toggle(List),
    /// Plays on one side, or on one after the other
    Test(Option<Side>),
    /// The test with this number is over, and may go on
    Tested(u64, Option<Side>),
    /// Nothing has changed for a moment since this change
    Settled(u64),
    /// Back to where the sound came from before
    Back,
    /// The pill with this number has shown for long enough
    Told(u64),
    Icon(String, Option<Picture>),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Sound(message)
    }
}

/// Something with a volume, by its number
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Line {
    Device(Direction),
    App(u32),
}

/// What slides open under a row
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Devices(Direction),
    App(u32),
    Card(u32),
}

/// A pill that says where the sound comes from now
struct Pill {
    words: String,
    /// The way back, and its name
    back: Option<(String, Spot)>,
    shown: Motion,
}

pub struct State {
    formats: Formats,
    /// Whether the page is open, or one inside it
    here: bool,
    /// Whether the level of the microphone shows. Nothing listens to it otherwise.
    listens: bool,
    focused: bool,
    sound: Sound,
    amplified: [bool; 2],
    level: f32,
    open: Shown<List>,
    pointed: Shown<Line>,
    /// The side that plays, and since when
    playing: Option<(Side, Instant)>,
    tests: u64,
    /// Where sound comes from once it has settled, and what was heard last
    spot: Option<Spot>,
    heard: Option<Spot>,
    changes: u64,
    chosen: Option<Instant>,
    pill: Option<Pill>,
    pills: u64,
    /// The icons of apps by name. None until one is found, or if there is none.
    icons: HashMap<String, Option<Picture>>,
}

/// The name that keeps the icon of an app
fn icon_name(app: &App<'_>) -> String {
    let id = app.info.application_id.as_deref().unwrap_or_default();
    format!("{id}/{}", app.name())
}

impl State {
    pub fn new() -> Self {
        Self {
            formats: Formats::of_env(),
            here: false,
            listens: false,
            focused: true,
            sound: Sound::default(),
            amplified: Self::read_amplified(),
            level: 0.0,
            open: Shown::new(260),
            pointed: Shown::new(200),
            playing: None,
            tests: 0,
            spot: None,
            heard: None,
            changes: 0,
            chosen: None,
            pill: None,
            pills: 0,
            icons: HashMap::new(),
        }
    }

    fn read_amplified() -> [bool; 2] {
        [Direction::Output, Direction::Input].map(|direction| direction.amplified().read())
    }

    fn is_amplified(&self, direction: Direction) -> bool {
        self.amplified[direction as usize]
    }

    fn most(&self, direction: Direction) -> u32 {
        if self.is_amplified(direction) {
            150
        } else {
            100
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) {
        self.here = page.is_sound();
        self.listens = page == Page::Sound;
        self.level = 0.0;
        self.reset(now);
        self.pointed.show(None, now);
        if !self.here {
            self.playing = None;
            self.pill = None;
            // Whatever happens until the page is open again isn't news then
            (self.spot, self.heard) = (None, None);
        }
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.tell_no_more(now);
    }

    pub fn refresh(&mut self) {
        self.amplified = Self::read_amplified();
    }

    pub fn subscription(&self) -> Subscription<Message> {
        if !self.here {
            return Subscription::none();
        }
        let focus = event::listen_with(|event, _, _| match event {
            iced::Event::Window(window::Event::Focused) => Some(Message::Focus(true)),
            iced::Event::Window(window::Event::Unfocused) => Some(Message::Focus(false)),
            _ => None,
        });
        let service = Subscription::run(sound::follow).map(Message::Heard);
        let mut all = vec![focus, service];
        if self.listens
            && self.focused
            && self.sound.muted(Direction::Input) == Some(false)
            && let Some(device) = self.sound.device_id(Direction::Input)
        {
            let device = device.to_owned();
            let level = Subscription::run_with(device, |device| listen::level(device));
            all.push(level.map(Message::Level));
        }
        Subscription::batch(all)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.open.is_moving(now)
            || self.pointed.is_moving(now)
            || self
                .pill
                .as_ref()
                .is_some_and(|pill| pill.shown.is_moving(now))
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Heard(update) => return self.hear(update),
            Message::Level(level) => self.level = level.max(self.level - FALL),
            Message::Focus(focused) => {
                self.focused = focused;
                if !focused {
                    self.level = 0.0;
                }
            }
            Message::Do(command) => {
                if matches!(command, Command::Choose(_) | Command::Profile(..)) {
                    self.chosen = Some(now);
                    self.open.show(None, now);
                    self.tell_no_more(now);
                }
                self.sound.change(command);
                if self.sound.muted(Direction::Input) != Some(false) {
                    self.level = 0.0;
                }
            }
            Message::Amplify(direction) => {
                let on = !self.is_amplified(direction);
                self.amplified[direction as usize] = on;
                if let Err(why) = direction.amplified().write(on) {
                    eprintln!("Amplification wasn't saved: {why}");
                }
                if !on {
                    self.sound.lower(direction);
                }
            }
            Message::Point(line, true) => self.pointed.show(Some(line), now),
            Message::Point(line, false) if self.pointed.current() == Some(&line) => {
                self.pointed.show(None, now);
            }
            Message::Point(..) => {}
            Message::Toggle(list) => {
                let open = self.open.current() != Some(&list);
                self.open.show(open.then_some(list), now);
            }
            Message::Test(side) => {
                let next = side.is_none().then_some(Side::Right);
                return self.test(side.unwrap_or(Side::Left), next, now);
            }
            Message::Tested(test, next) if test == self.tests => match next {
                Some(side) if self.here => return self.test(side, None, now),
                _ => self.playing = None,
            },
            Message::Settled(change) if change == self.changes => return self.settle(now),
            Message::Tested(..) | Message::Settled(_) => {}
            Message::Back => {
                let back = self.pill.as_ref().and_then(|pill| pill.back.as_ref());
                if let Some(way) = back.and_then(|(_, spot)| self.sound.way_to(spot)) {
                    self.chosen = Some(now);
                    self.sound.change(way);
                }
                self.tell_no_more(now);
            }
            Message::Told(pill) => {
                if pill == self.pills {
                    self.tell_no_more(now);
                }
            }
            Message::Icon(name, icon) => {
                self.icons.insert(name, icon);
            }
        }
        Task::none()
    }

    fn hear(&mut self, update: Update) -> Task<Message> {
        let plays = matches!(
            update,
            Update::Event(cosmic_settings_audio_client::Event::Playback(..))
        );
        self.sound.apply(update);
        let icons = if plays {
            self.find_icons()
        } else {
            Task::none()
        };
        let spot = self.sound.spot();
        if spot == self.heard {
            return icons;
        }
        self.heard = spot;
        self.changes += 1;
        let change = self.changes;
        let settled = Task::perform(tokio::time::sleep(SETTLE), move |()| {
            Message::Settled(change)
        });
        Task::batch([icons, settled])
    }

    /// Looks for the icons of apps that are new.
    fn find_icons(&mut self) -> Task<Message> {
        let mut tasks = Vec::new();
        for app in self.sound.apps() {
            let name = icon_name(&app);
            if self.icons.contains_key(&name) {
                continue;
            }
            let info = app.info;
            let names = [
                &info.application_id,
                &info.icon_name,
                &info.application_name,
            ];
            let names = names.into_iter().flatten();
            let names: Vec<_> = names.filter(|name| !name.is_empty()).cloned().collect();
            let find = tokio::task::spawn_blocking(move || apps::icon(&names));
            self.icons.insert(name.clone(), None);
            tasks.push(Task::perform(find, move |icon| {
                Message::Icon(name.clone(), icon.ok().flatten())
            }));
        }
        Task::batch(tasks)
    }

    /// Says so if the sound went somewhere else by itself.
    fn settle(&mut self, now: Instant) -> Task<Message> {
        let Some(new) = self.sound.spot() else {
            return Task::none();
        };
        let old = self.spot.replace(new.clone());
        let chosen = self.chosen.take();
        let chosen = chosen.is_some_and(|when| now.saturating_duration_since(when) < CHOICE);
        let Some(old) = old.filter(|old| *old != new && !chosen) else {
            return Task::none();
        };
        let back = self.sound.way_to(&old).is_some();
        let words = if back {
            let device = new.title();
            crate::fl!("settings-sound-moved", device = device.as_ref())
        } else {
            let gone = old.gone();
            let device = new.title();
            crate::fl!(
                "settings-sound-gone-moved",
                gone = gone.as_str(),
                device = device.as_ref()
            )
        };
        let mut shown = Motion::new(0.0, 220);
        shown.restart(0.0, 1.0, now);
        self.pill = Some(Pill {
            words,
            back: back.then(|| {
                let device = old.short_title();
                (
                    crate::fl!("settings-sound-use", device = device.as_ref()),
                    old,
                )
            }),
            shown,
        });
        self.pills += 1;
        let pill = self.pills;
        Task::perform(tokio::time::sleep(TOLD), move |()| Message::Told(pill))
    }

    fn tell_no_more(&mut self, now: Instant) {
        if let Some(pill) = &mut self.pill {
            pill.shown.go(0.0, now);
        }
    }

    fn test(&mut self, side: Side, next: Option<Side>, now: Instant) -> Task<Message> {
        let Some(device) = self.sound.device_id(Direction::Output) else {
            return Task::none();
        };
        self.tests += 1;
        self.playing = Some((side, now));
        let (test, play) = (self.tests, listen::play(device.to_owned(), side));
        let both = async move { tokio::join!(play, tokio::time::sleep(TEST)) };
        Task::perform(both, move |_| Message::Tested(test, next))
    }

    // What shows

    fn volume<'a>(
        &self,
        line: Line,
        name: impl Into<std::borrow::Cow<'a, str>>,
        (id, node): (u32, &sound::Node),
        now: Instant,
    ) -> Volume<'a, crate::Message> {
        let direction = match line {
            Line::Device(direction) => direction,
            Line::App(_) => Direction::Output,
        };
        Volume {
            name: name.into(),
            is_microphone: direction == Direction::Input,
            value: node.volume,
            max: self.most(direction),
            muted: node.muted,
            pointed: self.pointed.at(&line, now),
            set: Box::new(move |volume| Message::Do(Command::Volume(id, volume)).into()),
            mute: Message::Do(Command::Mute(id, !node.muted)).into(),
            point: (
                Message::Point(line, true).into(),
                Message::Point(line, false).into(),
            ),
        }
    }

    fn slide<'a>(
        &self,
        kit: Colors,
        list: List,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.open.at(&list, now);
        let opens = self.open.current() == Some(&list);
        (open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    /// The device in use, and the others under it
    fn devices<'a>(
        &self,
        kit: Colors,
        direction: Direction,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let list = List::Devices(direction);
        let devices = self.sound.devices(direction);
        let (name, nothing) = match direction {
            Direction::Output => (
                crate::fl!("settings-sound-output-device"),
                crate::fl!("settings-sound-no-output"),
            ),
            Direction::Input => (
                crate::fl!("settings-sound-input-device"),
                crate::fl!("settings-sound-no-input"),
            ),
        };
        let chosen = devices.iter().find(|(_, _, chosen)| *chosen);
        let value = chosen.map_or(nothing, |(_, name, _)| name.clone());
        let open = self.open.at(&list, now);
        let row = kit.unfold(name, value, open, Message::Toggle(list).into());
        let slide = self.slide(kit, list, now, || {
            let rows = devices.into_iter().map(|(id, name, chosen)| {
                kit.pick(name, chosen, Message::Do(Command::Choose(id)).into())
            });
            column(rows).into()
        });
        std::iter::once(row).chain(slide).collect()
    }

    fn amplification<'a>(&self, kit: Colors, direction: Direction) -> Element<'a, crate::Message> {
        kit.toggle(
            crate::fl!("settings-sound-amplification"),
            Some(
                crate::fl!(
                    "settings-sound-amplification-note",
                    percent = self.formats.number(150, 0)
                )
                .into(),
            ),
            self.is_amplified(direction),
            Message::Amplify(direction).into(),
        )
    }

    /// Instead of everything, when COSMIC's service isn't there
    fn missing<'a>(&self, kit: Colors) -> Option<Element<'a, crate::Message>> {
        (!self.sound.is_connected()).then(|| {
            kit.groups([Group {
                title: None,
                rows: vec![kit.centered(None, crate::fl!("settings-sound-no-service"))],
            }])
        })
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        if let Some(missing) = self.missing(kit) {
            return missing;
        }
        let mut groups = Vec::new();

        let mut output = Vec::new();
        let device = self.sound.device(Direction::Output);
        if let Some(device) = device {
            let line = Line::Device(Direction::Output);
            output.push(kit.volume(self.volume(
                line,
                crate::fl!("settings-sound-output-volume"),
                device,
                now,
            )));
        }
        output.extend(self.devices(kit, Direction::Output, now));
        if let Some((id, node)) = device {
            output.push(kit.balance(Balance {
                value: node.balance(),
                set: Box::new(move |value| Message::Do(Command::Balance(id, value)).into()),
                playing: self.playing,
                test: Box::new(|side| Message::Test(side).into()),
            }));
        }
        output.push(self.amplification(kit, Direction::Output));
        groups.push(Group {
            title: Some(crate::fl!("settings-sound-output").into()),
            rows: output,
        });

        if !self.sound.devices(Direction::Input).is_empty() {
            let mut input = Vec::new();
            if let Some(device) = self.sound.device(Direction::Input) {
                let line = Line::Device(Direction::Input);
                input.push(kit.volume(self.volume(
                    line,
                    crate::fl!("settings-sound-input-volume"),
                    device,
                    now,
                )));
                input.push(kit.level(self.level));
            }
            input.extend(self.devices(kit, Direction::Input, now));
            input.push(self.amplification(kit, Direction::Input));
            groups.push(Group {
                title: Some(crate::fl!("settings-sound-input").into()),
                rows: input,
            });
        }

        let muted = device.is_some_and(|(_, node)| node.muted);
        let mut seen = Vec::new();
        let mut who: Vec<(Option<&Picture>, bool)> = Vec::new();
        for app in self.sound.apps() {
            let name = icon_name(&app);
            let still = muted || app.node.muted;
            // An app may play several things, but shows once
            if let Some(index) = seen.iter().position(|known| *known == name) {
                who[index].1 &= still;
                continue;
            }
            who.push((self.icon(&name), still));
            seen.push(name);
        }
        who.truncate(MOST);
        groups.push(Group {
            title: None,
            rows: vec![
                kit.who_plays(who, crate::Message::Go(Page::SoundApps)),
                kit.inner_page(
                    Page::SoundCards.title(),
                    "",
                    crate::Message::Go(Page::SoundCards),
                ),
            ],
        });
        kit.groups(groups)
    }

    fn icon(&self, name: &str) -> Option<&Picture> {
        self.icons.get(name)?.as_ref()
    }

    pub fn view_apps(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        if let Some(missing) = self.missing(kit) {
            return missing;
        }
        let muted = self.sound.muted(Direction::Output) == Some(true);
        let mut rows = Vec::new();
        for app in self.sound.apps() {
            let (id, list) = (app.id, List::App(app.id));
            let volume = self.volume(Line::App(id), app.name(), (id, app.node), now);
            rows.push(
                kit.app_volume(AppVolume {
                    volume,
                    icon: self.icon(&icon_name(&app)),
                    note: app
                        .title()
                        .map_or_else(|| crate::fl!("settings-sound-playing"), str::to_owned),
                    still: muted,
                    open: self.open.at(&list, now),
                    more: Message::Toggle(list).into(),
                }),
            );
            rows.extend(self.slide(kit, list, now, || {
                let output = self.sound.output_of(&app);
                let outputs = self.sound.devices(Direction::Output).into_iter();
                let outputs = outputs.map(|(device, name, _)| {
                    let choose = Message::Do(Command::PlayOn(id, device));
                    kit.pick(name, output == Some(device), choose.into())
                });
                let set = move |value| Message::Do(Command::Balance(id, value)).into();
                column![kit.caption(crate::fl!("settings-sound-output-device"))]
                    .extend(outputs)
                    .push(kit.small_balance(app.node.balance(), set))
                    .into()
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-sound-no-apps")));
        }
        kit.groups([Group { title: None, rows }])
    }

    pub fn view_cards(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        if let Some(missing) = self.missing(kit) {
            return missing;
        }
        let mut rows = Vec::new();
        for profiles in self.sound.profiles() {
            let list = List::Card(profiles.card);
            let chosen = profiles.all.iter().find(|(_, _, chosen)| *chosen);
            let value = chosen.map_or("", |(_, name, _)| *name);
            let open = self.open.at(&list, now);
            rows.push(kit.unfold(profiles.name, value, open, Message::Toggle(list).into()));
            rows.extend(self.slide(kit, list, now, || {
                let all = profiles.all.iter().map(|&(profile, name, chosen)| {
                    let choose = Message::Do(Command::Profile(profiles.card, profile));
                    kit.pick(name, chosen, choose.into())
                });
                column(all).into()
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-sound-no-cards")));
        }
        kit.groups([Group { title: None, rows }])
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let pill = self.pill.as_ref()?;
        let shown = pill.shown.at(now);
        if shown == 0.0 {
            return None;
        }
        let back = pill.back.as_ref();
        let offer = Offer {
            words: pill.words.clone(),
            dot: None,
            action: back.map(|(name, _)| (name.as_str().into(), Message::Back.into())),
            close: Some(Message::Told(self.pills).into()),
            left: None,
        };
        Some(kit.offer(offer, shown))
    }
}
