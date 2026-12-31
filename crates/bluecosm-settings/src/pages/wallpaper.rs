//! The page for wallpapers: what the displays show, and everything to choose from.

use std::{
    borrow::Cow,
    cell::Cell,
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use bluecosm_core::desktop::files;
use bluecosm_core::hardware::wallpapers::{
    self, ALL, COLORS, Config, Display, Entry, Own, ScalingMode, Showing, Source, Wallpapers,
    entry, entry_mut,
};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::pictures::{self, Half, Picture};
use bluecosm_ui::themes::Mode;
use bluecosm_ui::widgets::dots::hsl;
use bluecosm_ui::widgets::gallery::{self, Kind};
use bluecosm_ui::widgets::page::Group;
use bluecosm_ui::widgets::reveal::{place, stay};
use bluecosm_ui::widgets::screen::{Flight, Layer, Paint, Screen, Tile};
use futures::StreamExt as _;
use iced::{
    Color, Element, Rectangle, Subscription, Task,
    widget::{column, image::Handle, stack},
};

use crate::{
    Page, SearchItem,
    appearance::{color_words, read_color},
};

const PICTURE_EXTS: &[&str] = &[
    "*.jpg", "*.jpeg", "*.png", "*.webp", "*.jxl", "*.JPG", "*.JPEG", "*.PNG",
];
/// How long a slideshow can show each picture, in seconds
const PACES: [u64; 6] = [300, 600, 900, 1800, 3600, 7200];
/// How long the pills at the bottom stay
const UNDO: Duration = Duration::from_secs(6);
const ACCENT: Duration = Duration::from_secs(8);
/// The question about the accent colour waits until the picture has landed
const LANDS: Duration = Duration::from_millis(450);
/// The service needs a moment to read its settings
const SETTLES: Duration = Duration::from_millis(500);
/// How many pictures to open at the same time
const AT_ONCE: usize = 3;
/// How many large pictures to keep
const MOST_LARGE: usize = 24;
/// The hue of a new colour
const HUE: f32 = 215.0;

/// The settings here, for the search
pub const SETTINGS: [SearchItem; 5] = [
    SearchItem {
        page: Page::Wallpaper,
        en_name: "Same wallpaper on all displays",
        localized: || crate::fl!("settings-wallpaper-search-same"),
    },
    SearchItem {
        page: Page::Wallpaper,
        en_name: "Wallpaper fit",
        localized: || crate::fl!("settings-wallpaper-search-fit"),
    },
    SearchItem {
        page: Page::Wallpaper,
        en_name: "Slideshow",
        localized: || crate::fl!("settings-wallpaper-search-slideshow"),
    },
    SearchItem {
        page: Page::Wallpaper,
        en_name: "A second picture for dark mode",
        localized: || crate::fl!("settings-wallpaper-search-pair"),
    },
    SearchItem {
        page: Page::Wallpaper,
        en_name: "Add wallpaper",
        localized: || crate::fl!("settings-wallpaper-search-add"),
    },
];

#[derive(Debug, Clone)]
pub enum Message {
    /// Takes a wallpaper, whose picture is here on the page
    Pick(Source, Rectangle),
    /// The same once it is known how far down the wallpapers are
    Take(Source, f32),
    /// Shows one on the display while the pointer is on it
    Try(Source),
    StopTrying(Source),
    Display(usize),
    Same(bool),
    Fits(bool),
    Slideshow(bool),
    Pace(u64),
    NextNow,
    Pair(bool),
    Side(Mode),
    Show(Shelf),
    Open(Opening),
    Close,
    AskForPictures,
    Pictures(Result<Vec<PathBuf>, String>),
    AskForFolder,
    Folder(Result<Option<PathBuf>, String>),
    Hue(u32),
    ColorWords(String),
    AddColor,
    Remove(Source),
    Undo,
    /// Takes the accent colour that goes with a picture. The page for the look does that.
    UseAccent(usize, bool),
    NoThanks,
    Small(PathBuf, Option<Picture>),
    Large(PathBuf, Option<Handle>),
    Found(PathBuf, Vec<PathBuf>),
    Displays(Vec<Display>),
    Done(Box<Done>),
    /// The service may show something else by now
    Look,
}

/// What there is to choose from
#[derive(Debug, Clone, PartialEq)]
pub enum Shelf {
    /// Those that come with the system, and your own
    Wallpapers,
    Colors,
    Folder(PathBuf),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Opening {
    Fit,
    Color,
}

/// How work on the files went, with what it has read
#[derive(Debug, Clone)]
pub struct Done {
    result: Result<(), String>,
    all: Option<Wallpapers>,
    showing: Showing,
    mode: Mode,
    seen: Seen,
    /// The number of changes when it started
    changes: u64,
}

type Seen = [Option<SystemTime>; 5];

/// A small picture, and when it came
struct Small {
    picture: Picture,
    since: Instant,
}

/// What a display shows on the page
#[derive(Debug, Clone, PartialEq)]
struct Look {
    day: Source,
    /// On the other half, if dark mode has its own
    night: Option<Source>,
    fits: bool,
}

/// The same on its way from what was there before
struct Face {
    look: Look,
    before: Look,
    fade: Motion,
    fits: Motion,
}

/// The half of a display for dark mode, ready to show
struct Night {
    source: Source,
    shape: f32,
    fits: bool,
    picture: Handle,
}

/// A picture on its way to the display
struct Flying {
    paint: Paint,
    from: Rectangle,
    motion: Motion,
}

/// The pill at the bottom
struct Notice {
    about: About,
    since: Instant,
    shown: Motion,
}

enum About {
    /// Something of your own is gone, and this is how it was
    Removed(String, Own),
    Accent {
        index: usize,
        name: String,
        color: Color,
        /// Whether the picture is for dark and light mode
        both: bool,
    },
}

impl About {
    fn time(&self) -> Duration {
        match self {
            Self::Removed(..) => UNDO,
            Self::Accent { .. } => ACCENT,
        }
    }
}

pub struct State {
    /// None if the files can't be read
    all: Option<Wallpapers>,
    /// What is in the files
    saved: Option<Wallpapers>,
    showing: Showing,
    displays: Vec<Display>,
    /// The one to choose for
    display: usize,
    /// The mode that the desktop is in
    mode: Mode,
    /// Whether dark mode has a wallpaper of its own, and the mode to choose for
    pair: bool,
    side: Mode,
    /// The one for dark mode, in case it gets one again
    second: Option<Config>,
    shelf: Shelf,
    /// The pictures in the folder that is open
    found: Vec<PathBuf>,
    /// None for files that turned out not to be pictures
    small: HashMap<PathBuf, Option<Small>>,
    large: HashMap<PathBuf, Option<Handle>>,
    loading: HashSet<PathBuf>,
    nights: Vec<Night>,
    faces: HashMap<String, Face>,
    trial: Option<Source>,
    flying: Option<Flying>,
    place: Cell<Rectangle>,
    /// A picture that was just taken: its hue, and whether it is for both modes
    pub picked: Option<(f32, bool)>,
    open: Shown<Opening>,
    hue: f32,
    words: String,
    notice: Option<Notice>,
    problem: Option<String>,
    is_shown: bool,
    working: bool,
    /// What is still to do: write the settings, say where a slideshow is, read everything
    save: bool,
    jump: bool,
    read: bool,
    changes: u64,
    seen: Seen,
    formats: Formats,
}

impl State {
    pub fn new() -> Self {
        Self {
            all: None,
            saved: None,
            showing: Showing::default(),
            displays: Vec::new(),
            display: 0,
            mode: Mode::Dark,
            pair: false,
            side: Mode::Dark,
            second: None,
            shelf: Shelf::Wallpapers,
            found: Vec::new(),
            small: HashMap::new(),
            large: HashMap::new(),
            loading: HashSet::new(),
            nights: Vec::new(),
            faces: HashMap::new(),
            trial: None,
            flying: None,
            place: Cell::new(Rectangle::default()),
            picked: None,
            open: Shown::new(260),
            hue: HUE,
            words: String::new(),
            notice: None,
            problem: None,
            is_shown: false,
            working: false,
            save: false,
            jump: false,
            read: false,
            changes: 0,
            seen: Seen::default(),
            formats: Formats::of_env(),
        }
    }

    /// Goes to a page. The one for a theme shows the wallpaper as well.
    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let theme = match page {
            Page::DarkTheme => Some(Mode::Dark),
            Page::LightTheme => Some(Mode::Light),
            _ => None,
        };
        let came_from = self.side;
        let was_theme = std::mem::replace(&mut self.is_shown, page == Page::Wallpaper);
        self.reset(now);
        self.trial = None;
        self.flying = None;
        if page != Page::Wallpaper && theme.is_none() {
            // Many pictures take a lot of memory
            self.small.clear();
            self.large.clear();
            self.nights.clear();
            self.faces.clear();
            self.side = self.mode;
            return Task::none();
        }
        if !self.save && !self.working {
            self.all = Wallpapers::read()
                .inspect_err(|why| eprintln!("The wallpapers can't be read: {why}"))
                .ok();
            self.saved.clone_from(&self.all);
            self.showing = Showing::read();
            self.mode = mode_in_use();
            self.seen = wallpapers::changed();
        }
        if let Some(theme) = theme {
            self.side = theme;
            let picture = self.visible(theme, ALL).and_then(path_of);
            return self.load_small(picture.into_iter().collect());
        }
        // From the page of a theme, this is about that one
        self.side = if was_theme { self.mode } else { came_from };
        self.problem = None;
        self.pair = false;
        let displays = Task::perform(wallpapers::displays(), Message::Displays);
        let Some(all) = &self.all else {
            return displays;
        };
        self.pair = all.is_pair(&self.displays);
        let is_color = matches!(self.chosen(), Some(Source::Color(_)));
        self.shelf = match &all.own.folder {
            _ if is_color => Shelf::Colors,
            Some(folder) => Shelf::Folder(folder.clone()),
            None => Shelf::Wallpapers,
        };
        Task::batch([displays, self.look_around(), self.show(now)])
    }

    /// Closes what is open.
    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
    }

    /// Looks whether another program has changed anything, such as a slideshow going on.
    pub fn refresh(&mut self) -> Task<Message> {
        if !self.is_shown || self.working || self.save || wallpapers::changed() == self.seen {
            return Task::none();
        }
        self.read = true;
        self.work()
    }

    #[expect(
        clippy::disallowed_methods,
        reason = "only while this page shows a slideshow"
    )]
    pub fn subscription(&self) -> Subscription<Message> {
        if self.is_shown && self.slideshow().is_some() {
            iced::time::every(Duration::from_secs(1)).map(|_| Message::Look)
        } else {
            Subscription::none()
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let mut faces = self.faces.values();
        let mut small = self.small.values().flatten();
        self.open.is_moving(now)
            || self.notice.is_some()
            || self.flying.is_some()
            || faces.any(|face| face.fade.is_moving(now) || face.fits.is_moving(now))
            || small.any(|small| small.shown(now) < 1.0)
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.is_moving(now)
    }

    /// Something moves on.
    pub fn frame(&mut self, now: Instant) {
        if let Some(notice) = &mut self.notice {
            let passed = now.saturating_duration_since(notice.since);
            let ends = passed >= notice.about.time();
            notice.shown.go(if ends { 0.0 } else { 1.0 }, now);
            if ends && !notice.shown.is_moving(now) {
                self.notice = None;
            }
        }
        let flies = |flying: &mut Flying| flying.motion.is_moving(now);
        self.flying = self.flying.take_if(flies);
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        let task = self.apply(message, now);
        Task::batch([task, self.show(now)])
    }

    fn apply(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Pick(source, from) => {
                self.flying = Some(Flying {
                    paint: self.paint(&source),
                    from,
                    motion: {
                        let mut motion = Motion::new(0.0, 620);
                        motion.restart(0.0, 1.0, now);
                        motion
                    },
                });
                return place().map(move |place| Message::Take(source.clone(), place));
            }
            // A colour has fewer settings than a picture, and those above make the page shorter
            Message::Take(source, place) => return Task::batch([stay(place), self.pick(source)]),
            Message::Try(source) => self.trial = Some(source),
            Message::StopTrying(source) => {
                self.trial = self.trial.take().filter(|trial| *trial != source);
            }
            Message::Display(index) => self.display = index,
            Message::Same(same) => return self.set_same(same),
            Message::Fits(fits) => {
                self.reset(now);
                return self.change(true, |entry| {
                    entry.scaling_mode = if fits {
                        ScalingMode::Fit([0.0; 3])
                    } else {
                        ScalingMode::Zoom
                    };
                });
            }
            Message::Slideshow(on) => return self.set_slideshow(on),
            Message::Pace(pace) => {
                if let Some(all) = &mut self.all {
                    all.own.pace = pace;
                }
                return self.change(true, |entry| entry.rotation_frequency = pace);
            }
            Message::NextNow => {
                if let Some(folder) = self.slideshow() {
                    let now = self.showing.on(self.id()).and_then(path_of);
                    if let Some(next) = wallpapers::next(&folder, now.as_deref()) {
                        return self.start(folder, &next);
                    }
                }
            }
            Message::Pair(on) => return self.set_pair(on),
            Message::Side(side) => self.side = side,
            Message::Show(shelf) => return self.open_shelf(shelf, now),
            Message::Open(opening) => {
                let is_open = self.open.current() == Some(&opening);
                self.open.show((!is_open).then_some(opening), now);
                if opening == Opening::Color {
                    self.words = color_words(self.new_color());
                }
            }
            Message::Close => self.reset(now),
            Message::AskForPictures => {
                let title = crate::fl!("settings-wallpaper-choose-image");
                let kind = crate::fl!("settings-wallpaper-file-kind");
                let ask = async move { files::open_several(&title, (&kind, PICTURE_EXTS)).await };
                return Task::perform(ask, |files| {
                    Message::Pictures(files.map_err(|why| why.to_string()))
                });
            }
            Message::Pictures(Ok(files)) => return self.add_pictures(files),
            Message::AskForFolder => {
                let title = crate::fl!("settings-wallpaper-choose-folder");
                let ask = async move { files::open_folder(&title).await };
                return Task::perform(ask, |folder| {
                    Message::Folder(folder.map_err(|why| why.to_string()))
                });
            }
            Message::Folder(Ok(Some(folder))) => {
                if let Some(all) = &mut self.all {
                    all.own.open(folder.clone());
                }
                return self.open_shelf(Shelf::Folder(folder), now);
            }
            Message::Folder(Ok(None)) => {}
            Message::Pictures(Err(why)) | Message::Folder(Err(why)) => self.problem = Some(why),
            Message::Hue(hue) => {
                self.hue = hue as f32;
                self.words = color_words(self.new_color());
            }
            Message::ColorWords(words) => {
                if let Some(hue) = read_color(&words).and_then(bluecosm_ui::widgets::dots::hue) {
                    self.hue = hue;
                }
                self.words = words;
            }
            Message::AddColor => {
                let Some(Color { r, g, b, .. }) = read_color(&self.words) else {
                    return Task::none();
                };
                let color = wallpapers::Paint::Single([r, g, b]);
                if let Some(all) = &mut self.all
                    && !all.own.colors.contains(&color)
                {
                    all.own.colors.insert(0, color.clone());
                }
                self.reset(now);
                return self.pick(Source::Color(color));
            }
            Message::Remove(source) => return self.remove(&source, now),
            Message::Undo => {
                if let Some(Notice {
                    about: About::Removed(_, before),
                    ..
                }) = &self.notice
                    && let Some(all) = &mut self.all
                {
                    all.own.pictures.clone_from(&before.pictures);
                    all.own.colors.clone_from(&before.colors);
                    self.end_notice(now);
                    let known = self.all.iter().flat_map(|all| all.own.pictures.clone());
                    let load = self.load_small(known.collect());
                    return Task::batch([load, self.keep()]);
                }
            }
            Message::UseAccent(..) | Message::NoThanks => self.end_notice(now),
            Message::Small(path, picture) => {
                let small = picture.map(|picture| Small {
                    picture,
                    since: now,
                });
                self.small.insert(path, small);
            }
            Message::Large(path, picture) => {
                self.loading.remove(&path);
                self.large.insert(path, picture);
            }
            Message::Found(folder, found) => {
                if self.folder() == Some(folder) {
                    self.found.clone_from(&found);
                    return self.load_small(found);
                }
            }
            Message::Displays(displays) => {
                self.displays = displays;
                let built_in = self.displays.iter().position(|display| display.is_built_in);
                if self.display == 0 || self.display >= self.displays.len() {
                    self.display = built_in.unwrap_or(0);
                }
                let all = self.all.as_ref();
                self.pair |= all.is_some_and(|all| all.is_pair(&self.displays));
            }
            Message::Done(done) => return self.finish(*done),
            Message::Look => {
                if !self.working && !self.save {
                    self.showing = Showing::read();
                }
            }
        }
        Task::none()
    }

    // What is chosen

    /// The name of the display to choose for, or the one for all
    fn id(&self) -> &str {
        let same = self.all.as_ref().is_none_or(|all| self.is_same(all));
        let display = self.displays.get(self.display).filter(|_| !same);
        display.map_or(ALL, |display| &display.id)
    }

    fn is_same(&self, all: &Wallpapers) -> bool {
        all.of(self.target()).same_on_all
    }

    /// The mode that a choice counts for. Without a pair it counts for both.
    fn target(&self) -> Mode {
        if self.pair { self.side } else { self.mode }
    }

    fn entry(&self) -> Option<&Entry> {
        let all = self.all.as_ref()?;
        Some(entry(all.of(self.target()), self.id()))
    }

    /// What a display shows in a mode. In a slideshow that is the picture it is at.
    fn visible(&self, mode: Mode, display: &str) -> Option<&Source> {
        let source = &entry(self.all.as_ref()?.of(mode), display).source;
        if folder_of(source).is_none() {
            return Some(source);
        }
        let shown = self.showing.on(display);
        shown.filter(|shown| mode == self.mode && matches!(shown, Source::Path(_)))
    }

    /// The wallpaper that is chosen now
    fn chosen(&self) -> Option<&Source> {
        self.visible(self.target(), self.id())
    }

    /// The folder of the slideshow that runs on the display, if one does
    fn slideshow(&self) -> Option<PathBuf> {
        let source = &self.entry()?.source;
        let runs = self.target() == self.mode;
        folder_of(source).filter(|_| runs).map(Path::to_owned)
    }

    /// The folder that the pictures to choose from are in
    fn folder(&self) -> Option<PathBuf> {
        match &self.shelf {
            Shelf::Wallpapers => Some(wallpapers::system_folder()),
            Shelf::Folder(folder) => Some(folder.clone()),
            Shelf::Colors => None,
        }
    }

    // Changes

    /// Changes the wallpaper of the display, or how it is there. Each mode has its own settings,
    /// but only the picture may differ.
    fn change(&mut self, always_both: bool, change: impl Fn(&mut Entry)) -> Task<Message> {
        let display = self.id().to_owned();
        let target = self.target();
        let Some(all) = &mut self.all else {
            return Task::none();
        };
        for mode in Mode::ALL {
            if always_both || !self.pair || mode == target {
                change(entry_mut(all.of_mut(mode), &display));
            }
        }
        self.keep()
    }

    /// Writes the settings as they are now.
    fn keep(&mut self) -> Task<Message> {
        self.changes += 1;
        self.save = true;
        self.work()
    }

    fn pick(&mut self, source: Source) -> Task<Message> {
        self.trial = None;
        self.notice = None;
        self.picked = path_of(&source).and_then(|path| {
            let small = self.small.get(&path)?.as_ref()?;
            let is_for_now = !self.pair || self.side == self.mode;
            small
                .picture
                .hue
                .filter(|_| is_for_now)
                .zip(Some(!self.pair))
        });
        // A slideshow goes on from there, if it is one of its pictures
        if self.slideshow().is_some()
            && let Source::Path(picture) = &source
            && let Some(folder) = self.folder().filter(|folder| picture.starts_with(folder))
        {
            return self.start(folder, picture);
        }
        self.change(false, |entry| entry.source.clone_from(&source))
    }

    /// Lets a slideshow go on from a picture.
    fn start(&mut self, folder: PathBuf, picture: &Path) -> Task<Message> {
        let display = self.id().to_owned();
        self.showing.go_to(&display, picture);
        self.jump = true;
        let folder = Source::Path(folder);
        self.change(false, |entry| {
            entry.source.clone_from(&folder);
            wallpapers::nudge(entry);
        })
    }

    fn set_slideshow(&mut self, on: bool) -> Task<Message> {
        let Some(all) = &self.all else {
            return Task::none();
        };
        let pace = all.own.pace;
        let shown = self.chosen().cloned();
        if on {
            let folder = self.folder().unwrap_or_else(|| all.own.folder());
            let source = Source::Path(folder);
            return self.change(false, |entry| {
                entry.source.clone_from(&source);
                entry.rotation_frequency = pace;
            });
        }
        // It stays at the picture that it is at
        let first = || self.found.first().cloned().map(Source::Path);
        let Some(source) = shown.or_else(first) else {
            return Task::none();
        };
        self.change(false, |entry| entry.source.clone_from(&source))
    }

    fn set_same(&mut self, same: bool) -> Task<Message> {
        let Some(all) = &mut self.all else {
            return Task::none();
        };
        let display = self.displays.get(self.display);
        for mode in Mode::ALL {
            let config = all.of_mut(mode);
            let Some(display) = display else {
                config.same_on_all = same;
                continue;
            };
            if same {
                let chosen = entry(config, &display.id).clone();
                config.default_background = Entry {
                    output: ALL.to_owned(),
                    ..chosen
                };
                config.same_on_all = true;
            } else {
                let shared = config.default_background.clone();
                config.same_on_all = false;
                // The others may have had their own before
                *entry_mut(config, &display.id) = Entry {
                    output: display.id.clone(),
                    ..shared
                };
                for other in &self.displays {
                    entry_mut(config, &other.id);
                }
            }
        }
        self.keep()
    }

    /// Gives dark mode a wallpaper of its own, or takes it away again.
    fn set_pair(&mut self, on: bool) -> Task<Message> {
        self.pair = on;
        let Some(all) = &mut self.all else {
            return Task::none();
        };
        if !on {
            self.side = self.mode;
            self.second = Some(std::mem::replace(&mut all.dark, all.light.clone()));
            return self.keep();
        }
        self.side = Mode::Dark;
        if let Some(second) = self.second.take() {
            all.dark = second;
            all.dark.same_on_all = all.light.same_on_all;
            return self.keep();
        }
        // Some pictures come in two versions
        for mode in Mode::ALL {
            let config = all.of_mut(mode);
            let others = config.backgrounds.iter_mut();
            for entry in others.chain([&mut config.default_background]) {
                if let Source::Path(picture) = &mut entry.source
                    && let Some(partner) = wallpapers::partner(picture, mode)
                {
                    *picture = partner;
                }
            }
        }
        self.keep()
    }

    fn add_pictures(&mut self, mut files: Vec<PathBuf>) -> Task<Message> {
        files.retain(|file| pictures::is_picture(file));
        let Some(all) = &mut self.all else {
            return Task::none();
        };
        for file in &files {
            if !all.own.pictures.contains(file) {
                all.own.pictures.push(file.clone());
            }
        }
        let load = self.load_small(files.clone());
        // Only one can be the wallpaper
        let keep = match <[PathBuf; 1]>::try_from(files) {
            Ok([only]) => self.pick(Source::Path(only)),
            Err(_) => self.keep(),
        };
        Task::batch([load, keep])
    }

    fn remove(&mut self, source: &Source, now: Instant) -> Task<Message> {
        let Some(all) = &mut self.all else {
            return Task::none();
        };
        self.trial = None;
        let before = all.own.clone();
        let words = match source {
            Source::Path(path) => {
                all.own.pictures.retain(|picture| picture != path);
                crate::fl!("settings-wallpaper-picture-removed")
            }
            Source::Color(gone) => {
                all.own.colors.retain(|color| color != gone);
                crate::fl!("settings-wallpaper-color-removed")
            }
        };
        self.notice = Some(Notice::new(About::Removed(words, before), now));
        self.keep()
    }

    fn open_shelf(&mut self, shelf: Shelf, now: Instant) -> Task<Message> {
        self.reset(now);
        self.trial = None;
        self.shelf = shelf;
        let Some(all) = &mut self.all else {
            return Task::none();
        };
        match &self.shelf {
            Shelf::Wallpapers => all.own.folder = None,
            Shelf::Folder(folder) => all.own.folder = Some(folder.clone()),
            Shelf::Colors => return Task::none(),
        }
        self.found.clear();
        Task::batch([self.look_around(), self.keep()])
    }

    /// Asks whether to take an accent colour that goes with a picture.
    pub fn offer_accent(
        &mut self,
        (index, name, color): (usize, String, Color),
        both: bool,
        now: Instant,
    ) {
        let about = About::Accent {
            index,
            name,
            color,
            both,
        };
        self.notice = Some(Notice::new(about, now + LANDS));
    }

    fn end_notice(&mut self, now: Instant) {
        if let Some(notice) = &mut self.notice {
            // It fades out from here
            let time = notice.about.time();
            notice.since = now.checked_sub(time).unwrap_or(now);
            notice.shown.go(0.0, now);
        }
    }

    fn new_color(&self) -> Color {
        hsl(self.hue, 0.55, 0.45)
    }

    // Work on the files

    fn work(&mut self) -> Task<Message> {
        if self.working || !(self.save || self.read) {
            return Task::none();
        }
        self.working = true;
        let save = std::mem::take(&mut self.save);
        let jump = std::mem::take(&mut self.jump);
        if !save {
            self.read = false;
        }
        let new = self.all.clone().zip(self.saved.clone()).filter(|_| save);
        if save {
            self.saved.clone_from(&self.all);
        }
        let showing = self.showing.clone();
        let changes = self.changes;
        let work = tokio::task::spawn_blocking(move || {
            let mut result = Ok(());
            if jump {
                result = showing.save();
            }
            if let Some((new, old)) = &new {
                result = result.and(new.save(old));
            }
            let all = match new {
                Some(_) => None,
                None => Wallpapers::read()
                    .inspect_err(|why| eprintln!("The wallpapers can't be read: {why}"))
                    .ok(),
            };
            Done {
                result,
                all,
                showing: Showing::read(),
                mode: mode_in_use(),
                seen: wallpapers::changed(),
                changes,
            }
        });
        Task::perform(work, |done| {
            Message::Done(Box::new(done.unwrap_or_else(|why| Done {
                result: Err(why.to_string()),
                all: None,
                showing: Showing::default(),
                mode: Mode::Dark,
                seen: Seen::default(),
                changes: 0,
            })))
        })
    }

    fn finish(&mut self, done: Done) -> Task<Message> {
        self.working = false;
        self.seen = done.seen;
        if let Err(why) = done.result {
            self.problem = Some(why);
        }
        // What was read before the last change would take it away again
        if done.changes == self.changes {
            self.showing = done.showing;
            self.mode = done.mode;
            if let Some(all) = done.all {
                self.pair |= all.is_pair(&self.displays);
                self.saved = Some(all.clone());
                self.all = Some(all);
            }
        }
        let later = Task::perform(tokio::time::sleep(SETTLES), |()| Message::Look);
        Task::batch([self.work(), later])
    }

    // Pictures

    /// Finds the pictures on the shelf.
    fn look_around(&self) -> Task<Message> {
        let Some(folder) = self.folder() else {
            return Task::none();
        };
        let find = tokio::task::spawn_blocking(move || {
            let found = pictures::find(&folder);
            (folder, found)
        });
        Task::perform(find, |found| {
            let (folder, found) = found.unwrap_or_default();
            Message::Found(folder, found)
        })
    }

    fn load_small(&self, mut paths: Vec<PathBuf>) -> Task<Message> {
        paths.retain(|path| !self.small.contains_key(path));
        let open = |path: PathBuf| async move {
            let shown = path.clone();
            let small = tokio::task::spawn_blocking(move || pictures::small(&path));
            (shown, small.await.ok().flatten())
        };
        let pictures = futures::stream::iter(paths).map(open).buffered(AT_ONCE);
        Task::run(pictures, |(path, picture)| Message::Small(path, picture))
    }

    /// What there is of a wallpaper to show
    fn paint(&self, source: &Source) -> Paint {
        let picture = match source {
            Source::Color(color) => return Paint::Fill(pictures::background(color)),
            Source::Path(path) => path,
        };
        let large = self.large.get(picture).and_then(Option::as_ref);
        let small = || Some(&self.small.get(picture)?.as_ref()?.picture.small);
        let found = large.or_else(small).cloned();
        found.map_or(Paint::Nothing, Paint::Picture)
    }

    /// Whether a picture can't be opened. A display stays black then.
    fn is_broken(&self, source: &Source) -> bool {
        path_of(source).is_some_and(|path| matches!(self.large.get(&path), Some(None)))
    }

    fn small_layer(&self, source: Option<&Source>, now: Instant) -> Layer {
        let Some(source) = source else {
            return Layer {
                paint: Paint::Nothing,
                shown: 0.0,
            };
        };
        let small = path_of(source).and_then(|path| self.small.get(&path)?.as_ref());
        Layer {
            paint: match small {
                Some(small) => Paint::Picture(small.picture.small.clone()),
                None => self.paint(source),
            },
            shown: match (source, small) {
                (Source::Color(_), _) => 1.0,
                (_, small) => small.map_or(0.0, |small| small.shown(now)),
            },
        }
    }

    /// The displays on the page, with their names and shapes
    fn screens(&self) -> Vec<(&str, Cow<'_, str>, f32)> {
        let same = self.all.as_ref().is_none_or(|all| self.is_same(all));
        if same || self.displays.is_empty() {
            let shape = self.displays.get(self.display);
            let shape = shape.map_or(16.0 / 9.0, |display| display.shape);
            return vec![(ALL, crate::fl!("settings-all-displays").into(), shape)];
        }
        let displays = self.displays.iter();
        displays
            .map(|display| (&*display.id, Cow::Borrowed(&*display.name), display.shape))
            .collect()
    }

    /// How a display is to look, with what is being tried
    fn look_of(&self, display: &str) -> Option<Look> {
        let trial = |mode| {
            let is_here = display == self.id() && (!self.pair || mode == self.side);
            self.trial.as_ref().filter(|_| is_here)
        };
        let source = |mode| trial(mode).or_else(|| self.visible(mode, display)).cloned();
        let config = self.all.as_ref()?.of(self.target());
        let fits = matches!(entry(config, display).scaling_mode, ScalingMode::Fit(_));
        Some(if self.pair {
            Look {
                day: source(Mode::Light).or_else(|| source(Mode::Dark))?,
                night: source(Mode::Dark),
                fits,
            }
        } else {
            Look {
                day: source(self.mode)?,
                night: None,
                fits,
            }
        })
    }

    /// Lets the displays on the page show what is chosen, once the pictures for it are there.
    fn show(&mut self, now: Instant) -> Task<Message> {
        if !self.is_shown {
            return Task::none();
        }
        let screens = self.screens().into_iter();
        let screens: Vec<(String, f32)> = screens
            .map(|(id, _, shape)| (id.to_owned(), shape))
            .collect();
        let mut wanted = Vec::new();
        for (id, shape) in screens {
            let Some(look) = self.look_of(&id) else {
                continue;
            };
            wanted.extend(path_of(&look.day));
            wanted.extend(look.night.as_ref().and_then(path_of));
            let night = look.night.as_ref();
            let is_ready = (self.is_broken(&look.day)
                || !matches!(self.paint(&look.day), Paint::Nothing))
                && night.is_none_or(|night| self.make_night(night, shape, look.fits));
            let Some(face) = self.faces.get_mut(&id) else {
                let fits = Motion::new(f32::from(u8::from(look.fits)), 250);
                let mut fade = Motion::new(1.0, 200);
                fade.restart(0.0, 1.0, now);
                if is_ready {
                    let before = look.clone();
                    self.faces.insert(
                        id,
                        Face {
                            look,
                            before,
                            fade,
                            fits,
                        },
                    );
                }
                continue;
            };
            if is_ready && face.look != look {
                face.fits.go(f32::from(u8::from(look.fits)), now);
                let zooms = face.look.day == look.day && face.look.night == look.night;
                face.before = std::mem::replace(&mut face.look, look);
                if !zooms || face.look.night.is_some() {
                    face.fade.restart(0.0, 1.0, now);
                }
            }
        }
        self.load_large(wanted)
    }

    fn load_large(&mut self, mut wanted: Vec<PathBuf>) -> Task<Message> {
        if self.large.len() > MOST_LARGE {
            let shown: HashSet<PathBuf> = self
                .faces
                .values()
                .flat_map(|face| [&face.look, &face.before])
                .flat_map(|look| [Some(&look.day), look.night.as_ref()])
                .filter_map(|source| path_of(source?))
                .collect();
            self.large
                .retain(|path, _| shown.contains(path) || wanted.contains(path));
        }
        wanted.retain(|path| !self.large.contains_key(path) && self.loading.insert(path.clone()));
        Task::batch(wanted.into_iter().map(|path| {
            let shown = path.clone();
            let large = tokio::task::spawn_blocking(move || pictures::large(&path));
            Task::perform(large, move |large| {
                Message::Large(shown.clone(), large.ok().flatten())
            })
        }))
    }

    fn night(&self, source: &Source, shape: f32, fits: bool) -> Option<&Handle> {
        let mut nights = self.nights.iter();
        let night = nights
            .find(|night| night.source == *source && night.shape == shape && night.fits == fits);
        night.map(|night| &night.picture)
    }

    /// Gets the half for dark mode ready. Says whether it is.
    fn make_night(&mut self, source: &Source, shape: f32, fits: bool) -> bool {
        const WIDTH: f32 = 640.0;
        const MOST: usize = 12;
        if self.night(source, shape, fits).is_some() {
            return true;
        }
        let half = match source {
            Source::Color(color) => Some(Half::Paint(color)),
            Source::Path(path) => {
                let large = self.large.get(path).and_then(Option::as_ref);
                large.and_then(Half::of)
            }
        };
        let Some(half) = half else {
            return self.is_broken(source);
        };
        let size = (WIDTH as u32, (WIDTH / shape).round().max(1.0) as u32);
        let picture = pictures::dark_half(half, size, fits);
        if self.nights.len() >= MOST {
            self.nights.remove(0);
        }
        self.nights.push(Night {
            source: source.clone(),
            shape,
            fits,
            picture,
        });
        true
    }

    // The page

    /// The wallpaper for a mode, as a small picture
    pub fn thumb(&self, mode: Mode, now: Instant) -> Layer {
        self.small_layer(self.visible(mode, ALL), now)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, Message> {
        let Some(all) = &self.all else {
            return kit.centered(None, crate::fl!("settings-wallpaper-unreadable"));
        };
        let mut top = Vec::new();
        if let Some(problem) = &self.problem {
            top.push(kit.issue(problem, None));
        }
        top.push(self.preview(kit, now));
        top.extend(self.countdown(kit));
        let groups = [top, self.rows(kit, all, now), self.choices(kit, all, now)];
        let page = kit.groups(groups.map(|rows| Group { title: None, rows }));
        let flying = self.flying.as_ref().map(|flying| Flight {
            paint: flying.paint.clone(),
            from: flying.from,
            to: &self.place,
            progress: flying.motion.at(now),
        });
        stack![page].push(flying).into()
    }

    fn preview(&self, kit: Colors, now: Instant) -> Element<'_, Message> {
        let screens = self.screens();
        let one = screens.len() == 1;
        let height = if one { 190.0 } else { 144.0 };
        let chosen = self.id();
        let screens = screens.into_iter().enumerate();
        let screens = screens.map(|(index, (id, name, shape))| {
            let is_chosen = id == chosen;
            let face = self.faces.get(id);
            let (layers, nights) = face.map(|face| self.layers(face, shape, now)).unzip();
            let screen = Screen {
                shape,
                layers: layers.unwrap_or_default(),
                nights: nights.unwrap_or_default(),
                fits: face.map_or(0.0, |face| face.fits.at(now)),
                is_pair: self.pair,
                ring: (is_chosen && !one).then(|| kit.accent_color()),
                press: (!is_chosen).then_some(Message::Display(index)),
                place: is_chosen.then_some(&self.place),
            };
            (screen, name)
        });
        kit.screens(screens.collect(), height)
    }

    /// What a display shows, over what it showed before
    fn layers(&self, face: &Face, shape: f32, now: Instant) -> (Vec<Layer>, Vec<Layer>) {
        let fade = face.fade.at(now);
        let layer = |paint, shown| Layer { paint, shown };
        let mut days = Vec::new();
        if fade < 1.0 && face.before.day != face.look.day {
            days.push(layer(self.paint(&face.before.day), 1.0));
            days.push(layer(self.paint(&face.look.day), fade));
        } else {
            days.push(layer(self.paint(&face.look.day), 1.0));
        }
        let night = |look: &Look| {
            let picture = self.night(look.night.as_ref()?, shape, look.fits)?;
            Some(Paint::Picture(picture.clone()))
        };
        let after = night(&face.look);
        let before = night(&face.before).filter(|_| fade < 1.0);
        let is_new = before.is_none();
        let leaves = if after.is_some() { 1.0 } else { 1.0 - fade };
        let mut nights = Vec::new();
        nights.extend(before.map(|paint| layer(paint, leaves)));
        nights
            .extend(after.map(|paint| layer(paint, if is_new { 1.0_f32.min(fade) } else { fade })));
        (days, nights)
    }

    fn countdown(&self, kit: Colors) -> Option<Element<'_, Message>> {
        self.slideshow()?;
        let pace = self.entry()?.rotation_frequency;
        let passed = self.showing.since?.elapsed().unwrap_or_default().as_secs();
        // The service isn't there, or the computer slept meanwhile
        if passed > pace + 10 {
            return None;
        }
        let left = pace.saturating_sub(passed);
        let time = time_left(left);
        let words = crate::fl!("settings-wallpaper-next-in", time = time.as_str());
        let left = left as f32 / pace.max(1) as f32;
        Some(kit.next_picture(words, left, Message::NextNow))
    }

    fn rows<'a>(
        &'a self,
        kit: Colors,
        all: &'a Wallpapers,
        now: Instant,
    ) -> Vec<Element<'a, Message>> {
        let Some(chosen) = self.entry() else {
            return Vec::new();
        };
        let same = self.is_same(all);
        let fits = matches!(chosen.scaling_mode, ScalingMode::Fit(_));
        let mut rows = vec![
            kit.toggle(
                crate::fl!("settings-wallpaper-search-same"),
                None,
                same,
                Message::Same(!same),
            ),
            kit.unfold(
                crate::fl!("settings-wallpaper-search-fit"),
                if fits {
                    crate::fl!("settings-wallpaper-fit-screen")
                } else {
                    crate::fl!("settings-wallpaper-fit-fill")
                },
                self.open.at(&Opening::Fit, now),
                Message::Open(Opening::Fit),
            ),
        ];
        rows.extend(self.fold(kit, Opening::Fit, now, || {
            column![
                kit.pick(
                    crate::fl!("settings-wallpaper-fit-fill"),
                    !fits,
                    Message::Fits(false),
                ),
                kit.pick(
                    crate::fl!("settings-wallpaper-fit-screen"),
                    fits,
                    Message::Fits(true),
                ),
            ]
            .into()
        }));
        let is_color = matches!(chosen.source, Source::Color(_));
        if !is_color {
            let runs = folder_of(&chosen.source).is_some();
            rows.push(kit.toggle(
                crate::fl!("settings-wallpaper-search-slideshow"),
                None,
                runs,
                Message::Slideshow(!runs),
            ));
            if runs {
                let pace = chosen.rotation_frequency;
                let known = PACES.iter().position(|known| pace <= *known);
                let used = known.unwrap_or(PACES.len() - 1);
                let paces = PACES.into_iter().enumerate().map(|(index, pace)| {
                    let label = if pace >= 3600 {
                        let hours = self.formats.number((pace / 3600) as i64, 0);
                        crate::fl!("settings-duration-hours", hours = hours.as_str())
                    } else {
                        let minutes = self.formats.number((pace / 60) as i64, 0);
                        crate::fl!("settings-duration-min", minutes = minutes.as_str())
                    };
                    (label, index == used, Message::Pace(pace))
                });
                rows.push(kit.steps(crate::fl!("settings-wallpaper-change-every"), "", paces));
            }
        }
        if !is_color || self.pair {
            rows.push(kit.toggle(
                crate::fl!("settings-wallpaper-search-pair"),
                None,
                self.pair,
                Message::Pair(!self.pair),
            ));
        }
        rows
    }

    fn choices<'a>(
        &'a self,
        kit: Colors,
        all: &'a Wallpapers,
        now: Instant,
    ) -> Vec<Element<'a, Message>> {
        let shelf = |name: Cow<'a, str>, shelf: Shelf| Kind {
            name,
            is_folder: matches!(shelf, Shelf::Folder(_)),
            on: self.shelf == shelf,
            press: Message::Show(shelf),
        };
        let mut shelves = vec![
            shelf(
                crate::fl!("settings-wallpaper-tab-wallpapers").into(),
                Shelf::Wallpapers,
            ),
            shelf(
                crate::fl!("settings-wallpaper-tab-colors").into(),
                Shelf::Colors,
            ),
        ];
        shelves.extend(all.own.folders.iter().filter_map(|folder| {
            let name = folder.file_name()?.to_str()?;
            Some(shelf(name.into(), Shelf::Folder(folder.clone())))
        }));
        shelves.push(Kind {
            name: crate::fl!("settings-wallpaper-open-folder").into(),
            is_folder: true,
            on: false,
            press: Message::AskForFolder,
        });
        let add = match self.shelf {
            Shelf::Wallpapers => Some((
                crate::fl!("settings-wallpaper-add-image").into(),
                Message::AskForPictures,
            )),
            Shelf::Colors => Some((
                crate::fl!("settings-wallpaper-add-color").into(),
                Message::Open(Opening::Color),
            )),
            Shelf::Folder(_) => None,
        };
        let mut rows = vec![kit.kinds(shelves, add)];
        rows.extend(self.fold(kit, Opening::Color, now, || {
            let typed = read_color(&self.words);
            let color = typed.unwrap_or_else(|| self.new_color());
            kit.new_color(
                crate::fl!("settings-wallpaper-add-color"),
                (self.hue, color),
                &self.words,
                Message::Hue,
                Message::ColorWords,
                (Message::Close, typed.map(|_| Message::AddColor)),
            )
        }));
        if self.pair {
            let sides = [
                (crate::fl!("settings-wallpaper-light-mode"), Mode::Light),
                (crate::fl!("settings-wallpaper-dark-mode"), Mode::Dark),
            ];
            let sides = sides.map(|(name, side)| (name, side == self.side, Message::Side(side)));
            rows.push(kit.steps(crate::fl!("settings-wallpaper-choosing-for"), "", sides));
        }
        let mark = match self.target() {
            _ if !self.pair => Icon::Check,
            Mode::Dark => Icon::Dark,
            Mode::Light => Icon::Brightness,
        };
        let chosen = self.chosen();
        let tiles = self.wallpapers(all).into_iter().map(|(source, is_own)| {
            let pressed = source.clone();
            Tile {
                look: kit,
                layer: self.small_layer(Some(&source), now),
                mark: (chosen == Some(&source)).then_some(mark),
                remove: is_own.then(|| Message::Remove(source.clone())),
                press: Box::new(move |place| Message::Pick(pressed.clone(), place)),
                point: (Message::Try(source.clone()), Message::StopTrying(source)),
            }
        });
        let tiles: Vec<_> = tiles.collect();
        rows.push(if tiles.is_empty() {
            kit.centered(Some(Icon::Picture), crate::fl!("settings-wallpaper-empty"))
        } else {
            kit.tiles(tiles)
        });
        rows
    }

    /// Everything on the shelf, and whether it is your own
    fn wallpapers(&self, all: &Wallpapers) -> Vec<(Source, bool)> {
        let own = &all.own;
        if self.shelf == Shelf::Colors {
            let mut colors: Vec<_> = own.colors.iter().map(|color| (color, true)).collect();
            // One that came from elsewhere belongs here too
            if let Some(Source::Color(chosen)) = self.chosen()
                && !own.colors.contains(chosen)
                && !COLORS.contains(chosen)
            {
                colors.insert(0, (chosen, false));
            }
            let known = COLORS.iter().filter(|color| !own.colors.contains(color));
            colors.extend(known.map(|color| (color, false)));
            let colors = colors.into_iter();
            return colors
                .map(|(color, is_own)| (Source::Color(color.clone()), is_own))
                .collect();
        }
        let is_first = self.shelf == Shelf::Wallpapers;
        let own = own.pictures.iter().filter(|_| is_first);
        let found = self.found.iter();
        let found = found.filter(|picture| !is_first || !all.own.pictures.contains(picture));
        own.map(|picture| (picture, true))
            .chain(found.map(|picture| (picture, false)))
            // Those that can't be opened aren't pictures
            .filter(|(picture, _)| !matches!(self.small.get(*picture), Some(None)))
            .map(|(picture, is_own)| (Source::Path(picture.clone()), is_own))
            .collect()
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

    /// The pill at the bottom of the window
    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, Message>> {
        let notice = self.notice.as_ref()?;
        let shown = notice.shown.at(now);
        if shown == 0.0 {
            return None;
        }
        let offer = match &notice.about {
            About::Removed(words, _) => {
                let passed = now.saturating_duration_since(notice.since).as_secs_f32();
                gallery::Offer {
                    words: words.clone(),
                    dot: None,
                    action: Some((crate::fl!("settings-undo").into(), Message::Undo)),
                    close: None,
                    left: Some((1.0 - passed / UNDO.as_secs_f32()).max(0.0)),
                }
            }
            About::Accent {
                index,
                name,
                color,
                both,
            } => gallery::Offer {
                words: crate::fl!("settings-wallpaper-use-accent", name = name.as_str()),
                dot: Some(*color),
                action: Some((
                    crate::fl!("settings-wallpaper-use-it").into(),
                    Message::UseAccent(*index, *both),
                )),
                close: Some(Message::NoThanks),
                left: None,
            },
        };
        Some(kit.offer(offer, shown))
    }
}

impl Notice {
    fn new(about: About, since: Instant) -> Self {
        Self {
            about,
            since,
            shown: Motion::new(0.0, 220),
        }
    }
}

impl Small {
    fn shown(&self, now: Instant) -> f32 {
        const TIME: f32 = 0.2;
        let passed = now.saturating_duration_since(self.since).as_secs_f32();
        (passed / TIME).min(1.0)
    }
}

fn mode_in_use() -> Mode {
    Mode::from_is_dark(bluecosm_core::config::DARK_MODE.read())
}

fn path_of(source: &Source) -> Option<PathBuf> {
    match source {
        Source::Path(path) => Some(path.clone()),
        Source::Color(_) => None,
    }
}

/// The folder that a slideshow takes its pictures from. Its name tells it from a picture.
fn folder_of(source: &Source) -> Option<&Path> {
    match source {
        Source::Path(path) if !pictures::is_picture(path) => Some(path),
        _ => None,
    }
}

/// "4:35" or "1 h 20 min"
fn time_left(seconds: u64) -> String {
    let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
    if hours > 0 {
        format!("{hours} h {minutes} min")
    } else {
        format!("{minutes}:{:02}", seconds % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_how_long_a_picture_stays() {
        assert_eq!(time_left(275), "4:35");
        assert_eq!(time_left(5), "0:05");
        assert_eq!(time_left(4850), "1 h 20 min");
    }

    #[test]
    fn tells_a_slideshow_from_a_picture() {
        let folder = Source::Path("/usr/share/backgrounds".into());
        assert!(folder_of(&folder).is_some());
        assert!(folder_of(&Source::Path("/a/sky.jxl".into())).is_none());
    }
}
