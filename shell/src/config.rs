//! COSMIC keeps each setting in a small file of its own. COSMIC's programs watch these
//! files, so a change made here takes effect in them right away.

use std::{env, fs, io, path::PathBuf};

pub const DARK_MODE: Setting = Setting("com.system76.CosmicTheme.Mode", "is_dark", true);
pub const DO_NOT_DISTURB: Setting =
    Setting("com.system76.CosmicNotifications", "do_not_disturb", false);

/// An on/off setting: the program it belongs to, its name and COSMIC's default.
#[derive(Debug, Clone, Copy)]
pub struct Setting(&'static str, &'static str, bool);

impl Setting {
    fn user_file(self) -> PathBuf {
        self.file_in(user_folder())
    }

    fn file_in(self, root: PathBuf) -> PathBuf {
        root.join("cosmic").join(self.0).join("v1").join(self.1)
    }

    pub fn read(self) -> bool {
        [self.user_file(), self.file_in("/usr/share".into())]
            .into_iter()
            .find_map(|file| fs::read_to_string(file).ok()?.trim().parse().ok())
            .unwrap_or(self.2)
    }

    pub fn write(self, on: bool) -> io::Result<()> {
        write_whole(self.user_file(), &on.to_string())
    }
}

/// Where programs keep the user's settings
pub fn user_folder() -> PathBuf {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"))
}

/// Replaces the file in one step, so a program that is watching never reads half of it.
pub fn write_whole(file: PathBuf, words: &str) -> io::Result<()> {
    let folder = file.parent().expect("the file is inside a folder");
    fs::create_dir_all(folder)?;
    let new = folder.join(format!(".bluecosm-{}", std::process::id()));
    fs::write(&new, words)?;
    fs::rename(new, file)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_the_file_cosmic_reads() {
        let root = env::temp_dir().join(format!("bluecosm-shell-{}", std::process::id()));
        let file = DARK_MODE.file_in(root.clone());
        assert!(file.ends_with("cosmic/com.system76.CosmicTheme.Mode/v1/is_dark"));
        write_whole(file.clone(), "false").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "false");
        write_whole(file.clone(), "true").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "true");
        assert_eq!(fs::read_dir(file.parent().unwrap()).unwrap().count(), 1);
        fs::remove_dir_all(root).unwrap();
    }
}
