//! Finds what someone types into the launcher: how well a name fits, how often an app was opened,
//! and files in the home folder.

use std::{
    collections::HashMap,
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use serde::{Deserialize, Serialize};

use crate::config;

/// More files than this aren't looked at, and no folder that is deeper
const MOST_FILES: usize = 60_000;
const DEEPEST: usize = 7;
/// Folders with more files than anybody made by hand
const DULL: [&str; 6] = [
    "node_modules",
    "target",
    "__pycache__",
    "venv",
    "vendor",
    "build",
];

/// The words in small letters, without accents, so that `cafe` finds `Café` and `ss` finds `ß`
pub fn plain(words: &str) -> String {
    let mut out = String::with_capacity(words.len());
    for letter in words.chars().flat_map(char::to_lowercase) {
        match letter {
            'à'..='å' => out.push('a'),
            'ç' => out.push('c'),
            'è'..='ë' => out.push('e'),
            'ì'..='ï' => out.push('i'),
            'ñ' => out.push('n'),
            'ò'..='ö' | 'ø' => out.push('o'),
            'ù'..='ü' => out.push('u'),
            'ý' | 'ÿ' => out.push('y'),
            'ß' => out.push_str("ss"),
            letter => out.push(letter),
        }
    }
    out
}

/// How well a name fits what was typed. Less is better, and None doesn't fit at all. Both have to
/// be `plain`.
pub fn fit(name: &str, typed: &str) -> Option<u32> {
    if name == typed {
        return Some(0);
    }
    if name.starts_with(typed) {
        return Some(1);
    }
    let breaks = |letter: char| !letter.is_alphanumeric();
    let starts = || {
        let mut before = ' ';
        name.char_indices().filter(move |(_, letter)| {
            let is_start = breaks(before) && !breaks(*letter);
            before = *letter;
            is_start
        })
    };
    if starts().any(|(at, _)| name[at..].starts_with(typed)) {
        return Some(2);
    }
    // Every word that was typed starts one of the name
    let mut parts = typed.split_whitespace();
    if typed.contains(' ') && parts.all(|part| starts().any(|(at, _)| name[at..].starts_with(part)))
    {
        return Some(3);
    }
    // "vsc" for Visual Studio Code
    let firsts: String = starts().map(|(_, letter)| letter).collect();
    if typed.chars().count() > 1 && firsts.starts_with(typed) {
        return Some(3);
    }
    (typed.chars().count() > 2 && name.contains(typed)).then_some(4)
}

/// How often apps were opened from the launcher and the dock, by their names
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Habits(HashMap<String, f32>);

impl Habits {
    fn file() -> PathBuf {
        config::state_folder().join("bluecosm/opened.ron")
    }

    pub fn read() -> Self {
        let words = fs::read_to_string(Self::file()).ok();
        words
            .and_then(|words| ron::from_str(&words).ok())
            .unwrap_or_default()
    }

    /// Counts an app that was opened. What was opened long ago counts less and less.
    pub fn opened(&mut self, app: &str) -> io::Result<()> {
        for times in self.0.values_mut() {
            *times *= 0.98;
        }
        self.0.retain(|_, times| *times > 0.05);
        *self.0.entry(app.to_owned()).or_default() += 1.0;
        let words = ron::to_string(self).map_err(io::Error::other)?;
        config::write_whole(Self::file(), &words)
    }

    pub fn of(&self, app: &str) -> f32 {
        self.0.get(app).copied().unwrap_or_default()
    }

    /// Apps that were opened, the most usual one first
    pub fn usual(&self) -> Vec<&str> {
        let mut apps: Vec<_> = self.0.iter().collect();
        apps.sort_by(|one, other| other.1.total_cmp(one.1).then(one.0.cmp(other.0)));
        apps.into_iter().map(|(app, _)| app.as_str()).collect()
    }
}

/// A file or a folder that can be opened
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub name: String,
    /// The name as `fit` wants it
    plain: String,
    pub is_folder: bool,
    pub changed: SystemTime,
}

/// The files in someone's home folder, except hidden ones. It takes a moment.
pub fn files(home: &Path) -> Vec<Found> {
    let mut found = Vec::new();
    // Folders near the top come first, in case there are too many files
    let mut folders = std::collections::VecDeque::from([(home.to_owned(), 0)]);
    while let Some((folder, deep)) = folders.pop_front() {
        let Ok(entries) = fs::read_dir(folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(name) = entry.file_name().into_string() else {
                continue;
            };
            // Links could lead around in circles
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if name.starts_with('.') || kind.is_symlink() {
                continue;
            }
            let is_folder = kind.is_dir();
            if is_folder && deep < DEEPEST && !DULL.contains(&name.as_str()) {
                folders.push_back((entry.path(), deep + 1));
            }
            let changed = entry.metadata().and_then(|it| it.modified());
            found.push(Found {
                path: entry.path(),
                plain: plain(&name),
                name,
                is_folder,
                changed: changed.unwrap_or(SystemTime::UNIX_EPOCH),
            });
            if found.len() >= MOST_FILES {
                return found;
            }
        }
    }
    found
}

/// The files that fit best, and of those the ones that changed last
pub fn best<'a>(files: &'a [Found], typed: &str, most: usize) -> Vec<(u32, &'a Found)> {
    let fits = files
        .iter()
        .filter_map(|file| Some((fit(&file.plain, typed)?, file)));
    let mut fits: Vec<_> = fits.collect();
    fits.sort_by(|(one, a), (other, b)| one.cmp(other).then(b.changed.cmp(&a.changed)));
    fits.truncate(most);
    fits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn better_names_come_first() {
        let fits = |name: &str, typed: &str| fit(&plain(name), &plain(typed));
        assert_eq!(fits("Files", "files"), Some(0));
        assert_eq!(fits("Calendar", "ca"), Some(1));
        assert_eq!(fits("Cabin packing list.md", "pack"), Some(2));
        assert_eq!(fits("Visual Studio Code", "vsc"), Some(3));
        assert_eq!(fits("Cabin in Norway", "nor cab"), Some(3));
        assert_eq!(fits("Thunderbird", "bird"), Some(4));
        assert_eq!(fits("Thunderbird", "ir"), None, "too little to go by");
        assert_eq!(fits("Café Müller", "cafe mu"), Some(1));
        assert_eq!(plain("Große Straße"), "grosse strasse");
        assert_eq!(fit(&plain("Schließen"), &plain("schliessen")), Some(0));
        assert_eq!(fits("Files", "mail"), None);
    }

    #[test]
    fn habits_change() {
        let mut habits = Habits::default();
        for (app, times) in [("a", 5.0), ("b", 2.0)] {
            habits.0.insert(app.to_owned(), times);
        }
        assert_eq!(habits.usual(), ["a", "b"]);
        assert_eq!(habits.of("c"), 0.0);
    }

    #[test]
    fn finds_files_but_no_hidden_ones() {
        let home = std::env::temp_dir().join(format!("bluecosm-finder-{}", std::process::id()));
        for file in [
            "Documents/Cabin list.md",
            ".config/cabin.ron",
            "code/node_modules/cabin/index.js",
        ] {
            config::write_whole(home.join(file), "").unwrap();
        }
        std::os::unix::fs::symlink(&home, home.join("again")).unwrap();
        let files = files(&home);
        let best = best(&files, "cabin", 9);
        let names: Vec<_> = best.iter().map(|(_, file)| file.name.as_str()).collect();
        assert_eq!(names, ["Cabin list.md"]);
        assert_eq!(files.iter().filter(|file| file.is_folder).count(), 3);
        fs::remove_dir_all(home).unwrap();
    }
}
