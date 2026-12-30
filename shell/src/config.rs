//! COSMIC keeps each setting in a small file of its own. COSMIC's programs watch these
//! files, so a change made here takes effect in them right away.

use std::{
    env, fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize, de::DeserializeOwned};

pub const DARK_MODE: Setting<bool> = Setting::new("com.system76.CosmicTheme.Mode", "is_dark", true);
pub const DO_NOT_DISTURB: Setting<bool> =
    Setting::new("com.system76.CosmicNotifications", "do_not_disturb", false);

pub(crate) const COMPOSITOR: &str = "com.system76.CosmicComp";
pub const SHAKE_TO_FIND: Setting<bool> = Setting::new(COMPOSITOR, "cursor_shake_to_find", true);
/// In pixels. None is the size that the system starts with.
pub const POINTER_SIZE: Setting<Option<u32>> = Setting::new(COMPOSITOR, "cursor_size", None);
pub const MAGNIFIER: Setting<Magnifier> = Setting::new(
    COMPOSITOR,
    "accessibility_zoom",
    Magnifier {
        start_on_login: false,
        show_overlay: true,
        increment: 50,
        view_moves: ViewMoves::Continuously,
        enable_mouse_zoom_shortcuts: true,
    },
);
pub const MONO_SOUND: Setting<bool> =
    Setting::new("com.system76.CosmicSettingsDaemon", "mono_sound", false);

pub const WORKSPACES: Setting<Workspaces> = Setting::new(
    COMPOSITOR,
    "workspaces",
    Workspaces {
        workspace_mode: WorkspaceMode::OutputBound,
        workspace_layout: WorkspaceLayout::Vertical,
        action_on_typing: OnTyping::None,
        workspace_wraparound: true,
    },
);
pub const ACTIVE_HINT: Setting<bool> = Setting::new(COMPOSITOR, "active_hint", true);
pub const FOCUS_FOLLOWS_CURSOR: Setting<bool> =
    Setting::new(COMPOSITOR, "focus_follows_cursor", false);
/// In milliseconds
pub const FOCUS_DELAY: Setting<u64> = Setting::new(COMPOSITOR, "focus_follows_cursor_delay", 250);
pub const CURSOR_FOLLOWS_FOCUS: Setting<bool> =
    Setting::new(COMPOSITOR, "cursor_follows_focus", false);
/// How close to an edge, in pixels, a window is pulled there. 0 leaves them alone.
pub const EDGE_PULL: Setting<u32> = Setting::new(COMPOSITOR, "edge_snap_threshold", 0);
pub const HEADERS: Setting<Headers> =
    Setting::new(COMPOSITOR, "decoration_preference", Headers::ServerSide);
const TOOLKIT: &str = "com.system76.CosmicTk";
pub const MAXIMIZE_BUTTON: Setting<bool> = Setting::new(TOOLKIT, "show_maximize", true);
pub const MINIMIZE_BUTTON: Setting<bool> = Setting::new(TOOLKIT, "show_minimize", true);

const SCREEN_KEYBOARD: &str = "com.system76.CosmicOSK";
pub const SCREEN_KEYBOARD_ALWAYS: Setting<bool> =
    Setting::for_this_computer(SCREEN_KEYBOARD, "always_shown", false);
pub const SCREEN_KEYBOARD_GAMEPAD: Setting<bool> =
    Setting::for_this_computer(SCREEN_KEYBOARD, "gamepad_shortcut", false);
pub const SCREEN_KEYBOARD_TEXT: Setting<bool> =
    Setting::for_this_computer(SCREEN_KEYBOARD, "ime_activation", false);

/// COSMIC's magnifier. The names are those in its file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Magnifier {
    pub start_on_login: bool,
    pub show_overlay: bool,
    /// How much each step zooms, in percent
    pub increment: u32,
    pub view_moves: ViewMoves,
    pub enable_mouse_zoom_shortcuts: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ViewMoves {
    OnEdge,
    Centered,
    Continuously,
}

/// How COSMIC's workspaces work. The names are those in its file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Workspaces {
    pub workspace_mode: WorkspaceMode,
    #[serde(default)]
    pub workspace_layout: WorkspaceLayout,
    #[serde(default)]
    pub action_on_typing: OnTyping,
    #[serde(default = "yes")]
    pub workspace_wraparound: bool,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum WorkspaceMode {
    /// Each display has its own
    OutputBound,
    Global,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum WorkspaceLayout {
    #[default]
    Vertical,
    Horizontal,
}

/// What typing in the overview of workspaces does
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum OnTyping {
    #[default]
    None,
    OpenLauncher,
    OpenApplications,
}

/// Who draws the title of a window, if the app can leave that to the system
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Headers {
    ClientSide,
    ServerSide,
}

/// A setting: the program it belongs to, its name and COSMIC's default.
#[derive(Debug, Clone, Copy)]
pub struct Setting<T> {
    program: &'static str,
    name: &'static str,
    default: T,
    /// Whether it is about this computer, so that it stays out of the user's settings
    local: bool,
}

impl<T> Setting<T> {
    pub(crate) const fn new(program: &'static str, name: &'static str, default: T) -> Self {
        Self {
            program,
            name,
            default,
            local: false,
        }
    }

    pub(crate) const fn for_this_computer(
        program: &'static str,
        name: &'static str,
        default: T,
    ) -> Self {
        Self {
            program,
            name,
            default,
            local: true,
        }
    }
}

impl<T> Setting<T> {
    /// Where the user's own choice is kept
    pub(crate) fn folder(self) -> PathBuf {
        let root = if self.local {
            state_folder()
        } else {
            user_folder()
        };
        root.join("cosmic").join(self.program).join("v1")
    }
}

impl<T: Copy + Serialize + DeserializeOwned> Setting<T> {
    /// What COSMIC starts with
    pub fn usual(self) -> T {
        self.default
    }

    fn user_file(self) -> PathBuf {
        self.folder().join(self.name)
    }

    fn file_in(self, root: PathBuf) -> PathBuf {
        root.join("cosmic")
            .join(self.program)
            .join("v1")
            .join(self.name)
    }

    pub fn read(self) -> T {
        read_first([self.user_file(), self.file_in("/usr/share".into())]).unwrap_or(self.default)
    }

    pub fn write(self, value: T) -> io::Result<()> {
        let words = ron::to_string(&value).map_err(io::Error::other)?;
        write_whole(self.user_file(), &words)
    }
}

fn read_first<T: DeserializeOwned>(files: impl IntoIterator<Item = PathBuf>) -> Option<T> {
    let mut files = files.into_iter();
    files.find_map(|file| ron::from_str(&fs::read_to_string(file).ok()?).ok())
}

/// A setting that isn't just a number or a choice, from the user or from the system
pub(crate) fn read<T: DeserializeOwned>(program: &str, name: &str) -> Option<T> {
    let folders = [user_folder(), "/usr/share".into()];
    read_first(folders.map(|folder| folder.join("cosmic").join(program).join("v1").join(name)))
}

/// What the user has changed. None if that is nothing, an error if it can't be read.
pub(crate) fn read_own<T: DeserializeOwned>(program: &str, name: &str) -> io::Result<Option<T>> {
    let folder = user_folder().join("cosmic").join(program).join("v1");
    match fs::read_to_string(folder.join(name)) {
        Ok(words) => ron::from_str(&words).map(Some).map_err(io::Error::other),
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(why) => Err(why),
    }
}

/// What the system sets up, whatever the user has changed
pub(crate) fn read_system<T: DeserializeOwned>(program: &str, name: &str) -> Option<T> {
    read_first([PathBuf::from("/usr/share/cosmic")
        .join(program)
        .join("v1")
        .join(name)])
}

pub(crate) fn write<T: Serialize>(program: &str, name: &str, value: &T) -> io::Result<()> {
    let words = ron::to_string(value).map_err(io::Error::other)?;
    let file = user_folder()
        .join("cosmic")
        .join(program)
        .join("v1")
        .join(name);
    write_whole(file, &words)
}

/// The set of icons that apps show
pub fn icon_theme() -> String {
    let folders = [user_folder(), "/usr/share".into()];
    let files = folders.map(|folder| folder.join("cosmic/com.system76.CosmicTk/v1/icon_theme"));
    read_first(files).unwrap_or_else(|| "Cosmic".to_owned())
}

/// Where programs keep the user's settings
pub fn user_folder() -> PathBuf {
    folder("XDG_CONFIG_HOME", ".config")
}

/// Where programs keep what is only true for this computer
pub fn state_folder() -> PathBuf {
    folder("XDG_STATE_HOME", ".local/state")
}

/// Where programs keep the user's data
pub fn data_folder() -> PathBuf {
    folder("XDG_DATA_HOME", ".local/share")
}

/// Where programs keep what they can make again
pub fn cache_folder() -> PathBuf {
    folder("XDG_CACHE_HOME", ".cache")
}

fn folder(variable: &str, usual: &str) -> PathBuf {
    env::var_os(variable)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(usual))
}

/// Replaces the file in one step, so a program that is watching never reads half of it.
pub fn write_whole(file: PathBuf, words: &str) -> io::Result<()> {
    let folder = file.parent().expect("the file is inside a folder");
    fs::create_dir_all(folder)?;
    let new = folder.join(format!("{UNFINISHED}{}", std::process::id()));
    fs::write(&new, words)?;
    fs::rename(new, file)
}

const UNFINISHED: &str = ".bluecosm-";

/// Whether this file only waits to take the place of another
pub(crate) fn is_unfinished(file: &Path) -> bool {
    let name = file.file_name().and_then(|name| name.to_str());
    name.is_some_and(|name| name.starts_with(UNFINISHED))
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

    #[test]
    fn reads_the_workspaces_that_the_system_sets_up() {
        let file = "(\n    workspace_mode: OutputBound,\n    workspace_layout: Horizontal,\n)";
        let workspaces: Workspaces = ron::from_str(file).unwrap();
        assert_eq!(workspaces.workspace_layout, WorkspaceLayout::Horizontal);
        assert_eq!(workspaces.action_on_typing, OnTyping::None);
        assert!(workspaces.workspace_wraparound);
    }

    #[test]
    fn speaks_the_language_of_cosmics_files() {
        assert_eq!(ron::to_string(&Some(48)).unwrap(), "Some(48)");
        let file = "(\n    start_on_login: true,\n    show_overlay: false,\n    increment: 25,\n    \
                    view_moves: OnEdge,\n    enable_mouse_zoom_shortcuts: true,\n)";
        let magnifier: Magnifier = ron::from_str(file).unwrap();
        assert_eq!(
            (magnifier.increment, magnifier.view_moves),
            (25, ViewMoves::OnEdge)
        );
        let written = ron::to_string(&magnifier).unwrap();
        assert_eq!(ron::from_str::<Magnifier>(&written).unwrap(), magnifier);
        assert!(written.starts_with("(start_on_login:true,"));
    }
}
