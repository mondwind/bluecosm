//! The to-do list of the hub, which is a file of its own.

use std::{fs, io, path::PathBuf};

use jiff::{ToSpan as _, civil::Date};
use serde::{Deserialize, Serialize};

use crate::config;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub words: String,
    pub is_done: bool,
    /// Such as "2026-12-24"
    day: Option<String>,
}

impl Entry {
    pub fn day(&self) -> Option<Date> {
        self.day.as_ref()?.parse().ok()
    }
}

#[derive(Debug, Default)]
pub struct Todo {
    entries: Vec<Entry>,
    /// The list as it was before what is done was cleared
    before: Option<Vec<Entry>>,
}

fn file() -> PathBuf {
    config::state_folder().join("bluecosm/todo.ron")
}

impl Todo {
    pub fn read() -> Self {
        let words = match fs::read_to_string(file()) {
            Ok(words) => words,
            Err(why) => {
                if why.kind() != io::ErrorKind::NotFound {
                    eprintln!("The to-do list can't be read: {why}");
                }
                return Self::default();
            }
        };
        let entries = ron::from_str(&words).unwrap_or_else(|why| {
            eprintln!("The to-do list can't be read: {why}");
            // It would be lost with the next change
            if let Err(why) = fs::copy(file(), file().with_extension("ron.unreadable")) {
                eprintln!("It couldn't be kept either: {why}");
            }
            Vec::new()
        });
        Self {
            entries,
            before: None,
        }
    }

    pub fn write(&self) -> io::Result<()> {
        let pretty = ron::ser::PrettyConfig::default();
        let words = ron::ser::to_string_pretty(&self.entries, pretty);
        config::write_whole(file(), &words.map_err(io::Error::other)?)
    }

    pub fn all(&self) -> &[Entry] {
        &self.entries
    }

    /// Puts something for this day at the top. False if there is nothing to add.
    pub fn add(&mut self, words: &str, day: Date) -> bool {
        let words = words.trim();
        if words.is_empty() {
            return false;
        }
        self.before = None;
        let entry = Entry {
            words: words.to_owned(),
            is_done: false,
            day: Some(day.to_string()),
        };
        self.entries.insert(0, entry);
        true
    }

    pub fn tick(&mut self, index: usize) {
        if let Some(entry) = self.entries.get_mut(index) {
            entry.is_done = !entry.is_done;
            self.before = None;
        }
    }

    /// Goes on to the next choice: today, tomorrow or no day.
    pub fn turn_day(&mut self, index: usize, today: Date) {
        let tomorrow = today.checked_add(1.day()).unwrap_or(today);
        if let Some(entry) = self.entries.get_mut(index) {
            let next = match entry.day() {
                Some(day) if day == today => Some(tomorrow),
                Some(day) if day == tomorrow => None,
                _ => Some(today),
            };
            entry.day = next.map(|day| day.to_string());
            self.before = None;
        }
    }

    pub fn done(&self) -> usize {
        self.entries.iter().filter(|entry| entry.is_done).count()
    }

    pub fn can_undo(&self) -> bool {
        self.before.is_some()
    }

    /// Clears what is done, or puts it back.
    pub fn clear_or_undo(&mut self) {
        if let Some(before) = self.before.take() {
            self.entries = before;
        } else {
            self.before = Some(self.entries.clone());
            self.entries.retain(|entry| !entry.is_done);
        }
    }

    /// Once the hub is closed, what was cleared in it can't come back.
    pub fn forget(&mut self) {
        self.before = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_done_can_be_cleared_and_put_back() {
        let today: Date = "2026-12-24".parse().unwrap();
        let mut todo = Todo::default();
        assert!(!todo.add("  ", today));
        assert!(todo.add("Water the plants", today));
        assert!(todo.add(" Book the cabin ", today));
        assert_eq!(todo.all()[0].words, "Book the cabin");
        todo.tick(1);
        todo.clear_or_undo();
        assert_eq!((todo.all().len(), todo.can_undo()), (1, true));
        todo.clear_or_undo();
        assert_eq!((todo.all().len(), todo.done()), (2, 1));
    }

    #[test]
    fn days_go_round() {
        let today: Date = "2026-12-31".parse().unwrap();
        let mut todo = Todo::default();
        todo.add("Ferry", today);
        todo.turn_day(0, today);
        assert_eq!(todo.all()[0].day(), "2027-01-01".parse().ok());
        todo.turn_day(0, today);
        assert_eq!(todo.all()[0].day(), None);
        todo.turn_day(0, today);
        assert_eq!(todo.all()[0].day(), Some(today));
    }
}
