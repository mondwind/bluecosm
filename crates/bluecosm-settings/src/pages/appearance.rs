//! The page for how everything looks, and the page inside it that changes a theme. Changes show in
//! this window at once, and everywhere else as soon as they are saved.

use std::{
    collections::VecDeque,
    path::PathBuf,
    time::{Duration, Instant, SystemTime},
};

use bluecosm_core::desktop::files;
use bluecosm_core::locale::day::{Day, clock, duration};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::{Colors, colors};
use bluecosm_ui::look::{color, same, srgb, stock};
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::themes::{
    self, Card, Cards, Density, Glass, IconKind, Looks, Mode, Roundness, ThemeBuilder, Wallpaper,
};
use bluecosm_ui::widgets::dots::{hsl, hue};
use bluecosm_ui::widgets::gallery::{self, Chip, Choice, Dot};
use bluecosm_ui::widgets::page::{Group, Pill};
use bluecosm_ui::widgets::screen::Layer;
use iced::{
    Color, Element, Task,
    widget::{column, operation::focus},
};

use crate::{Page, SearchItem};

const NAME_FIELD: &str = "theme-name";
/// COSMIC takes no longer names
const LONGEST_NAME: usize = 40;
const THEME_EXTS: &[&str] = &["*.zip", "*.ron"];
/// How long a change can be undone
const OFFER: Duration = Duration::from_secs(6);
const MOST_HINT: u32 = 64;
const MOST_GAP: u32 = 500;
/// The hue of a new colour, and of an accent colour of your own
const HUE: f32 = 215.0;
const OWN_HUE: f32 = 265.0;
/// Longer lists get a field to search them, and scroll
const LONG_LIST: usize = 12;

/// Accent colours to choose from, in dark and in light mode. The first one is Bluecosm's own.
/// The last one is a grey.
const ACCENTS: [[Color; 2]; 9] = [
    [iced::color!(0x5b92f0), iced::color!(0x2a66cf)],
    [iced::color!(0x8b8cf5), iced::color!(0x4b4dc4)],
    [iced::color!(0xb78cf2), iced::color!(0x7c45c4)],
    [iced::color!(0xee86b8), iced::color!(0xb93678)],
    [iced::color!(0xf08078), iced::color!(0xad2f27)],
    [iced::color!(0xf08a4b), iced::color!(0xb4530f)],
    [iced::color!(0xd9b44a), iced::color!(0x8a6a10)],
    [iced::color!(0x76b866), iced::color!(0x3d7a2c)],
    [iced::color!(0xb3aa9d), iced::color!(0x6f665a)],
];

fn accent_name(index: usize) -> String {
    match index {
        0 => crate::fl!("settings-appearance-accent-blue"),
        1 => crate::fl!("settings-appearance-accent-indigo"),
        2 => crate::fl!("settings-appearance-accent-purple"),
        3 => crate::fl!("settings-appearance-accent-pink"),
        4 => crate::fl!("settings-appearance-accent-red"),
        5 => crate::fl!("settings-appearance-accent-orange"),
        6 => crate::fl!("settings-appearance-accent-yellow"),
        7 => crate::fl!("settings-appearance-accent-green"),
        _ => crate::fl!("settings-appearance-accent-warm-grey"),
    }
}

/// The settings here, for the search
pub const SETTINGS: [SearchItem; 18] = [
    SearchItem {
        page: Page::Appearance,
        en_name: "Light or dark mode",
        localized: || crate::fl!("settings-appearance-search-mode"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Dark theme",
        localized: || crate::fl!("settings-appearance-search-dark-theme"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Light theme",
        localized: || crate::fl!("settings-appearance-search-light-theme"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Import theme",
        localized: || crate::fl!("settings-appearance-search-import"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Interface density",
        localized: || crate::fl!("settings-appearance-search-density"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Text size",
        localized: || crate::fl!("settings-appearance-search-text-size"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Frosted glass",
        localized: || crate::fl!("settings-appearance-search-glass"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Active window hint size",
        localized: || crate::fl!("settings-appearance-search-hint-size"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Gaps around tiled windows",
        localized: || crate::fl!("settings-appearance-search-gaps"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "Window shadow and corners",
        localized: || crate::fl!("settings-appearance-search-corners"),
    },
    SearchItem {
        page: Page::Appearance,
        en_name: "GNOME apps look like Bluecosm",
        localized: || crate::fl!("settings-appearance-search-gnome"),
    },
    SearchItem {
        page: Page::DarkTheme,
        en_name: "Accent colour",
        localized: || crate::fl!("settings-appearance-search-accent"),
    },
    SearchItem {
        page: Page::DarkTheme,
        en_name: "Window background",
        localized: || crate::fl!("settings-appearance-search-window-bg"),
    },
    SearchItem {
        page: Page::LightTheme,
        en_name: "Accent colour",
        localized: || crate::fl!("settings-appearance-search-accent"),
    },
    SearchItem {
        page: Page::LightTheme,
        en_name: "Window background",
        localized: || crate::fl!("settings-appearance-search-window-bg"),
    },
    SearchItem {
        page: Page::DarkTheme,
        en_name: "System font",
        localized: || crate::fl!("settings-appearance-search-font"),
    },
    SearchItem {
        page: Page::DarkTheme,
        en_name: "Icons theme",
        localized: || crate::fl!("settings-appearance-search-icons"),
    },
    SearchItem {
        page: Page::DarkTheme,
        en_name: "Cursor theme",
        localized: || crate::fl!("settings-appearance-search-cursor"),
    },
];

#[derive(Debug, Clone)]
pub enum Message {
    Light(LightMode),
    /// Shows how it looks at this minute of the day
    Ahead(u32),
    BackToNow,
    Choose(Mode, String),
    /// Shows something in this window while the pointer is on it
    Try(Trial),
    StopTrying(Trial),
    /// Opens or closes what belongs to a row
    Open(Opening),
    Close,
    Type(String),
    Submit,
    ChooseFile,
    File(Result<Option<PathBuf>, String>),
    Set(Edit),
    /// Types the colour that is open
    ColorWords(String),
    CustomGlass,
    /// Opens the page of a theme, or the one for wallpapers
    Customize(Mode),
    Wallpaper,
    Export,
    ExportTo(Mode, Result<Option<PathBuf>, String>),
    Reset,
    Undo,
    Done(Box<Done>),
    Lists(Box<Lists>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum LightMode {
    Light,
    Dark,
    Automatic,
}

/// Something to try before choosing it
#[derive(Debug, Clone, PartialEq)]
pub enum Trial {
    Accent(Color),
    Theme(Mode, String),
    Style(Style),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Style {
    Round,
    SlightlyRound,
    Square,
}

impl Style {
    fn of(parts: &ThemeBuilder) -> Self {
        match themes::roundness(parts) {
            Roundness::Round => Self::Round,
            Roundness::SlightlyRound => Self::SlightlyRound,
            Roundness::Square => Self::Square,
        }
    }

    fn put_in(self, parts: &mut ThemeBuilder) {
        let roundness = match self {
            Self::Round => Roundness::Round,
            Self::SlightlyRound => Roundness::SlightlyRound,
            Self::Square => Roundness::Square,
        };
        parts.corner_radii = roundness.into();
    }
}

/// What can be open on the page
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Opening {
    Rename(Mode),
    Remove(Mode),
    Import,
    SaveAs,
    Color(Part),
    List(List),
    Corners,
}

/// The parts of a theme that have a colour
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Part {
    Accent,
    Window,
    Container,
    Text,
    Control,
    Hint,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Font,
    Monospace,
    Icons,
    Pointers,
}

/// A change to how things look
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    Accent(Color),
    /// One of the accent colours to choose from, in one mode or in both
    KnownAccent(usize, bool),
    Hue(Part, u32),
    ResetColor(Part),
    /// Whether the active window gets the accent colour around it
    HintLikeAccent(bool),
    Style(Style),
    Pick(List, String),
    Density(Density),
    TextScale(f32),
    Glass(Glass),
    /// The same, from the lines for a glass of your own
    OwnGlass(Glass),
    Frost(Frosted, bool),
    Hint(u32),
    Gaps(u32),
    Corners(themes::Corners),
    GnomeApps(bool),
}

/// Where the glass can be
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Frosted {
    Panels,
    Applets,
    System,
    Windows,
}

/// What is in the lists, each with COSMIC's name for it and the one to show
#[derive(Debug, Clone, Default)]
pub struct Lists {
    fonts: Vec<(String, String)>,
    monospace: Vec<(String, String)>,
    icons: Vec<(String, String)>,
    pointers: Vec<(String, String)>,
}

/// Work on the files, one after the other
#[derive(Debug)]
enum Job {
    Save,
    Read,
    Choose(String),
    ChooseNamed(Mode, String),
    Rename(String, String),
    Remove(String),
    SaveAs(Mode, String),
    Import(PathBuf, String),
    Export(Mode, PathBuf),
    Reset(Mode),
    TakeBackReset(Mode, Option<Wallpaper>),
}

/// How a job went, with everything as it is now if that may be different
#[derive(Debug, Clone)]
pub struct Done {
    result: Result<(), String>,
    read: Option<Looks>,
    cards: Option<Cards>,
    seen: Seen,
    /// The number of changes when it started
    changes: u64,
}

type Seen = Vec<Option<SystemTime>>;

/// The chance to undo a change
struct Offer {
    what: String,
    back: Back,
    since: Instant,
    shown: Motion,
}

/// How to undo it
#[derive(Clone)]
enum Back {
    Edit(Box<Looks>),
    Theme(Mode, String),
    Reset(Mode, Box<Looks>, Option<Wallpaper>),
}

pub struct State {
    /// None if the files can't be read
    looks: Option<Looks>,
    cards: Cards,
    lists: Lists,
    formats: Formats,
    page: Page,
    day: Option<Day>,
    /// The minute of the day to show instead of now
    ahead: Option<u32>,
    trial: Option<Trial>,
    /// A theme that is on its way to be the one in use
    chosen: Option<(Mode, String)>,
    /// The looks of the dark and the light theme in use
    looks_in_use: [Colors; 2],
    /// What this window looks like, and the look before it
    look: Colors,
    before: Colors,
    glide: Motion,
    /// Whether the compositor can blur what is behind this window
    pub blurs: bool,
    open: Shown<Opening>,
    focus: bool,
    draft: String,
    file: Option<PathBuf>,
    /// The colour that is open, as you type it
    words: String,
    /// The accent colour of your own, to come back to
    own_accent: Option<Color>,
    own_glass: bool,
    offer: Option<Offer>,
    problem: Option<String>,
    jobs: VecDeque<Job>,
    working: bool,
    changes: u64,
    seen: Seen,
}

impl State {
    pub fn read() -> Self {
        let looks = Looks::read()
            .inspect_err(|why| eprintln!("The themes can't be read: {why}"))
            .ok();
        let dark = looks.as_ref().is_none_or(|looks| looks.dark);
        let mut state = Self {
            looks,
            cards: Cards::default(),
            lists: Lists::default(),
            formats: Formats::of_env(),
            page: Page::Wifi,
            day: None,
            ahead: None,
            trial: None,
            chosen: None,
            looks_in_use: [true, false].map(colors),
            look: colors(dark),
            before: colors(dark),
            glide: Motion::new(1.0, 140),
            blurs: false,
            open: Shown::new(260),
            focus: false,
            draft: String::new(),
            file: None,
            words: String::new(),
            own_accent: None,
            own_glass: false,
            offer: None,
            problem: None,
            jobs: VecDeque::new(),
            working: false,
            changes: 0,
            seen: themes::changed(),
        };
        state.show(false, Instant::now());
        state
    }

    /// The look of this window
    pub fn look(&self, now: Instant) -> Colors {
        let look = self.before.toward(self.look, self.glide.at(now));
        if self.blurs {
            look.on_glass()
        } else {
            look.opaque()
        }
    }

    pub fn is_dark(&self) -> bool {
        self.mode(self.page).is_dark()
    }

    /// Whether the window is light or dark on a page. The page of a theme always shows that theme.
    fn mode(&self, page: Page) -> Mode {
        let dark = match (page, self.ahead, self.day) {
            (Page::DarkTheme, ..) => true,
            (Page::LightTheme, ..) => false,
            (Page::Appearance, Some(minute), Some(day)) => day.is_dark(minute as f32),
            _ => self.looks.as_ref().is_none_or(|looks| looks.dark),
        };
        Mode::from_is_dark(dark)
    }

    /// Whether the window goes from light to dark with this, or the other way
    pub fn turns(&self, message: &Message) -> bool {
        let Some(looks) = &self.looks else {
            return false;
        };
        let dark = match message {
            Message::Light(LightMode::Light) => false,
            Message::Light(LightMode::Dark) => true,
            Message::Light(LightMode::Automatic) => {
                Day::today().map_or(looks.dark, |day| day.is_dark(day.now))
            }
            Message::BackToNow => looks.dark,
            _ => return false,
        };
        dark != self.is_dark()
    }

    pub fn turns_on(&self, page: Page) -> bool {
        self.mode(page).is_dark() != self.is_dark()
    }

    /// The theme on this page, with what is being tried
    fn shown(&self) -> Colors {
        let mode = self.mode(self.page);
        let used = self.look_of(mode);
        let Some(looks) = &self.looks else {
            return used;
        };
        let card = |theme: &(Mode, String)| {
            let cards = self.cards.of(mode).iter();
            let mut cards = cards.filter(|card| theme.0 == mode && card.id == theme.1);
            cards
                .next()
                .filter(|card| !card.in_use)
                .map(|card| card.look)
        };
        if let Some(look) = self.chosen.as_ref().and_then(card) {
            return look;
        }
        let tried = |change: &dyn Fn(&mut ThemeBuilder)| {
            let mut theme = looks.theme(mode).clone();
            change(&mut theme.parts);
            bluecosm_ui::themes::theme_look(&theme)
        };
        match &self.trial {
            Some(Trial::Accent(color)) => tried(&|parts| parts.accent = Some(srgb(*color))),
            Some(Trial::Style(style)) => tried(&|parts| style.put_in(parts)),
            Some(Trial::Theme(mode, id)) => card(&(*mode, id.clone())).unwrap_or(used),
            None => used,
        }
    }

    /// The look of the theme that a mode uses
    fn look_of(&self, mode: Mode) -> Colors {
        self.looks_in_use[usize::from(!mode.is_dark())]
    }

    /// Takes on the look that things have now. It glides there, unless a circle shows the change.
    fn show(&mut self, glides: bool, now: Instant) {
        if let Some(looks) = &self.looks {
            self.looks_in_use = [Mode::Dark, Mode::Light].map(|mode| {
                bluecosm_ui::themes::theme_look(looks.theme(mode)).with_text_scale(looks.text_scale)
            });
        }
        let look = self.shown();
        if look == self.look {
            return;
        }
        self.before = self.before.toward(self.look, self.glide.at(now));
        self.look = look;
        let from = if glides { 0.0 } else { 1.0 };
        self.glide.restart(from, 1.0, now);
    }

    /// Goes to a page. Only the pages here show anything but the theme in use.
    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.page = page;
        self.ahead = None;
        self.trial = None;
        self.problem = None;
        self.reset(now);
        self.show(false, now);
        if !page.is_appearance() {
            return Task::none();
        }
        self.day = Day::today();
        let read = self.work(Job::Read);
        if page == Page::Appearance || !self.lists.icons.is_empty() {
            return read;
        }
        let lists = Task::perform(tokio::task::spawn_blocking(Lists::read), |lists| {
            Message::Lists(Box::new(lists.unwrap_or_default()))
        });
        Task::batch([read, lists])
    }

    /// Closes what is open.
    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.focus = false;
    }

    /// Looks whether another program has changed anything.
    pub fn refresh(&mut self) -> Task<Message> {
        if self.page.is_appearance() {
            self.day = Day::today();
        }
        if self.working || themes::changed() == self.seen {
            return Task::none();
        }
        self.work(Job::Read)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.open.is_moving(now) || self.glide.is_moving(now) || self.offer.is_some()
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.is_moving(now)
    }

    /// Something moves on.
    pub fn frame(&mut self, now: Instant) -> Task<Message> {
        if let Some(offer) = &mut self.offer
            && now.saturating_duration_since(offer.since) >= OFFER
        {
            offer.shown.go(0.0, now);
            if !offer.shown.is_moving(now) {
                self.offer = None;
            }
        }
        if std::mem::take(&mut self.focus) {
            focus(NAME_FIELD)
        } else {
            Task::none()
        }
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Light(mode) => return self.set_light(mode, now),
            Message::Ahead(minute) => {
                self.ahead = Some(minute);
                self.show(true, now);
            }
            Message::BackToNow => {
                self.ahead = None;
                self.show(false, now);
            }
            Message::Choose(mode, id) => return self.choose(mode, id, now),
            Message::Try(trial) => {
                self.trial = Some(trial);
                self.show(true, now);
            }
            Message::StopTrying(trial) => {
                if self.trial == Some(trial) {
                    self.trial = None;
                    self.show(true, now);
                }
            }
            Message::Open(opening) => return self.open(opening, now),
            Message::Close => self.reset(now),
            Message::Type(words) => self.draft = words.chars().take(LONGEST_NAME).collect(),
            Message::Submit => return self.submit(now),
            Message::ChooseFile => {
                let title = crate::fl!("settings-appearance-import-dialog");
                let kind = crate::fl!("settings-appearance-file-kind");
                let ask = async move { files::open(&title, (&kind, THEME_EXTS)).await };
                return Task::perform(ask, |file| {
                    Message::File(file.map_err(|why| why.to_string()))
                });
            }
            Message::File(Ok(Some(file))) => {
                self.problem = None;
                self.draft = themes::name_in(&file).unwrap_or_default();
                self.file = Some(file);
            }
            Message::File(Err(why)) | Message::ExportTo(_, Err(why)) => self.problem = Some(why),
            Message::File(Ok(None)) | Message::ExportTo(_, Ok(None)) => {}
            // The window goes there, not this page
            Message::Customize(_) | Message::Wallpaper => {}
            Message::Set(edit) => return self.set(edit, now),
            Message::ColorWords(words) => {
                self.words = words;
                if let (Some(Opening::Color(part)), Some(color)) =
                    (self.open.current().copied(), read_color(&self.words))
                {
                    return self.change(part.name(), now, |state, looks| {
                        state.put_color(looks, part, Some(color));
                    });
                }
            }
            Message::CustomGlass => self.own_glass = true,
            Message::Export => {
                let Some(looks) = &self.looks else {
                    return Task::none();
                };
                let mode = self.mode_of(looks);
                let name = format!("{}.zip", shown_name(&looks.theme(mode).name));
                let title = crate::fl!("settings-appearance-export-dialog");
                let ask = async move { files::save(&title, &name).await };
                return Task::perform(ask, move |file| {
                    Message::ExportTo(mode, file.map_err(|why| why.to_string()))
                });
            }
            Message::ExportTo(mode, Ok(Some(file))) => {
                return self.work(Job::Export(mode, file));
            }
            Message::Reset => {
                let mode = self.mode(self.page);
                if let Some(looks) = self.looks.clone() {
                    let back = Back::Reset(mode, Box::new(looks), themes::wallpaper(mode));
                    self.offer(crate::fl!("settings-appearance-theme"), back, now);
                    self.reset(now);
                    return self.work(Job::Reset(mode));
                }
            }
            Message::Undo => return self.undo(now),
            Message::Done(done) => return self.finish(*done, now),
            Message::Lists(lists) => self.lists = *lists,
        }
        Task::none()
    }

    fn set_light(&mut self, mode: LightMode, now: Instant) -> Task<Message> {
        self.ahead = None;
        self.day = Day::today();
        let day = self.day;
        let Some(looks) = &mut self.looks else {
            return Task::none();
        };
        looks.automatic = mode == LightMode::Automatic;
        looks.dark = match mode {
            LightMode::Light => false,
            LightMode::Dark => true,
            // Without a place, COSMIC finds out by itself
            LightMode::Automatic => day.map_or(looks.dark, |day| day.is_dark(day.now)),
        };
        self.changes += 1;
        self.show(false, now);
        self.work(Job::Save)
    }

    fn choose(&mut self, mode: Mode, id: String, now: Instant) -> Task<Message> {
        let used = self.cards.in_use(mode);
        if used.is_none_or(|card| card.id == id) {
            return Task::none();
        }
        let name = used.map(|card| card.name.clone()).unwrap_or_default();
        self.offer(
            crate::fl!("settings-appearance-theme"),
            Back::Theme(mode, name),
            now,
        );
        self.reset(now);
        self.chosen = Some((mode, id.clone()));
        self.show(true, now);
        self.work(Job::Choose(id))
    }

    fn open(&mut self, opening: Opening, now: Instant) -> Task<Message> {
        if self.open.current() == Some(&opening) {
            self.reset(now);
            return Task::none();
        }
        self.problem = None;
        self.file = None;
        self.draft.clear();
        match opening {
            Opening::Rename(mode) => {
                let used = self.cards.in_use(mode);
                self.draft = used.map(|card| card.name.clone()).unwrap_or_default();
                self.focus = true;
            }
            Opening::SaveAs => self.focus = true,
            Opening::Color(part) => self.words = self.color_words(part),
            Opening::List(list) => self.focus = self.lists.of(list).len() > LONG_LIST,
            Opening::Remove(_) | Opening::Import | Opening::Corners => {}
        }
        self.open.show(Some(opening), now);
        // The first colour of your own, to have something to change
        if opening == Opening::Color(Part::Accent) && self.own_accent().is_none() {
            return self.set(Edit::Hue(Part::Accent, OWN_HUE as u32), now);
        }
        Task::none()
    }

    fn submit(&mut self, now: Instant) -> Task<Message> {
        let name = self.draft.trim().to_owned();
        let used = |mode| self.cards.in_use(mode).map(|card| card.id.clone());
        let job = match self.open.current() {
            Some(Opening::Remove(mode)) => used(*mode).map(Job::Remove),
            _ if name.is_empty() => None,
            Some(Opening::Rename(mode)) => used(*mode).map(|id| Job::Rename(id, name)),
            Some(Opening::SaveAs) => Some(Job::SaveAs(self.mode(self.page), name)),
            Some(Opening::Import) => self.file.take().map(|file| Job::Import(file, name)),
            _ => None,
        };
        let Some(job) = job else {
            return Task::none();
        };
        if matches!(job, Job::Remove(_)) {
            // Another theme takes its place, so there is nothing to go back to
            self.offer = None;
        }
        self.problem = None;
        self.reset(now);
        self.work(job)
    }

    fn set(&mut self, edit: Edit, now: Instant) -> Task<Message> {
        self.trial = None;
        match &edit {
            Edit::Glass(_) => self.own_glass = false,
            Edit::OwnGlass(_) => self.own_glass = true,
            Edit::Pick(..) => self.reset(now),
            _ => {}
        }
        let name = edit.name();
        let part = match edit {
            Edit::Hue(part, _) | Edit::ResetColor(part) => Some(part),
            _ => None,
        };
        let resets_accent = edit == Edit::ResetColor(Part::Accent);
        let save = self.change(name, now, |state, looks| state.apply(looks, edit));
        if resets_accent {
            self.reset(now);
        } else if let Some(part) = part {
            self.words = self.color_words(part);
        }
        save
    }

    /// Makes a change that can be undone, shows it and saves it.
    fn change(
        &mut self,
        what: String,
        now: Instant,
        change: impl FnOnce(&mut Self, &mut Looks),
    ) -> Task<Message> {
        let Some(mut looks) = self.looks.take() else {
            return Task::none();
        };
        let before = looks.clone();
        change(self, &mut looks);
        let changed = looks != before;
        self.looks = Some(looks);
        if !changed {
            return Task::none();
        }
        self.changes += 1;
        self.offer(what, Back::Edit(Box::new(before)), now);
        self.show(false, now);
        self.work(Job::Save)
    }

    fn apply(&mut self, looks: &mut Looks, edit: Edit) {
        let mode = self.mode_of(looks);
        match edit {
            Edit::Accent(color) => looks.theme_mut(mode).parts.accent = Some(srgb(color)),
            Edit::KnownAccent(index, both) => {
                for other in Mode::ALL {
                    if both || other == mode {
                        let color = ACCENTS[index][usize::from(!other.is_dark())];
                        looks.theme_mut(other).parts.accent = Some(srgb(color));
                    }
                }
            }
            Edit::Hue(part, hue) => {
                let color = part.color(hue as f32, mode.is_dark());
                self.put_color(looks, part, Some(color));
            }
            Edit::ResetColor(part) => self.put_color(looks, part, None),
            Edit::HintLikeAccent(on) => {
                let accent = self.look_of(mode).accent_color();
                looks.theme_mut(mode).parts.window_hint = (!on).then(|| srgb(accent));
            }
            Edit::Style(style) => style.put_in(&mut looks.theme_mut(mode).parts),
            Edit::Pick(list, id) => {
                let parts = &mut looks.theme_mut(mode).parts;
                match list {
                    List::Font => parts.font = themes::font(&id),
                    List::Monospace => parts.mono_font = themes::font(&id),
                    List::Icons => parts.icon_theme = id,
                    List::Pointers => parts.cursor_theme = Some(id).filter(|id| !id.is_empty()),
                }
            }
            Edit::Density(density) => {
                looks.density = density;
                looks.both(|parts| parts.spacing = density.into());
            }
            Edit::TextScale(scale) => looks.text_scale = scale,
            Edit::Glass(glass) | Edit::OwnGlass(glass) => looks.both(|parts| glass.put_in(parts)),
            Edit::Frost(place, on) => looks.both(|parts| *place.part(parts) = on),
            // The line around the active window is inside the gap
            Edit::Hint(size) => looks.both(|parts| {
                parts.active_hint = size;
                parts.gaps.1 = parts.gaps.1.max(size);
            }),
            Edit::Gaps(size) => looks.both(|parts| parts.gaps.1 = size.max(parts.active_hint)),
            Edit::Corners(corners) => looks.corners = corners,
            Edit::GnomeApps(on) => looks.gnome_apps = on,
        }
    }

    /// The mode of the theme that this page changes
    fn mode_of(&self, looks: &Looks) -> Mode {
        match self.page {
            Page::DarkTheme => Mode::Dark,
            Page::LightTheme => Mode::Light,
            _ => Mode::from_is_dark(looks.dark),
        }
    }

    /// Gives a part a colour, or its usual one.
    fn put_color(&mut self, looks: &mut Looks, part: Part, new: Option<Color>) {
        let mode = self.mode_of(looks);
        let parts = &mut looks.theme_mut(mode).parts;
        let opaque = new.map(|color| srgb(color).into());
        let new = new.map(srgb);
        match part {
            Part::Accent => {
                self.own_accent = new.map(color);
                parts.accent = new.or(Some(srgb(own_blue(mode))));
            }
            Part::Window => parts.bg_color = opaque,
            Part::Container => parts.primary_container_bg = opaque,
            Part::Text => parts.text_tint = new,
            Part::Control => parts.neutral_tint = new,
            Part::Hint => parts.window_hint = new,
        }
    }

    /// The colour of a part, if the theme sets one
    fn color(&self, part: Part) -> Option<Color> {
        let looks = self.looks.as_ref()?;
        let mode = self.mode_of(looks);
        let parts = &looks.theme(mode).parts;
        match part {
            Part::Accent => parts.accent.map(color),
            // COSMIC's own background shows as Bluecosm's
            Part::Window => Some(self.look_of(mode).surface_color()),
            Part::Container => parts.primary_container_bg.map(color),
            Part::Text => parts.text_tint.map(color),
            Part::Control => parts.neutral_tint.map(color),
            Part::Hint => parts.window_hint.map(color),
        }
    }

    fn color_words(&self, part: Part) -> String {
        self.color(part).map(color_words).unwrap_or_default()
    }

    /// The accent colour if it isn't one of those to choose from
    fn own_accent(&self) -> Option<Color> {
        let mode = self.mode(self.page);
        let used = self.color(Part::Accent).filter(|accent| {
            let known = ACCENTS.map(|colors| colors[usize::from(!mode.is_dark())]);
            let is_known = known.iter().any(|color| same(*color, *accent));
            !is_known && !self.is_usual_accent()
        });
        used.or(self.own_accent)
    }

    /// Whether the theme has kept COSMIC's accent colour, for which Bluecosm shows its own
    fn is_usual_accent(&self) -> bool {
        let usual = stock(self.is_dark()).accent.base;
        let accent = self.color(Part::Accent);
        accent.is_none_or(|accent| same(accent, color(usual)))
    }

    /// The accent colour that is closest to a hue, with its name and place, unless it is in use
    pub fn accent_near(&self, hue: f32) -> Option<(usize, String, Color)> {
        let looks = self.looks.as_ref()?;
        let mode = usize::from(!looks.dark);
        let nearest = nearest_accent(hue, mode)?;
        let color = ACCENTS[nearest][mode];
        let used = self.look_of(Mode::from_is_dark(looks.dark)).accent_color();
        (!same(color, used)).then(|| (nearest, accent_name(nearest), color))
    }

    fn offer(&mut self, what: String, back: Back, now: Instant) {
        let mut offer = Offer {
            what: what.clone(),
            back,
            since: now,
            shown: Motion::new(0.0, 220),
        };
        // Several steps of the same change get undone together
        if let Some(old) = self.offer.take() {
            offer.shown = old.shown;
            if old.what == what && matches!(old.back, Back::Edit(_)) {
                offer.back = old.back;
            }
        }
        // Nothing is left to undo once it is as it was
        let is_back =
            matches!(&offer.back, Back::Edit(back) if self.looks.as_ref() == Some(&**back));
        if !is_back {
            offer.shown.go(1.0, now);
            self.offer = Some(offer);
        }
    }

    fn undo(&mut self, now: Instant) -> Task<Message> {
        let Some(offer) = &mut self.offer else {
            return Task::none();
        };
        let back = offer.back.clone();
        // It fades out from here
        offer.since = now.checked_sub(OFFER).unwrap_or(now);
        offer.shown.go(0.0, now);
        self.trial = None;
        self.changes += 1;
        match back {
            Back::Edit(before) => {
                self.take_back(*before, now);
                self.work(Job::Save)
            }
            Back::Theme(mode, name) => {
                let cards = self.cards.of(mode).iter();
                let mut old = cards.filter(|card| card.name == name);
                self.chosen = old.next().map(|card| (mode, card.id.clone()));
                self.show(true, now);
                self.work(Job::ChooseNamed(mode, name))
            }
            Back::Reset(mode, before, wallpaper) => {
                self.take_back(*before, now);
                let save = self.work(Job::Save);
                Task::batch([save, self.work(Job::TakeBackReset(mode, wallpaper))])
            }
        }
    }

    /// Goes back to earlier settings, but stays light or dark, and leaves the names alone.
    fn take_back(&mut self, before: Looks, now: Instant) {
        if let Some(looks) = &mut self.looks {
            for mode in Mode::ALL {
                looks.theme_mut(mode).parts = before.theme(mode).parts.clone();
            }
            looks.density = before.density;
            looks.text_scale = before.text_scale;
            looks.gnome_apps = before.gnome_apps;
            looks.corners = before.corners;
        }
        if let Some(Opening::Color(part)) = self.open.current().copied() {
            self.words = self.color_words(part);
        }
        self.show(true, now);
    }

    // Work on the files

    fn work(&mut self, job: Job) -> Task<Message> {
        // What is saved is always the latest, so one of these is enough
        let has = |known: fn(&Job) -> bool| self.jobs.iter().any(known);
        let waits = match job {
            Job::Save => has(|job| matches!(job, Job::Save)),
            Job::Read => has(|job| matches!(job, Job::Read)),
            _ => false,
        };
        if !waits {
            self.jobs.push_back(job);
        }
        self.next_job()
    }

    fn next_job(&mut self) -> Task<Message> {
        if self.working {
            return Task::none();
        }
        let Some(job) = self.jobs.pop_front() else {
            return Task::none();
        };
        self.working = true;
        let looks = self.looks.clone();
        let changes = self.changes;
        let with_cards = self.page.is_appearance();
        let work = tokio::task::spawn_blocking(move || {
            let reads = !matches!(job, Job::Save | Job::Export(..));
            let result = job.run(looks.as_ref());
            let read = reads
                .then(Looks::read)
                .and_then(|looks| looks.inspect_err(|why| eprintln!("{why}")).ok());
            let cards = (reads && with_cards)
                .then(themes::cards)
                .and_then(|cards| cards.inspect_err(|why| eprintln!("{why}")).ok());
            Done {
                result,
                read,
                cards,
                seen: themes::changed(),
                changes,
            }
        });
        Task::perform(work, |done| {
            Message::Done(Box::new(done.unwrap_or_else(|why| Done {
                result: Err(why.to_string()),
                read: None,
                cards: None,
                seen: Seen::default(),
                changes: 0,
            })))
        })
    }

    fn finish(&mut self, done: Done, now: Instant) -> Task<Message> {
        self.working = false;
        self.seen = done.seen;
        if let Err(why) = done.result {
            self.problem = Some(why);
        }
        // What was read before the last change would take it away again
        if done.changes == self.changes
            && let Some(read) = done.read
        {
            self.looks = Some(read);
        }
        // The theme may have been as it came already
        if let Some(Offer {
            back: Back::Reset(_, before, _),
            ..
        }) = &self.offer
            && self.looks.as_ref() == Some(&**before)
        {
            self.offer = None;
        }
        if let Some(cards) = done.cards {
            self.cards = cards;
        }
        let chooses = |job: &Job| matches!(job, Job::Choose(_) | Job::ChooseNamed(..));
        if !self.jobs.iter().any(chooses) {
            self.chosen = None;
        }
        self.show(true, now);
        self.next_job()
    }

    // The pages

    /// `wallpaper` is that of the mode whose theme is on the page.
    pub fn view(&self, kit: Colors, wallpaper: Layer, now: Instant) -> Element<'_, Message> {
        let Some(looks) = &self.looks else {
            return kit.centered(None, crate::fl!("settings-appearance-unreadable"));
        };
        match self.page {
            Page::DarkTheme => self.theme_page(kit, looks, Mode::Dark, wallpaper, now),
            Page::LightTheme => self.theme_page(kit, looks, Mode::Light, wallpaper, now),
            _ => self.main_page(kit, looks, now),
        }
    }

    fn main_page<'a>(
        &'a self,
        kit: Colors,
        looks: &'a Looks,
        now: Instant,
    ) -> Element<'a, Message> {
        let mut top = self.light_rows(kit, looks);
        if let Some(problem) = self.problem.as_deref().filter(|_| !self.is_asking()) {
            top.insert(0, kit.issue(problem, None));
        }
        let mut light = self.deck(kit, looks, Mode::Light, now);
        light.push(kit.quiet_row(
            crate::fl!("settings-appearance-search-import"),
            Message::Open(Opening::Import),
        ));
        light.extend(self.fold(kit, Opening::Import, now, || self.import(kit)));

        let densities = [
            (
                crate::fl!("settings-appearance-density-compact"),
                Density::Compact,
            ),
            (
                crate::fl!("settings-appearance-density-comfortable"),
                Density::Standard,
            ),
            (
                crate::fl!("settings-appearance-density-spacious"),
                Density::Spacious,
            ),
        ];
        let densities = densities.map(|(name, density)| {
            let set = Message::Set(Edit::Density(density));
            kit.pick(name, looks.density == density, set)
        });
        let nearest_scale = themes::TEXT_SCALES
            .into_iter()
            .min_by(|a, b| {
                (a - looks.text_scale)
                    .abs()
                    .total_cmp(&(b - looks.text_scale).abs())
            })
            .unwrap_or(1.0);
        let text_scales = themes::TEXT_SCALES.into_iter().map(|scale| {
            let percent = (scale * 100.0).round() as i64;
            let value = self.formats.number(percent, 0);
            let label = crate::fl!("settings-percent", value = value.as_str());
            (
                label,
                (scale - nearest_scale).abs() < 0.001,
                Message::Set(Edit::TextScale(scale)),
            )
        });
        let default_scale_note = crate::fl!(
            "settings-appearance-text-size-default",
            percent = self.formats.number(100, 0)
        );
        let text_size = kit.steps(
            crate::fl!("settings-appearance-search-text-size"),
            default_scale_note,
            text_scales,
        );
        let gnome = kit.toggle(
            crate::fl!("settings-appearance-search-gnome"),
            Some(crate::fl!("settings-appearance-gnome-note").into()),
            looks.gnome_apps,
            Message::Set(Edit::GnomeApps(!looks.gnome_apps)),
        );
        let groups = [
            (None, top),
            (
                Some(crate::fl!("settings-page-dark-theme")),
                self.deck(kit, looks, Mode::Dark, now),
            ),
            (Some(crate::fl!("settings-page-light-theme")), light),
            (
                Some(crate::fl!("settings-appearance-search-density")),
                densities.into(),
            ),
            (None, vec![text_size]),
            (
                Some(crate::fl!("settings-appearance-search-glass")),
                self.glass_rows(kit, looks),
            ),
            (
                Some(crate::fl!("settings-appearance-group-window-management")),
                self.window_rows(kit, looks, now),
            ),
            (
                Some(crate::fl!("settings-appearance-group-other-apps")),
                vec![gnome],
            ),
        ];
        kit.groups(groups.map(|(title, rows)| Group {
            title: title.map(Into::into),
            rows,
        }))
    }

    fn light_rows<'a>(&'a self, kit: Colors, looks: &'a Looks) -> Vec<Element<'a, Message>> {
        let (light, dark) = (self.look_of(Mode::Light), self.look_of(Mode::Dark));
        let choice = |picture, name: String, on, mode| Choice {
            picture,
            name: name.into(),
            on,
            press: Message::Light(mode),
            point: None,
        };
        let automatic = looks.automatic;
        let modes = kit.pictures(
            [
                choice(
                    gallery::window(light),
                    crate::fl!("settings-light"),
                    !automatic && !looks.dark,
                    LightMode::Light,
                ),
                choice(
                    gallery::window(dark),
                    crate::fl!("settings-dark"),
                    !automatic && looks.dark,
                    LightMode::Dark,
                ),
                choice(
                    gallery::window_by_day(light, dark),
                    crate::fl!("settings-appearance-automatic"),
                    automatic,
                    LightMode::Automatic,
                ),
            ],
            8.0,
        );
        let below = match self.day {
            _ if !automatic => kit.caption(crate::fl!("settings-appearance-automatic-note")),
            None if looks.dark => {
                kit.caption(crate::fl!("settings-appearance-switches-light-sunrise"))
            }
            None => kit.caption(crate::fl!("settings-appearance-switches-dark-sunset")),
            Some(day) => {
                let words = match self.ahead {
                    Some(minute) => {
                        let time = clock(minute as f32);
                        crate::fl!("settings-appearance-at-time-preview", time = time.as_str())
                    }
                    None if day.is_dark(day.now) => {
                        let dur = duration(day.left);
                        crate::fl!(
                            "settings-appearance-switches-light-in",
                            duration = dur.as_str()
                        )
                    }
                    None => {
                        let dur = duration(day.left);
                        crate::fl!(
                            "settings-appearance-switches-dark-in",
                            duration = dur.as_str()
                        )
                    }
                };
                let minute = self.ahead.map_or(day.now, |minute| minute as f32);
                let back = self.ahead.map(|_| Message::BackToNow);
                kit.day(words, day, minute, Message::Ahead, back)
            }
        };
        vec![modes, below]
    }

    /// The themes of a mode, and what can be done with the one in use
    fn deck<'a>(
        &'a self,
        kit: Colors,
        looks: &'a Looks,
        mode: Mode,
        now: Instant,
    ) -> Vec<Element<'a, Message>> {
        let chosen = self.chosen.as_ref().filter(|(of, _)| *of == mode);
        let is_used = |card: &Card| chosen.map_or(card.in_use, |(_, id)| card.id == *id);
        let cards = self.cards.of(mode).iter().map(|card| {
            let look = if card.in_use {
                self.look_of(mode)
            } else {
                card.look
            };
            // Only a theme of the mode in use can be tried on this window
            let trial = Trial::Theme(mode, card.id.clone());
            let tries = mode == self.mode(self.page);
            Choice {
                picture: gallery::theme(look, kit.edge()),
                name: shown_name(&card.name),
                on: is_used(card),
                press: Message::Choose(mode, card.id.clone()),
                point: tries.then(|| (Message::Try(trial.clone()), Message::StopTrying(trial))),
            }
        });
        let used = self.cards.of(mode).iter().find(|card| is_used(card));
        let can = |allowed: fn(&Card) -> bool, opening| {
            used.is_some_and(allowed).then_some(Message::Open(opening))
        };
        let name = used.map_or(looks.theme(mode).name.as_str(), |card| card.name.as_str());
        let bar = kit.theme_bar(
            shown_name(name),
            can(|card| card.own, Opening::Rename(mode)),
            can(|card| card.removable, Opening::Remove(mode)),
            Message::Customize(mode),
        );
        let mut rows = vec![kit.cards(cards), bar];
        rows.extend(self.fold(kit, Opening::Rename(mode), now, || {
            self.ask(
                kit,
                Some(crate::fl!("settings-appearance-rename-theme")),
                None,
                crate::fl!("settings-rename"),
            )
        }));
        rows.extend(self.fold(kit, Opening::Remove(mode), now, || {
            kit.under(
                column![
                    kit.question(crate::fl!("settings-appearance-remove-theme-question")),
                    kit.explain(crate::fl!("settings-appearance-remove-theme-note")),
                    kit.answers(vec![
                        kit.pill(
                            crate::fl!("settings-cancel"),
                            Pill::Plain,
                            Some(Message::Close)
                        ),
                        kit.pill(
                            crate::fl!("settings-remove"),
                            Pill::Danger,
                            Some(Message::Submit)
                        ),
                    ])
                ]
                .spacing(8),
            )
        }));
        rows
    }

    fn import(&self, kit: Colors) -> Element<'_, Message> {
        let name = self
            .file
            .as_ref()
            .and_then(|file| file.file_name()?.to_str());
        let file = kit.file(
            name.map_or_else(
                || crate::fl!("settings-appearance-select-file"),
                str::to_owned,
            ),
            Message::ChooseFile,
        );
        // The row above says what this is
        self.ask(kit, None, Some(file), crate::fl!("settings-import"))
    }

    /// Asks for the name of a theme.
    fn ask<'a>(
        &'a self,
        kit: Colors,
        title: Option<String>,
        file: Option<Element<'a, Message>>,
        action: String,
    ) -> Element<'a, Message> {
        let ready = !self.draft.trim().is_empty() && (file.is_none() || self.file.is_some());
        let hint = crate::fl!("settings-appearance-name");
        let field = kit
            .field(&hint, &self.draft)
            .on_change(Message::Type)
            .on_submit(Message::Submit)
            .id(NAME_FIELD);
        let content = column![]
            .push(title.map(|title| kit.question(title)))
            .push(file)
            .push(field)
            .push(self.problem.as_deref().map(|why| kit.complaint(why)))
            .push(kit.answers(vec![
                kit.pill(
                    crate::fl!("settings-cancel"),
                    Pill::Plain,
                    Some(Message::Close),
                ),
                kit.pill(action, Pill::Main, ready.then_some(Message::Submit)),
            ]));
        kit.under(content.spacing(8))
    }

    /// Whether a question is open that shows what went wrong
    fn is_asking(&self) -> bool {
        matches!(
            self.open.current(),
            Some(Opening::Rename(_) | Opening::Import | Opening::SaveAs)
        )
    }

    /// What is open under a row, while it is
    fn fold<'a>(
        &self,
        kit: Colors,
        opening: Opening,
        now: Instant,
        content: impl FnOnce() -> Element<'a, Message>,
    ) -> Option<Element<'a, Message>> {
        let progress = self.open.at(&opening, now);
        let opens = self.open.current() == Some(&opening);
        (progress > 0.0 || opens).then(|| kit.slide(content(), progress, opens))
    }

    fn glass_rows<'a>(&'a self, kit: Colors, looks: &'a Looks) -> Vec<Element<'a, Message>> {
        let parts = &looks.theme(Mode::from_is_dark(looks.dark)).parts;
        let glass = Glass::of(parts);
        let own = self.own_glass || !(glass.is_like(Glass::FROSTY) || glass.is_like(Glass::GLASSY));
        let look = self.look_of(self.mode(self.page));
        let choice = |name: String, covered, on, press| Choice {
            picture: look.glass_picture(covered),
            name: name.into(),
            on,
            press,
            point: None,
        };
        let is = |other: Glass| !own && glass.is_like(other);
        let kinds = kit.pictures(
            [
                choice(
                    crate::fl!("settings-appearance-glass-frosty"),
                    0.72,
                    is(Glass::FROSTY),
                    Message::Set(Edit::Glass(Glass::FROSTY)),
                ),
                choice(
                    crate::fl!("settings-appearance-glass-glassy"),
                    0.45,
                    is(Glass::GLASSY),
                    Message::Set(Edit::Glass(Glass::GLASSY)),
                ),
                choice(
                    crate::fl!("settings-appearance-glass-custom"),
                    parts.alpha_map.blurred_alpha(parts.frosted),
                    own,
                    Message::CustomGlass,
                ),
            ],
            8.0,
        );
        let mut rows = vec![kinds];
        if own {
            let most = u32::from(Glass::MOST_BLUR);
            rows.push(kit.span(
                crate::fl!("settings-appearance-frost-thickness"),
                u32::from(glass.blur),
                most,
                move |blur| {
                    let blur = blur as u8;
                    Message::Set(Edit::OwnGlass(Glass { blur, ..glass }))
                },
            ));
            let cover = (glass.cover * 100.0).round() as u32;
            rows.push(kit.span(
                crate::fl!("settings-appearance-glass-opacity"),
                cover,
                100,
                move |cover| {
                    let cover = cover as f32 / 100.0;
                    Message::Set(Edit::OwnGlass(Glass { cover, ..glass }))
                },
            ));
        }
        let places = [
            (
                Frosted::Panels,
                parts.frosted_panel,
                crate::fl!("settings-appearance-frost-panels-note"),
            ),
            (
                Frosted::Applets,
                parts.frosted_applets,
                crate::fl!("settings-appearance-frost-applets-note"),
            ),
            (
                Frosted::System,
                parts.frosted_system_interface,
                crate::fl!("settings-appearance-frost-system-note"),
            ),
            (
                Frosted::Windows,
                parts.frosted_windows,
                crate::fl!("settings-appearance-frost-windows-note"),
            ),
        ];
        rows.extend(places.map(|(place, on, note)| {
            let set = Message::Set(Edit::Frost(place, !on));
            kit.toggle(place.name(), Some(note.into()), on, set)
        }));
        rows
    }

    fn window_rows<'a>(
        &'a self,
        kit: Colors,
        looks: &'a Looks,
        now: Instant,
    ) -> Vec<Element<'a, Message>> {
        let parts = &looks.theme(self.mode(self.page)).parts;
        let (hint, gaps) = (parts.active_hint, parts.gaps.1);
        let hint_color = parts.window_hint.map_or(kit.accent_color(), color);
        let gap = gaps.min(30) as f32;
        let preview = gallery::windows(kit, gap, hint.min(8).min(gaps) as f32, hint_color);
        let set_hint = |size| Message::Set(Edit::Hint(size));
        let set_gaps = |size| Message::Set(Edit::Gaps(size));
        let mut rows = vec![
            kit.preview(preview),
            kit.count(
                crate::fl!("settings-appearance-search-hint-size"),
                self.formats.number(i64::from(hint), 0),
                (hint > 0).then(|| set_hint(hint - 1)),
                (hint < MOST_HINT).then(|| set_hint(hint + 1)),
            ),
            kit.count(
                crate::fl!("settings-appearance-search-gaps"),
                self.formats.number(i64::from(gaps), 0),
                (gaps > hint).then(|| set_gaps(gaps.saturating_sub(2))),
                (gaps < MOST_GAP).then(|| set_gaps((gaps + 2).min(MOST_GAP))),
            ),
            kit.unfold(
                crate::fl!("settings-appearance-search-corners"),
                "",
                self.open.at(&Opening::Corners, now),
                Message::Open(Opening::Corners),
            ),
        ];
        let corners = looks.corners;
        rows.extend(self.fold(kit, Opening::Corners, now, || {
            let set = |corners| Message::Set(Edit::Corners(corners));
            let floating = !corners.clip_floating_windows;
            let tiled = !corners.clip_tiled_windows;
            let shadow = !corners.shadow_tiled_windows;
            column![
                kit.caption(crate::fl!("settings-appearance-floating-windows")),
                kit.toggle(
                    crate::fl!("settings-appearance-match-corners-shadows"),
                    None,
                    corners.clip_floating_windows,
                    set(themes::Corners {
                        clip_floating_windows: floating,
                        ..corners
                    }),
                ),
                kit.caption(crate::fl!("settings-appearance-tiled-windows")),
                kit.toggle(
                    crate::fl!("settings-appearance-match-corners"),
                    None,
                    corners.clip_tiled_windows,
                    set(themes::Corners {
                        clip_tiled_windows: tiled,
                        ..corners
                    }),
                ),
                kit.toggle(
                    crate::fl!("settings-appearance-apply-shadows"),
                    None,
                    corners.shadow_tiled_windows,
                    set(themes::Corners {
                        shadow_tiled_windows: shadow,
                        ..corners
                    }),
                ),
            ]
            .into()
        }));
        rows
    }

    /// Everything about one theme
    fn theme_page<'a>(
        &'a self,
        kit: Colors,
        looks: &'a Looks,
        mode: Mode,
        wallpaper: Layer,
        now: Instant,
    ) -> Element<'a, Message> {
        let mut top = Vec::new();
        if let Some(problem) = self.problem.as_deref().filter(|_| !self.is_asking()) {
            top.push(kit.issue(problem, None));
        }
        top.push(kit.wallpaper_row(
            crate::fl!("settings-appearance-change-wallpaper"),
            wallpaper,
            Message::Wallpaper,
        ));

        let parts = &looks.theme(mode).parts;
        let style = Style::of(parts);
        let styles = [
            (
                crate::fl!("settings-appearance-style-round"),
                Style::Round,
                [13.0, 8.0, 8.0],
            ),
            (
                crate::fl!("settings-appearance-style-slightly-round"),
                Style::SlightlyRound,
                [9.0, 5.0, 5.0],
            ),
            (
                crate::fl!("settings-appearance-style-square"),
                Style::Square,
                [4.0, 1.0, 1.0],
            ),
        ];
        let styles = styles.map(|(name, other, corners)| {
            let trial = Trial::Style(other);
            Choice {
                picture: kit.style_picture(corners),
                name: name.into(),
                on: style == other,
                press: Message::Set(Edit::Style(other)),
                point: Some((Message::Try(trial.clone()), Message::StopTrying(trial))),
            }
        });

        let lists = [List::Font, List::Monospace, List::Icons, List::Pointers];
        let lists = lists.into_iter().flat_map(|list| {
            let used = list.used(parts);
            let known = self.lists.of(list).iter();
            let mut known = known.filter(|(id, _)| id == used);
            let name = known.next().map_or(used, |(_, name)| name.as_str());
            let opening = Opening::List(list);
            let row = kit.unfold(
                list.name(),
                name,
                self.open.at(&opening, now),
                Message::Open(opening),
            );
            let choices = self.fold(kit, opening, now, || self.choices(kit, list, used));
            std::iter::once(row).chain(choices)
        });

        let mut end = vec![kit.quiet_row(
            crate::fl!("settings-appearance-save-as"),
            Message::Open(Opening::SaveAs),
        )];
        end.extend(self.fold(kit, Opening::SaveAs, now, || {
            self.ask(
                kit,
                Some(crate::fl!("settings-appearance-save-theme-as")),
                None,
                crate::fl!("settings-save"),
            )
        }));
        end.push(kit.elsewhere(crate::fl!("settings-export"), Message::Export));
        end.push(kit.quiet_row(crate::fl!("settings-reset-default"), Message::Reset));

        let groups = [
            (Some(crate::fl!("settings-page-wallpaper")), top),
            (
                Some(crate::fl!("settings-appearance-group-colors")),
                self.color_rows(kit, mode, now),
            ),
            (
                Some(crate::fl!("settings-appearance-group-style")),
                vec![kit.pictures(styles, 8.0)],
            ),
            (
                Some(crate::fl!("settings-appearance-group-font-icons")),
                lists.collect(),
            ),
            (None, end),
        ];
        kit.groups(groups.map(|(title, rows)| Group {
            title: title.map(Into::into),
            rows,
        }))
    }

    fn color_rows(&self, kit: Colors, mode: Mode, now: Instant) -> Vec<Element<'_, Message>> {
        let used = self.color(Part::Accent);
        let usual = self.is_usual_accent();
        let accents = ACCENTS.map(|colors| colors[usize::from(!mode.is_dark())]);
        let mut dots: Vec<Dot<Message>> = accents
            .into_iter()
            .enumerate()
            .map(|(index, color)| {
                let is_used = used.is_some_and(|used| same(used, color));
                let trial = Trial::Accent(color);
                Dot {
                    color: Some(color),
                    on: is_used || (usual && index == 0),
                    press: Message::Set(Edit::Accent(color)),
                    point: Some((Message::Try(trial.clone()), Message::StopTrying(trial))),
                }
            })
            .collect();
        let own = self.own_accent();
        let own_used = own.is_some_and(|own| used.is_some_and(|used| same(used, own)));
        let trial = own.map(Trial::Accent);
        dots.push(Dot {
            color: own,
            on: own_used,
            press: match own {
                // The first click takes it, and the next one opens the way to change it
                Some(own) if !own_used => Message::Set(Edit::Accent(own)),
                _ => Message::Open(Opening::Color(Part::Accent)),
            },
            point: trial.map(|trial| (Message::Try(trial.clone()), Message::StopTrying(trial))),
        });
        let mut rows = vec![kit.caption(Part::Accent.name()), kit.dots(dots)];
        rows.extend(self.hue(kit, Part::Accent, now));

        let sidebar = kit.sidebar_color();
        let parts = [
            (Part::Window, None, Chip::Color(kit.surface_color())),
            (
                Part::Container,
                Some(crate::fl!("settings-appearance-part-container-note").into()),
                sidebar.map_or(Chip::Auto, Chip::Color),
            ),
            (
                Part::Text,
                Some(crate::fl!("settings-appearance-part-text-note").into()),
                Chip::Color(kit.text()),
            ),
            (
                Part::Control,
                Some(crate::fl!("settings-appearance-part-control-note").into()),
                Chip::Color(kit.control_color()),
            ),
        ];
        for (part, note, chip) in parts {
            let open = Message::Open(Opening::Color(part));
            rows.push(kit.color_row(part.name(), note, chip, open));
            rows.extend(self.hue(kit, part, now));
        }
        let hint = self.color(Part::Hint);
        rows.push(kit.toggle(
            crate::fl!("settings-appearance-hint-like-accent"),
            None,
            hint.is_none(),
            Message::Set(Edit::HintLikeAccent(hint.is_some())),
        ));
        if let Some(hint) = hint {
            let open = Message::Open(Opening::Color(Part::Hint));
            rows.push(kit.color_row(Part::Hint.name(), None, Chip::Color(hint), open));
            rows.extend(self.hue(kit, Part::Hint, now));
        }
        rows
    }

    /// The line of hues for a part, while that is open
    fn hue(&self, kit: Colors, part: Part, now: Instant) -> Option<Element<'_, Message>> {
        let (usual, reset) = if part == Part::Container {
            (
                crate::fl!("settings-auto"),
                crate::fl!("settings-reset-auto"),
            )
        } else {
            (
                crate::fl!("settings-default"),
                crate::fl!("settings-reset-default"),
            )
        };
        self.fold(kit, Opening::Color(part), now, || {
            kit.hues(
                self.color(part).and_then(hue).unwrap_or(HUE),
                (&usual, &self.words),
                move |hue| Message::Set(Edit::Hue(part, hue)),
                Message::ColorWords,
                (reset, Message::Set(Edit::ResetColor(part))),
            )
        })
    }

    fn choices<'a>(&'a self, kit: Colors, list: List, used: &str) -> Element<'a, Message> {
        let all = self.lists.of(list);
        let query = self.draft.trim().to_lowercase();
        let found = all
            .iter()
            .filter(|(_, name)| name.to_lowercase().contains(&query));
        let rows: Vec<_> = found
            .map(|(id, name)| {
                let pick = Message::Set(Edit::Pick(list, id.clone()));
                kit.pick(name, id == used, pick)
            })
            .collect();
        if all.len() <= LONG_LIST {
            return column(rows).into();
        }
        let hint = crate::fl!("settings-search");
        let field = kit
            .field(&hint, &self.draft)
            .on_change(Message::Type)
            .id(NAME_FIELD);
        kit.long_list(field, rows)
    }

    /// What was changed last, and the way back
    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, Message>> {
        let offer = self.offer.as_ref()?;
        let passed = now.saturating_duration_since(offer.since).as_secs_f32();
        let left = (1.0 - passed / OFFER.as_secs_f32()).max(0.0);
        let pill = gallery::Offer {
            words: crate::fl!("settings-changed-item", name = offer.what.as_str()),
            dot: None,
            action: Some((crate::fl!("settings-undo").into(), Message::Undo)),
            close: None,
            left: Some(left),
        };
        Some(kit.offer(pill, offer.shown.at(now)))
    }
}

impl Job {
    fn run(self, looks: Option<&Looks>) -> Result<(), String> {
        match self {
            Self::Save => looks.map_or(Ok(()), Looks::save),
            Self::Read => Ok(()),
            Self::Choose(id) => themes::choose(&id),
            Self::ChooseNamed(mode, name) => themes::choose_named(mode, &name),
            Self::Rename(id, name) => themes::rename(&id, &name),
            Self::Remove(id) => themes::remove(&id),
            Self::SaveAs(mode, name) => themes::save_as(mode, &name),
            Self::Import(file, name) => themes::import(&file, &name),
            Self::Export(mode, file) => themes::export(mode, &file),
            Self::Reset(mode) => themes::reset(mode),
            Self::TakeBackReset(mode, wallpaper) => {
                wallpaper.map_or(Ok(()), |wallpaper| wallpaper.restore(mode))
            }
        }
    }
}

impl Edit {
    /// What it changes, for the way back
    fn name(&self) -> String {
        match self {
            Self::Accent(_) | Self::KnownAccent(..) => Part::Accent.name(),
            Self::Hue(part, _) | Self::ResetColor(part) => part.name(),
            Self::HintLikeAccent(_) => Part::Hint.name(),
            Self::Style(_) => crate::fl!("settings-appearance-group-style"),
            Self::Pick(list, _) => list.name(),
            Self::Density(_) => crate::fl!("settings-appearance-density"),
            Self::TextScale(_) => crate::fl!("settings-appearance-search-text-size"),
            Self::Glass(_) | Self::OwnGlass(_) => crate::fl!("settings-appearance-search-glass"),
            Self::Frost(place, _) => place.name(),
            Self::Hint(_) => crate::fl!("settings-appearance-search-hint-size"),
            Self::Gaps(_) => crate::fl!("settings-appearance-search-gaps"),
            Self::Corners(_) => crate::fl!("settings-appearance-search-corners"),
            Self::GnomeApps(_) => crate::fl!("settings-appearance-gnome-theme"),
        }
    }
}

impl Part {
    fn name(self) -> String {
        match self {
            Self::Accent => crate::fl!("settings-appearance-search-accent"),
            Self::Window => crate::fl!("settings-appearance-search-window-bg"),
            Self::Container => crate::fl!("settings-appearance-part-container"),
            Self::Text => crate::fl!("settings-appearance-part-text"),
            Self::Control => crate::fl!("settings-appearance-part-control"),
            Self::Hint => crate::fl!("settings-appearance-part-hint"),
        }
    }

    /// A colour with this hue that suits the part
    fn color(self, hue: f32, dark: bool) -> Color {
        let (strong, in_dark, in_light) = match (self, dark) {
            (Self::Accent, _) => (72.0, 66.0, 48.0),
            (Self::Window, true) => (16.0, 14.5, 0.0),
            (Self::Window, false) => (36.0, 0.0, 96.5),
            (Self::Container, true) => (18.0, 12.0, 0.0),
            (Self::Container, false) => (30.0, 0.0, 93.0),
            (Self::Text, true) => (30.0, 92.0, 0.0),
            (Self::Text, false) => (40.0, 0.0, 14.0),
            (Self::Control, _) => (20.0, 25.0, 90.0),
            (Self::Hint, _) => (70.0, 55.0, 55.0),
        };
        let light = if dark { in_dark } else { in_light };
        hsl(hue, strong / 100.0, light / 100.0)
    }
}

impl List {
    fn name(self) -> String {
        match self {
            Self::Font => crate::fl!("settings-appearance-search-font"),
            Self::Monospace => crate::fl!("settings-appearance-font-monospace"),
            Self::Icons => crate::fl!("settings-appearance-search-icons"),
            Self::Pointers => crate::fl!("settings-appearance-search-cursor"),
        }
    }

    /// The one that a theme uses
    fn used(self, parts: &ThemeBuilder) -> &str {
        match self {
            Self::Font => &parts.font.family,
            Self::Monospace => &parts.mono_font.family,
            Self::Icons => &parts.icon_theme,
            Self::Pointers => parts.cursor_theme.as_deref().unwrap_or_default(),
        }
    }
}

impl Lists {
    fn read() -> Self {
        let (fonts, monospace) = themes::fonts();
        let same_name = |name: String| (name.clone(), name);
        let mut pointers = themes::icon_themes(IconKind::Pointers);
        pointers.retain(|(id, _)| id != "default");
        pointers.insert(0, (String::new(), crate::fl!("settings-default")));
        Self {
            fonts: fonts.into_iter().map(same_name).collect(),
            monospace: monospace.into_iter().map(same_name).collect(),
            icons: themes::icon_themes(IconKind::Icons),
            pointers,
        }
    }

    fn of(&self, list: List) -> &[(String, String)] {
        match list {
            List::Font => &self.fonts,
            List::Monospace => &self.monospace,
            List::Icons => &self.icons,
            List::Pointers => &self.pointers,
        }
    }
}

impl Frosted {
    fn name(self) -> String {
        match self {
            Self::Panels => crate::fl!("settings-appearance-frost-panels"),
            Self::Applets => crate::fl!("settings-appearance-frost-applets"),
            Self::System => crate::fl!("settings-appearance-frost-system"),
            Self::Windows => crate::fl!("settings-appearance-frost-windows"),
        }
    }

    fn part(self, parts: &mut ThemeBuilder) -> &mut bool {
        match self {
            Self::Panels => &mut parts.frosted_panel,
            Self::Applets => &mut parts.frosted_applets,
            Self::System => &mut parts.frosted_system_interface,
            Self::Windows => &mut parts.frosted_windows,
        }
    }
}

/// The accent colour that is closest to a hue, if one is close at all. The grey one has none.
fn nearest_accent(near: f32, mode: usize) -> Option<usize> {
    const FURTHEST: f32 = 35.0;
    let colors = &ACCENTS[..ACCENTS.len() - 1];
    let distances = colors.iter().enumerate().filter_map(|(index, colors)| {
        let apart = (hue(colors[mode])? - near).rem_euclid(360.0);
        Some((index, apart.min(360.0 - apart)))
    });
    distances
        .filter(|(_, apart)| *apart < FURTHEST)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(index, _)| index)
}

/// Bluecosm's accent colour
fn own_blue(mode: Mode) -> Color {
    ACCENTS[0][usize::from(!mode.is_dark())]
}

/// COSMIC's own themes have a name for files only.
fn shown_name(name: &str) -> std::borrow::Cow<'_, str> {
    match name {
        "cosmic-dark" => crate::fl!("settings-appearance-default-dark").into(),
        "cosmic-light" => crate::fl!("settings-appearance-default-light").into(),
        name => name.into(),
    }
}

/// "#5B92F0"
pub fn color_words(color: Color) -> String {
    let [red, green, blue, _] = color.into_rgba8();
    format!("#{red:02X}{green:02X}{blue:02X}")
}

/// The colour that someone typed, with or without the sign in front. None until it is whole.
pub fn read_color(words: &str) -> Option<Color> {
    let digits = words.trim().trim_start_matches('#');
    if digits.len() != 6 || !digits.bytes().all(|digit| digit.is_ascii_hexdigit()) {
        return None;
    }
    let number = u32::from_str_radix(digits, 16).ok()?;
    let [_, red, green, blue] = number.to_be_bytes();
    Some(Color::from_rgb8(red, green, blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_colours() {
        let blue = Color::from_rgb8(0x5b, 0x92, 0xf0);
        assert_eq!(color_words(blue), "#5B92F0");
        assert_eq!(read_color("#5b92f0"), Some(blue));
        assert_eq!(read_color("5B92F0 "), Some(blue));
        assert_eq!(read_color("#5b92"), None);
        assert_eq!(read_color("+5b92f"), None);
        assert_eq!(read_color("grün"), None);
    }

    #[test]
    fn finds_the_accent_for_a_picture() {
        const ACCENT_KEYS: [&str; 9] = [
            "settings-appearance-accent-blue",
            "settings-appearance-accent-indigo",
            "settings-appearance-accent-purple",
            "settings-appearance-accent-pink",
            "settings-appearance-accent-red",
            "settings-appearance-accent-orange",
            "settings-appearance-accent-yellow",
            "settings-appearance-accent-green",
            "settings-appearance-accent-warm-grey",
        ];
        for (hue, name) in [
            (215.0, "blue"),
            (355.0, "red"),
            (2.0, "red"),
            (110.0, "green"),
        ] {
            for mode in [0, 1] {
                let found = nearest_accent(hue, mode).map(|index| ACCENT_KEYS[index]);
                let expected = match name {
                    "blue" => "settings-appearance-accent-blue",
                    "red" => "settings-appearance-accent-red",
                    "green" => "settings-appearance-accent-green",
                    _ => unreachable!(),
                };
                assert_eq!(found, Some(expected), "{hue} {mode}");
            }
        }
        assert_eq!(nearest_accent(168.0, 0), None);
    }

    #[test]
    fn a_hue_stays_the_same_in_every_part() {
        let parts = [Part::Accent, Part::Window, Part::Text, Part::Control];
        for part in parts {
            for dark in [true, false] {
                let found = hue(part.color(200.0, dark)).unwrap();
                assert!((found - 200.0).abs() < 1.0, "{part:?} {dark} {found}");
            }
        }
    }
}
