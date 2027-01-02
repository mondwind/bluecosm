// SPDX-License-Identifier: GPL-3.0-only
//! Iced-facing theme API wrapping `bluecosm_core::theme::palette`.

use std::{
    env, fs,
    path::{Path, PathBuf},
};

use cosmic_theme::FontConfig;
pub use cosmic_theme::{Density, Roundness, ThemeBuilder};
pub use cosmic_theme_bundle_config::Mode;

pub use bluecosm_core::theme::palette::{
    Corners, Glass, Looks, TEXT_SCALES, ThemeInUse, changed, folders, reset_all, say, store,
};

use crate::{kit::Colors, look};

/// How round the corners of a theme are.
pub fn roundness(parts: &ThemeBuilder) -> Roundness {
    parts.corner_radii.into()
}

/// A font in its usual form.
pub fn font(name: &str) -> FontConfig {
    FontConfig::new(name)
}

/// The look of the theme for dark or for light mode.
pub fn look(dark: bool) -> Colors {
    bluecosm_core::theme::palette::palette(dark).into()
}

/// Converts a [`ThemeInUse`] into iced [`Colors`].
pub fn theme_look(theme: &ThemeInUse) -> Colors {
    theme.palette().into()
}

/// A theme to choose.
#[derive(Debug, Clone)]
pub struct Card {
    pub id: String,
    pub name: String,
    pub in_use: bool,
    pub own: bool,
    pub removable: bool,
    pub look: Colors,
}

#[derive(Debug, Clone, Default)]
pub struct Cards {
    pub dark: Vec<Card>,
    pub light: Vec<Card>,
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

/// A wallpaper, to put back.
#[derive(Debug, Clone)]
pub struct Wallpaper(cosmic_bg_config::Config);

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
        let is_same = |one: &cosmic_theme_bundle_config::Bundle,
                       other: &cosmic_theme_bundle_config::Bundle| {
            one.slug == other.slug || (one.mode == other.mode && one.name == other.name)
        };
        let mut own = Vec::new();
        for bundle in bundles.extract_if(.., |bundle| bundle.mode == mode) {
            own.push(bundle);
        }
        let new: Vec<_> = installed
            .iter()
            .filter(|bundle| bundle.mode == mode && !own.iter().any(|other| is_same(bundle, other)))
            .cloned()
            .collect();
        let mut deck: Vec<Card> = own
            .into_iter()
            .chain(new)
            .filter_map(|bundle| {
                let used = bundle.name == in_use.name;
                let card_look = if used {
                    theme_look(&in_use)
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
                    look: card_look,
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
                look: theme_look(&in_use),
            });
        }
        deck.sort_by(|one, other| (&one.name, &one.id).cmp(&(&other.name, &other.id)));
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

pub fn choose(id: &str) -> Result<(), String> {
    say(store()?.activate(id))?;
    keep_dressed()
}

fn keep_dressed() -> Result<(), String> {
    if bluecosm_core::theme::gnome::is_on() {
        bluecosm_core::theme::gnome::dress().map_err(|why| why.to_string())?;
    }
    Ok(())
}

pub fn choose_named(mode: Mode, name: &str) -> Result<(), String> {
    let bundles = say(store()?.bundles())?;
    let bundle = bundles
        .iter()
        .find(|bundle| bundle.mode == mode && bundle.name == name)
        .ok_or_else(|| crate::fl!("common-error-theme-missing", name = name))?;
    choose(&bundle.slug)
}

pub fn rename(id: &str, name: &str) -> Result<(), String> {
    say(store()?.rename(id, name)).map(drop)
}

pub fn remove(id: &str) -> Result<(), String> {
    say(store()?.delete(id))
}

pub fn save_as(mode: Mode, name: &str) -> Result<(), String> {
    say(store()?.save_live_as(mode, name)).map(drop)
}

pub fn reset(mode: Mode) -> Result<(), String> {
    reset_all(mode)?;
    keep_dressed()
}

pub fn wallpaper(mode: Mode) -> Option<Wallpaper> {
    let background = store().ok()?.display_background(mode).ok()?;
    cosmic_bg_config::Config::load(&background)
        .ok()
        .map(Wallpaper)
}

impl Wallpaper {
    pub fn restore(&self, mode: Mode) -> Result<(), String> {
        let store = store()?;
        let background = say(store.display_background(mode))?;
        bluecosm_core::hardware::wallpapers::write(&self.0, &background)
            .map_err(|why| why.to_string())?;
        say(store.sync_active_background(mode)).map(drop)
    }
}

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

pub fn import(file: &Path, name: &str) -> Result<(), String> {
    let store = store()?;
    if is_kind(file, "zip") {
        let name = Some(name).filter(|name| !name.is_empty());
        return say(store.import_archive(file, name)).map(drop);
    }
    let words = fs::read_to_string(file).map_err(|why| why.to_string())?;
    let parts: ThemeBuilder =
        ron::from_str(&words).map_err(|_| crate::fl!("common-error-theme-invalid"))?;
    say(store.import_theme_builder(&parts, name)).map(drop)
}

pub fn export(mode: Mode, file: &Path) -> Result<(), String> {
    say(store()?.export_live_archive(mode, file)).map(drop)
}

/// The fonts of this computer: all, and those whose letters are equally wide.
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

/// Sets of icons or pointers, each with COSMIC's name for it and its own.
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
