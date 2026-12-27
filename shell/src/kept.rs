//! The files on the shelf of the hub. Only their addresses are kept, and the files stay where they are.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::config;

#[derive(Debug, Default)]
pub struct Kept {
    /// The newest is first
    files: Vec<PathBuf>,
    /// The files as they were before some were taken off
    before: Option<Vec<PathBuf>>,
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
        let files = ron::from_str(&words).unwrap_or_else(|why| {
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

    pub fn all(&self) -> &[PathBuf] {
        &self.files
    }

    pub fn add(&mut self, files: Vec<PathBuf>) {
        self.files.retain(|file| !files.contains(file));
        self.files.splice(0..0, files);
    }

    /// Takes off one that isn't there any more, for good.
    pub fn lose(&mut self, file: &Path) {
        self.files.retain(|it| it != file);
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
                self.files.retain(|file| !before.contains(file));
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
    use super::*;

    #[test]
    fn what_was_taken_off_comes_back() {
        let [one, two, three] = ["/a/one", "/a/two", "/a/three"].map(PathBuf::from);
        let mut kept = Kept::default();
        kept.add(vec![one.clone(), two.clone()]);
        kept.add(vec![two.clone()]);
        assert_eq!(kept.all(), [two.clone(), one.clone()], "it is there once");

        kept.take_off(&two);
        kept.add(vec![three.clone()]);
        assert_eq!(kept.all(), [three.clone(), one.clone()]);
        kept.clear_or_undo();
        assert_eq!(kept.all(), [three, two, one]);
        assert!(!kept.can_undo());

        kept.clear_or_undo();
        assert!(kept.all().is_empty() && kept.can_undo());
        kept.forget();
        assert!(!kept.can_undo());
    }
}
