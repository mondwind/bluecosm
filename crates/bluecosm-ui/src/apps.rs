//! Apps that are installed, their icons, and those that start when you log in.

use std::{
    collections::HashSet,
    fs, io,
    path::{Path, PathBuf},
    process::Command,
};

use freedesktop_desktop_entry::{
    DesktopEntry, desktop_entries, find_app_by_id, get_languages_from_env, unicase::Ascii,
};
use iced::widget::{image, svg};

use bluecosm_core::config::{icon_theme, user_folder};

/// An app, as its desktop file describes it
#[derive(Debug, Clone)]
pub struct App {
    /// The name of its file, without the ending
    pub id: String,
    pub name: String,
    pub icon: Option<Picture>,
    pub file: PathBuf,
    pub command: Option<String>,
    /// The kinds of files that it opens
    pub opens: Vec<String>,
    pub is_terminal: bool,
    /// Whether it stays out of menus, because it only does something for other apps
    pub is_hidden: bool,
    /// Its name there, if it is a Flatpak
    pub flatpak: Option<String>,
    /// Other words that find it
    pub also: Vec<String>,
    /// What its windows call themselves, if that isn't the name of its file
    pub class: Option<String>,
}

/// Resolves preferred desktop entry languages from an optional `BLUECOSM_LANG` override and
/// environment defaults. A valid override replaces the environment list completely so it matches
/// Fluent's loader behavior.
fn desktop_languages_from(override_val: Option<&str>, env_langs: Vec<String>) -> Vec<String> {
    if let Some(raw) = override_val {
        let trimmed = raw.trim();
        if !trimmed.is_empty()
            && !trimmed.eq_ignore_ascii_case("qps-ploc")
            && let Some(id) = crate::i18n::parse_posix_locale(trimmed)
        {
            let mut languages = Vec::new();
            let lang = id.language.as_str().to_owned();
            if let Some(region) = id.region {
                languages.push(format!("{lang}_{}", region.as_str()));
            }
            if !languages.contains(&lang) {
                languages.push(lang);
            }
            return languages;
        }
    }
    env_langs
}

/// Returns preferred desktop entry languages, honoring `BLUECOSM_LANG` when valid.
fn desktop_languages() -> Vec<String> {
    desktop_languages_from(
        std::env::var("BLUECOSM_LANG").ok().as_deref(),
        get_languages_from_env(),
    )
}

impl App {
    fn of(entry: &DesktopEntry, languages: &[String]) -> Self {
        let owned = |words: Option<Vec<&str>>| {
            let words = words.unwrap_or_default().into_iter();
            words
                .filter(|word| !word.is_empty())
                .map(str::to_owned)
                .collect::<Vec<_>>()
        };
        let categories = entry.categories().unwrap_or_default();
        let name = entry
            .name(languages)
            .map_or_else(|| entry.appid.clone(), |name| name.into_owned());
        let mut also = Vec::new();
        let mut push_unique = |word: &str| {
            let trimmed = word.trim();
            if !trimmed.is_empty() && trimmed != name && !also.iter().any(|it| it == trimmed) {
                also.push(trimmed.to_owned());
            }
        };
        let none: &[&str] = &[];
        for word in entry
            .generic_name(languages)
            .into_iter()
            .chain(entry.keywords(languages).unwrap_or_default())
            .chain(entry.name(none))
            .chain(entry.generic_name(none))
            .chain(entry.keywords(none).unwrap_or_default())
        {
            push_unique(&word);
        }
        Self {
            id: entry.appid.clone(),
            name,
            icon: entry.icon().and_then(named),
            file: entry.path.clone(),
            command: entry.exec().map(str::to_owned),
            opens: owned(entry.mime_type()),
            is_terminal: categories.contains(&"TerminalEmulator"),
            is_hidden: entry.no_display(),
            flatpak: entry.flatpak().map(str::to_owned),
            also,
            class: entry.startup_wm_class().map(str::to_owned),
        }
    }

    /// Whether it is only there for this user, and not a Flatpak
    pub fn is_own(&self) -> bool {
        // Homes can be behind a link, and the file may be named either way
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let real = home.as_ref().and_then(|home| fs::canonicalize(home).ok());
        let mut homes = home.iter().chain(&real);
        self.flatpak.is_none() && homes.any(|home| self.file.starts_with(home))
    }
}

/// The app that a window belongs to, by what the window says
pub fn of_window<'a>(apps: &'a [App], says: &str) -> Option<&'a App> {
    if says.is_empty() {
        return None;
    }
    let is = |name: &str| name.eq_ignore_ascii_case(says);
    let ways: [&dyn Fn(&App) -> bool; 4] = [
        &|app| is(&app.id),
        &|app| app.class.as_deref().is_some_and(is),
        // "Nautilus" for org.gnome.Nautilus
        &|app| app.id.rsplit('.').next().is_some_and(is),
        &|app| is(&app.name),
    ];
    // One that is in menus is more likely to be meant
    let find = |way: &&dyn Fn(&App) -> bool| {
        let mut fits: Vec<_> = apps.iter().filter(|app| way(app)).collect();
        fits.sort_by_key(|app| app.is_hidden);
        fits.first().copied()
    };
    ways.iter().find_map(find)
}

/// Starts an app, maybe with files. It outlives the program that started it.
pub fn launch(app: &App, files: &[PathBuf]) -> io::Result<()> {
    let start = |command: &mut Command| {
        let command = command.arg("launch").arg(&app.file).args(files);
        let done = command.stdin(std::process::Stdio::null()).status()?;
        if done.success() {
            Ok(())
        } else {
            Err(io::Error::other(format!("{} didn't start", app.id)))
        }
    };
    // In a scope of its own, which systemd keeps when this program starts again
    let mut scope = Command::new("systemd-run");
    scope.args(["--user", "--scope", "--quiet", "--collect"]);
    scope.args(["--slice=app.slice", "--", "gio"]);
    start(&mut scope).or_else(|_| start(&mut Command::new("gio")))
}

fn sort(apps: &mut [App]) {
    apps.sort_by_cached_key(|app| app.name.to_lowercase());
}

/// Every app that runs in COSMIC, by its name. It takes a moment, because it finds all icons.
pub fn all() -> Vec<App> {
    let languages = desktop_languages();
    let mut seen = HashSet::new();
    let mut apps: Vec<App> = desktop_entries(&languages)
        .iter()
        // The first one counts, which is the user's own if there is one
        .filter(|entry| seen.insert(entry.appid.clone()))
        .filter(|entry| {
            let has =
                |desktops: Option<Vec<&str>>| desktops.map(|desktops| desktops.contains(&"COSMIC"));
            entry.exec().is_some()
                && !entry.hidden()
                && entry.desktop_entry("X-CosmicApplet").is_none()
                && has(entry.only_show_in()) != Some(false)
                && has(entry.not_show_in()) != Some(true)
        })
        .map(|entry| App::of(entry, &languages))
        .collect();
    sort(&mut apps);
    apps
}

/// Something that COSMIC's panel or dock can show
#[derive(Debug, Clone)]
pub struct Applet {
    pub id: String,
    pub name: String,
    pub icon: Option<Picture>,
    /// Whether its icon takes the colour of the words around it
    pub is_plain: bool,
}

/// The applets for COSMIC's panel and dock, by their names
pub fn applets() -> Vec<Applet> {
    let languages = desktop_languages();
    let mut seen = HashSet::new();
    let mut applets: Vec<_> = desktop_entries(&languages)
        .iter()
        .filter(|entry| seen.insert(entry.appid.clone()))
        .filter(|entry| !entry.hidden() && entry.desktop_entry("X-CosmicApplet").is_some())
        .map(|entry| Applet {
            id: entry.appid.clone(),
            name: entry
                .name(&languages)
                .map_or_else(|| entry.appid.clone(), |name| name.into_owned()),
            icon: entry.icon().and_then(named),
            is_plain: entry.icon().is_some_and(|icon| icon.ends_with("-symbolic")),
        })
        .collect();
    applets.sort_by_cached_key(|applet| applet.name.to_lowercase());
    applets
}

fn start_folder() -> PathBuf {
    user_folder().join("autostart")
}

/// The apps that start when the user logs in
pub fn starting() -> Vec<App> {
    let languages = desktop_languages();
    let files = fs::read_dir(start_folder()).into_iter().flatten().flatten();
    let entries = files
        .map(|file| file.path())
        .filter(|file| file.extension().is_some_and(|kind| kind == "desktop"))
        .filter_map(|file| DesktopEntry::from_path(file, Some(&languages)).ok())
        .filter(|entry| !entry.hidden());
    let mut apps: Vec<App> = entries.map(|entry| App::of(&entry, &languages)).collect();
    sort(&mut apps);
    apps
}

/// Starts an app when the user logs in, from now on. A link does it, so an update changes it too.
pub fn start(app: &App) -> io::Result<()> {
    let folder = start_folder();
    fs::create_dir_all(&folder)?;
    let link = folder.join(format!("{}.desktop", app.id));
    // One that is turned off, or that leads nowhere any more
    if fs::symlink_metadata(&link).is_ok() {
        fs::remove_file(&link)?;
    }
    std::os::unix::fs::symlink(&app.file, link)
}

pub fn stop_starting(id: &str) -> io::Result<()> {
    fs::remove_file(start_folder().join(format!("{id}.desktop")))
}

/// Opens the first app that goes by one of these names, as a click on it in a menu does.
pub fn open_app(names: &[String]) -> io::Result<()> {
    let ui_languages = desktop_languages();
    let env_languages = get_languages_from_env();
    let mut lookup_languages = ui_languages.clone();
    for lang in &env_languages {
        if !lookup_languages.contains(lang) {
            lookup_languages.push(lang.clone());
        }
    }
    let entries = desktop_entries(&lookup_languages);
    let by_name = |name: &String| {
        let is_it = |entry: &&DesktopEntry| {
            entry.exec().is_some()
                && (entry.name(&ui_languages).is_some_and(|it| it == *name)
                    || entry.name(&env_languages).is_some_and(|it| it == *name))
        };
        entries.iter().find(is_it)
    };
    let by_id = |name: &String| find_app_by_id(&entries, Ascii::new(name));
    let app = names
        .iter()
        .find_map(|name| by_id(name).or_else(|| by_name(name)));
    let Some(app) = app else {
        // Many come from programs that aren't apps
        return Ok(());
    };
    let done = Command::new("gio").arg("launch").arg(&app.path).status()?;
    if done.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!("{} didn't start", app.appid)))
    }
}

/// The icon of an app
#[derive(Debug, Clone)]
pub enum Picture {
    Svg(svg::Handle),
    Image(image::Handle),
}

/// The icon for an app that goes by one of these names. It takes a moment, because it may look
/// through all apps.
pub fn icon(names: &[String]) -> Option<Picture> {
    let entries = desktop_entries(&[]);
    let known = names
        .iter()
        .filter_map(|name| find_app_by_id(&entries, Ascii::new(name))?.icon());
    known
        .chain(names.iter().map(String::as_str))
        .find_map(named)
}

pub fn named(icon: &str) -> Option<Picture> {
    if icon.starts_with('/') {
        return open(Path::new(icon));
    }
    let look = |theme: &str| {
        freedesktop_icons::lookup(icon)
            .with_size(48)
            .with_theme(theme)
            .find()
    };
    open(&look(&icon_theme()).or_else(|| look("hicolor"))?)
}

pub fn open(file: &Path) -> Option<Picture> {
    if file.extension().is_some_and(|kind| kind == "svg") {
        return Some(Picture::Svg(svg::Handle::from_path(file)));
    }
    let picture = ::image::open(file)
        .inspect_err(|why| eprintln!("{} can't be shown: {why}", file.display()))
        .ok()?;
    let picture = picture.into_rgba8();
    let handle = image::Handle::from_rgba(picture.width(), picture.height(), picture.into_raw());
    Some(Picture::Image(handle))
}

#[cfg(test)]
mod tests {
    use super::desktop_languages_from;

    #[test]
    fn valid_override_stops_env_fallback() {
        let env = vec!["de_DE".to_owned(), "de".to_owned()];
        assert_eq!(desktop_languages_from(Some("en"), env), vec!["en"]);

        let env = vec!["en_US".to_owned(), "en".to_owned()];
        assert_eq!(
            desktop_languages_from(Some("de_AT"), env),
            vec!["de_AT", "de"]
        );
    }

    #[test]
    fn blank_pseudo_or_missing_override_keeps_env() {
        let env = vec!["fr_FR".to_owned(), "fr".to_owned()];
        assert_eq!(desktop_languages_from(None, env.clone()), env);
        assert_eq!(desktop_languages_from(Some(""), env.clone()), env);
        assert_eq!(desktop_languages_from(Some("  "), env.clone()), env);
        assert_eq!(desktop_languages_from(Some("qps-ploc"), env.clone()), env);
        assert_eq!(desktop_languages_from(Some("C"), env.clone()), env);
    }
}
