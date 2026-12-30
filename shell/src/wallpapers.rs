//! Wallpapers as COSMIC keeps them: one set for dark mode and one for light mode, each for all
//! displays together or one by one. Its background service watches the files and shows them.

use std::{
    collections::{HashMap, VecDeque},
    env, fs,
    path::{Path, PathBuf},
    time::SystemTime,
};

use cosmic_bg_config::state::State;
pub use cosmic_bg_config::{Color as Paint, Config, Context, Entry, Gradient, ScalingMode, Source};
use cosmic_config::{ConfigGet as _, ConfigSet as _, CosmicConfigEntry as _};
use serde::{Serialize, de::DeserializeOwned};

use crate::{
    config::{state_folder, user_folder},
    pictures,
    themes::{Mode, say, store},
};

/// Where COSMIC Settings keeps what you add to its wallpapers
const OWN: &str = "com.system76.CosmicSettings.Wallpaper";
/// The name of the wallpaper for all displays
pub const ALL: &str = "all";
/// COSMIC remembers this many folders
const MOST_FOLDERS: usize = 5;
/// Seconds
const USUAL_PACE: u64 = 300;

/// The colours that COSMIC offers
pub static COLORS: [Paint; 19] = [
    Paint::Single([0.580, 0.922, 0.922]),
    Paint::Single([0.000, 0.286, 0.427]),
    Paint::Single([1.000, 0.678, 0.000]),
    Paint::Single([0.282, 0.725, 0.78]),
    Paint::Single([0.333, 0.278, 0.259]),
    Paint::Single([0.969, 0.878, 0.384]),
    Paint::Single([0.063, 0.165, 0.298]),
    Paint::Single([1.000, 0.843, 0.631]),
    Paint::Single([0.976, 0.227, 0.514]),
    Paint::Single([1.000, 0.612, 0.867]),
    Paint::Single([0.812, 0.490, 1.000]),
    Paint::Single([0.835, 0.549, 1.000]),
    Paint::Single([0.243, 0.533, 1.000]),
    Paint::Single([0.584, 0.769, 0.988]),
    fade(&[[1.000, 0.678, 0.000], [0.282, 0.725, 0.78]]),
    fade(&[[1.000, 0.843, 0.631], [0.58, 0.922, 0.922]]),
    fade(&[[1.000, 0.612, 0.867], [0.976, 0.29, 0.514]]),
    fade(&[[0.584, 0.769, 0.988], [0.063, 0.165, 0.298]]),
    fade(&[[0.969, 0.878, 0.384], [0.333, 0.278, 0.259]]),
];

const fn fade(colors: &'static [[f32; 3]]) -> Paint {
    Paint::Gradient(Gradient {
        colors: std::borrow::Cow::Borrowed(colors),
        radius: 180.0,
    })
}

/// All settings for wallpapers
#[derive(Debug, Clone, PartialEq)]
pub struct Wallpapers {
    pub dark: Config,
    pub light: Config,
    pub own: Own,
}

/// What you have added, and the folder that is open
#[derive(Debug, Clone, PartialEq)]
pub struct Own {
    /// None is the folder that comes with the system
    pub folder: Option<PathBuf>,
    pub folders: VecDeque<PathBuf>,
    pub pictures: Vec<PathBuf>,
    pub colors: Vec<Paint>,
    /// How many seconds a slideshow shows each picture
    pub pace: u64,
}

/// What the displays show at the moment, which changes by itself in a slideshow
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Showing {
    displays: Vec<(String, Source)>,
    /// When it last changed
    pub since: Option<SystemTime>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// COSMIC's name for it, such as `DP-1`
    pub id: String,
    pub name: String,
    /// Its width divided by its height
    pub shape: f32,
    pub is_built_in: bool,
}

impl Wallpapers {
    pub fn read() -> Result<Self, String> {
        let store = store()?;
        let read = |mode| {
            let context = say(store.display_background(mode))?;
            let mut config = Config::load(&context).map_err(|why| why.to_string())?;
            // Those for single displays stay known while all show the same
            config.load_backgrounds(&context);
            Ok::<_, String>(config)
        };
        Ok(Self {
            dark: read(Mode::Dark)?,
            light: read(Mode::Light)?,
            own: Own::read()?,
        })
    }

    /// Writes what differs. A theme remembers its wallpaper, so the theme in use gets it too.
    pub fn save(&self, before: &Self) -> Result<(), String> {
        let store = store()?;
        for mode in Mode::ALL {
            if self.of(mode) == before.of(mode) {
                continue;
            }
            let context = say(store.display_background(mode))?;
            write(self.of(mode), &context).map_err(|why| why.to_string())?;
            say(store.sync_active_background(mode))?;
        }
        if self.own != before.own {
            self.own.write().map_err(|why| why.to_string())?;
        }
        Ok(())
    }

    pub fn of(&self, mode: Mode) -> &Config {
        if mode.is_dark() {
            &self.dark
        } else {
            &self.light
        }
    }

    pub fn of_mut(&mut self, mode: Mode) -> &mut Config {
        if mode.is_dark() {
            &mut self.dark
        } else {
            &mut self.light
        }
    }

    /// Whether dark mode has a wallpaper of its own
    pub fn is_pair(&self, displays: &[Display]) -> bool {
        let (dark, light) = (&self.dark, &self.light);
        if dark.same_on_all != light.same_on_all {
            return true;
        }
        let differs = |display: &str| entry(dark, display).source != entry(light, display).source;
        if dark.same_on_all {
            differs(ALL)
        } else {
            displays.iter().any(|display| differs(&display.id))
        }
    }
}

/// What a display shows now, and how it fits there
pub fn now_on(display: &str, dark: bool) -> Option<(Source, ScalingMode)> {
    let mode = if dark { Mode::Dark } else { Mode::Light };
    let all = Wallpapers::read()
        .inspect_err(|why| eprintln!("Wallpapers can't be read: {why}"))
        .ok()?;
    let entry = entry(all.of(mode), display);
    let showing = Showing::read().on(display).cloned();
    let source = showing.unwrap_or_else(|| entry.source.clone());
    Some((source, entry.scaling_mode.clone()))
}

/// The settings of a display, or of all
pub fn entry<'a>(config: &'a Config, display: &str) -> &'a Entry {
    let own = config.entry(display).filter(|_| !config.same_on_all);
    own.unwrap_or(&config.default_background)
}

/// The same, to change it
pub fn entry_mut<'a>(config: &'a mut Config, display: &str) -> &'a mut Entry {
    if config.same_on_all || display == ALL {
        return &mut config.default_background;
    }
    let mut known = config.backgrounds.iter();
    let index = known
        .position(|entry| entry.output == display)
        .unwrap_or_else(|| {
            let mut entry = config.default_background.clone();
            display.clone_into(&mut entry.output);
            config.outputs.insert(display.to_owned());
            config.backgrounds.push(entry);
            config.backgrounds.len() - 1
        });
    &mut config.backgrounds[index]
}

/// Writes the wallpapers of a mode. The service looks after each file, so what decides which of
/// the others count comes last.
pub(crate) fn write(config: &Config, to: &Context) -> Result<(), cosmic_config::Error> {
    set(&to.0, ALL, &config.default_background)?;
    for entry in &config.backgrounds {
        set(&to.0, &format!("output.{}", entry.output), entry)?;
    }
    let mut displays: Vec<String> = config
        .backgrounds
        .iter()
        .map(|entry| entry.output.clone())
        .collect();
    displays.sort();
    let mut known = to.backgrounds();
    known.sort();
    if displays != known {
        set(&to.0, cosmic_bg_config::BACKGROUNDS, &displays)?;
    }
    set(&to.0, cosmic_bg_config::SAME_ON_ALL, &config.same_on_all)
}

/// Writes a value unless it is there already.
fn set<T>(file: &cosmic_config::Config, key: &str, value: &T) -> Result<(), cosmic_config::Error>
where
    T: PartialEq + Serialize + DeserializeOwned,
{
    if file.get::<T>(key).ok().as_ref() == Some(value) {
        return Ok(());
    }
    file.set(key, value)
}

impl Own {
    fn file() -> Result<cosmic_config::Config, cosmic_config::Error> {
        cosmic_config::Config::new(OWN, 1)
    }

    fn read() -> Result<Self, String> {
        let file = Self::file().map_err(|why| why.to_string())?;
        let folder: Option<PathBuf> = file.get("current-folder").unwrap_or_default();
        let mut folders: VecDeque<PathBuf> = file.get("recent-folders").unwrap_or_default();
        let mut pictures: Vec<PathBuf> = file.get("custom-images").unwrap_or_default();
        folders.retain(|folder| folder.is_dir());
        pictures.retain(|picture| picture.is_file());
        Ok(Self {
            folder: folder.filter(|folder| folder.is_dir()),
            folders,
            pictures,
            colors: file.get("custom-colors").unwrap_or_default(),
            pace: file.get("rotation-frequency").unwrap_or(USUAL_PACE),
        })
    }

    fn write(&self) -> Result<(), cosmic_config::Error> {
        let file = Self::file()?;
        set(&file, "current-folder", &self.folder)?;
        set(&file, "recent-folders", &self.folders)?;
        set(&file, "custom-images", &self.pictures)?;
        set(&file, "custom-colors", &self.colors)?;
        set(&file, "rotation-frequency", &self.pace)
    }

    /// Opens a folder and remembers it. The oldest one makes room.
    pub fn open(&mut self, folder: PathBuf) {
        if !self.folders.contains(&folder) {
            while self.folders.len() >= MOST_FOLDERS {
                self.folders.pop_front();
            }
            self.folders.push_back(folder.clone());
        }
        self.folder = Some(folder);
    }

    /// The folder whose pictures are to be shown
    pub fn folder(&self) -> PathBuf {
        self.folder.clone().unwrap_or_else(system_folder)
    }
}

/// The folder with the pictures that come with the system
pub fn system_folder() -> PathBuf {
    let places = env::var_os("XDG_DATA_DIRS").unwrap_or_default();
    env::split_paths(&places)
        .map(|place| place.join("backgrounds"))
        .find(|folder| folder.is_dir())
        .unwrap_or_else(|| "/usr/share/backgrounds".into())
}

impl Showing {
    pub fn read() -> Self {
        let displays = State::state()
            .map(|file| {
                State::get_entry(&file)
                    .unwrap_or_else(|(_, state)| state)
                    .wallpapers
            })
            .unwrap_or_default();
        let file = state_file().join("wallpapers");
        Self {
            displays,
            since: fs::metadata(file).and_then(|about| about.modified()).ok(),
        }
    }

    /// The picture on a display. `ALL` is any of them.
    pub fn on(&self, display: &str) -> Option<&Source> {
        let mut displays = self.displays.iter();
        let found = displays.find(|(id, _)| display == ALL || id == display);
        found.map(|(_, source)| source)
    }

    /// Says that a slideshow is at this picture. The service goes on from there once it reads its
    /// settings anew.
    pub fn go_to(&mut self, display: &str, picture: &Path) {
        let shown = Source::Path(picture.to_owned());
        for (id, source) in &mut self.displays {
            if display == ALL || id == display {
                source.clone_from(&shown);
            }
        }
        self.since = Some(SystemTime::now());
    }

    pub fn save(&self) -> Result<(), String> {
        let state = State {
            wallpapers: self.displays.clone(),
        };
        let file = State::state().map_err(|why| why.to_string())?;
        state.write_entry(&file).map_err(|why| why.to_string())
    }
}

/// Makes the service read a slideshow anew. It does so whenever its settings differ, and this one
/// has no effect in COSMIC.
pub fn nudge(entry: &mut Entry) {
    entry.filter_by_theme = !entry.filter_by_theme;
}

/// The picture after this one in a folder. After the last comes the first.
pub fn next(folder: &Path, now: Option<&Path>) -> Option<PathBuf> {
    let pictures = pictures::find(folder);
    let index = pictures.iter().position(|picture| Some(&**picture) == now);
    let next = index.map_or(0, |index| (index + 1) % pictures.len());
    pictures.into_iter().nth(next)
}

/// The file for the other mode that goes with a picture, such as `f45-01-night` for `f45-01-day`
pub fn partner(picture: &Path, mode: Mode) -> Option<PathBuf> {
    const PAIRS: [(&str, &str); 4] = [
        ("day", "night"),
        ("light", "dark"),
        ("Light", "Dark"),
        ("White", "Dark"),
    ];
    let name = picture.file_stem()?.to_str()?;
    let kind = picture.extension()?.to_str()?;
    let mut others = PAIRS.iter().filter_map(|(light, dark)| {
        let (from, to) = if mode.is_dark() {
            (light, dark)
        } else {
            (dark, light)
        };
        let start = name.strip_suffix(from)?;
        Some(picture.with_file_name(format!("{start}{to}.{kind}")))
    });
    others.find(|other| other.is_file())
}

fn state_file() -> PathBuf {
    let name = cosmic_bg_config::NAME;
    state_folder().join("cosmic").join(name).join("v1")
}

/// When any of this last changed, to know whether to read it again
pub fn changed() -> [Option<SystemTime>; 5] {
    places().map(|folder| fs::metadata(folder).ok()?.modified().ok())
}

/// Where all of it is
pub(crate) fn folders() -> Vec<PathBuf> {
    places().into()
}

fn places() -> [PathBuf; 5] {
    let settings = |name: &str| user_folder().join("cosmic").join(name).join("v1");
    [
        settings(Mode::Dark.wallpapers()),
        settings(Mode::Light.wallpapers()),
        settings(OWN),
        settings(cosmic_bg_config::MODE_NAME),
        state_file(),
    ]
}

trait Named {
    fn wallpapers(self) -> &'static str;
}

impl Named for Mode {
    fn wallpapers(self) -> &'static str {
        cosmic_bg_config::Mode::from_is_dark(self.is_dark()).config_name()
    }
}

/// Which displays are on, from the left to the right
pub async fn displays() -> Vec<Display> {
    let list = tokio::process::Command::new("cosmic-randr")
        .args(["list", "--kdl"])
        .output();
    match list.await {
        Ok(list) => read_displays(&String::from_utf8_lossy(&list.stdout)),
        Err(why) => {
            eprintln!("The displays can't be listed: {why}");
            Vec::new()
        }
    }
}

fn read_displays(list: &str) -> Vec<Display> {
    let mut displays: Vec<(i32, Display)> = Vec::new();
    let mut is_on = false;
    let mut turned = false;
    for line in list.lines() {
        let line = line.trim();
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let mut numbers = rest.split(' ').filter_map(|part| part.parse::<i32>().ok());
        if word == "output" {
            is_on = rest.contains("enabled=#true") || rest.contains("enabled=true");
            turned = false;
            let id = quoted(rest).next().unwrap_or_default().to_owned();
            if is_on {
                let built_in = ["eDP-", "LVDS-", "DSI-"];
                let is_built_in = built_in.iter().any(|kind| id.starts_with(kind));
                let name = if is_built_in {
                    "Built-in display"
                } else {
                    "External display"
                };
                let display = Display {
                    id,
                    name: name.to_owned(),
                    shape: 16.0 / 9.0,
                    is_built_in,
                };
                displays.push((0, display));
            }
            continue;
        }
        let Some((left, display)) = displays.last_mut().filter(|_| is_on) else {
            continue;
        };
        match word {
            "description" if !display.is_built_in => {
                let model = rest.split_once("model=").map(|(_, model)| model);
                let model = model.and_then(|model| quoted(model).next());
                if let Some(model) = model.filter(|model| !model.trim().is_empty()) {
                    model.trim().clone_into(&mut display.name);
                }
            }
            "position" => *left = numbers.next().unwrap_or_default(),
            "transform" => turned = rest.contains("90") || rest.contains("270"),
            "mode" if rest.contains("current=") => {
                if let (Some(width), Some(height @ 1..)) = (numbers.next(), numbers.next()) {
                    let shape = width as f32 / height as f32;
                    display.shape = if turned { 1.0 / shape } else { shape };
                }
            }
            _ => {}
        }
    }
    displays.sort_by_key(|(left, _)| *left);
    let mut displays: Vec<Display> = displays.into_iter().map(|(_, display)| display).collect();
    // Two of the same kind need more to tell them apart
    let mut names: HashMap<String, usize> = HashMap::new();
    for display in &displays {
        *names.entry(display.name.clone()).or_default() += 1;
    }
    for display in &mut displays {
        if names[&display.name] > 1 {
            display.name = format!("{} ({})", display.name, display.id);
        }
    }
    displays
}

/// The parts of a line in quotation marks
fn quoted(line: &str) -> impl Iterator<Item = &str> {
    line.split('"').skip(1).step_by(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"output "HDMI-A-1" enabled=#true {
  description make="Dell Inc." model="DELL U2720Q"
  physical 600 340
  position 1920 0
  scale 1.50
  transform "rotate90"
  modes {
    mode 3840 2160 60000 current=#true preferred=#true
    mode 1920 1080 60000
  }
}
output "DP-2" enabled=#false {
  description make="Dell Inc." model="Old"
  modes {
    mode 800 600 60000 preferred=#true
  }
}
output "eDP-1" enabled=#true {
  description make="BOE" model="0x095F"
  position 0 0
  transform "normal"
  modes {
    mode 2256 1504 60000 current=#true
  }
}
"#;

    #[test]
    fn reads_the_displays_from_left_to_right() {
        let displays = read_displays(LIST);
        let names: Vec<&str> = displays.iter().map(|display| &*display.name).collect();
        assert_eq!(names, ["Built-in display", "DELL U2720Q"]);
        assert_eq!(displays[0].shape, 1.5);
        assert_eq!(displays[1].shape, 9.0 / 16.0);
    }

    #[test]
    fn tells_two_of_the_same_apart() {
        let list = r#"output "DP-1" enabled=#true {
  description make="A" model="B"
}
output "DP-2" enabled=#true {
  description make="A" model="B"
}"#;
        let names = read_displays(list).into_iter().map(|display| display.name);
        assert_eq!(names.collect::<Vec<_>>(), ["B (DP-1)", "B (DP-2)"]);
    }

    #[test]
    fn a_display_without_its_own_wallpaper_shows_that_of_all() {
        let mut config = Config {
            same_on_all: false,
            ..Config::default()
        };
        assert_eq!(entry(&config, "DP-1").output, ALL);
        let red = Source::Color(Paint::Single([1.0, 0.0, 0.0]));
        entry_mut(&mut config, "DP-1").source = red.clone();
        assert_eq!(entry(&config, "DP-1").source, red);
        assert_ne!(entry(&config, "DP-2").source, red);
        config.same_on_all = true;
        assert_ne!(entry(&config, "DP-1").source, red);
    }

    #[test]
    fn remembers_only_some_folders() {
        let mut own = Own {
            folder: None,
            folders: VecDeque::new(),
            pictures: Vec::new(),
            colors: Vec::new(),
            pace: USUAL_PACE,
        };
        for name in ["a", "b", "c", "d", "e", "b", "f"] {
            own.open(name.into());
        }
        let names = ["b", "c", "d", "e", "f"].map(PathBuf::from);
        assert_eq!(own.folders, names);
        assert_eq!(own.folder(), PathBuf::from("f"));
    }
}
