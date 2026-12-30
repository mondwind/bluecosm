//! The Dock tab: whether the dock shows, where it is, how it looks and what is in it. The picture
//! above shows it on all displays. Applets only go into COSMIC's own dock.

use std::{
    io,
    time::{Duration, Instant},
};

use bluecosm_core::desktop::dock::{self, APP_TRAY, Background, Dock, Edge, Output, Segment, Size};
use bluecosm_core::desktop::panel::Panel;
use bluecosm_core::hardware::wallpapers::{self, Display};
use bluecosm_ui::apps::{self, App};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::lanes::{Act, Chip, Lane, Sign};
use bluecosm_ui::widgets::miniature::{DockPicture, Screen};
use bluecosm_ui::widgets::page::Group;
use bluecosm_ui::widgets::reveal::reveal;
use bluecosm_ui::widgets::stage::Pointer;
use iced::{Element, Task, widget::column};

use crate::{Found, Page, panel::Tab};

const DOCK: &str = "Dock";
const HIDE: &str = "Automatically hide dock";
const POSITION: &str = "Position on screen";
const DISPLAY: &str = "Show on display";
const FOLLOW: &str = "Same look as the panel";
const GAP: &str = "Gap between dock and screen edges";
const EXTEND: &str = "Extend dock to screen edges";
const APPEARANCE: &str = "Appearance";
const SIZE: &str = "Size";
const OPACITY: &str = "Background opacity";
const ADD: &str = "Add applet";
const PINNED: &str = "Pinned apps";
const PIN: &str = "Pin another app";
const NOTHING: &str = "Place applets here";
/// How long the pill at the bottom stays
const PILL: Duration = Duration::from_secs(6);

const HERE: Page = Page::Panel(Tab::Dock);
pub const SETTINGS: &[Found] = &[
    Found(HERE, DOCK),
    Found(HERE, HIDE),
    Found(HERE, "Position of the dock on screen"),
    Found(HERE, "Show dock on display"),
    Found(HERE, "Same look as the panel for the dock"),
    Found(HERE, GAP),
    Found(HERE, EXTEND),
    Found(HERE, "Size of the dock"),
    Found(HERE, "Applets in the dock"),
    Found(HERE, PINNED),
];

const EDGES: [(Edge, &str); 4] = [
    (Edge::Left, "Left"),
    (Edge::Right, "Right"),
    (Edge::Top, "Top"),
    (Edge::Bottom, "Bottom"),
];
const LOOKS: [(Background, &str); 3] = [
    (Background::ThemeDefault, "Match desktop"),
    (Background::Light, "Light"),
    (Background::Dark, "Dark"),
];

fn name(segment: Segment) -> &'static str {
    match segment {
        Segment::Start => "Start segment",
        Segment::Center => "Center segment",
        Segment::End => "End segment",
    }
}

const GONE: &str = ", not installed";

/// What to call something that isn't installed
fn gone(id: &str) -> String {
    let short = id.rsplit('.').next().unwrap_or(id);
    format!("{short}{GONE}")
}

#[derive(Debug, Clone)]
pub enum Message {
    Displays(Vec<Display>),
    Apps(Vec<apps::Applet>, Vec<App>),
    Point(Pointer),
    Toggle(Fold),
    Turn,
    Follow,
    Set(Change),
    /// The line for the size is let go
    UseSize,
    Act(String, Act<Segment>),
    Put(String, Segment),
    Search(String),
    Add(String),
    Pin(String, Act<()>),
    AddPin(String),
    Restore,
    Reset,
    Undo,
    Dismiss(u64),
}

/// A setting that has a new value
#[derive(Debug, Clone)]
pub enum Change {
    Hides,
    Edge(Edge),
    Output(Output),
    Gap,
    Extends,
    Background(Background),
    Size(u32),
    Opacity(u32),
}

/// What can be open on the page
#[derive(Debug, Clone, PartialEq)]
pub enum Fold {
    Applet(String),
    App(String),
    Add,
    Pin,
    Edge,
    Output,
    Background,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Dock(message)
    }
}

/// How something was, to go back to
enum Before {
    Dock(Box<Dock>, bool),
    Pinned(Vec<String>),
}

pub struct State {
    is_here: bool,
    is_on: bool,
    /// Whether it is Bluecosm's dock, not COSMIC's
    is_own: bool,
    follows: bool,
    /// None if COSMIC has no settings for it
    dock: Option<Dock>,
    usual: Dock,
    pinned: Vec<String>,
    panel: Panel,
    /// Whether the size is still being chosen
    sizes: bool,

    screens: Vec<Screen>,
    peek: Option<usize>,
    applets: Vec<apps::Applet>,
    apps: Vec<App>,
    open: Shown<Fold>,
    query: String,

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
            is_on: false,
            is_own: false,
            follows: false,
            dock: None,
            usual: Dock::default(),
            pinned: Vec::new(),
            panel: Panel::default(),
            sizes: false,
            screens: Vec::new(),
            peek: None,
            applets: Vec::new(),
            apps: Vec::new(),
            open: Shown::new(240),
            query: String::new(),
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
        let displays = Task::perform(wallpapers::displays(), Message::Displays);
        let apps = tokio::task::spawn_blocking(|| (apps::applets(), apps::all()));
        let apps = Task::perform(apps, |apps| {
            let (applets, apps) = apps.unwrap_or_default();
            Message::Apps(applets, apps)
        });
        Task::batch([displays, apps])
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.query.clear();
        self.peek = None;
        self.pill.go(0.0, now);
    }

    fn read(&mut self) {
        self.is_on = dock::is_on();
        self.is_own = dock::is_own();
        self.follows = dock::follows_panel();
        self.dock = Dock::read();
        self.usual = Dock::usual();
        self.pinned = dock::pinned();
        self.panel = Panel::read();
    }

    /// Follows the files, since COSMIC can change them too.
    pub fn refresh(&mut self) {
        if self.is_here && !self.sizes {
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

    fn change(&mut self, change: impl FnOnce(&mut Dock)) {
        // What COSMIC changed meanwhile stays
        self.sizes = false;
        self.read();
        let Some(before) = &self.dock else {
            return;
        };
        let mut dock = before.clone();
        change(&mut dock);
        report(dock.write(Some(before)));
        // What is on screen is what got saved
        self.read();
    }

    fn pin(&mut self, pinned: Vec<String>) {
        report(dock::pin(&pinned));
        self.read();
    }

    /// The dock as it is, to go back to
    fn as_is(&self) -> Option<Before> {
        let dock = self.dock.clone()?;
        Some(Before::Dock(Box::new(dock), self.follows))
    }

    /// Says what happened, with a way back
    fn tell(&mut self, note: String, before: Option<Before>, now: Instant) -> Task<Message> {
        self.note = note;
        self.before = before;
        self.since = now;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Dismiss(notes))
    }

    fn picture_of(&self) -> DockPicture<'_> {
        DockPicture {
            dock: self.dock.as_ref().filter(|_| self.is_on),
            screens: &self.screens,
            panel: self.panel.edge,
            pinned: self.pinned.len(),
            peek: self.peek,
        }
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Displays(displays) => {
                let screens = displays.into_iter().map(|display| Screen {
                    name: label(&display),
                    id: display.id,
                    shape: display.shape,
                    is_built_in: display.is_built_in,
                });
                self.screens = screens.collect();
            }
            Message::Apps(applets, apps) => {
                self.applets = applets;
                self.apps = apps;
            }
            Message::Point(pointer) => {
                self.peek = match pointer {
                    Pointer::At(at) | Pointer::Press(at) => self.picture_of().peek_at(at),
                    Pointer::Release(_) => self.peek,
                    Pointer::Away => None,
                };
            }
            Message::Toggle(fold) => {
                let opens = self.open.current() != Some(&fold);
                self.open.show(opens.then_some(fold), now);
                self.query.clear();
            }
            Message::Turn => {
                self.open.show(None, now);
                self.peek = None;
                report(dock::turn(!self.is_on));
                self.read();
            }
            Message::Follow => {
                report(dock::follow_panel(!self.follows));
                self.read();
            }
            Message::Set(Change::Size(step)) => {
                // Every size starts the applets again, so only the last one counts
                let size = Size::ALL.get(step as usize).copied();
                if let (Some(dock), Some(size)) = (&mut self.dock, size) {
                    dock.set_size(size);
                    self.sizes = true;
                }
            }
            Message::UseSize => {
                if let Some(size) = self.dock.as_ref().map(|dock| dock.size)
                    && self.sizes
                {
                    self.change(|dock| dock.set_size(size));
                }
            }
            Message::Set(change) => {
                self.peek = None;
                self.change(|dock| change.apply(dock));
            }
            Message::Act(applet, Act::Press) => {
                return self.update(Message::Toggle(Fold::Applet(applet)), now);
            }
            Message::Act(applet, Act::Drop(segment, index)) => {
                self.change(|dock| dock.put(&applet, segment, index));
            }
            Message::Act(applet, Act::Shift(on)) => self.change(|dock| dock.shift(&applet, on)),
            Message::Act(applet, Act::Remove) => {
                let before = self.as_is();
                self.open.show(None, now);
                self.change(|dock| dock.remove(&applet));
                let note = format!("{} removed", self.applet(&applet).0.replace(GONE, ""));
                return self.tell(note, before, now);
            }
            Message::Put(applet, segment) => {
                let place = self.dock.as_ref().and_then(|dock| dock.place_of(&applet));
                if place.is_some_and(|(place, _)| place == segment) {
                    return Task::none();
                }
                self.change(|dock| dock.put(&applet, segment, usize::MAX));
                return reveal();
            }
            Message::Search(words) => self.query = words,
            Message::Add(applet) => {
                let before = self.as_is();
                self.change(|dock| dock.put(&applet, Segment::End, usize::MAX));
                let note = format!("{} is in the end segment", self.applet(&applet).0);
                return self.tell(note, before, now);
            }
            Message::Pin(app, Act::Press) => {
                return self.update(Message::Toggle(Fold::App(app)), now);
            }
            Message::Pin(app, act) => return self.arrange_pinned(app, act, now),
            Message::AddPin(app) => {
                self.read();
                let mut pinned = self.pinned.clone();
                pinned.push(app);
                self.pin(pinned);
            }
            Message::Restore => {
                report(dock::restore());
                self.read();
            }
            Message::Reset => {
                let before = self.as_is();
                self.open.show(None, now);
                report(dock::follow_panel(false));
                let usual = self.usual.clone();
                self.change(|dock| *dock = usual);
                return self.tell("The dock is back to default".to_owned(), before, now);
            }
            Message::Undo => {
                self.pill.go(0.0, now);
                match self.before.take() {
                    Some(Before::Dock(before, follows)) => {
                        self.change(|dock| *dock = *before);
                        if follows != self.follows {
                            report(dock::follow_panel(follows));
                            self.read();
                        }
                    }
                    Some(Before::Pinned(pinned)) => self.pin(pinned),
                    None => {}
                }
            }
            Message::Dismiss(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Dismiss(_) => {}
        }
        Task::none()
    }

    fn arrange_pinned(&mut self, app: String, act: Act<()>, now: Instant) -> Task<Message> {
        self.read();
        let before = self.pinned.clone();
        let mut pinned = before.clone();
        let Some(index) = pinned.iter().position(|it| *it == app) else {
            return Task::none();
        };
        pinned.remove(index);
        let to = match act {
            Act::Press => return Task::none(),
            Act::Remove => {
                self.open.show(None, now);
                self.pin(pinned);
                let note = format!("{} unpinned", self.app(&app).0.replace(GONE, ""));
                return self.tell(note, Some(Before::Pinned(before)), now);
            }
            // Everything after it has moved up by one
            Act::Drop((), to) => to - usize::from(index < to),
            Act::Shift(true) => index + 1,
            Act::Shift(false) => index.saturating_sub(1),
        };
        pinned.insert(to.min(pinned.len()), app);
        if pinned != before {
            self.pin(pinned);
        }
        Task::none()
    }

    // What shows

    /// The name and the icon of an applet
    fn applet(&self, id: &str) -> (String, Sign) {
        match self.applets.iter().find(|applet| applet.id == id) {
            Some(applet) => (applet.name.clone(), sign(applet)),
            // Until they are read
            None if self.applets.is_empty() => (String::new(), Sign::App(None, true)),
            None => (gone(id), Sign::App(None, true)),
        }
    }

    fn app(&self, id: &str) -> (String, Sign) {
        let found = self.apps.iter().find(|app| app.id.eq_ignore_ascii_case(id));
        match found {
            Some(app) => (app.name.clone(), Sign::App(app.icon.clone(), false)),
            None if self.apps.is_empty() => (String::new(), Sign::App(None, true)),
            None => (gone(id), Sign::App(None, true)),
        }
    }

    pub fn picture(&self, kit: Colors, width: f32) -> Option<Element<'_, crate::Message>> {
        let has = !self.screens.is_empty() && self.dock.is_some();
        has.then(|| {
            let on_pointer = |pointer| Message::Point(pointer).into();
            self.picture_of().view(kit, width, on_pointer)
        })
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let group = |title: Option<&'static str>, rows| Group {
            title: title.map(Into::into),
            rows,
        };
        let Some(dock) = &self.dock else {
            let rows = vec![
                kit.under_note("Panel configuration is missing"),
                kit.reset_row("Reset to default", Message::Restore.into()),
            ];
            return kit.groups([group(None, rows)]);
        };
        let mut first = vec![kit.toggle(DOCK, None, self.is_on, Message::Turn.into())];
        if !self.is_on {
            let note = "Turn the dock on to set it up. Your settings are kept.";
            first.push(kit.under_note(note));
            return kit.groups([group(None, first)]);
        }
        let set = |change| Message::Set(change).into();

        let mut place = vec![kit.toggle(HIDE, None, dock.hides(), set(Change::Hides))];
        let edges = EDGES.map(|(edge, name)| (name.to_owned(), edge == dock.anchor, edge));
        place.extend(self.choices(kit, POSITION, Fold::Edge, now, edges.into(), Change::Edge));
        let displays = self.outputs(&dock.output);
        place.extend(self.choices(kit, DISPLAY, Fold::Output, now, displays, Change::Output));

        let mut groups = vec![
            group(None, first),
            group(Some("Behavior and position"), place),
            group(Some("Style"), self.view_style(kit, dock, now)),
        ];
        if !self.is_own {
            groups.push(group(Some("Applets"), self.view_applets(kit, dock, now)));
        }
        if self.is_own || dock.place_of(APP_TRAY).is_some() {
            groups.push(group(Some(PINNED), self.view_pinned(kit, now)));
        }
        if *dock != self.usual || self.follows {
            let reset = kit.reset_row("Reset to default", Message::Reset.into());
            groups.push(group(None, vec![reset]));
        }
        kit.groups(groups)
    }

    fn view_style(
        &self,
        kit: Colors,
        dock: &Dock,
        now: Instant,
    ) -> Vec<Element<'_, crate::Message>> {
        let set = |change| Message::Set(change).into();
        let note = Some("Appearance, opacity and gap follow the Panel tab");
        let mut rows = vec![kit.toggle(FOLLOW, note, self.follows, Message::Follow.into())];
        if !self.follows {
            rows.push(kit.toggle(GAP, None, dock.anchor_gap, set(Change::Gap)));
        }
        rows.push(kit.toggle(EXTEND, None, dock.expand_to_edges, set(Change::Extends)));
        if !self.follows {
            let mut looks: Vec<_> = LOOKS
                .map(|(look, name)| (name.to_owned(), look == dock.background, look))
                .into();
            // One that was written into the file
            if let Background::Color(_) = dock.background {
                looks.push(("Own color".to_owned(), true, dock.background));
            }
            let fold = Fold::Background;
            rows.extend(self.choices(kit, APPEARANCE, fold, now, looks, Change::Background));
        }
        // The longest value, so that both lines end at the same place
        let room = Size::XL.label();
        let sizes = [dock.size.step() as u32, Size::ALL.len() as u32 - 1];
        rows.push(kit.amount_until(
            (SIZE, 160.0),
            (dock.size.label().to_owned(), room),
            sizes,
            Some(self.usual.size.step() as u32),
            move |step| Message::Set(Change::Size(step)).into(),
            Some(Message::UseSize.into()),
        ));
        if !self.follows {
            let percent = |opacity: f32| (opacity * 100.0).round() as u32;
            let opacity = percent(dock.opacity);
            rows.push(kit.amount_for(
                (OPACITY, 160.0),
                (format!("{opacity}%"), room),
                [opacity, 100],
                Some(percent(self.usual.opacity)),
                move |opacity| Message::Set(Change::Opacity(opacity)).into(),
            ));
        }
        rows
    }

    fn view_applets(
        &self,
        kit: Colors,
        dock: &Dock,
        now: Instant,
    ) -> Vec<Element<'_, crate::Message>> {
        let lanes = Segment::ALL.map(|segment| {
            let applets = dock.at(segment);
            let chips = applets.iter().map(|id| {
                let (name, sign) = self.applet(id);
                Chip {
                    it: id.clone(),
                    name,
                    sign,
                    is_fixed: false,
                }
            });
            let folds = applets.iter().filter_map(|id| {
                let content = || self.view_applet(kit, id, segment);
                self.fold(kit, &Fold::Applet(id.clone()), now, content)
            });
            Lane {
                place: segment,
                name: name(segment),
                chips: chips.collect(),
                empty: NOTHING,
                takes_after: Some(0),
                more: together(folds),
            }
        });
        let chosen = match self.open.current() {
            Some(Fold::Applet(applet)) => Some(applet.clone()),
            _ => None,
        };
        let on_act = |applet, act| Message::Act(applet, act).into();
        let mut rows = vec![
            kit.lanes(lanes.into(), chosen, on_act),
            kit.add_row(ADD, Message::Toggle(Fold::Add).into()),
        ];
        rows.extend(self.fold(kit, &Fold::Add, now, || {
            let spare = self.applets.iter().filter(|applet| {
                dock.place_of(&applet.id).is_none() && self.is_found(&applet.name)
            });
            let spare = spare.map(|applet| {
                let add = Message::Add(applet.id.clone()).into();
                (sign(applet), applet.name.clone(), add)
            });
            let field = self.field(kit, "Search applets");
            kit.new_applets(field, ("Add", "No applets found"), spare)
        }));
        rows
    }

    fn view_applet(
        &self,
        kit: Colors,
        id: &str,
        segment: Segment,
    ) -> Element<'static, crate::Message> {
        let places = [
            (Segment::Start, "Start"),
            (Segment::Center, "Center"),
            (Segment::End, "End"),
        ];
        let places = places.map(|(place, name)| {
            let put = Message::Put(id.to_owned(), place);
            (name, place == segment, put.into())
        });
        let remove = Message::Act(id.to_owned(), Act::Remove);
        column![
            kit.places(places),
            kit.applet_end(None, Some(("Remove", remove.into())))
        ]
        .into()
    }

    fn view_pinned(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let chips = self.pinned.iter().map(|id| {
            let (name, sign) = self.app(id);
            Chip {
                it: id.clone(),
                name,
                sign,
                is_fixed: false,
            }
        });
        let folds = self.pinned.iter().filter_map(|id| {
            self.fold(kit, &Fold::App(id.clone()), now, || {
                let act = |act| Message::Pin(id.clone(), act).into();
                let moves = [
                    ("Move left", false, act(Act::Shift(false))),
                    ("Move right", false, act(Act::Shift(true))),
                ];
                let unpin = Some(("Unpin", act(Act::Remove)));
                column![kit.places(moves), kit.applet_end(None, unpin)].into()
            })
        });
        let lane = Lane {
            place: (),
            name: if self.is_own {
                "In the dock"
            } else {
                "In the app tray"
            },
            chips: chips.collect(),
            empty: "Nothing pinned",
            takes_after: Some(0),
            more: together(folds),
        };
        let chosen = match self.open.current() {
            Some(Fold::App(app)) => Some(app.clone()),
            _ => None,
        };
        let on_act = |app, act| Message::Pin(app, act).into();
        let mut rows = vec![
            kit.lanes(vec![lane], chosen, on_act),
            kit.add_row(PIN, Message::Toggle(Fold::Pin).into()),
        ];
        rows.extend(self.fold(kit, &Fold::Pin, now, || {
            let spare = self.apps.iter().filter(|app| {
                let is_pinned = self.pinned.iter().any(|id| app.id.eq_ignore_ascii_case(id));
                !is_pinned && !app.is_hidden && self.is_found(&app.name)
            });
            let spare = spare.map(|app| {
                let sign = Sign::App(app.icon.clone(), false);
                (
                    sign,
                    app.name.clone(),
                    Message::AddPin(app.id.clone()).into(),
                )
            });
            let field = self.field(kit, "Search apps");
            kit.new_applets(field, ("Pin", "No apps found"), spare)
        }));
        rows
    }

    fn is_found(&self, name: &str) -> bool {
        name.to_lowercase()
            .contains(&self.query.trim().to_lowercase())
    }

    fn field<'a>(&'a self, kit: Colors, hint: &'a str) -> Element<'a, crate::Message> {
        let field = kit.field(hint, &self.query);
        field
            .on_change(|words| Message::Search(words).into())
            .into()
    }

    /// What is open on the page, as far as it is
    fn fold<'a>(
        &self,
        kit: Colors,
        fold: &Fold,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.open.at(fold, now);
        let opens = self.open.current() == Some(fold);
        (opens || open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    /// A row with the choice in use, and all of them under it
    fn choices<T>(
        &self,
        kit: Colors,
        name: &'static str,
        fold: Fold,
        now: Instant,
        choices: Vec<(String, bool, T)>,
        change: impl Fn(T) -> Change,
    ) -> Vec<Element<'_, crate::Message>> {
        let used = choices.iter().find(|(_, on, _)| *on);
        let used = used.map_or_else(String::new, |(name, ..)| name.clone());
        let open = self.open.at(&fold, now);
        let row = kit.unfold(name, used, open, Message::Toggle(fold.clone()).into());
        let picks = self.fold(kit, &fold, now, || {
            let rows = choices.into_iter().map(|(name, on, choice)| {
                kit.pick_under(name, on, Message::Set(change(choice)).into())
            });
            kit.picks_in_line(rows.collect())
        });
        [row].into_iter().chain(picks).collect()
    }

    /// The displays that the dock can be on
    fn outputs(&self, used: &Output) -> Vec<(String, bool, Output)> {
        let mut all = vec![("All displays".to_owned(), Output::All)];
        let screens = self.screens.iter();
        all.extend(screens.map(|it| (it.name.clone(), Output::Name(it.id.clone()))));
        if all.iter().all(|(_, output)| output != used) {
            let name = match used {
                Output::Name(id) => format!("{id}, not connected"),
                Output::Active | Output::All => "Active display".to_owned(),
            };
            all.push((name, used.clone()));
        }
        let all = all.into_iter();
        all.map(|(name, output)| (name, output == *used, output))
            .collect()
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let passed = now.saturating_duration_since(self.since).as_secs_f32();
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: Some(("Undo", Message::Undo.into())),
            close: None,
            left: Some((1.0 - passed / PILL.as_secs_f32()).max(0.0)),
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}

fn report(done: io::Result<()>) {
    if let Err(why) = done {
        eprintln!("The dock wasn't saved: {why}");
    }
}

fn sign(applet: &apps::Applet) -> Sign {
    Sign::App(applet.icon.clone(), applet.is_plain)
}

pub fn label(display: &Display) -> String {
    if display.is_built_in {
        "Built-in display".to_owned()
    } else {
        display.name.clone()
    }
}

/// One thing closes while another one opens
fn together<'a>(
    folds: impl Iterator<Item = Element<'a, crate::Message>>,
) -> Option<Element<'a, crate::Message>> {
    let folds: Vec<_> = folds.collect();
    (!folds.is_empty()).then(|| column(folds).into())
}

impl Change {
    fn apply(self, dock: &mut Dock) {
        match self {
            Self::Hides => dock.set_hides(!dock.hides()),
            Self::Edge(edge) => dock.anchor = edge,
            Self::Output(output) => dock.output = output,
            Self::Gap => dock.toggle_gap(),
            Self::Extends => dock.expand_to_edges = !dock.expand_to_edges,
            Self::Background(background) => dock.background = background,
            Self::Size(step) => {
                let size = Size::ALL.get(step as usize);
                dock.set_size(size.copied().unwrap_or(dock.size));
            }
            Self::Opacity(opacity) => dock.opacity = opacity as f32 / 100.0,
        }
    }
}
