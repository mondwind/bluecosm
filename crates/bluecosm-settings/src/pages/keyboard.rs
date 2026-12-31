//! The Keyboard page: layouts, keys with another job, shortcuts, and how held keys repeat.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use crate::controls::shortcuts::{
    self, Action, All, Binding, Category, Modifiers, Pressed, Shortcut, caps, only_super, words,
};
use bluecosm_core::hardware::keyboard::{
    CAPS, COMPOSES, Caps, DELAY, Jobs, Key, LEVELS, Layout, Letters, NUMLOCK, Numlock, RATE,
    Source, Typing, layouts, letters,
};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::services::seat;
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::keys::{Board, NewSource, SourceRow, Typed};
use bluecosm_ui::widgets::page::{Group, Pill};
use bluecosm_ui::widgets::reveal::reveal;
use iced::{
    Element, Event, Subscription, Task, event, keyboard, mouse,
    widget::{column, operation, row, space},
    window,
};

use crate::{Page, SearchItem};

fn key_label(key: Key) -> String {
    match key {
        Key::CapsLock => crate::fl!("settings-kbd-key-caps-lock"),
        Key::LeftAlt => crate::fl!("settings-kbd-key-left-alt"),
        Key::RightAlt => crate::fl!("settings-kbd-key-right-alt"),
        Key::LeftSuper => crate::fl!("settings-kbd-key-left-super"),
        Key::RightSuper => crate::fl!("settings-kbd-key-right-super"),
        Key::LeftCtrl => crate::fl!("settings-kbd-key-left-ctrl"),
        Key::RightCtrl => crate::fl!("settings-kbd-key-right-ctrl"),
        Key::Menu => crate::fl!("settings-kbd-key-menu"),
        Key::ScrollLock => crate::fl!("settings-kbd-key-scroll-lock"),
        Key::PrintScreen => crate::fl!("settings-kbd-key-print-screen"),
    }
}

fn caps_label(caps: Caps) -> String {
    match caps {
        Caps::Escape => crate::fl!("settings-kbd-caps-escape"),
        Caps::SwapEscape => crate::fl!("settings-kbd-caps-swap-escape"),
        Caps::Backspace => crate::fl!("settings-kbd-caps-backspace"),
        Caps::Super => crate::fl!("settings-kbd-caps-super"),
        Caps::Control => crate::fl!("settings-kbd-caps-control"),
        Caps::SwapControl => crate::fl!("settings-kbd-caps-swap-control"),
    }
}

fn numlock_label(state: Numlock) -> String {
    match state {
        Numlock::BootOff => crate::fl!("settings-kbd-numlock-off"),
        Numlock::BootOn => crate::fl!("settings-kbd-numlock-on"),
        Numlock::LastBoot => crate::fl!("settings-kbd-numlock-last"),
    }
}

const NUMLOCKS: [Numlock; 3] = [Numlock::BootOff, Numlock::BootOn, Numlock::LastBoot];
/// What the search finds. It finds the shortcuts too.
pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Keyboard,
        en_name: "Input Sources",
        localized: || crate::fl!("settings-kbd-input-sources"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Add input source",
        localized: || crate::fl!("settings-kbd-add-source"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Alternate characters key",
        localized: || crate::fl!("settings-kbd-level"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Compose key",
        localized: || crate::fl!("settings-kbd-compose"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Caps Lock key",
        localized: || crate::fl!("settings-kbd-caps"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Repeat delay",
        localized: || crate::fl!("settings-kbd-repeat-delay"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Repeat rate",
        localized: || crate::fl!("settings-kbd-repeat-rate"),
    },
    SearchItem {
        page: Page::Keyboard,
        en_name: "Numlock",
        localized: || crate::fl!("settings-kbd-numlock"),
    },
    SearchItem {
        page: Page::Shortcuts,
        en_name: "Keyboard shortcuts",
        localized: || crate::fl!("settings-kbd-shortcuts"),
    },
];
const SEARCH: &str = "shortcut-search";
/// Nothing has this name, so focusing it takes the cursor out of every field
const NOWHERE: &str = "nowhere";
/// How long the pill stays, and how long the key can be held before it is enough
const PILL: Duration = Duration::from_secs(3);
const ENOUGH: f32 = 6000.0;
/// A field gets the letter of a combination too, at about the same time
const SAME: Duration = Duration::from_millis(80);

#[derive(Debug, Clone)]
pub enum Message {
    /// All layouts that there are
    Layouts(Vec<Layout>),
    /// The place of the layout in use
    InUse(usize),
    /// The pointer is on this layout, so the keyboard shows it
    Point(Source),
    Leave(Source),
    Toggle(Fold),
    Up(usize),
    Down(usize),
    Remove(usize),
    Find(String),
    Extended,
    Add(Source),
    Level(Option<Key>),
    Compose(Option<Key>),
    Caps(Option<Caps>),
    Delay(u32),
    Rate(u32),
    Hold(bool),
    Numlock(Numlock),
    Dismiss,
    /// The pill has been there long enough, unless another one came
    Late(u64),
    Shortcut(ShortcutMessage),
}

#[derive(Debug, Clone)]
pub enum ShortcutMessage {
    Search(String),
    /// Something happened that can move the cursor to another field
    Look,
    /// Whether the search field has it
    Searching(bool),
    Key(keyboard::Key, keyboard::Location, keyboard::Modifiers),
    Modifiers(keyboard::Modifiers),
    /// The window isn't in use any more
    Away,
    /// Shows what a combination does, where that can be changed
    Open(Category, Action),
    /// Waits for a combination
    Record(Place),
    Delete(Binding),
    /// Leaves a taken combination where it is, or takes it
    Cancel,
    Replace,
    Reset(Action),
    Remove(Action),
    Name(String),
    Command(String),
    Close,
    Save,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Keyboard(message)
    }
}

impl From<ShortcutMessage> for crate::Message {
    fn from(message: ShortcutMessage) -> Self {
        Self::Keyboard(Message::Shortcut(message))
    }
}

/// What slides open under a row
#[derive(Debug, Clone, PartialEq)]
pub enum Fold {
    Source(usize),
    NewSource,
    Level,
    Compose,
    Caps,
    Numlock,
    Action(Action),
    NewShortcut,
}

/// What a typed combination is for
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Action(Action),
    New,
}

/// A shortcut that isn't there yet
#[derive(Default)]
struct Draft {
    name: String,
    command: String,
    binding: Option<Binding>,
}

pub struct State {
    formats: Formats,
    page: Option<Page>,
    /// Whether the page has ever been open. Only then does it need to know the layout in use.
    seen: bool,
    typing: Typing,
    numlock: Numlock,
    layouts: Vec<Layout>,
    letters: HashMap<Source, Option<Letters>>,
    in_use: usize,
    /// When the layouts changed here, which can change the one in use too
    moved: Option<Instant>,
    pointed: Option<Source>,
    query: String,
    extended: bool,
    /// The jobs of the keys before the last change, and how far that is
    before: Jobs,
    changed: Motion,
    examples: Motion,
    open: Shown<Fold>,
    held: Option<Instant>,
    switched: String,
    switches: u64,
    pill: Motion,

    all: All,
    search: String,
    /// The combination that the search field got
    found: Option<Binding>,
    found_at: Option<Instant>,
    searching: bool,
    recording: Option<Place>,
    /// What is held down while a combination is typed
    held_keys: Modifiers,
    /// Whether nothing but Super was pressed since it went down
    super_alone: bool,
    /// A taken combination, and what has it now
    asked: Option<(Action, Binding, String)>,
    draft: Draft,
    keys: Option<&'static seat::Shortcuts>,
    hold: Option<seat::Held>,
}

impl State {
    pub fn new() -> Self {
        let typing = Typing::read();
        let jobs = typing.jobs();
        Self {
            formats: Formats::of_env(),
            page: None,
            seen: false,
            typing,
            numlock: NUMLOCK.read().numlock_state,
            layouts: Vec::new(),
            letters: HashMap::new(),
            in_use: 0,
            moved: None,
            pointed: None,
            query: String::new(),
            extended: false,
            before: jobs,
            changed: Motion::new(1.0, 250),
            examples: Motion::new(f32::from(jobs.compose.is_some()), 260),
            open: Shown::new(260),
            held: None,
            switched: String::new(),
            switches: 0,
            pill: Motion::new(0.0, 220),
            all: All::read(),
            search: String::new(),
            found: None,
            found_at: None,
            searching: false,
            recording: None,
            held_keys: Modifiers::new(),
            super_alone: false,
            asked: None,
            draft: Draft::default(),
            keys: None,
            hold: None,
        }
    }

    /// The compositor can give this window the keys of shortcuts.
    pub fn can_hold(&mut self, keys: &'static seat::Shortcuts) {
        self.keys = Some(keys);
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let page = page.is_keyboard().then_some(page);
        if page == self.page {
            return Task::none();
        }
        self.page = page;
        self.pointed = None;
        self.held = None;
        self.open.show(None, now);
        self.query.clear();
        self.search.clear();
        self.found = None;
        self.searching = false;
        self.draft = Draft::default();
        self.stop(None);
        if page.is_none() {
            return Task::none();
        }
        self.seen = true;
        self.refresh(now);
        self.learn_letters();
        if self.layouts.is_empty() {
            let read = async {
                let layouts = tokio::task::spawn_blocking(layouts).await;
                layouts.unwrap_or_default()
            };
            return Task::perform(read, Message::Layouts);
        }
        Task::none()
    }

    pub fn reset(&mut self, now: Instant) {
        if self.recording.is_some() {
            // Escape was for that
            return;
        }
        self.open.show(None, now);
        self.search.clear();
        self.found = None;
        self.asked = None;
        self.pill.go(0.0, now);
    }

    /// Whether keys such as Tab are for a combination now
    pub fn takes_keys(&self) -> bool {
        self.recording.is_some()
    }

    pub fn refresh(&mut self, now: Instant) {
        if self.page.is_none() {
            return;
        }
        let typing = Typing::read();
        if typing != self.typing {
            self.type_like(typing, now);
        }
        self.numlock = NUMLOCK.read().numlock_state;
        self.all = All::read();
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let layout = if self.seen {
            Subscription::run(seat::layout).map(Message::InUse)
        } else {
            Subscription::none()
        };
        let keys = if self.searching || self.recording.is_some() {
            event::listen_with(|event, _, _| match event {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    location,
                    modifiers,
                    ..
                }) => Some(ShortcutMessage::Key(key, location, modifiers)),
                Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)) => {
                    Some(ShortcutMessage::Modifiers(modifiers))
                }
                Event::Window(window::Event::Unfocused) => Some(ShortcutMessage::Away),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        let cursor = if self.page == Some(Page::Shortcuts) {
            event::listen_with(|event, _, _| match event {
                Event::Mouse(mouse::Event::ButtonReleased(_))
                | Event::Keyboard(keyboard::Event::KeyReleased {
                    key:
                        keyboard::Key::Named(keyboard::key::Named::Tab | keyboard::key::Named::Escape),
                    ..
                }) => Some(ShortcutMessage::Look),
                _ => None,
            })
        } else {
            Subscription::none()
        };
        Subscription::batch([
            layout,
            keys.map(Message::Shortcut),
            cursor.map(Message::Shortcut),
        ])
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let holds = self.held.is_some() && self.held_for(now) < Some(ENOUGH);
        holds
            || self.open.is_moving(now)
            || self.changed.is_moving(now)
            || self.examples.is_moving(now)
            || self.pill.is_moving(now)
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    /// For how many milliseconds the key to try is held
    fn held_for(&self, now: Instant) -> Option<f32> {
        let held = now.saturating_duration_since(self.held?);
        Some(held.as_secs_f32() * 1000.0)
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Layouts(layouts) => self.layouts = layouts,
            Message::InUse(place) => return self.switch(place, now),
            Message::Point(source) => {
                self.pointed = Some(source);
                self.learn_letters();
            }
            Message::Leave(source) if self.pointed.as_ref() == Some(&source) => {
                self.pointed = None;
            }
            Message::Leave(_) => {}
            Message::Toggle(fold) => {
                self.query.clear();
                self.stop(None);
                let opens = self.open.current() != Some(&fold);
                self.open.show(opens.then_some(fold), now);
            }
            Message::Up(place) => self.arrange(now, |sources| sources.swap(place - 1, place)),
            Message::Down(place) => self.arrange(now, |sources| sources.swap(place, place + 1)),
            Message::Remove(place) => self.arrange(now, |sources| {
                sources.remove(place);
            }),
            Message::Find(query) => self.query = query,
            Message::Extended => self.extended = !self.extended,
            Message::Add(source) => self.arrange(now, |sources| sources.push(source)),
            Message::Level(level) => self.give_job(now, |jobs| jobs.level = level),
            Message::Compose(compose) => self.give_job(now, |jobs| jobs.compose = compose),
            Message::Caps(caps) => self.give_job(now, |jobs| jobs.caps = caps),
            Message::Delay(delay) => {
                self.typing.repeat_delay = delay;
                self.save();
            }
            Message::Rate(rate) => {
                self.typing.repeat_rate = rate;
                self.save();
            }
            Message::Hold(held) => self.held = held.then_some(now),
            Message::Numlock(numlock) => {
                self.numlock = numlock;
                self.open.show(None, now);
                let mut config = NUMLOCK.read();
                config.numlock_state = numlock;
                if let Err(why) = NUMLOCK.write(config) {
                    eprintln!("Numlock wasn't saved: {why}");
                }
            }
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(switches) if switches == self.switches => self.pill.go(0.0, now),
            Message::Late(_) => {}
            Message::Shortcut(message) => return self.update_shortcuts(message, now),
        }
        Task::none()
    }

    fn save(&self) {
        if let Err(why) = self.typing.write() {
            eprintln!("The keyboard wasn't saved: {why}");
        }
    }

    /// Shows other settings, with the change of keys that they bring.
    fn type_like(&mut self, typing: Typing, now: Instant) {
        let (before, after) = (self.typing.jobs(), typing.jobs());
        if before != after {
            self.before = before;
            self.changed.restart(0.0, 1.0, now);
            self.examples.go(f32::from(after.compose.is_some()), now);
        }
        self.typing = typing;
        self.learn_letters();
    }

    fn give_job(&mut self, now: Instant, give: impl FnOnce(&mut Jobs)) {
        let mut jobs = self.typing.jobs();
        give(&mut jobs);
        let mut typing = self.typing.clone();
        typing.set_jobs(jobs);
        self.type_like(typing, now);
        self.save();
        self.open.show(None, now);
    }

    fn arrange(&mut self, now: Instant, change: impl FnOnce(&mut Vec<Source>)) {
        let mut sources = self.typing.sources();
        change(&mut sources);
        self.typing.set_sources(&sources);
        self.save();
        self.moved = Some(now);
        self.pointed = None;
        self.query.clear();
        self.open.show(None, now);
        self.learn_letters();
    }

    /// Another layout is in use, which the pill says.
    fn switch(&mut self, place: usize, now: Instant) -> Task<Message> {
        let was = std::mem::replace(&mut self.in_use, place);
        self.learn_letters();
        let moved = self
            .moved
            .is_some_and(|moved| now.saturating_duration_since(moved) < Duration::from_secs(1));
        if was == place || moved || self.page.is_none() {
            return Task::none();
        }
        let Some(source) = self.typing.sources().into_iter().nth(place) else {
            return Task::none();
        };
        self.switched = crate::fl!("settings-kbd-typing-in", name = self.name(&source));
        self.switches += 1;
        self.pill.go(1.0, now);
        let switches = self.switches;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(switches))
    }

    /// The layout that the keyboard shows
    fn shown(&self) -> Option<Source> {
        let sources = self.typing.sources();
        let in_use = sources.get(self.in_use).or(sources.first());
        self.pointed.as_ref().or(in_use).cloned()
    }

    fn learn_letters(&mut self) {
        if let Some(source) = self.shown()
            && !self.letters.contains_key(&source)
        {
            let letters = letters(&source);
            self.letters.insert(source, letters);
        }
    }

    fn name<'a>(&'a self, source: &'a Source) -> &'a str {
        let known = self.layouts.iter().find(|layout| layout.source == *source);
        match known {
            Some(layout) => &layout.name,
            None if source.variant.is_empty() => &source.layout,
            None => &source.variant,
        }
    }

    // Shortcuts

    fn update_shortcuts(&mut self, message: ShortcutMessage, now: Instant) -> Task<Message> {
        match message {
            ShortcutMessage::Search(words) => {
                let same = self
                    .found_at
                    .is_some_and(|at| now.saturating_duration_since(at) < SAME);
                if !same {
                    self.search = words;
                    self.found = None;
                }
            }
            ShortcutMessage::Look => {
                return operation::is_focused(SEARCH)
                    .map(|on| Message::Shortcut(ShortcutMessage::Searching(on)));
            }
            ShortcutMessage::Searching(on) => {
                self.searching = on;
                self.hold();
            }
            ShortcutMessage::Key(key, location, modifiers) => {
                return self.press(&key, location, modifiers, now);
            }
            ShortcutMessage::Modifiers(modifiers) => {
                let held = shortcuts::modifiers(modifiers);
                if self.super_alone && !held.logo {
                    self.super_alone = false;
                    return self.take(only_super(), now);
                }
                if !held.logo {
                    self.super_alone = false;
                }
                self.held_keys = held;
            }
            ShortcutMessage::Away => {
                self.searching = false;
                self.stop(None);
                return operation::focus(NOWHERE);
            }
            // The window goes to that page first, and then this opens there
            ShortcutMessage::Open(_, action) => {
                self.open.show(Some(Fold::Action(action)), now);
            }
            ShortcutMessage::Record(place) => {
                let again = self.recording.as_ref() == Some(&place);
                self.stop((!again).then_some(place));
                return operation::focus(NOWHERE).chain(reveal());
            }
            ShortcutMessage::Delete(binding) => self.change(|all| all.take_away(&binding)),
            ShortcutMessage::Cancel => self.asked = None,
            ShortcutMessage::Replace => {
                if let Some((action, binding, _)) = self.asked.take() {
                    self.change(|all| all.give(action, binding));
                }
            }
            ShortcutMessage::Reset(action) => {
                self.stop(None);
                self.change(|all| all.reset(&action));
            }
            ShortcutMessage::Remove(action) => {
                self.stop(None);
                self.open.show(None, now);
                self.change(|all| all.remove(&action));
            }
            ShortcutMessage::Name(name) => self.draft.name = name,
            ShortcutMessage::Command(command) => self.draft.command = command,
            ShortcutMessage::Close => {
                self.stop(None);
                self.open.show(None, now);
                self.draft = Draft::default();
            }
            ShortcutMessage::Save => {
                if let Some((name, command, binding)) = self.finished() {
                    self.change(|all| all.add(&name, &command, binding));
                    return self.update_shortcuts(ShortcutMessage::Close, now);
                }
            }
        }
        Task::none()
    }

    /// The new shortcut, once it has everything and nothing else has its combination
    fn finished(&self) -> Option<(String, String, Binding)> {
        let [name, command] = [&self.draft.name, &self.draft.command].map(|words| words.trim());
        let binding = self.draft.binding.as_ref()?;
        let whole = !name.is_empty() && !command.is_empty() && self.all.user_of(binding).is_none();
        whole.then(|| (name.to_owned(), command.to_owned(), binding.clone()))
    }

    fn change(&mut self, change: impl FnOnce(&mut All)) {
        // Something else may have changed them since they were read
        self.all = All::read();
        change(&mut self.all);
        if let Err(why) = self.all.save() {
            eprintln!("The shortcuts weren't saved: {why}");
        }
    }

    /// Waits for a combination for something else, or not any more.
    fn stop(&mut self, next: Option<Place>) {
        self.recording = next;
        self.held_keys = Modifiers::new();
        self.super_alone = false;
        self.asked = None;
        self.hold();
    }

    /// Keeps combinations from doing something while they are typed here.
    fn hold(&mut self) {
        let wants = self.searching || self.recording.is_some();
        if !wants {
            self.hold = None;
        } else if self.hold.is_none() {
            self.hold = self.keys.map(seat::Shortcuts::hold);
        }
    }

    fn press(
        &mut self,
        key: &keyboard::Key,
        location: keyboard::Location,
        modifiers: keyboard::Modifiers,
        now: Instant,
    ) -> Task<Message> {
        let named = match key {
            keyboard::Key::Named(named) => Some(*named),
            _ => None,
        };
        if modifiers.is_empty() {
            match named {
                Some(keyboard::key::Named::Escape) => {
                    self.found = None;
                    self.stop(None);
                    return Task::none();
                }
                Some(keyboard::key::Named::Backspace) if self.recording == Some(Place::New) => {
                    self.draft.binding = None;
                    return Task::none();
                }
                _ => {}
            }
        }
        match shortcuts::pressed(key, location, modifiers) {
            Pressed::Held(held) => {
                self.super_alone = held == only_super().modifiers;
                self.held_keys = held;
                Task::none()
            }
            Pressed::Whole(binding) => {
                self.super_alone = false;
                self.take(binding, now)
            }
            Pressed::Alone => {
                self.super_alone = false;
                Task::none()
            }
        }
    }

    fn take(&mut self, binding: Binding, now: Instant) -> Task<Message> {
        match self.recording.clone() {
            Some(Place::Action(action)) => {
                self.stop(None);
                match self.all.user_of(&binding) {
                    Some(user) if *user == action => {}
                    Some(_) => {
                        let user = self.all.named_user_of(&binding);
                        let name = user.map(|(name, _)| name).unwrap_or_default();
                        self.asked = Some((action, binding, name));
                        return reveal();
                    }
                    None => self.change(|all| all.give(action, binding)),
                }
            }
            Some(Place::New) => {
                self.stop(None);
                self.draft.binding = Some(binding);
            }
            None if self.searching && is_for_search(&binding) => {
                self.search.clear();
                self.found = Some(binding);
                self.found_at = Some(now);
            }
            None => {}
        }
        Task::none()
    }

    // What shows

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        match self.page {
            Some(Page::Shortcuts) => self.view_shortcuts(kit, now),
            Some(Page::ShortcutGroup(category)) => {
                let mut rows = self.shortcuts(self.all.of(category), kit, now);
                if category == Category::Custom {
                    if rows.is_empty() {
                        rows.push(kit.remark(crate::fl!("settings-kbd-custom-empty")));
                    }
                    rows.extend(self.new_shortcut(kit, now));
                }
                kit.groups([Group { title: None, rows }])
            }
            _ => self.view_page(kit, now),
        }
    }

    fn view_page(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let group = |title: String, rows| Group {
            title: Some(title.into()),
            rows,
        };
        let shortcuts = kit.inner_page(
            crate::fl!("settings-kbd-shortcuts-open"),
            "",
            crate::Message::Go(Page::Shortcuts),
        );
        let numlock = NUMLOCKS.map(|state| {
            let pick = Message::Numlock(state).into();
            (numlock_label(state), state == self.numlock, pick)
        });
        let numlock = self.fold(
            Fold::Numlock,
            (
                crate::fl!("settings-kbd-numlock-state"),
                numlock_label(self.numlock),
            ),
            kit.picks(None, numlock),
            (kit, now),
        );
        kit.groups([
            Group {
                title: None,
                rows: vec![self.board(kit, now)],
            },
            group(
                crate::fl!("settings-kbd-input-sources"),
                self.sources(kit, now),
            ),
            group(
                crate::fl!("settings-kbd-special"),
                self.special_keys(kit, now),
            ),
            group(crate::fl!("settings-kbd-shortcuts"), vec![shortcuts]),
            group(crate::fl!("settings-kbd-typing"), self.repeat(kit, now)),
            group(crate::fl!("settings-kbd-numlock"), numlock),
        ])
    }

    /// A row with a value, and what slides open under it
    fn fold<'a>(
        &self,
        fold: Fold,
        (name, value): (String, String),
        content: Element<'a, crate::Message>,
        (kit, now): (Colors, Instant),
    ) -> Vec<Element<'a, crate::Message>> {
        let open = self.open.at(&fold, now);
        let opens = self.open.current() == Some(&fold);
        let mut rows = vec![kit.unfold(name, value, open, Message::Toggle(fold).into())];
        if open > 0.0 {
            rows.push(kit.slide(content, open, opens));
        }
        rows
    }

    fn board<'a>(&self, kit: Colors, now: Instant) -> Element<'a, crate::Message> {
        let jobs = self.typing.jobs();
        let sources = self.typing.sources();
        let shown = self.shown();
        let clash = jobs.clash();
        let is_warning = clash.is_some();
        let caption = clash.unwrap_or_else(|| {
            let name = shown.as_ref().map_or("", |source| self.name(source));
            let in_use = sources.get(self.in_use).or(sources.first());
            if shown.as_ref() == in_use {
                name.to_owned()
            } else {
                crate::fl!("settings-kbd-preview", name = name)
            }
        });
        kit.board(&Board {
            letters: shown
                .and_then(|source| self.letters.get(&source))
                .and_then(Option::as_ref),
            jobs,
            before: self.before,
            changed: self.changed.at(now),
            caption,
            is_warning,
        })
    }

    fn sources(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let sources = self.typing.sources();
        let count = sources.len();
        let mut rows = Vec::new();
        for (place, source) in sources.iter().enumerate() {
            let fold = Fold::Source(place);
            let open = self.open.at(&fold, now);
            let opens = self.open.current() == Some(&fold);
            // The name outlives this list, since the layouts know it too
            let known = self.layouts.iter().find(|layout| layout.source == *source);
            rows.push(kit.source(SourceRow {
                name: known.map_or("", |layout| &layout.name),
                in_use: count > 1 && place == self.in_use.min(count - 1),
                options: (Message::Toggle(fold).into(), open),
                point: Message::Point(source.clone()).into(),
                leave: Message::Leave(source.clone()).into(),
            }));
            if open > 0.0 {
                let choices = [
                    (
                        crate::fl!("settings-kbd-move-up"),
                        place > 0,
                        Message::Up(place),
                    ),
                    (
                        crate::fl!("settings-kbd-move-down"),
                        place + 1 < count,
                        Message::Down(place),
                    ),
                    (
                        crate::fl!("settings-kbd-remove"),
                        count > 1,
                        Message::Remove(place),
                    ),
                ];
                let choices =
                    choices.map(|(name, can, message)| (name.into(), can.then(|| message.into())));
                rows.push(kit.slide(kit.choices(choices), open, opens));
            }
        }
        rows.push(kit.add_row(
            crate::fl!("settings-kbd-add-source"),
            Message::Toggle(Fold::NewSource).into(),
        ));
        let open = self.open.at(&Fold::NewSource, now);
        if open > 0.0 {
            let opens = self.open.current() == Some(&Fold::NewSource);
            rows.push(kit.slide(self.new_sources(kit, &sources), open, opens));
        }
        if count > 1 {
            let keys = self.all.first(&shortcuts::SWITCH_LAYOUT);
            if let Some(keys) = keys.as_ref().map(words) {
                rows.push(kit.remark(crate::fl!("settings-kbd-switch-hint", keys = keys.as_str())));
            }
        }
        rows
    }

    fn new_sources(&self, kit: Colors, sources: &[Source]) -> Element<'_, crate::Message> {
        let query = self.query.trim().to_lowercase();
        let found = self.layouts.iter().filter(|layout| {
            (self.extended || !layout.is_extended) && layout.name.to_lowercase().contains(&query)
        });
        let rows = found.map(|layout| NewSource {
            name: &layout.name,
            is_inside: query.is_empty() && layout.is_variant(),
            add: (!sources.contains(&layout.source))
                .then(|| Message::Add(layout.source.clone()).into()),
            point: Message::Point(layout.source.clone()).into(),
            leave: Message::Leave(layout.source.clone()).into(),
        });
        let field = kit
            .field(crate::fl!("settings-kbd-search-sources"), &self.query)
            .on_change(|words| Message::Find(words).into());
        let extended = (self.extended, Message::Extended.into());
        kit.new_sources(field, extended, rows.collect())
    }

    fn special_keys<'a>(&self, kit: Colors, now: Instant) -> Vec<Element<'a, crate::Message>> {
        let jobs = self.typing.jobs();
        let none = crate::fl!("settings-kbd-none");
        let level = LEVELS.map(|(key, _)| {
            let pick = Message::Level(Some(key)).into();
            (key_label(key), jobs.level == Some(key), pick)
        });
        let no_level = (
            none.clone(),
            jobs.level.is_none(),
            Message::Level(None).into(),
        );
        let compose = COMPOSES.map(|(key, _)| {
            let pick = Message::Compose(Some(key)).into();
            (key_label(key), jobs.compose == Some(key), pick)
        });
        let no_compose = (
            none.clone(),
            jobs.compose.is_none(),
            Message::Compose(None).into(),
        );
        let caps = CAPS.map(|(job, _)| {
            let pick = Message::Caps(Some(job)).into();
            (caps_label(job), jobs.caps == Some(job), pick)
        });
        let usual = key_label(Key::CapsLock);
        let no_caps = (
            usual.clone(),
            jobs.caps.is_none(),
            Message::Caps(None).into(),
        );

        let mut rows = self.fold(
            Fold::Level,
            (
                crate::fl!("settings-kbd-level"),
                jobs.level.map_or_else(|| none.clone(), key_label),
            ),
            kit.picks(None, std::iter::once(no_level).chain(level)),
            (kit, now),
        );
        rows.extend(self.fold(
            Fold::Compose,
            (
                crate::fl!("settings-kbd-compose"),
                jobs.compose.map_or_else(|| none.clone(), key_label),
            ),
            kit.picks(
                Some(crate::fl!("settings-kbd-compose-note").into()),
                std::iter::once(no_compose).chain(compose),
            ),
            (kit, now),
        ));
        let shown = self.examples.at(now);
        if shown > 0.0 {
            // On its way out, it keeps the key that it had
            let key = jobs.compose.or(self.before.compose);
            let key = key.map_or_else(|| crate::fl!("settings-kbd-compose-fallback"), key_label);
            let examples = [("O", "C", "©"), ("'", "E", "é"), ("=", "E", "€")];
            let examples = examples.map(|(first, second, gives)| {
                (
                    vec![key.clone(), first.to_owned(), second.to_owned()],
                    gives,
                )
            });
            rows.push(kit.slide(kit.examples(examples), shown, false));
        }
        rows.extend(self.fold(
            Fold::Caps,
            (
                crate::fl!("settings-kbd-caps"),
                jobs.caps.map_or(usual, caps_label),
            ),
            kit.picks(None, std::iter::once(no_caps).chain(caps)),
            (kit, now),
        ));
        rows
    }

    fn repeat<'a>(&self, kit: Colors, now: Instant) -> Vec<Element<'a, crate::Message>> {
        let (delay, rate) = (self.typing.repeat_delay, self.typing.repeat_rate);
        vec![
            kit.between_ends(
                crate::fl!("settings-kbd-repeat-delay"),
                [
                    crate::fl!("settings-kbd-short"),
                    crate::fl!("settings-kbd-long"),
                ],
                delay,
                DELAY,
                |delay| Message::Delay(delay).into(),
            ),
            kit.between_ends(
                crate::fl!("settings-kbd-repeat-rate"),
                [
                    crate::fl!("settings-kbd-slow"),
                    crate::fl!("settings-kbd-fast"),
                ],
                rate,
                RATE,
                |rate| Message::Rate(rate).into(),
            ),
            kit.try_key(self.held_for(now), delay, rate, |held| {
                Message::Hold(held).into()
            }),
        ]
    }

    fn view_shortcuts(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let hint = crate::fl!("settings-kbd-search-shortcuts");
        let field = kit
            .field(hint, &self.search)
            .id(SEARCH)
            .on_change(|words| ShortcutMessage::Search(words).into());
        let found = self.found.as_ref().map(|binding| {
            let user = self.all.user_of(binding);
            let (name, category) = self
                .all
                .named_user_of(binding)
                .unwrap_or_else(|| (crate::fl!("settings-kbd-nothing-uses"), None));
            let open = user
                .zip(category)
                .map(|(action, category)| ShortcutMessage::Open(category, action.clone()).into());
            let place = category.map_or_else(String::new, Category::name);
            kit.found(caps(binding), name, place, open)
        });
        let top = Group {
            title: None,
            rows: vec![kit.under(column![field].push(found).spacing(6))],
        };
        let query = self.search.trim().to_lowercase();
        if query.is_empty() {
            let rows = Category::ALL.map(|category| {
                let all = self.all.of(category);
                let changed = all.iter().filter(|shortcut| shortcut.is_changed).count();
                let value = if changed > 0 {
                    crate::fl!(
                        "settings-kbd-modified",
                        shown = self.formats.number(i64::try_from(changed).unwrap_or(0), 0)
                    )
                } else {
                    String::new()
                };
                let go = crate::Message::Go(Page::ShortcutGroup(category));
                kit.inner_page(category.name(), value, go)
            });
            let rows = Group {
                title: None,
                rows: rows.into(),
            };
            return kit.groups([top, rows]);
        }
        let all = Category::ALL
            .into_iter()
            .flat_map(|category| self.all.of(category));
        let hits = all.filter(|shortcut| {
            let mut keys = shortcut.bindings.iter().map(words);
            let en = shortcuts::en_name(&shortcut.action);
            shortcut.name.to_lowercase().contains(&query)
                || en.to_lowercase().contains(&query)
                || keys.any(|keys| keys.to_lowercase().contains(&query))
        });
        let mut rows = self.shortcuts(hits.collect(), kit, now);
        if rows.is_empty() {
            rows.push(kit.remark(crate::fl!("settings-kbd-shortcuts-empty")));
        }
        kit.groups([top, Group { title: None, rows }])
    }

    fn shortcuts<'a>(
        &self,
        shortcuts: Vec<Shortcut>,
        kit: Colors,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let mut rows = Vec::new();
        for shortcut in shortcuts {
            let fold = Fold::Action(shortcut.action.clone());
            let open = self.open.at(&fold, now);
            let opens = self.open.current() == Some(&fold);
            rows.push(kit.shortcut(
                shortcut.name.clone(),
                shortcut.is_changed,
                shortcut.bindings.iter().map(caps).collect(),
                open,
                Message::Toggle(fold).into(),
            ));
            if open > 0.0 {
                rows.push(kit.slide(self.panel(shortcut, kit), open, opens));
            }
        }
        rows
    }

    /// Everything that can be done with one shortcut
    fn panel<'a>(&self, shortcut: Shortcut, kit: Colors) -> Element<'a, crate::Message> {
        let Shortcut {
            action,
            bindings,
            is_changed,
            ..
        } = shortcut;
        let command = match &action {
            Action::Spawn(command) => Some(command.clone()),
            _ => None,
        };
        let is_own = command.is_some();
        // The user's own goes away with its last combination, which has a button of its own
        let can_delete = !is_own || bindings.len() > 1;
        let rows = bindings.into_iter().map(|binding| {
            let keys = caps(&binding);
            let delete = ShortcutMessage::Delete(binding).into();
            kit.combination(keys, can_delete.then_some(delete))
        });
        let place = Place::Action(action.clone());
        let is_listening = self.recording.as_ref() == Some(&place);
        let record = ShortcutMessage::Record(place);
        let typed = is_listening.then(|| {
            kit.typed(Typed {
                keys: caps(&Binding::new(self.held_keys.clone(), None)),
                is_listening,
                press: record.clone().into(),
            })
        });
        let asked = self.asked.as_ref().filter(|(asked, ..)| *asked == action);
        let is_asked = asked.is_some();
        let asked = asked.map(|(_, binding, name)| {
            let others = self.all.others(binding);
            let left = if others.is_empty() {
                crate::fl!("settings-kbd-replace-disabled")
            } else {
                let mut others = others.iter().map(words);
                let first = others.next().unwrap_or_default();
                let joined = others.fold(first, |a, b| {
                    crate::fl!("settings-kbd-replace-and", a = a.as_str(), b = b.as_str())
                });
                crate::fl!("settings-kbd-replace-keep", others = joined.as_str())
            };
            let keys = words(binding);
            let question = crate::fl!(
                "settings-kbd-replace-question",
                keys = keys.as_str(),
                name = name.as_str(),
                left = left.as_str()
            );
            kit.replace(
                question,
                ShortcutMessage::Cancel.into(),
                ShortcutMessage::Replace.into(),
            )
        });
        let remove = is_own.then(|| {
            let remove = ShortcutMessage::Remove(action.clone()).into();
            (crate::fl!("settings-kbd-remove-shortcut").into(), remove)
        });
        let reset = is_changed.then(|| {
            (
                crate::fl!("settings-kbd-reset-default").into(),
                ShortcutMessage::Reset(action).into(),
            )
        });
        let add = (!is_listening && !is_asked).then(|| {
            (
                crate::fl!("settings-kbd-add-keybinding").into(),
                record.into(),
            )
        });
        let buttons = kit.panel_buttons(remove, reset.into_iter().chain(add));
        let command = command.map(|command| {
            kit.explain(crate::fl!(
                "settings-kbd-command-line",
                command = command.as_str()
            ))
        });
        let content = column![]
            .push(command)
            .extend(rows)
            .push(typed)
            .push(asked)
            .push(buttons)
            .spacing(4);
        kit.panel(content)
    }

    fn new_shortcut(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let toggle = Message::Toggle(Fold::NewShortcut).into();
        let mut rows = vec![kit.add_row(crate::fl!("settings-kbd-add-shortcut"), toggle)];
        let open = self.open.at(&Fold::NewShortcut, now);
        if open == 0.0 {
            return rows;
        }
        let is_listening = self.recording == Some(Place::New);
        let keys = match &self.draft.binding {
            Some(binding) if !is_listening => caps(binding),
            _ => caps(&Binding::new(self.held_keys.clone(), None)),
        };
        let typed = kit.typed(Typed {
            keys,
            is_listening,
            press: ShortcutMessage::Record(Place::New).into(),
        });
        let user = self.draft.binding.as_ref();
        let user = user.and_then(|binding| self.all.named_user_of(binding));
        let warning = user
            .map(|(name, _)| kit.warning(crate::fl!("settings-kbd-used-by", name = name.as_str())));
        let save = self.finished().map(|_| ShortcutMessage::Save.into());
        let bottom = row![]
            .push(warning)
            .push(space().width(iced::Length::Fill))
            .push(kit.pill(
                crate::fl!("settings-kbd-cancel"),
                Pill::Plain,
                Some(ShortcutMessage::Close.into()),
            ))
            .push(kit.pill(crate::fl!("settings-kbd-add"), Pill::Main, save))
            .spacing(8)
            .align_y(iced::Center);
        let form = column![
            kit.label(crate::fl!("settings-kbd-shortcut-name")),
            kit.field("", &self.draft.name)
                .on_change(|words| ShortcutMessage::Name(words).into()),
            kit.label(crate::fl!("settings-kbd-command")),
            kit.field("", &self.draft.command)
                .on_change(|words| ShortcutMessage::Command(words).into()),
            typed,
            bottom
        ];
        let opens = self.open.current() == Some(&Fold::NewShortcut);
        rows.push(kit.slide(kit.under(form.spacing(6)), open, opens));
        rows
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        (shown > 0.0).then(|| {
            let offer = Offer {
                words: self.switched.clone(),
                dot: None,
                action: None,
                close: Some(Message::Dismiss.into()),
                left: None,
            };
            kit.offer(offer, shown)
        })
    }
}

/// Whether the search field takes this as a combination. The rest is for typing in it.
fn is_for_search(binding: &Binding) -> bool {
    let held = &binding.modifiers;
    let only_ctrl = held.ctrl && !held.logo && !held.alt && !held.shift;
    let keys = words(binding);
    if only_ctrl {
        let letter = keys.trim_start_matches("Ctrl+");
        return !["A", "C", "V", "X", "Z"].contains(&letter)
            && !["Left", "Right", "BackSpace", "Delete"].contains(&letter);
    }
    if held.logo || held.ctrl || held.alt {
        return true;
    }
    // By themselves, only keys that do nothing in a field
    let edits = [
        "Left", "Right", "Up", "Down", "Home", "End", "Delete", "Escape",
    ];
    !held.shift && !edits.contains(&keys.as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_field_still_types() {
        let takes = |words: &str| is_for_search(&words.parse().unwrap());
        assert!(takes("Super+t") && takes("Super") && takes("Ctrl+Alt+t") && takes("F5"));
        assert!(takes("XF86AudioMute") && takes("Super+Left"));
        assert!(!takes("Ctrl+a") && !takes("Left") && !takes("Shift+Home") && !takes("Delete"));
    }
}
