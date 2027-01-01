//! The Apps page: which app opens what, what starts at login, all apps, and those that use X11.

use std::{
    collections::HashMap,
    io,
    time::{Duration, Instant},
};

use bluecosm_core::hardware::x11::{self, Hearing, Keys, Scaling, Screens};
use bluecosm_core::locale::region::Formats;
use bluecosm_core::system::flatpak::{self, Package, Right, Rights};
use bluecosm_ui::apps::{self, App};
use bluecosm_ui::defaults::{self, Before, Defaults, Role};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::page::Group;
use bluecosm_ui::widgets::shelf::{AppRow, Face, Heard, Looks};
use iced::{
    Element, Task,
    widget::{column, operation},
};

use crate::{Page, SearchItem};

/// What the search finds, besides the default apps
const SETTINGS: &[SearchItem] = &[
    SearchItem::new(Page::Apps, "Applications launched when you log in", || {
        crate::fl!("settings-apps-startup")
    }),
    SearchItem::new(Page::AllApps, "All apps", || {
        crate::fl!("settings-apps-all")
    })
    .no_highlight(),
    SearchItem::new(Page::X11, "X11 window system application scaling", || {
        crate::fl!("settings-apps-x11-scaling")
    }),
    SearchItem::new(
        Page::X11,
        "Preferred display for games and full screen X11 applications",
        || crate::fl!("settings-apps-x11-screen"),
    )
    .with_highlight(|| crate::fl!("settings-apps-x11-screen-short")),
    SearchItem::new(Page::X11, "Global shortcuts in X11 applications", || {
        crate::fl!("settings-apps-x11-shortcuts")
    }),
    SearchItem::new(Page::X11, "Mouse button events in X11 applications", || {
        crate::fl!("settings-apps-x11-mouse")
    })
    .with_highlight(|| crate::fl!("settings-apps-x11-mouse-short")),
];

fn right_name(right: Right) -> String {
    match right {
        Right::Files => crate::fl!("settings-apps-right-files"),
        Right::Camera => crate::fl!("settings-apps-right-camera"),
        Right::Sound => crate::fl!("settings-apps-right-sound"),
        Right::Network => crate::fl!("settings-apps-right-network"),
    }
}

fn role_en_name(role: Role) -> &'static str {
    match role {
        Role::Web => "Web browser",
        Role::Files => "File manager",
        Role::Mail => "Mail",
        Role::Music => "Music",
        Role::Video => "Video",
        Role::Photos => "Photos",
        Role::Calendar => "Calendar",
        Role::Terminal => "Terminal",
        Role::Text => "Text editor",
    }
}
const NEW: &str = "new-app";
const PILL: Duration = Duration::from_secs(6);

#[derive(Debug, Clone)]
pub enum Message {
    Read(Box<Reading>),
    Screens(Screens),
    /// What this app may use
    Rights(String, Option<Rights>),
    Toggle(List),
    Choose(Role, String),
    /// The type of a file, as somebody types it
    Type(String),
    ChooseForType(String),
    SearchNew(String),
    Start(String),
    AskStop(String),
    Stop(String),
    SearchAll(String),
    ToggleStart(String),
    Allow(String, Right),
    AskRemove(String),
    Remove(String),
    Removed(String, bool),
    Scale(Scaling),
    Hear(Keys),
    HearAll,
    HearMouse,
    Prefer(Option<String>),
    Cancel,
    Undo,
    Dismiss,
    /// The pill has been there long enough, unless another one came
    Late(u64),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Apps(message)
    }
}

/// Everything that takes a moment to read
#[derive(Debug, Clone)]
pub struct Reading {
    apps: Vec<App>,
    starting: Vec<App>,
    packages: HashMap<String, Package>,
}

/// What slides open under a row
#[derive(Debug, Clone, PartialEq)]
pub enum List {
    Role(Role),
    New,
    /// More about an app
    App(String),
    Screens,
}

/// A question under a row
#[derive(Debug, Clone, PartialEq)]
enum Question {
    Stop(String),
    Remove(String),
    AllKeys,
}

/// Apps by their place in the list of all, and which of these is in use
#[derive(Debug, Clone, Default)]
struct Choices {
    apps: Vec<usize>,
    in_use: Option<usize>,
}

/// What opens files of a type
struct Type {
    ending: String,
    /// None if nobody knows it
    kind: Option<String>,
    choices: Choices,
}

pub struct State {
    formats: Formats,
    page: Option<Page>,
    /// None until it has been read for the first time
    reading: Option<Reading>,
    defaults: Defaults,
    roles: Vec<(Role, Choices)>,
    rights: HashMap<String, Rights>,
    /// Apps that are being uninstalled
    removing: Vec<String>,

    typed: String,
    /// The last type that somebody asked for
    found: Option<Type>,
    found_shown: Motion,
    new_search: String,
    all_search: String,

    open: Shown<List>,
    asked: Shown<Question>,

    scaling: Scaling,
    hearing: Hearing,
    screens: Screens,
    looks: [Motion; 3],
    heard: [Motion; 4],

    note: String,
    before: Option<Before>,
    notes: u64,
    pill: Motion,
}

fn gauge(on: bool) -> f32 {
    f32::from(u8::from(on))
}

fn report<T>(result: io::Result<T>) -> Option<T> {
    result
        .inspect_err(|why| eprintln!("The change to apps didn't work: {why}"))
        .ok()
}

async fn read() -> Reading {
    let apps = tokio::task::spawn_blocking(|| (apps::all(), apps::starting()));
    let (apps, packages) = tokio::join!(apps, flatpak::packages());
    let (apps, starting) = apps.unwrap_or_default();
    Reading {
        apps,
        starting,
        packages,
    }
}

fn face(app: &App) -> Face<'_> {
    Face {
        icon: app.icon.as_ref(),
        name: &app.name,
    }
}

/// The end of a file name, whether somebody types all of it or only that
fn ending(typed: &str) -> String {
    let typed = typed.trim();
    let ending = typed.rsplit('.').next().unwrap_or(typed);
    ending.to_lowercase()
}

impl State {
    pub fn new() -> Self {
        Self {
            formats: Formats::of_env(),
            page: None,
            reading: None,
            defaults: Defaults::default(),
            roles: Vec::new(),
            rights: HashMap::new(),
            removing: Vec::new(),
            typed: String::new(),
            found: None,
            found_shown: Motion::new(0.0, 260),
            new_search: String::new(),
            all_search: String::new(),
            open: Shown::new(260),
            asked: Shown::new(260),
            scaling: x11::SCALING.read(),
            hearing: x11::HEARING.read(),
            screens: Screens::default(),
            looks: [Motion::new(0.0, 280); 3],
            heard: [Motion::new(0.0, 200); 4],
            note: String::new(),
            before: None,
            notes: 0,
            pill: Motion::new(0.0, 220),
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let page = Some(page).filter(|page| page.root() == Page::Apps);
        let was = std::mem::replace(&mut self.page, page);
        if page == was {
            return Task::none();
        }
        self.open.show(None, now);
        self.asked.show(None, now);
        if page.is_none() || was.is_some() {
            return Task::none();
        }
        self.typed.clear();
        self.found_shown.jump(0.0);
        self.all_search.clear();
        self.pill.jump(0.0);
        self.read_x11();
        for (motion, to) in self.looks.iter_mut().zip(looks(self.scaling)) {
            motion.jump(to);
        }
        for (motion, to) in self.heard.iter_mut().zip(heard(self.hearing)) {
            motion.jump(to);
        }
        Task::batch([
            Self::read(),
            Task::perform(x11::screens(), Message::Screens),
        ])
    }

    fn read() -> Task<Message> {
        Task::perform(read(), |reading| Message::Read(Box::new(reading)))
    }

    fn read_x11(&mut self) {
        self.scaling = x11::SCALING.read();
        self.hearing = x11::HEARING.read();
    }

    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.asked.show(None, now);
        self.pill.go(0.0, now);
    }

    pub fn refresh(&mut self, now: Instant) {
        if self.page.is_some() {
            self.sort_out();
            self.read_x11();
            self.settle(now);
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let motions = self.looks.iter().chain(&self.heard);
        let mut motions = motions.chain([&self.found_shown, &self.pill]);
        self.page.is_some()
            && (motions.any(|motion| motion.is_moving(now))
                || self.open.is_moving(now)
                || self.asked.is_moving(now))
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        (self.open.current().is_some() && self.open.is_moving(now))
            || (self.asked.current().is_some() && self.asked.is_moving(now))
    }

    pub fn settings() -> impl Iterator<Item = (String, String, Page, Option<String>)> {
        let roles = Role::ALL.map(|role| {
            let role_name = role.name();
            (
                crate::fl!("settings-apps-default-entry", role = role_name.as_str()),
                format!("Default app: {}", role_en_name(role)),
                Page::Apps,
                Some(role_name),
            )
        });
        let others = SETTINGS.iter().map(|item| {
            let title = (item.localized)();
            let highlight = item.resolved_highlight(&title);
            (title, item.en_name.to_owned(), item.page, highlight)
        });
        roles.into_iter().chain(others)
    }

    // What there is

    fn apps(&self) -> &[App] {
        self.reading.as_ref().map_or(&[], |reading| &reading.apps)
    }

    fn app(&self, id: &str) -> Option<&App> {
        self.apps().iter().find(|app| app.id == id)
    }

    fn package<'a>(&'a self, app: &'a App) -> Option<(&'a str, &'a Package)> {
        let name = app.flatpak.as_deref()?;
        let packages = &self.reading.as_ref()?.packages;
        packages.get(name).map(|package| (name, package))
    }

    fn starts(&self, id: &str) -> bool {
        let reading = self.reading.as_ref();
        reading.is_some_and(|reading| reading.starting.iter().any(|app| app.id == id))
    }

    /// Finds out again which app opens what.
    fn sort_out(&mut self) {
        self.defaults = Defaults::read();
        let apps = self
            .reading
            .as_ref()
            .map_or(&[][..], |reading| &reading.apps);
        let choices = |(chosen, in_use): (Vec<&App>, Option<usize>)| Choices {
            apps: chosen
                .into_iter()
                .filter_map(|app| apps.iter().position(|known| known.id == app.id))
                .collect(),
            in_use,
        };
        let defaults = &self.defaults;
        let roles = Role::ALL.map(|role| (role, choices(defaults.for_role(apps, role))));
        let ending = ending(&self.typed);
        if ending.len() > 1 {
            let found = defaults.for_type(apps, &ending);
            let (kind, choices) = found.map_or_else(
                || (None, Choices::default()),
                |(kind, apps, in_use)| (Some(kind), choices((apps, in_use))),
            );
            self.found = Some(Type {
                ending,
                kind,
                choices,
            });
        }
        self.roles = roles.into();
    }

    fn settle(&mut self, now: Instant) {
        for (motion, to) in self.looks.iter_mut().zip(looks(self.scaling)) {
            motion.go(to, now);
        }
        for (motion, to) in self.heard.iter_mut().zip(heard(self.hearing)) {
            motion.go(to, now);
        }
        self.found_shown
            .go(gauge(ending(&self.typed).len() > 1), now);
    }

    fn tell(&mut self, note: String, before: Option<Before>, now: Instant) -> Task<Message> {
        self.note = note;
        self.before = before;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(notes))
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        let task = self.apply(message, now);
        self.settle(now);
        task
    }

    fn apply(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Read(reading) => {
                self.reading = Some(*reading);
                self.removing.retain(|id| {
                    let apps = self.reading.iter().flat_map(|reading| &reading.apps);
                    apps.into_iter().any(|app| app.id == *id)
                });
                self.sort_out();
            }
            Message::Screens(screens) => self.screens = screens,
            Message::Rights(app, rights) => {
                if let Some(rights) = rights {
                    self.rights.insert(app, rights);
                }
            }
            Message::Toggle(list) => return self.toggle(list, now),
            Message::Choose(role, id) => {
                self.open.show(None, now);
                let is_in_use = self.roles.iter().any(|(known, choices)| {
                    let in_use = choices.in_use.and_then(|place| choices.apps.get(place));
                    let app = in_use.and_then(|place| self.apps().get(*place));
                    *known == role && app.is_some_and(|app| app.id == id)
                });
                let Some(app) = self.app(&id).filter(|_| !is_in_use) else {
                    return Task::none();
                };
                let note = if role == Role::Terminal {
                    crate::fl!(
                        "settings-apps-note-opens",
                        things = role.things(),
                        app = app.name.as_str()
                    )
                } else {
                    crate::fl!(
                        "settings-apps-note-open-in",
                        things = role.things(),
                        app = app.name.as_str()
                    )
                };
                let before = report(defaults::choose(role, app));
                return self.chosen(note, before, now);
            }
            Message::Type(typed) => {
                self.typed = typed;
                self.sort_out();
            }
            Message::ChooseForType(id) => {
                let found = self.found.as_ref();
                let kind = found.and_then(|found| Some((&found.ending, found.kind.clone()?)));
                let Some(((ending, kind), app)) = kind.zip(self.app(&id)) else {
                    return Task::none();
                };
                let note = crate::fl!(
                    "settings-apps-note-type-opens",
                    ending = ending.as_str(),
                    app = app.name.as_str()
                );
                let before = report(defaults::choose_for(&[kind], app));
                return self.chosen(note, before, now);
            }
            Message::SearchNew(words) => self.new_search = words,
            Message::Start(id) => {
                self.open.show(None, now);
                self.start(&id);
            }
            Message::AskStop(id) => {
                self.open.show(None, now);
                self.asked.show(Some(Question::Stop(id)), now);
            }
            Message::Stop(id) => {
                self.asked.show(None, now);
                self.stop(&id);
            }
            Message::SearchAll(words) => {
                self.all_search = words;
                self.open.show(None, now);
                self.asked.show(None, now);
            }
            Message::ToggleStart(id) => {
                if self.starts(&id) {
                    self.stop(&id);
                } else {
                    self.start(&id);
                }
            }
            Message::Allow(id, right) => {
                let Some(name) = self.app(&id).and_then(|app| app.flatpak.clone()) else {
                    return Task::none();
                };
                let Some(rights) = self.rights.get_mut(&name) else {
                    return Task::none();
                };
                let on = !rights.has(right);
                rights.set(right, on);
                let change = async move {
                    report(flatpak::allow(&name, right, on).await);
                    let rights = flatpak::rights(name.clone()).await;
                    (name, rights)
                };
                return Task::perform(change, |(name, rights)| Message::Rights(name, rights));
            }
            Message::AskRemove(id) => self.asked.show(Some(Question::Remove(id)), now),
            Message::Remove(id) => {
                self.asked.show(None, now);
                let app = self.app(&id).and_then(|app| self.package(app));
                let Some((name, package)) = app else {
                    return Task::none();
                };
                let (name, package) = (name.to_owned(), package.clone());
                self.open.show(None, now);
                self.removing.push(id.clone());
                let remove = async move { report(flatpak::remove(&name, &package).await) };
                return Task::perform(remove, move |done| {
                    Message::Removed(id.clone(), done.is_some())
                });
            }
            Message::Removed(id, is_gone) => {
                let name = self.app(&id).map_or(id.clone(), |app| app.name.clone());
                if !is_gone {
                    self.removing.retain(|app| *app != id);
                    return self.tell(
                        crate::fl!("settings-apps-remove-failed", name = name.as_str()),
                        None,
                        now,
                    );
                }
                if self.starts(&id) {
                    self.stop(&id);
                }
                let tell = self.tell(
                    crate::fl!("settings-apps-removed", name = name.as_str()),
                    None,
                    now,
                );
                return Task::batch([tell, Self::read()]);
            }
            Message::Scale(scaling) => {
                self.scaling = scaling;
                report(x11::SCALING.write(scaling));
            }
            Message::Hear(Keys::All) if self.hearing.keyboard != Keys::All => {
                self.asked.show(Some(Question::AllKeys), now);
            }
            Message::Hear(keys) => self.hear(keys, now),
            Message::HearAll => self.hear(Keys::All, now),
            Message::HearMouse => {
                self.hearing.pointer = !self.hearing.pointer;
                report(x11::HEARING.write(self.hearing));
            }
            Message::Prefer(screen) => {
                self.open.show(None, now);
                self.screens.preferred.clone_from(&screen);
                let prefer = async {
                    report(x11::prefer(screen).await);
                    x11::screens().await
                };
                return Task::perform(prefer, Message::Screens);
            }
            Message::Cancel => self.asked.show(None, now),
            Message::Undo => {
                if let Some(before) = self.before.take() {
                    report(defaults::undo(&before));
                    self.sort_out();
                }
                self.pill.go(0.0, now);
            }
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Late(_) => {}
        }
        Task::none()
    }

    fn toggle(&mut self, list: List, now: Instant) -> Task<Message> {
        let opens = self.open.current() != Some(&list);
        self.asked.show(None, now);
        self.open.show(opens.then_some(list.clone()), now);
        match list {
            List::New if opens => {
                self.new_search.clear();
                operation::focus(NEW)
            }
            List::App(id) if opens => {
                let name = self.app(&id).and_then(|app| app.flatpak.clone());
                name.map_or_else(Task::none, |name| {
                    let rights = flatpak::rights(name.clone());
                    Task::perform(rights, move |rights| Message::Rights(name.clone(), rights))
                })
            }
            _ => Task::none(),
        }
    }

    fn chosen(&mut self, note: String, before: Option<Before>, now: Instant) -> Task<Message> {
        self.sort_out();
        match before {
            Some(before) => self.tell(note, Some(before), now),
            None => Task::none(),
        }
    }

    fn start(&mut self, id: &str) {
        if let Some(app) = self.app(id).cloned()
            && report(apps::start(&app)).is_some()
            && let Some(reading) = &mut self.reading
        {
            reading.starting.push(app);
            reading
                .starting
                .sort_by_cached_key(|app| app.name.to_lowercase());
        }
    }

    fn stop(&mut self, id: &str) {
        if report(apps::stop_starting(id)).is_some()
            && let Some(reading) = &mut self.reading
        {
            reading.starting.retain(|app| app.id != id);
        }
    }

    fn hear(&mut self, keys: Keys, now: Instant) {
        self.asked.show(None, now);
        self.hearing.keyboard = keys;
        report(x11::HEARING.write(self.hearing));
    }

    // What shows

    /// What is open under a row, or on its way
    fn slide<'a>(
        &self,
        kit: Colors,
        list: &List,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.open.at(list, now);
        let opens = self.open.current() == Some(list);
        // It is there from the start, so that its field can be ready for typing
        (opens || open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    fn question<'a>(
        &self,
        kit: Colors,
        question: &Question,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.asked.at(question, now);
        let opens = self.asked.current() == Some(question);
        (open > 0.0).then(|| kit.slide(content(), open, opens))
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        // It takes a moment to read, and nothing should jump after that
        let Some(reading) = &self.reading else {
            return column![].into();
        };
        let shown = reading.apps.iter().filter(|app| !app.is_hidden).count();
        let group = |title: String, rows| Group {
            title: Some(title.into()),
            rows,
        };
        kit.groups([
            group(
                crate::fl!("settings-apps-default-apps"),
                self.view_defaults(kit, now),
            ),
            group(
                crate::fl!("settings-apps-startup"),
                self.view_starting(kit, reading, now),
            ),
            Group {
                title: None,
                rows: vec![
                    kit.inner_page(
                        crate::fl!("settings-apps-all"),
                        self.formats.number(i64::try_from(shown).unwrap_or(0), 0),
                        crate::Message::Go(Page::AllApps),
                    ),
                    kit.inner_page(Page::Extras.title(), "", crate::Message::Go(Page::Extras)),
                    kit.inner_page(Page::X11.title(), "", crate::Message::Go(Page::X11)),
                ],
            },
        ])
    }

    /// The apps in these choices, and whether each is the one in use
    fn faces<'a>(&'a self, choices: &'a Choices) -> impl Iterator<Item = (&'a App, bool)> {
        let places = choices.apps.iter().enumerate();
        places.filter_map(|(index, place)| {
            Some((self.apps().get(*place)?, choices.in_use == Some(index)))
        })
    }

    fn view_defaults(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let mut rows = Vec::new();
        for (role, choices) in &self.roles {
            let list = List::Role(*role);
            let in_use = self.faces(choices).find(|(_, is_in_use)| *is_in_use);
            let app = in_use.map(|(app, _)| (face(app), Message::Toggle(list.clone()).into()));
            rows.push(kit.default_app(role.name(), app, self.open.at(&list, now)));
            rows.extend(self.slide(kit, &list, now, || {
                kit.app_choices(self.faces(choices).map(|(app, is_in_use)| {
                    let choose = Message::Choose(*role, app.id.clone());
                    (face(app), is_in_use, choose.into())
                }))
            }));
        }
        let field = kit
            .field(crate::fl!("settings-apps-type-placeholder"), &self.typed)
            .on_change(|words| Message::Type(words).into());
        rows.push(kit.typed_row(field));
        let shown = self.found_shown.at(now);
        if let Some(found) = self.found.as_ref().filter(|_| shown > 0.0) {
            let words = if found.choices.apps.is_empty() {
                crate::fl!(
                    "settings-apps-nothing-opens",
                    ending = found.ending.as_str()
                )
            } else {
                crate::fl!("settings-apps-opens-with", ending = found.ending.as_str())
            };
            let apps = self.faces(&found.choices).map(|(app, is_in_use)| {
                let choose = Message::ChooseForType(app.id.clone());
                (face(app), is_in_use, choose.into())
            });
            let opens = ending(&self.typed).len() > 1;
            rows.push(kit.slide(kit.opens_with(words, apps), shown, opens));
        }
        rows
    }

    fn view_starting<'a>(
        &'a self,
        kit: Colors,
        reading: &'a Reading,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let mut rows = Vec::new();
        for app in &reading.starting {
            rows.push(kit.app_to_remove(face(app), Message::AskStop(app.id.clone()).into()));
            let question = Question::Stop(app.id.clone());
            rows.extend(self.question(kit, &question, now, || {
                let answers = [
                    (
                        crate::fl!("settings-apps-cancel").into(),
                        Message::Cancel.into(),
                    ),
                    (
                        crate::fl!("settings-apps-remove").into(),
                        Message::Stop(app.id.clone()).into(),
                    ),
                ];
                let words = crate::fl!("settings-apps-startup-remove-body");
                kit.ask(
                    crate::fl!("settings-apps-remove-title", name = app.name.as_str()),
                    words,
                    answers,
                )
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-apps-startup-none")));
        }
        rows.push(kit.add_row(
            crate::fl!("settings-apps-add"),
            Message::Toggle(List::New).into(),
        ));
        rows.extend(self.slide(kit, &List::New, now, || {
            let search = self.new_search.trim().to_lowercase();
            let apps = reading.apps.iter().filter(|app| {
                !app.is_hidden && !self.starts(&app.id) && app.name.to_lowercase().contains(&search)
            });
            let apps = apps.map(|app| (face(app), Message::Start(app.id.clone()).into()));
            let field = kit
                .field(crate::fl!("settings-apps-search"), &self.new_search)
                .on_change(|words| Message::SearchNew(words).into())
                .id(NEW);
            kit.new_apps(field, apps.collect())
        }));
        rows
    }

    pub fn view_all(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        if self.reading.is_none() {
            return column![].into();
        }
        let search = self.all_search.trim().to_lowercase();
        let field = kit
            .field(crate::fl!("settings-apps-search"), &self.all_search)
            .on_change(|words| Message::SearchAll(words).into());
        let mut rows = Vec::new();
        let apps = self.apps().iter();
        for app in apps.filter(|app| !app.is_hidden && app.name.to_lowercase().contains(&search)) {
            let list = List::App(app.id.clone());
            let package = self.package(app);
            let value = match package {
                _ if self.removing.contains(&app.id) => crate::fl!("settings-apps-removing"),
                Some((_, package)) => package.size.clone(),
                None if app.is_own() => crate::fl!("settings-apps-yours"),
                None => crate::fl!("settings-apps-system"),
            };
            rows.push(kit.app(AppRow {
                face: face(app),
                value,
                open: self.open.at(&list, now),
                press: Message::Toggle(list.clone()).into(),
            }));
            rows.extend(self.slide(kit, &list, now, || self.about(kit, app)));
            let question = Question::Remove(app.id.clone());
            rows.extend(self.question(kit, &question, now, || {
                let answers = [
                    (
                        crate::fl!("settings-apps-keep").into(),
                        Message::Cancel.into(),
                    ),
                    (
                        crate::fl!("settings-apps-remove").into(),
                        Message::Remove(app.id.clone()).into(),
                    ),
                ];
                let words = crate::fl!("settings-apps-remove-body");
                kit.under_name(kit.ask(
                    crate::fl!("settings-apps-remove-title", name = app.name.as_str()),
                    words,
                    answers,
                ))
            }));
        }
        if rows.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-apps-empty")));
        }
        kit.groups([
            Group {
                title: None,
                rows: vec![kit.typed_row(field)],
            },
            Group { title: None, rows },
        ])
    }

    fn about<'a>(&'a self, kit: Colors, app: &'a App) -> Element<'a, crate::Message> {
        let mut opens = self.roles.iter().filter(|(_, choices)| {
            let mut faces = self.faces(choices);
            faces.any(|(known, is_in_use)| is_in_use && known.id == app.id)
        });
        let opens: Vec<String> = opens.by_ref().map(|(role, _)| role.things()).collect();
        let opens = if opens.is_empty() {
            crate::fl!("settings-apps-default-none")
        } else {
            let list = opens.join(", ");
            crate::fl!("settings-apps-opens-list", list = list.as_str())
        };
        let start = Message::ToggleStart(app.id.clone()).into();
        let mut switches = vec![(
            crate::fl!("settings-apps-launch-at-login").into(),
            self.starts(&app.id),
            start,
        )];
        let package = self.package(app);
        let rights = package.and_then(|(name, _)| self.rights.get(name));
        if let Some(rights) = rights {
            switches.extend(Right::ALL.map(|right| {
                let allow = Message::Allow(app.id.clone(), right);
                (right_name(right).into(), rights.has(right), allow.into())
            }));
        }
        let foot = match package {
            Some(_) if rights.is_some() => crate::fl!("settings-apps-foot-restart"),
            Some(_) => crate::fl!("settings-apps-foot-flatpak"),
            None if app.is_own() => crate::fl!("settings-apps-foot-own"),
            None => crate::fl!("settings-apps-foot-system"),
        };
        let remove = package.map(|_| Message::AskRemove(app.id.clone()).into());
        kit.about_app(opens, switches, foot, remove)
    }

    pub fn view_x11(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let [games, apps, compatible] = self.looks.map(|motion| motion.at(now));
        let looks = Looks {
            games,
            apps,
            compatible,
        };
        let caption = match self.scaling {
            Scaling::Games => crate::fl!("settings-apps-x11-caption-games"),
            Scaling::Apps => crate::fl!("settings-apps-x11-caption-apps"),
            Scaling::Compatible => crate::fl!("settings-apps-x11-caption-compatible"),
        };
        let mut scaling = vec![kit.x11_looks(looks, caption)];
        let ways = [
            (
                Scaling::Games,
                crate::fl!("settings-apps-x11-games"),
                crate::fl!("settings-apps-x11-games-note"),
            ),
            (
                Scaling::Apps,
                crate::fl!("settings-apps-x11-apps"),
                crate::fl!("settings-apps-x11-apps-note"),
            ),
            (
                Scaling::Compatible,
                crate::fl!("settings-apps-x11-compatible"),
                crate::fl!("settings-apps-x11-compatible-note"),
            ),
        ];
        scaling.extend(ways.map(|(way, name, note)| {
            kit.pick_told(name, note, self.scaling == way, Message::Scale(way).into())
        }));
        let preferred = self.screens.preferred.as_deref();
        let none_label = crate::fl!("settings-apps-x11-none");
        scaling.push(kit.unfold(
            if kit.narrow_words() {
                crate::fl!("settings-apps-x11-screen-short")
            } else {
                crate::fl!("settings-apps-x11-screen")
            },
            preferred.map_or_else(|| none_label.clone(), str::to_owned),
            self.open.at(&List::Screens, now),
            Message::Toggle(List::Screens).into(),
        ));
        scaling.extend(self.slide(kit, &List::Screens, now, || {
            let names = self.screens.names.iter().map(String::as_str);
            let none = (
                none_label.clone(),
                preferred.is_none(),
                Message::Prefer(None).into(),
            );
            let names = names.map(|name| {
                let prefer = Message::Prefer(Some(name.to_owned()));
                (name.to_owned(), preferred == Some(name), prefer.into())
            });
            kit.picks(None, std::iter::once(none).chain(names))
        }));
        kit.groups([
            Group {
                title: Some(crate::fl!("settings-apps-x11-scaling").into()),
                rows: scaling,
            },
            Group {
                title: Some(crate::fl!("settings-apps-x11-shortcuts").into()),
                rows: self.view_hearing(kit, now),
            },
        ])
    }

    fn view_hearing(&self, kit: Colors, now: Instant) -> Vec<Element<'_, crate::Message>> {
        let keys = self.hearing.keyboard;
        let [modifiers, letters, together, mouse] = self.heard.map(|motion| motion.at(now));
        let heard = Heard {
            modifiers,
            letters,
            together,
            mouse,
        };
        let caption = match keys {
            Keys::None => crate::fl!("settings-apps-x11-hear-caption-none"),
            Keys::Modifiers => crate::fl!("settings-apps-x11-hear-caption-mods"),
            Keys::Combinations => crate::fl!("settings-apps-x11-hear-caption-combos"),
            Keys::All => crate::fl!("settings-apps-x11-hear-caption-all"),
        };
        let mut rows = vec![
            kit.remark(crate::fl!("settings-apps-x11-shortcuts-note")),
            kit.x11_hears(heard, caption, keys == Keys::All),
        ];
        let choices = [
            (Keys::None, crate::fl!("settings-apps-x11-hear-none")),
            (Keys::Modifiers, crate::fl!("settings-apps-x11-hear-mods")),
            (
                Keys::Combinations,
                crate::fl!("settings-apps-x11-hear-combos"),
            ),
            (Keys::All, crate::fl!("settings-apps-x11-hear-all")),
        ];
        rows.extend(
            choices
                .map(|(choice, name)| kit.pick(name, keys == choice, Message::Hear(choice).into())),
        );
        rows.extend(self.question(kit, &Question::AllKeys, now, || {
            let words = crate::fl!("settings-apps-x11-hear-all-body");
            let answers = [
                (
                    crate::fl!("settings-apps-cancel").into(),
                    Message::Cancel.into(),
                ),
                (
                    crate::fl!("settings-apps-x11-hear-all-allow").into(),
                    Message::HearAll.into(),
                ),
            ];
            kit.ask(
                crate::fl!("settings-apps-x11-hear-all-title"),
                words,
                answers,
            )
        }));
        let mouse = if kit.narrow_words() {
            crate::fl!("settings-apps-x11-mouse-short")
        } else {
            crate::fl!("settings-apps-x11-mouse")
        };
        rows.push(kit.toggle(mouse, None, self.hearing.pointer, Message::HearMouse.into()));
        rows
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let undo = self.before.is_some();
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: undo.then(|| {
                (
                    crate::fl!("settings-apps-undo").into(),
                    Message::Undo.into(),
                )
            }),
            close: Some(Message::Dismiss.into()),
            left: None,
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}

/// How far each way to scale X11 apps is chosen
fn looks(scaling: Scaling) -> [f32; 3] {
    [Scaling::Games, Scaling::Apps, Scaling::Compatible].map(|way| gauge(scaling == way))
}

/// How far the modifiers light up, the letters, the rings around those, and the mouse
fn heard(hearing: Hearing) -> [f32; 4] {
    let keys = hearing.keyboard;
    let together = keys == Keys::Combinations;
    [
        gauge(keys != Keys::None),
        gauge(keys == Keys::All || together),
        gauge(together),
        gauge(hearing.pointer),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_an_ending_or_a_whole_name() {
        for typed in ["pdf", ".PDF", "Report 2.pdf", " pdf "] {
            assert_eq!(ending(typed), "pdf");
        }
        assert_eq!(ending("report."), "");
    }
}
