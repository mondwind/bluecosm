//! Which app opens what, in the files that every desktop shares. They are called `mimeapps.list`.

use std::{
    collections::HashMap,
    env, fs, io,
    path::{Path, PathBuf},
};

use cosmic_settings_config::shortcuts::{SystemActions, action::System};

use crate::apps::App;
use bluecosm_core::config::{self, user_folder, write_whole};

const CHOSEN: &str = "[Default Applications]";
const SHORTCUTS: &str = "com.system76.CosmicSettings.Shortcuts";
const ACTIONS: &str = "system_actions";

/// What an app can be the default for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Web,
    Files,
    Mail,
    Music,
    Video,
    Photos,
    Calendar,
    Terminal,
    Text,
}

impl Role {
    pub const ALL: [Self; 9] = [
        Self::Web,
        Self::Files,
        Self::Mail,
        Self::Music,
        Self::Video,
        Self::Photos,
        Self::Calendar,
        Self::Terminal,
        Self::Text,
    ];

    pub fn name(self) -> String {
        match self {
            Self::Web => crate::fl!("common-role-web"),
            Self::Files => crate::fl!("common-role-files"),
            Self::Mail => crate::fl!("common-role-mail"),
            Self::Music => crate::fl!("common-role-music"),
            Self::Video => crate::fl!("common-role-video"),
            Self::Photos => crate::fl!("common-role-photos"),
            Self::Calendar => crate::fl!("common-role-calendar"),
            Self::Terminal => crate::fl!("common-role-terminal"),
            Self::Text => crate::fl!("common-role-text"),
        }
    }

    /// What it opens
    pub fn things(self) -> String {
        match self {
            Self::Web => crate::fl!("common-role-things-web"),
            Self::Files => crate::fl!("common-role-things-files"),
            Self::Mail => crate::fl!("common-role-things-mail"),
            Self::Music => crate::fl!("common-role-things-music"),
            Self::Video => crate::fl!("common-role-things-video"),
            Self::Photos => crate::fl!("common-role-things-photos"),
            Self::Calendar => crate::fl!("common-role-things-calendar"),
            Self::Terminal => crate::fl!("common-role-things-terminal"),
            Self::Text => crate::fl!("common-role-things-text"),
        }
    }

    /// The kinds of files that tell which apps can do it. The first one with a default counts.
    fn signs(self) -> &'static [&'static str] {
        match self {
            Self::Web => &["x-scheme-handler/http"],
            Self::Files => &["inode/directory"],
            Self::Mail => &["x-scheme-handler/mailto"],
            Self::Music => &["audio/mpeg", "application/ogg", "audio/x-flac", "video/mp4"],
            Self::Video => &["video/mp4"],
            Self::Photos => &["image/png"],
            Self::Calendar => &["text/calendar"],
            Self::Terminal => &[
                "x-scheme-handler/terminal",
                "application/x-terminal-emulator",
            ],
            Self::Text => &["text/plain"],
        }
    }

    /// The kinds of files that change with it
    fn kinds(self) -> Vec<String> {
        let (all, more): (_, &[&str]) = match self {
            Self::Web => (
                None,
                &[
                    "text/html",
                    "application/xhtml+xml",
                    "x-scheme-handler/chrome",
                    "x-scheme-handler/http",
                    "x-scheme-handler/https",
                ],
            ),
            Self::Music => (
                Some("audio/"),
                &[
                    "application/ogg",
                    "application/x-cue",
                    "application/x-ogg",
                    "audio/mpeg",
                    "audio/mp3",
                    "x-content/audio-cdda",
                ],
            ),
            Self::Video => (Some("video/"), &[]),
            Self::Photos => (Some("image/"), &[]),
            Self::Text => (None, &["application/x-zerosize", "text/plain"]),
            Self::Files | Self::Mail | Self::Calendar | Self::Terminal => (None, self.signs()),
        };
        let known = all.map(|start| {
            let kinds = shared("mime/types").flat_map(|words| {
                let kinds = words.lines().filter(|kind| kind.starts_with(start));
                kinds.map(str::to_owned).collect::<Vec<_>>()
            });
            kinds.collect::<Vec<_>>()
        });
        let mut kinds = known.unwrap_or_default();
        kinds.extend(more.iter().map(|kind| (*kind).to_owned()));
        kinds.sort_unstable();
        kinds.dedup();
        kinds
    }
}

/// The folders in a variable, or the usual ones
fn folders(variable: &str, usual: &str) -> Vec<PathBuf> {
    let folders = env::var_os(variable).filter(|folders| !folders.is_empty());
    let folders = folders.unwrap_or_else(|| usual.into());
    env::split_paths(&folders).collect()
}

fn data_folders() -> Vec<PathBuf> {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    let own = folders(
        "XDG_DATA_HOME",
        &home.join(".local/share").to_string_lossy(),
    );
    let shared = folders("XDG_DATA_DIRS", "/usr/local/share:/usr/share");
    own.into_iter().chain(shared).collect()
}

/// What this file says in every folder that has it
fn shared(file: &'static str) -> impl Iterator<Item = String> {
    let folders = data_folders().into_iter();
    folders.filter_map(move |folder| fs::read_to_string(folder.join(file)).ok())
}

/// What one of the files says: the apps for each kind, by their names
#[derive(Debug, Default)]
struct List {
    chosen: HashMap<String, Vec<String>>,
    added: HashMap<String, Vec<String>>,
    removed: HashMap<String, Vec<String>>,
}

impl List {
    fn read(words: &str) -> Self {
        let mut list = Self::default();
        let mut section = "";
        for line in words.lines().map(str::trim) {
            if line.starts_with('[') {
                section = line;
                continue;
            }
            let part = match section {
                CHOSEN => &mut list.chosen,
                "[Added Associations]" => &mut list.added,
                "[Removed Associations]" => &mut list.removed,
                _ => continue,
            };
            let Some((kind, apps)) = line.split_once('=').filter(|_| !line.starts_with('#')) else {
                continue;
            };
            let apps = apps.split(';').map(str::trim).filter(|app| !app.is_empty());
            let apps = apps.map(|app| app.strip_suffix(".desktop").unwrap_or(app).to_owned());
            part.insert(kind.trim().to_owned(), apps.collect());
        }
        list
    }
}

/// Which app opens what
#[derive(Debug, Default)]
pub struct Defaults {
    /// The files, the most important one first
    lists: Vec<List>,
}

impl Defaults {
    pub fn read() -> Self {
        let mut places = vec![user_folder()];
        places.extend(folders("XDG_CONFIG_DIRS", "/etc/xdg"));
        let applications = data_folders().into_iter();
        places.extend(applications.map(|folder| folder.join("applications")));
        let names = ["cosmic-mimeapps.list", "mimeapps.list"];
        let files = places
            .iter()
            .flat_map(|place| names.map(|name| place.join(name)));
        let words = files.filter_map(|file| fs::read_to_string(file).ok());
        Self {
            lists: words.map(|words| List::read(&words)).collect(),
        }
    }

    /// The app that somebody chose for this kind
    fn chosen<'a>(&self, apps: &'a [App], kind: &str) -> Option<&'a App> {
        let names = self.lists.iter().filter_map(|list| list.chosen.get(kind));
        names
            .flatten()
            .find_map(|name| apps.iter().find(|app| app.id == *name))
    }

    /// The apps that can open this kind
    fn able<'a>(&self, apps: &'a [App], kind: &str) -> Vec<&'a App> {
        let says = |app: &App| {
            for list in &self.lists {
                let has = |part: &HashMap<String, Vec<String>>| {
                    part.get(kind).is_some_and(|names| names.contains(&app.id))
                };
                if has(&list.added) {
                    return true;
                } else if has(&list.removed) {
                    return false;
                }
            }
            app.opens.iter().any(|known| known == kind)
        };
        apps.iter().filter(|app| says(app)).collect()
    }

    /// The apps to choose from for any of these kinds, and the place of the one in use
    fn choices<'a>(&self, apps: &'a [App], kinds: &[&str]) -> (Vec<&'a App>, Option<usize>) {
        let chosen = kinds.iter().find_map(|kind| self.chosen(apps, kind));
        let mut able: Vec<&App> = Vec::new();
        for app in kinds.iter().flat_map(|kind| self.able(apps, kind)) {
            let is_there = able.iter().any(|known| known.id == app.id);
            if !is_there && !app.is_hidden {
                able.push(app);
            }
        }
        able.extend(chosen.filter(|app| !able.iter().any(|known| known.id == app.id)));
        able.sort_by_cached_key(|app| app.name.to_lowercase());
        let place = chosen.and_then(|chosen| able.iter().position(|app| app.id == chosen.id));
        let place = place.or((!able.is_empty()).then_some(0));
        (able, place)
    }

    pub fn for_role<'a>(&self, apps: &'a [App], role: Role) -> (Vec<&'a App>, Option<usize>) {
        if role != Role::Terminal {
            return self.choices(apps, role.signs());
        }
        let terminals = apps.iter().filter(|app| app.is_terminal && !app.is_hidden);
        let terminals: Vec<&App> = terminals.collect();
        let place = |id: &str| terminals.iter().position(|app| app.id == id);
        let chosen = role.signs().iter();
        let chosen = chosen.filter_map(|kind| self.chosen(apps, kind));
        let chosen = chosen.map(|app| app.id.as_str());
        let in_use = chosen
            .chain(["com.system76.CosmicTerm"])
            .find_map(place)
            .or((!terminals.is_empty()).then_some(0));
        (terminals, in_use)
    }

    /// The apps for files of this type, and what those files are. None if nobody knows the type.
    pub fn for_type<'a>(
        &self,
        apps: &'a [App],
        ending: &str,
    ) -> Option<(String, Vec<&'a App>, Option<usize>)> {
        let globs: Vec<String> = shared("mime/globs2").collect();
        let kind = kind_of(globs.iter().flat_map(|words| words.lines()), ending)?;
        let family: Vec<String> = shared("mime/subclasses").collect();
        let kinds = with_parents(family.iter().flat_map(|words| words.lines()), &kind);
        let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
        let (apps, place) = self.choices(apps, &kinds);
        Some((kind, apps, place))
    }
}

/// The kind of files with this ending. The heaviest rule counts.
fn kind_of<'a>(globs: impl Iterator<Item = &'a str>, ending: &str) -> Option<String> {
    let ending = ending.to_lowercase();
    let mut best: Option<(u32, &str)> = None;
    for glob in globs {
        let mut parts = glob.split(':');
        let (Some(weight), Some(kind), Some(pattern)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let Some(known) = pattern.strip_prefix("*.") else {
            continue;
        };
        let weight = weight.parse().unwrap_or(0);
        if known.to_lowercase() == ending && best.is_none_or(|(most, _)| weight > most) {
            best = Some((weight, kind));
        }
    }
    best.map(|(_, kind)| kind.to_owned())
}

/// This kind and what it is a kind of, since apps for that can open it too
fn with_parents<'a>(family: impl Iterator<Item = &'a str>, kind: &str) -> Vec<String> {
    let family: Vec<_> = family.filter_map(|line| line.split_once(' ')).collect();
    let mut kinds = vec![kind.to_owned()];
    let mut next = 0;
    while let Some(kind) = kinds.get(next).cloned() {
        let parents = family.iter().filter(|(child, _)| *child == kind);
        let mut parents: Vec<&str> = parents.map(|(_, parent)| *parent).collect();
        if kind.starts_with("text/") {
            parents.push("text/plain");
        }
        for parent in parents {
            if !kinds.iter().any(|known| known == parent) {
                kinds.push(parent.to_owned());
            }
        }
        next += 1;
    }
    kinds
}

/// How it was before a choice
#[derive(Debug, Clone)]
pub struct Before {
    /// None if there was no file
    words: Option<String>,
    /// The commands of the shortcuts, if they changed too
    actions: Option<SystemActions>,
}

fn file() -> PathBuf {
    let file = user_folder().join("mimeapps.list");
    // It may be a link to where somebody keeps their settings
    fs::canonicalize(&file).unwrap_or(file)
}

fn save(file: &Path, words: &str) -> io::Result<()> {
    write_whole(file.to_owned(), words)
}

/// Opens everything that belongs to this role with an app from now on.
pub fn choose(role: Role, app: &App) -> io::Result<Before> {
    let mut before = choose_for(&role.kinds(), app)?;
    if let (Role::Terminal, Some(command)) = (role, &app.command) {
        let mut actions: SystemActions = config::read(SHORTCUTS, ACTIONS).unwrap_or_default();
        before.actions = Some(actions.clone());
        actions.insert(System::Terminal, command.clone());
        config::write(SHORTCUTS, ACTIONS, &actions)?;
    }
    Ok(before)
}

/// Opens these kinds of files with an app from now on.
pub fn choose_for(kinds: &[String], app: &App) -> io::Result<Before> {
    let file = file();
    let words = match fs::read_to_string(&file) {
        Ok(words) => Some(words),
        Err(why) if why.kind() == io::ErrorKind::NotFound => None,
        Err(why) => return Err(why),
    };
    let new = with_choice(words.as_deref().unwrap_or_default(), kinds, &app.id);
    save(&file, &new)?;
    Ok(Before {
        words,
        actions: None,
    })
}

/// Puts everything back to how it was.
pub fn undo(before: &Before) -> io::Result<()> {
    if let Some(actions) = &before.actions {
        config::write(SHORTCUTS, ACTIONS, actions)?;
    }
    match &before.words {
        Some(words) => save(&file(), words),
        None => fs::remove_file(file()),
    }
}

/// The words of the file with this app for these kinds. All else in it stays as it is.
fn with_choice(words: &str, kinds: &[String], id: &str) -> String {
    let choices = kinds.iter().map(|kind| format!("{kind}={id}.desktop"));
    let mut lines: Vec<String> = Vec::new();
    let mut is_inside = false;
    // Where the choices go: after the last one that is there
    let mut end = None;
    for line in words.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            is_inside = trimmed == CHOSEN;
        }
        let kind = trimmed.split_once('=').map(|(kind, _)| kind.trim());
        if is_inside && kind.is_some_and(|kind| kinds.iter().any(|new| new == kind)) {
            continue;
        }
        lines.push(line.to_owned());
        if is_inside && !trimmed.is_empty() {
            end = Some(lines.len());
        }
    }
    let end = end.unwrap_or_else(|| {
        if lines.last().is_some_and(|line| !line.is_empty()) {
            lines.push(String::new());
        }
        lines.push(CHOSEN.to_owned());
        lines.len()
    });
    lines.splice(end..end, choices);
    lines.join("\n") + "\n"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, opens: &[&str]) -> App {
        App {
            id: id.to_owned(),
            name: id.to_owned(),
            icon: None,
            file: PathBuf::new(),
            command: None,
            opens: opens.iter().map(|kind| (*kind).to_owned()).collect(),
            is_terminal: false,
            is_hidden: false,
            flatpak: None,
            also: Vec::new(),
            class: None,
        }
    }

    #[test]
    fn changes_only_the_choices() {
        let kinds = ["text/html".to_owned(), "x-scheme-handler/http".to_owned()];
        let new =
            "[Default Applications]\ntext/html=zen.desktop\nx-scheme-handler/http=zen.desktop\n";
        assert_eq!(with_choice("", &kinds, "zen"), new);
        assert_eq!(with_choice(new, &kinds, "zen"), new);
        let old = "# mine\n[Default Applications]\ntext/html = firefox.desktop;\nimage/png=eye.desktop\n\n\
                   [Added Associations]\ntext/html=edit.desktop;\n";
        let words = with_choice(old, &kinds, "zen");
        assert_eq!(
            words,
            "# mine\n[Default Applications]\nimage/png=eye.desktop\ntext/html=zen.desktop\n\
             x-scheme-handler/http=zen.desktop\n\n[Added Associations]\ntext/html=edit.desktop;\n"
        );
    }

    #[test]
    fn the_first_installed_choice_counts() {
        let apps = [
            app("a", &["text/plain"]),
            app("b", &["text/plain"]),
            app("c", &[]),
        ];
        let list = |words: &str| List::read(words);
        let defaults = Defaults {
            lists: vec![
                list("[Default Applications]\ntext/plain=gone.desktop;b.desktop;\n"),
                list(
                    "[Default Applications]\ntext/plain=a.desktop\n[Added Associations]\ntext/plain=c.desktop\n",
                ),
            ],
        };
        let (able, place) = defaults.choices(&apps, &["text/plain"]);
        assert_eq!((able.len(), place), (3, Some(1)));
        let removed = "[Removed Associations]\ntext/plain=a.desktop;\n";
        let defaults = Defaults {
            lists: vec![list(removed)],
        };
        let (able, place) = defaults.choices(&apps, &["text/plain"]);
        assert_eq!((able[0].id.as_str(), able.len(), place), ("b", 1, Some(0)));
        assert_eq!(defaults.choices(&apps, &["image/png"]).1, None);
    }

    #[test]
    fn knows_a_file_by_its_ending() {
        let globs = [
            "50:application/pdf:*.pdf",
            "50:application/x-gzpdf:*.pdf.gz",
            "10:text/x-other:*.md",
            "50:text/markdown:*.MD:cs",
        ];
        assert_eq!(
            kind_of(globs.into_iter(), "PDF").as_deref(),
            Some("application/pdf")
        );
        assert_eq!(
            kind_of(globs.into_iter(), "md").as_deref(),
            Some("text/markdown")
        );
        assert_eq!(kind_of(globs.into_iter(), "gz"), None);
        let family = ["text/markdown text/x-words", "a/b c/d"];
        let kinds = with_parents(family.into_iter(), "text/markdown");
        assert_eq!(kinds, ["text/markdown", "text/x-words", "text/plain"]);
    }
}
