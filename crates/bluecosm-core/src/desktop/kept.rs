//! The files on the shelf of the hub. Only their addresses are kept, and the files stay where they are.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::config;
use crate::desktop::hub_config::Keep;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct File {
    path: PathBuf,
    /// When it was put here, in seconds since 1970
    since: i64,
}

#[derive(Debug, Default)]
pub struct Kept {
    /// The newest is first
    files: Vec<File>,
    /// The files as they were before some were taken off
    before: Option<Vec<File>>,
}

fn file() -> PathBuf {
    config::state_folder().join("bluecosm/shelf.ron")
}

impl Kept {
    pub fn read() -> Self {
        let words = match fs::read_to_string(file()) {
            Ok(words) => words,
            Err(why) => {
                if why.kind() != io::ErrorKind::NotFound {
                    eprintln!("The shelf can't be read: {why}");
                }
                return Self::default();
            }
        };
        let files = ron::from_str(&words).or_else(|why| {
            // At first there were only addresses
            let files = ron::from_str::<Vec<PathBuf>>(&words).map_err(|_| why)?;
            let since = Timestamp::now().as_second();
            Ok(files.into_iter().map(|path| File { path, since }).collect())
        });
        let files = files.unwrap_or_else(|why: ron::error::SpannedError| {
            eprintln!("The shelf can't be read: {why}");
            Vec::new()
        });
        Self {
            files,
            before: None,
        }
    }

    pub fn write(&self) -> io::Result<()> {
        let pretty = ron::ser::PrettyConfig::default();
        let words = ron::ser::to_string_pretty(&self.files, pretty);
        config::write_whole(file(), &words.map_err(io::Error::other)?)
    }

    pub fn all(&self) -> impl Iterator<Item = &PathBuf> {
        self.files.iter().map(|file| &file.path)
    }

    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    pub fn add(&mut self, files: Vec<PathBuf>, now: Timestamp) {
        self.files.retain(|file| !files.contains(&file.path));
        let since = now.as_second();
        let files = files.into_iter().map(|path| File { path, since });
        self.files.splice(0..0, files);
    }

    /// Takes off what was here for long enough, and says whether anything was.
    pub fn tidy(&mut self, keep: Keep, now: Timestamp) -> bool {
        let count = self.files.len();
        if let Some(oldest) = keep.oldest(now) {
            self.files.retain(|file| file.since > oldest.as_second());
        }
        self.files.len() < count
    }

    /// Takes off one that isn't there any more, for good.
    pub fn lose(&mut self, file: &Path) {
        self.files.retain(|it| it.path != file);
    }

    pub fn take_off(&mut self, file: &Path) {
        self.before.get_or_insert_with(|| self.files.clone());
        self.lose(file);
    }

    pub fn can_undo(&self) -> bool {
        self.before.is_some()
    }

    /// Takes all of them off, or puts back what was taken off.
    pub fn clear_or_undo(&mut self) {
        match self.before.take() {
            Some(before) => {
                // Something may have been added in the meantime
                self.files
                    .retain(|file| before.iter().all(|it| it.path != file.path));
                self.files.extend(before);
            }
            None => self.before = Some(std::mem::take(&mut self.files)),
        }
    }

    pub fn forget(&mut self) {
        self.before = None;
    }
}

#[cfg(test)]
mod tests {
    use jiff::SignedDuration;

    use super::*;

    #[test]
    fn what_was_taken_off_comes_back() {
        let [one, two, three] = ["/a/one", "/a/two", "/a/three"].map(PathBuf::from);
        let now = Timestamp::UNIX_EPOCH;
        let all = |kept: &Kept| kept.all().cloned().collect::<Vec<_>>();
        let mut kept = Kept::default();
        kept.add(vec![one.clone(), two.clone()], now);
        kept.add(vec![two.clone()], now);
        assert_eq!(all(&kept), [two.clone(), one.clone()], "it is there once");

        kept.take_off(&two);
        kept.add(vec![three.clone()], now);
        assert_eq!(all(&kept), [three.clone(), one.clone()]);
        kept.clear_or_undo();
        assert_eq!(all(&kept), [three, two, one]);
        assert!(!kept.can_undo());

        kept.clear_or_undo();
        assert!(kept.is_empty() && kept.can_undo());
        kept.forget();
        assert!(!kept.can_undo());
    }

    #[test]
    fn files_go_after_a_while() {
        let start = Timestamp::UNIX_EPOCH;
        let later = |seconds| start + SignedDuration::from_secs(seconds);
        let mut kept = Kept::default();
        kept.add(vec![PathBuf::from("/a/old")], start);
        kept.add(vec![PathBuf::from("/a/new")], later(1800));
        assert!(!kept.tidy(Keep::Always, later(1_000_000)));
        assert!(!kept.tidy(Keep::Hour, later(3599)));
        assert!(kept.tidy(Keep::Hour, later(3600)));
        assert!(kept.all().eq([Path::new("/a/new")]));
        assert!(kept.tidy(Keep::Day, later(1800 + 86_400)) && kept.is_empty());
    }
}
