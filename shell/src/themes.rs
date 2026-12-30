//! COSMIC's themes: the one for dark mode and the one for light mode, those to choose from, and
//! changes to them. COSMIC's programs watch the same files, so a change shows everywhere at once.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
    sync::Mutex,
    time::SystemTime,
};

use cosmic_config::{Config, ConfigGet as _, ConfigSet as _, CosmicConfigEntry};
use cosmic_theme::{AlphaMap, BlurStrength, FontConfig, Spacing, Theme, ThemeMode};
pub use cosmic_theme::{Density, Roundness, ThemeBuilder};
pub use cosmic_theme_bundle_config::Mode;
use cosmic_theme_bundle_config::Store;

use serde::{Deserialize, Serialize};

use crate::{
    config::Setting,
    gnome,
    kit::Colors,
    look::{self, color},
};

const TOOLKIT: &str = "com.system76.CosmicTk";
const DENSITY: Setting<Density> = Setting::new(TOOLKIT, "interface_density", Density::Standard);
/// COSMIC's programs take the height of their title bar from here
const TITLE_BAR: Setting<Density> = Setting::new(TOOLKIT, "header_size", Density::Standard);
/// Whether COSMIC gives GNOME's apps its own colours. Bluecosm does that instead, in `gnome`.
const GNOME_APPS: Setting<bool> = Setting::new(TOOLKIT, "apply_theme_global", false);
const CORNERS: Setting<Corners> = Setting::new(
    "com.system76.CosmicComp",
    "appearance_settings",
    Corners {
        clip_floating_windows: true,
        clip_tiled_windows: true,
        shadow_tiled_windows: false,
    },
);

/// Which windows get round corners and a shadow. The names are those in COSMIC's file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Corners {
    pub clip_floating_windows: bool,
    pub clip_tiled_windows: bool,
    pub shadow_tiled_windows: bool,
}

impl Default for Corners {
    fn default() -> Self {
        CORNERS.usual()
    }
}

/// How strong the frosted glass is, from 0 to 13, and how much it covers, from 0 to 1
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    pub blur: u8,
    pub cover: f32,
}

impl Glass {
    pub const FROSTY: Self = Self {
        blur: 6,
        cover: 0.5,
    };
    pub const GLASSY: Self = Self {
        blur: 5,
        cover: 3.0 / 14.0,
    };
    pub const MOST_BLUR: u8 = BlurStrength::ExtremelyHigh2 as u8;

    pub fn of(parts: &ThemeBuilder) -> Self {
        Self {
            blur: parts.frosted as u8,
            cover: parts.alpha_map.guess_offset(),
        }
    }

    pub fn is_like(self, other: Self) -> bool {
        self.blur == other.blur && (self.cover - other.cover).abs() < 0.005
    }

    pub fn put_in(self, parts: &mut ThemeBuilder) {
        let map = AlphaMap::default();
        // From nothing over COSMIC's own values to everything
        let room = if self.cover < 0.5 {
            map.extremely_high_2
        } else {
            1.0 - map.extremely_low
        };
        parts.alpha_map = map.offset((self.cover - 0.5) / 0.5 * room);
        parts.frosted = BlurStrength::try_from(self.blur).unwrap_or_default();
    }
}

/// How round the corners of a theme are
pub fn roundness(parts: &ThemeBuilder) -> Roundness {
    parts.corner_radii.into()
}

/// A font in its usual form
pub fn font(name: &str) -> FontConfig {
    FontConfig::new(name)
}

/// Everything about how the desktop looks
#[derive(Debug, Clone, PartialEq)]
pub struct Looks {
    /// Whether it is dark now, and whether that follows the sun
    pub dark: bool,
    pub automatic: bool,
    pub dark_theme: ThemeInUse,
    pub light_theme: ThemeInUse,
    pub density: Density,
    pub gnome_apps: bool,
    pub corners: Corners,
}

/// The theme that dark or light mode uses
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeInUse {
    pub name: String,
    /// What the theme is made of. COSMIC works out the rest.
    pub parts: ThemeBuilder,
}

/// A theme to choose
#[derive(Debug, Clone)]
pub struct Card {
    /// COSMIC's name for it in files. Empty for one that isn't saved.
    pub id: String,
    pub name: String,
    pub in_use: bool,
    /// Whether someone made it, so that it can get another name
    pub own: bool,
    pub removable: bool,
    pub look: Colors,
}

#[derive(Debug, Clone, Default)]
pub struct Cards {
    pub dark: Vec<Card>,
    pub light: Vec<Card>,
}

/// A wallpaper, to put back
#[derive(Debug, Clone)]
pub struct Wallpaper(cosmic_bg_config::Config);

impl ThemeInUse {
    fn read(mode: Mode) -> Result<Self, cosmic_config::Error> {
        let (theme, parts) = files(mode)?;
        let theme = Theme::get_entry(&theme).unwrap_or_else(|(_, theme)| theme);
        let mut parts = ThemeBuilder::get_entry(&parts).unwrap_or_else(|(_, parts)| parts);
        // A theme can come without its parts, and then these are still in the theme itself
        parts.accent = Some(theme.accent.base.color);
        parts.bg_color = Some(theme.bg_color());
        parts.destructive = Some(theme.destructive.base.color);
        parts.success = Some(theme.success.base.color);
        parts.warning = Some(theme.warning.base.color);
        parts.corner_radii = theme.corner_radii;
        parts.spacing = theme.spacing;
        parts.gaps = theme.gaps;
        Ok(Self {
            name: theme.name,
            parts,
        })
    }

    pub fn look(&self) -> Colors {
        let sidebar = self.parts.primary_container_bg.map(color);
        look::of(&self.parts.clone().build(), sidebar)
    }
}

impl Looks {
    pub fn read() -> Result<Self, cosmic_config::Error> {
        let mode = mode()?;
        Ok(Self {
            dark: mode.is_dark,
            automatic: mode.auto_switch,
            dark_theme: ThemeInUse::read(Mode::Dark)?,
            light_theme: ThemeInUse::read(Mode::Light)?,
            density: DENSITY.read(),
            gnome_apps: gnome::is_on(),
            corners: CORNERS.read(),
        })
    }

    pub fn theme(&self, mode: Mode) -> &ThemeInUse {
        match mode {
            Mode::Dark => &self.dark_theme,
            Mode::Light => &self.light_theme,
        }
    }

    pub fn theme_mut(&mut self, mode: Mode) -> &mut ThemeInUse {
        match mode {
            Mode::Dark => &mut self.dark_theme,
            Mode::Light => &mut self.light_theme,
        }
    }

    /// Changes something that both themes have in common.
    pub fn both(&mut self, change: impl Fn(&mut ThemeBuilder)) {
        change(&mut self.dark_theme.parts);
        change(&mut self.light_theme.parts);
    }

    /// Saves what differs from the files. It takes a moment, so it isn't for the thread that draws.
    pub fn save(&self) -> Result<(), String> {
        /// One change after the other, so that the last one stays
        static BUSY: Mutex<()> = Mutex::new(());
        let _turn = BUSY.lock();
        self.write().map_err(|why| why.to_string())
    }

    fn write(&self) -> Result<(), Box<dyn std::error::Error>> {
        let (config, mut mode) = (ThemeMode::config()?, mode()?);
        // The dark setting goes first: COSMIC sets it by the sun as soon as it is automatic
        mode.set_is_dark(&config, self.dark)?;
        mode.set_auto_switch(&config, self.automatic)?;

        let store = Store::new()?;
        for mode in Mode::ALL {
            if write_theme(mode, &self.theme(mode).parts)? {
                store.sync_active(mode)?;
            }
        }
        if DENSITY.read() != self.density {
            DENSITY.write(self.density)?;
            TITLE_BAR.write(self.density)?;
            space_panels(self.density);
        }
        if gnome::is_on() != self.gnome_apps {
            gnome::turn(self.gnome_apps)?;
        }
        if CORNERS.read() != self.corners {
            CORNERS.write(self.corners)?;
        }
        Ok(())
    }
}

/// Stops COSMIC from writing a stylesheet for GNOME's apps, since Bluecosm's goes to the same place.
pub(crate) fn stop_cosmic_css() -> io::Result<()> {
    if GNOME_APPS.read() {
        GNOME_APPS.write(false)?;
    }
    Ok(())
}

/// Changes the icons and the font of both themes from the first name to the second. Others stay.
/// The list of themes doesn't hear of it, since it would make a theme of its own out of that.
pub(crate) fn swap_stock(icons: [&str; 2], fonts: [&str; 2]) -> Result<(), String> {
    for mode in Mode::ALL {
        let mut parts = ThemeInUse::read(mode).map_err(|why| why.to_string())?.parts;
        if parts.icon_theme == icons[0] {
            parts.icon_theme = icons[1].to_owned();
        }
        if parts.font.family == fonts[0] {
            parts.font.family = fonts[1].to_owned();
        }
        write_theme(mode, &parts).map_err(|why| why.to_string())?;
    }
    Ok(())
}

fn mode() -> Result<ThemeMode, cosmic_config::Error> {
    Ok(ThemeMode::get_entry(&ThemeMode::config()?).unwrap_or_else(|(_, mode)| mode))
}

fn files(mode: Mode) -> Result<(Config, Config), cosmic_config::Error> {
    Ok(match mode {
        Mode::Dark => (Theme::dark_config()?, ThemeBuilder::dark_config()?),
        Mode::Light => (Theme::light_config()?, ThemeBuilder::light_config()?),
    })
}

/// Where the files of the themes are
pub(crate) fn folders() -> Vec<PathBuf> {
    let ids = [
        ("com.system76.CosmicTheme.Dark", 2),
        ("com.system76.CosmicTheme.Dark.Builder", 2),
        ("com.system76.CosmicTheme.Light", 2),
        ("com.system76.CosmicTheme.Light.Builder", 2),
        ("com.system76.CosmicTheme.Mode", 1),
    ];
    let root = crate::config::user_folder().join("cosmic");
    let folders = ids.map(|(id, version)| root.join(id).join(format!("v{version}")));
    folders.into()
}

/// When the files of the themes last changed, to know whether to read them again
pub fn changed() -> Vec<Option<SystemTime>> {
    let folders = folders().into_iter();
    folders
        .map(|folder| fs::metadata(folder).ok()?.modified().ok())
        .collect()
}

/// The look of the theme for dark or for light mode
pub fn look(dark: bool) -> Colors {
    let theme = ThemeInUse::read(Mode::from_is_dark(dark));
    theme.map_or_else(|_| crate::kit::colors(dark), |theme| theme.look())
}

/// Writes the parts that differ, and all that follows from them. Says whether anything did.
fn write_theme(mode: Mode, parts: &ThemeBuilder) -> Result<bool, cosmic_config::Error> {
    let (theme_file, parts_file) = files(mode)?;
    macro_rules! write {
        ($old:ident, $file:ident, $new:ident, $($set:ident = $name:ident),* $(,)?) => {
            [$($old.$set(&$file, $new.$name.clone())?),*]
        };
    }
    let mut old = ThemeInUse::read(mode)?.parts;
    let changed = write!(
        old,
        parts_file,
        parts,
        set_spacing = spacing,
        set_corner_radii = corner_radii,
        set_neutral_tint = neutral_tint,
        set_bg_color = bg_color,
        set_primary_container_bg = primary_container_bg,
        set_text_tint = text_tint,
        set_accent = accent,
        set_success = success,
        set_warning = warning,
        set_destructive = destructive,
        set_frosted = frosted,
        set_gaps = gaps,
        set_active_hint = active_hint,
        set_window_hint = window_hint,
        set_frosted_windows = frosted_windows,
        set_frosted_system_interface = frosted_system_interface,
        set_frosted_panel = frosted_panel,
        set_frosted_applets = frosted_applets,
        set_alpha_map = alpha_map,
        set_icon_theme = icon_theme,
        set_cursor_theme = cursor_theme,
        set_font = font,
        set_mono_font = mono_font,
    );
    if !changed.contains(&true) {
        return Ok(false);
    }

    let mut old = Theme::get_entry(&theme_file).unwrap_or_else(|(_, theme)| theme);
    let new = parts.clone().build();
    write!(
        old,
        theme_file,
        new,
        set_button = button,
        set_accent = accent,
        set_success = success,
        set_destructive = destructive,
        set_warning = warning,
        set_accent_button = accent_button,
        set_success_button = success_button,
        set_destructive_button = destructive_button,
        set_warning_button = warning_button,
        set_icon_button = icon_button,
        set_link_button = link_button,
        set_list_button = list_button,
        set_text_button = text_button,
        set_palette = palette,
        set_spacing = spacing,
        set_corner_radii = corner_radii,
        set_gaps = gaps,
        set_active_hint = active_hint,
        set_window_hint = window_hint,
        set_frosted = frosted,
        set_frosted_windows = frosted_windows,
        set_frosted_system_interface = frosted_system_interface,
        set_frosted_panel = frosted_panel,
        set_frosted_applets = frosted_applets,
        set_alpha_map = alpha_map,
        set_shade = shade,
        set_accent_text = accent_text,
        set_control_tint = control_tint,
        set_text_tint = text_tint,
        set_icon_theme = icon_theme,
        set_cursor_theme = cursor_theme,
        set_font = font,
        set_mono_font = mono_font,
    );
    old.set_background(&theme_file, new.background(false).clone())?;
    old.set_primary(&theme_file, new.primary(false).clone())?;
    old.set_secondary(&theme_file, new.secondary(false).clone())?;
    old.set_transparent_background(&theme_file, new.background(true).clone())?;
    old.set_transparent_primary(&theme_file, new.primary(true).clone())?;
    old.set_transparent_secondary(&theme_file, new.secondary(true).clone())?;
    Ok(true)
}

/// COSMIC's panel and dock keep a spacing of their own.
fn space_panels(density: Density) {
    let spacing = u32::from(Spacing::from(density).space_none);
    for name in ["Panel", "Dock"] {
        let Ok(config) = Config::new(&format!("com.system76.CosmicPanel.{name}"), 1) else {
            continue;
        };
        if config.get::<String>("name").is_err() {
            continue;
        }
        if let Err(why) = config.set("spacing", spacing) {
            eprintln!("The spacing of the {name} didn't change: {why}");
        }
    }
}

// Themes to choose from

pub(crate) fn store() -> Result<Store, String> {
    Store::new().map_err(|why| why.to_string())
}

pub(crate) fn say<T>(result: Result<T, cosmic_theme_bundle_config::Error>) -> Result<T, String> {
    result.map_err(|why| why.to_string())
}

/// Reads all themes. The first time, COSMIC's older settings move into them.
pub fn cards() -> Result<Cards, String> {
    let store = store()?;
    let moves = [
        store.migrate_toolkit(),
        store.migrate_custom_themes(),
        store.normalize_names(),
    ];
    for why in moves.into_iter().filter_map(Result::err) {
        eprintln!("An older theme setting stays where it was: {why}");
    }
    let installed = say(store.system_bundles())?;
    let mut bundles = say(store.bundles())?;
    let mut cards = Cards::default();
    for mode in Mode::ALL {
        let in_use = ThemeInUse::read(mode).map_err(|why| why.to_string())?;
        // Someone's copy of an installed theme takes its place
        let is_same = |one: &cosmic_theme_bundle_config::Bundle,
                       other: &cosmic_theme_bundle_config::Bundle| {
            one.slug == other.slug || (one.mode == other.mode && one.name == other.name)
        };
        let mut own = Vec::new();
        for bundle in bundles.extract_if(.., |bundle| bundle.mode == mode) {
            own.push(bundle);
        }
        let new = installed.iter().filter(|bundle| {
            bundle.mode == mode && !own.iter().any(|other| is_same(bundle, other))
        });
        let new: Vec<_> = new.cloned().collect();
        let mut deck: Vec<Card> = own
            .into_iter()
            .chain(new)
            .filter_map(|bundle| {
                let used = bundle.name == in_use.name;
                let look = if used {
                    in_use.look()
                } else {
                    let theme = store.bundle_theme(&bundle.slug).ok()?;
                    look::of(&theme, None)
                };
                let own = !installed.iter().any(|other| is_same(&bundle, other));
                Some(Card {
                    own,
                    removable: own,
                    id: bundle.slug,
                    name: bundle.name,
                    in_use: used,
                    look,
                })
            })
            .collect();
        if !deck.iter().any(|card| card.in_use) {
            deck.push(Card {
                id: String::new(),
                name: in_use.name.clone(),
                in_use: true,
                own: false,
                removable: false,
                look: in_use.look(),
            });
        }
        deck.sort_by(|one, other| (&one.name, &one.id).cmp(&(&other.name, &other.id)));
        // The last theme of a mode has to stay
        if deck.len() == 1 {
            deck[0].removable = false;
        }
        match mode {
            Mode::Dark => cards.dark = deck,
            Mode::Light => cards.light = deck,
        }
    }
    Ok(cards)
}

impl Cards {
    pub fn of(&self, mode: Mode) -> &[Card] {
        match mode {
            Mode::Dark => &self.dark,
            Mode::Light => &self.light,
        }
    }

    pub fn in_use(&self, mode: Mode) -> Option<&Card> {
        self.of(mode).iter().find(|card| card.in_use)
    }
}

/// Puts a theme to use, with its wallpaper.
pub fn choose(id: &str) -> Result<(), String> {
    say(store()?.activate(id))?;
    keep_dressed()
}

/// Another theme comes with the icons and the font that it was made with, mostly COSMIC's.
fn keep_dressed() -> Result<(), String> {
    if gnome::is_on() {
        gnome::dress().map_err(|why| why.to_string())?;
    }
    Ok(())
}

/// Goes back to a theme by its name. It may have got an id only when another one replaced it.
pub fn choose_named(mode: Mode, name: &str) -> Result<(), String> {
    let bundles = say(store()?.bundles())?;
    let bundle = bundles
        .iter()
        .find(|bundle| bundle.mode == mode && bundle.name == name)
        .ok_or_else(|| format!("There is no theme “{name}” any more."))?;
    choose(&bundle.slug)
}

pub fn rename(id: &str, name: &str) -> Result<(), String> {
    say(store()?.rename(id, name)).map(drop)
}

pub fn remove(id: &str) -> Result<(), String> {
    say(store()?.delete(id))
}

/// Saves the theme in use as a new one, and uses that.
pub fn save_as(mode: Mode, name: &str) -> Result<(), String> {
    say(store()?.save_live_as(mode, name)).map(drop)
}

/// The theme goes back to how it was saved or installed, with its wallpaper. One that comes from
/// settings of older versions doesn't know that, and goes back to COSMIC's own.
pub fn reset(mode: Mode) -> Result<(), String> {
    reset_all(mode)?;
    keep_dressed()
}

fn reset_all(mode: Mode) -> Result<(), String> {
    let store = store()?;
    let name = ThemeInUse::read(mode).map_err(|why| why.to_string())?.name;
    let known = |bundles: Vec<cosmic_theme_bundle_config::Bundle>| {
        let mut bundles = bundles.into_iter();
        bundles.find(|bundle| bundle.mode == mode && bundle.name == name)
    };
    let own = known(say(store.bundles())?).filter(|bundle| !knows_start(&bundle.slug));
    if own.is_some() && known(say(store.system_bundles())?).is_none() {
        let start = if mode.is_dark() {
            ThemeBuilder::dark()
        } else {
            ThemeBuilder::light()
        };
        write_theme(mode, &start).map_err(|why| why.to_string())?;
        return say(store.sync_active(mode)).map(drop);
    }
    match store.reset_live(mode) {
        Ok(true) => Ok(()),
        _ => say(store.reset_live_to_installed(mode)),
    }
}

/// Whether a saved theme still knows how it was at first
fn knows_start(id: &str) -> bool {
    let id = format!("{}.{id}.Builder", cosmic_theme_bundle_config::NAME);
    let file = Config::new(&id, ThemeBuilder::VERSION);
    file.is_ok_and(|file| file.get::<ThemeBuilder>("base").is_ok())
}

pub fn wallpaper(mode: Mode) -> Option<Wallpaper> {
    let background = store().ok()?.display_background(mode).ok()?;
    cosmic_bg_config::Config::load(&background)
        .ok()
        .map(Wallpaper)
}

impl Wallpaper {
    /// Puts the wallpaper back.
    pub fn restore(&self, mode: Mode) -> Result<(), String> {
        let store = store()?;
        let background = say(store.display_background(mode))?;
        crate::wallpapers::write(&self.0, &background).map_err(|why| why.to_string())?;
        say(store.sync_active_background(mode)).map(drop)
    }
}

/// The name that a file suggests for the theme in it
pub fn name_in(file: &Path) -> Option<String> {
    if is_kind(file, "zip") {
        cosmic_theme_bundle_config::transfer::archive_name(file).ok()
    } else {
        Some(file.file_stem()?.to_str()?.to_owned())
    }
}

fn is_kind(file: &Path, kind: &str) -> bool {
    file.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(kind))
}

/// Adds a theme from a file: an archive, or only its parts as older versions of COSMIC wrote them.
pub fn import(file: &Path, name: &str) -> Result<(), String> {
    let store = store()?;
    if is_kind(file, "zip") {
        let name = Some(name).filter(|name| !name.is_empty());
        return say(store.import_archive(file, name)).map(drop);
    }
    let words = fs::read_to_string(file).map_err(|why| why.to_string())?;
    let parts: ThemeBuilder =
        ron::from_str(&words).map_err(|_| "This file isn’t a COSMIC theme.".to_owned())?;
    say(store.import_theme_builder(&parts, name)).map(drop)
}

pub fn export(mode: Mode, file: &Path) -> Result<(), String> {
    say(store()?.export_live_archive(mode, file)).map(drop)
}

// What a theme can choose from

/// The fonts of this computer: all, and those whose letters are equally wide
pub fn fonts() -> (Vec<String>, Vec<String>) {
    let mut fonts = iced::advanced::graphics::text::font_system()
        .write()
        .expect("nothing fails while it holds this");
    let (mut interface, mut monospace) = (Vec::new(), Vec::new());
    for face in fonts.raw().db().faces() {
        let Some((name, _)) = face.families.first() else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        let list = if face.monospaced {
            &mut monospace
        } else {
            &mut interface
        };
        list.push(name.clone());
    }
    for list in [&mut interface, &mut monospace] {
        list.sort_unstable();
        list.dedup();
    }
    (interface, monospace)
}

/// Sets of icons or pointers, each with COSMIC's name for it and its own
pub fn icon_themes(kind: IconKind) -> Vec<(String, String)> {
    let mut themes: Vec<(String, String)> = Vec::new();
    for folder in icon_folders() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let Ok(id) = entry.file_name().into_string() else {
                continue;
            };
            if themes.iter().any(|(other, _)| *other == id) {
                continue;
            }
            let index = fs::read_to_string(entry.path().join("index.theme"));
            let value = |name: &str| {
                let lines = index.as_ref().ok()?.lines();
                let mut found = lines.filter_map(|line| line.strip_prefix(name));
                found.next().map(|value| value.trim().to_owned())
            };
            let fits = match kind {
                IconKind::Pointers => entry.path().join("cursors").is_dir(),
                // A set that only has pointers says nothing about folders with icons
                IconKind::Icons => {
                    value("Directories=").is_some() && value("Hidden=").as_deref() != Some("true")
                }
            };
            if fits {
                let name = value("Name=").filter(|name| !name.is_empty());
                themes.push((id.clone(), name.unwrap_or(id)));
            }
        }
    }
    themes.sort_by_key(|(_, name)| name.to_lowercase());
    themes
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IconKind {
    Icons,
    Pointers,
}

fn icon_folders() -> Vec<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let own = env::var_os("XDG_DATA_HOME")
        .filter(|path| !path.is_empty())
        .map_or_else(|| home.join(".local/share"), PathBuf::from);
    let all = env::var_os("XDG_DATA_DIRS")
        .filter(|paths| !paths.is_empty())
        .unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    let shared = env::split_paths(&all).map(|path| path.join("icons"));
    [own.join("icons"), home.join(".icons")]
        .into_iter()
        .chain(shared)
        .collect()
}
