//! Keyboard shortcuts. The system comes with some, and COSMIC keeps the user's changes to them in a
//! list of their own, where a shortcut that is taken away is there as one that does nothing.

use std::collections::BTreeMap;

use cosmic_config::{Config, ConfigGet, ConfigSet};
use cosmic_settings_config::shortcuts::{
    self,
    action::{Direction, FocusDirection, Orientation, ResizeDirection},
    is_forbidden_unmodified_keysym,
};
pub use cosmic_settings_config::{
    Action, Binding, Shortcuts,
    shortcuts::{Modifiers, action::System},
};
use iced::keyboard::{self, Location, key::Named};
use xkbcommon::xkb::{self, Keysym};

use bluecosm_core::hardware::keyboard::capital;

/// The groups that shortcuts are in
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Category {
    Accessibility,
    Windows,
    Move,
    Navigation,
    System,
    Tiling,
    Custom,
}

impl Category {
    pub const ALL: [Self; 7] = [
        Self::Accessibility,
        Self::Windows,
        Self::Move,
        Self::Navigation,
        Self::System,
        Self::Tiling,
        Self::Custom,
    ];

    pub fn name(self) -> String {
        match self {
            Self::Accessibility => crate::fl!("settings-sc-cat-a11y"),
            Self::Windows => crate::fl!("settings-sc-cat-windows"),
            Self::Move => crate::fl!("settings-sc-cat-move"),
            Self::Navigation => crate::fl!("settings-sc-cat-nav"),
            Self::System => crate::fl!("settings-sc-cat-system"),
            Self::Tiling => crate::fl!("settings-sc-cat-tiling"),
            Self::Custom => crate::fl!("settings-sc-cat-custom"),
        }
    }

    pub fn en_name(self) -> &'static str {
        match self {
            Self::Accessibility => "Accessibility",
            Self::Windows => "Manage windows",
            Self::Move => "Move windows",
            Self::Navigation => "Navigation",
            Self::System => "System",
            Self::Tiling => "Window tiling",
            Self::Custom => "Custom",
        }
    }

    /// What can have a shortcut in this group. The user's own are only in their settings.
    pub fn actions(self) -> Vec<Action> {
        use Direction::{Down, Left, Right, Up};
        const SIDES: [Direction; 4] = [Left, Down, Up, Right];
        match self {
            Self::Accessibility => vec![
                Action::System(System::ScreenReader),
                Action::ZoomIn,
                Action::ZoomOut,
            ],
            Self::Windows => vec![
                Action::Close,
                Action::Maximize,
                Action::Fullscreen,
                Action::Minimize,
                Action::Resizing(ResizeDirection::Inwards),
                Action::Resizing(ResizeDirection::Outwards),
                Action::ToggleSticky,
            ],
            Self::Move => [
                SIDES.map(Action::Move).to_vec(),
                vec![
                    Action::MoveToPreviousWorkspace,
                    Action::MoveToNextWorkspace,
                    Action::MoveToLastWorkspace,
                ],
                (1..=9).map(Action::MoveToWorkspace).collect(),
                SIDES.map(Action::MoveToOutput).to_vec(),
            ]
            .concat(),
            Self::Navigation => [
                vec![
                    Action::Focus(FocusDirection::Left),
                    Action::Focus(FocusDirection::Down),
                    Action::Focus(FocusDirection::Up),
                    Action::Focus(FocusDirection::Right),
                    Action::Focus(FocusDirection::In),
                    Action::Focus(FocusDirection::Out),
                    Action::PreviousWorkspace,
                    Action::NextWorkspace,
                    Action::LastWorkspace,
                ],
                SIDES.map(Action::SwitchOutput).to_vec(),
                (1..=9).map(Action::Workspace).collect(),
            ]
            .concat(),
            Self::System => [
                System::Launcher,
                System::AppLibrary,
                System::WorkspaceOverview,
                System::WindowSwitcher,
                System::WindowSwitcherPrevious,
                System::Terminal,
                System::HomeFolder,
                System::WebBrowser,
                System::Screenshot,
                System::InputSourceSwitch,
                System::LockScreen,
                System::LogOut,
                System::Suspend,
                System::VolumeRaise,
                System::VolumeLower,
                System::Mute,
                System::MuteMic,
                System::PlayPause,
                System::PlayNext,
                System::PlayPrev,
                System::BrightnessUp,
                System::BrightnessDown,
                System::KeyboardBrightnessUp,
                System::KeyboardBrightnessDown,
                System::DisplayToggle,
                System::TouchpadToggle,
            ]
            .map(Action::System)
            .to_vec(),
            Self::Tiling => vec![
                Action::ToggleTiling,
                Action::ToggleWindowFloating,
                Action::ToggleStacking,
                Action::ToggleOrientation,
                Action::Orientation(Orientation::Horizontal),
                Action::Orientation(Orientation::Vertical),
                Action::SwapWindow,
            ],
            Self::Custom => Vec::new(),
        }
    }

    /// The group that an action is in. None for the few that can't be changed here.
    pub fn of(action: &Action) -> Option<Self> {
        if matches!(action, Action::Spawn(_)) {
            return Some(Self::Custom);
        }
        Self::ALL
            .into_iter()
            .find(|category| category.actions().contains(action))
    }
}

fn side(direction: Direction) -> String {
    match direction {
        Direction::Left => crate::fl!("settings-sc-side-left"),
        Direction::Right => crate::fl!("settings-sc-side-right"),
        Direction::Up => crate::fl!("settings-sc-side-up"),
        Direction::Down => crate::fl!("settings-sc-side-down"),
    }
}

fn en_side(direction: Direction) -> &'static str {
    match direction {
        Direction::Left => "left",
        Direction::Right => "right",
        Direction::Up => "up",
        Direction::Down => "down",
    }
}

/// Goes on to the next keyboard layout.
pub const SWITCH_LAYOUT: Action = Action::System(System::InputSourceSwitch);

/// What an action is called. The user's own have a name in their shortcut.
#[expect(deprecated, reason = "old settings can still have them")]
pub fn name(action: &Action) -> String {
    match action {
        Action::Close => crate::fl!("settings-sc-close"),
        Action::Debug => crate::fl!("settings-sc-debug"),
        Action::Disable => crate::fl!("settings-sc-disable"),
        Action::Focus(to) => match to {
            FocusDirection::Left => crate::fl!("settings-sc-focus-left"),
            FocusDirection::Right => crate::fl!("settings-sc-focus-right"),
            FocusDirection::Up => crate::fl!("settings-sc-focus-up"),
            FocusDirection::Down => crate::fl!("settings-sc-focus-down"),
            FocusDirection::In => crate::fl!("settings-sc-focus-in"),
            FocusDirection::Out => crate::fl!("settings-sc-focus-out"),
        },
        Action::LastWorkspace => crate::fl!("settings-sc-last-workspace"),
        Action::Maximize => crate::fl!("settings-sc-maximize"),
        Action::Fullscreen => crate::fl!("settings-sc-fullscreen"),
        Action::MigrateWorkspaceToNextOutput => crate::fl!("settings-sc-migrate-next"),
        Action::MigrateWorkspaceToPreviousOutput => crate::fl!("settings-sc-migrate-prev"),
        Action::MigrateWorkspaceToOutput(to) => {
            crate::fl!("settings-sc-migrate-output", side = side(*to))
        }
        Action::Minimize => crate::fl!("settings-sc-minimize"),
        Action::Move(to) => crate::fl!("settings-sc-move", side = side(*to)),
        Action::MoveToLastWorkspace | Action::SendToLastWorkspace => {
            crate::fl!("settings-sc-move-last-ws")
        }
        Action::MoveToNextOutput | Action::SendToNextOutput => {
            crate::fl!("settings-sc-move-next-display")
        }
        Action::MoveToPreviousOutput | Action::SendToPreviousOutput => {
            crate::fl!("settings-sc-move-prev-display")
        }
        Action::MoveToNextWorkspace | Action::SendToNextWorkspace => {
            crate::fl!("settings-sc-move-next-ws")
        }
        Action::MoveToPreviousWorkspace | Action::SendToPreviousWorkspace => {
            crate::fl!("settings-sc-move-prev-ws")
        }
        Action::MoveToOutput(to) | Action::SendToOutput(to) => {
            crate::fl!("settings-sc-move-output", side = side(*to))
        }
        Action::MoveToWorkspace(number) | Action::SendToWorkspace(number) => {
            crate::fl!("settings-sc-move-ws", number = u64::from(*number))
        }
        Action::NextOutput => crate::fl!("settings-sc-next-output"),
        Action::PreviousOutput => crate::fl!("settings-sc-prev-output"),
        Action::NextWorkspace => crate::fl!("settings-sc-next-ws"),
        Action::PreviousWorkspace => crate::fl!("settings-sc-prev-ws"),
        Action::Orientation(Orientation::Horizontal) => crate::fl!("settings-sc-orient-h"),
        Action::Orientation(Orientation::Vertical) => crate::fl!("settings-sc-orient-v"),
        Action::Resizing(ResizeDirection::Inwards) => crate::fl!("settings-sc-resize-in"),
        Action::Resizing(ResizeDirection::Outwards) => crate::fl!("settings-sc-resize-out"),
        Action::SwapWindow => crate::fl!("settings-sc-swap"),
        Action::SwitchOutput(to) => crate::fl!("settings-sc-switch-output", side = side(*to)),
        Action::System(system) => system_name(system),
        Action::Spawn(command) => command.clone(),
        Action::Terminate => crate::fl!("settings-sc-terminate"),
        Action::ToggleOrientation => crate::fl!("settings-sc-toggle-orient"),
        Action::ToggleStacking => crate::fl!("settings-sc-toggle-stacking"),
        Action::ToggleSticky => crate::fl!("settings-sc-toggle-sticky"),
        Action::ToggleTiling => crate::fl!("settings-sc-toggle-tiling"),
        Action::ToggleWindowFloating => crate::fl!("settings-sc-toggle-floating"),
        Action::Workspace(number) => crate::fl!("settings-sc-ws", number = u64::from(*number)),
        Action::ZoomIn => crate::fl!("settings-sc-zoom-in"),
        Action::ZoomOut => crate::fl!("settings-sc-zoom-out"),
    }
}

/// Canonical English name for bilingual Settings search.
#[expect(deprecated, reason = "old settings can still have them")]
pub fn en_name(action: &Action) -> String {
    let name = match action {
        Action::Close => "Close window",
        Action::Debug => "Debug",
        Action::Disable => "Disabled",
        Action::Focus(to) => match to {
            FocusDirection::Left => "Focus window left",
            FocusDirection::Right => "Focus window right",
            FocusDirection::Up => "Focus window up",
            FocusDirection::Down => "Focus window down",
            FocusDirection::In => "Focus window in",
            FocusDirection::Out => "Focus window out",
        },
        Action::LastWorkspace => "Focus last workspace",
        Action::Maximize => "Maximize window",
        Action::Fullscreen => "Fullscreen window",
        Action::MigrateWorkspaceToNextOutput => "Migrate workspace to next output",
        Action::MigrateWorkspaceToPreviousOutput => "Migrate workspace to previous output",
        Action::MigrateWorkspaceToOutput(to) => {
            return format!("Migrate workspace to output {}", en_side(*to));
        }
        Action::Minimize => "Minimize window",
        Action::Move(to) => return format!("Move window {}", en_side(*to)),
        Action::MoveToLastWorkspace | Action::SendToLastWorkspace => {
            "Move window to last workspace"
        }
        Action::MoveToNextOutput | Action::SendToNextOutput => "Move window to next display",
        Action::MoveToPreviousOutput | Action::SendToPreviousOutput => {
            "Move window to previous display"
        }
        Action::MoveToNextWorkspace | Action::SendToNextWorkspace => {
            "Move window to next workspace"
        }
        Action::MoveToPreviousWorkspace | Action::SendToPreviousWorkspace => {
            "Move window to previous workspace"
        }
        Action::MoveToOutput(to) | Action::SendToOutput(to) => {
            return format!("Move window one monitor {}", en_side(*to));
        }
        Action::MoveToWorkspace(number) | Action::SendToWorkspace(number) => {
            return format!("Move window to workspace {number}");
        }
        Action::NextOutput => "Focus next output",
        Action::PreviousOutput => "Focus previous output",
        Action::NextWorkspace => "Focus next workspace",
        Action::PreviousWorkspace => "Focus previous workspace",
        Action::Orientation(Orientation::Horizontal) => "Set horizontal orientation",
        Action::Orientation(Orientation::Vertical) => "Set vertical orientation",
        Action::Resizing(ResizeDirection::Inwards) => "Resize window inwards",
        Action::Resizing(ResizeDirection::Outwards) => "Resize window outwards",
        Action::SwapWindow => "Swap window",
        Action::SwitchOutput(to) => return format!("Switch to output {}", en_side(*to)),
        Action::System(system) => system_en_name(system),
        Action::Spawn(command) => return command.clone(),
        Action::Terminate => "Terminate",
        Action::ToggleOrientation => "Toggle orientation",
        Action::ToggleStacking => "Toggle window stacking",
        Action::ToggleSticky => "Toggle sticky window",
        Action::ToggleTiling => "Toggle window tiling",
        Action::ToggleWindowFloating => "Toggle window floating",
        Action::Workspace(number) => return format!("Switch to workspace {number}"),
        Action::ZoomIn => "Zoom In",
        Action::ZoomOut => "Zoom Out",
    };
    name.to_owned()
}

fn system_name(system: &System) -> String {
    match system {
        System::AppLibrary => crate::fl!("settings-sc-sys-app-library"),
        System::BrightnessDown => crate::fl!("settings-sc-sys-brightness-down"),
        System::BrightnessUp => crate::fl!("settings-sc-sys-brightness-up"),
        System::DisplayToggle => crate::fl!("settings-sc-sys-display-toggle"),
        System::HomeFolder => crate::fl!("settings-sc-sys-home"),
        System::InputSourceSwitch => crate::fl!("settings-sc-sys-input-source"),
        System::KeyboardBrightnessDown => crate::fl!("settings-sc-sys-kbd-down"),
        System::KeyboardBrightnessUp => crate::fl!("settings-sc-sys-kbd-up"),
        System::Launcher => crate::fl!("settings-sc-sys-launcher"),
        System::LockScreen => crate::fl!("settings-sc-sys-lock"),
        System::LogOut => crate::fl!("settings-sc-sys-logout"),
        System::Mute => crate::fl!("settings-sc-sys-mute"),
        System::MuteMic => crate::fl!("settings-sc-sys-mute-mic"),
        System::PlayPause => crate::fl!("settings-sc-sys-play-pause"),
        System::PlayNext => crate::fl!("settings-sc-sys-play-next"),
        System::PlayPrev => crate::fl!("settings-sc-sys-play-prev"),
        System::PowerOff => crate::fl!("settings-sc-sys-power-off"),
        System::ScreenReader => crate::fl!("settings-sc-sys-screen-reader"),
        System::Screenshot => crate::fl!("settings-sc-sys-screenshot"),
        System::Suspend => crate::fl!("settings-sc-sys-suspend"),
        System::Terminal => crate::fl!("settings-sc-sys-terminal"),
        System::TouchpadToggle => crate::fl!("settings-sc-sys-touchpad"),
        System::VolumeLower => crate::fl!("settings-sc-sys-volume-down"),
        System::VolumeRaise => crate::fl!("settings-sc-sys-volume-up"),
        System::WebBrowser => crate::fl!("settings-sc-sys-browser"),
        System::WindowSwitcher => crate::fl!("settings-sc-sys-win-switch"),
        System::WindowSwitcherPrevious => crate::fl!("settings-sc-sys-win-switch-prev"),
        System::WorkspaceOverview => crate::fl!("settings-sc-sys-overview"),
    }
}

fn system_en_name(system: &System) -> &'static str {
    match system {
        System::AppLibrary => "Open the app library",
        System::BrightnessDown => "Decrease display brightness",
        System::BrightnessUp => "Increase display brightness",
        System::DisplayToggle => "Toggle internal display",
        System::HomeFolder => "Open home folder",
        System::InputSourceSwitch => "Switch keyboard language input source",
        System::KeyboardBrightnessDown => "Decrease keyboard brightness",
        System::KeyboardBrightnessUp => "Increase keyboard brightness",
        System::Launcher => "Open the Launcher",
        System::LockScreen => "Lock the screen",
        System::LogOut => "Log Out",
        System::Mute => "Mute audio output",
        System::MuteMic => "Mute microphone input",
        System::PlayPause => "Play/pause",
        System::PlayNext => "Next track",
        System::PlayPrev => "Previous track",
        System::PowerOff => "Power off",
        System::ScreenReader => "Screen reader",
        System::Screenshot => "Take a screenshot",
        System::Suspend => "Suspend",
        System::Terminal => "Open a terminal",
        System::TouchpadToggle => "Toggle touchpad",
        System::VolumeLower => "Decrease audio output volume",
        System::VolumeRaise => "Increase audio output volume",
        System::WebBrowser => "Open a web browser",
        System::WindowSwitcher => "Switch between open windows",
        System::WindowSwitcherPrevious => "Switch between open windows reversed",
        System::WorkspaceOverview => "Open the workspace overview",
    }
}

/// Something that can have shortcuts, as a page shows it
#[derive(Debug, Clone, PartialEq)]
pub struct Shortcut {
    pub action: Action,
    pub name: String,
    pub bindings: Vec<Binding>,
    /// Whether they are different from those that the system came with
    pub is_changed: bool,
}

/// All shortcuts: those of the system, and the user's changes to them
#[derive(Debug, Clone, Default, PartialEq)]
pub struct All {
    system: Shortcuts,
    changes: Shortcuts,
}

impl All {
    pub fn read() -> Self {
        let Ok(config) = shortcuts::context() else {
            return Self::default();
        };
        // Someone who hasn't changed any has no list of changes
        let read = |name| config.get::<Shortcuts>(name).unwrap_or_default();
        Self {
            system: read("defaults"),
            changes: read("custom"),
        }
    }

    pub fn save(&self) -> Result<(), cosmic_config::Error> {
        let config: Config = shortcuts::context()?;
        config.set("custom", &self.changes)
    }

    /// What a combination does. None if it does nothing.
    pub fn user_of(&self, binding: &Binding) -> Option<&Action> {
        let changed = self.changes.0.get(binding);
        changed
            .or_else(|| self.system.0.get(binding))
            .filter(|action| **action != Action::Disable)
    }

    /// What else does the same as a combination
    pub fn others(&self, binding: &Binding) -> Vec<Binding> {
        let mut all = self
            .user_of(binding)
            .map_or(Vec::new(), |action| self.bindings(action));
        all.retain(|other| other != binding);
        all
    }

    /// The name of what a combination does, and its group
    pub fn named_user_of(&self, binding: &Binding) -> Option<(String, Option<Category>)> {
        let action = self.user_of(binding)?;
        Some((self.name(action), Category::of(action)))
    }

    fn name(&self, action: &Action) -> String {
        let bindings = self.changes.shortcuts(action).filter(|_| {
            // Only the user's own have a name in their shortcut
            matches!(action, Action::Spawn(_))
        });
        let mut names = bindings.filter_map(|binding| binding.description.clone());
        names.next().unwrap_or_else(|| name(action))
    }

    fn bindings(&self, action: &Action) -> Vec<Binding> {
        let system = self.system.shortcuts(action);
        let system = system.filter(|binding| !self.changes.0.contains_key(binding));
        let all = system.chain(self.changes.shortcuts(action));
        let mut all: Vec<_> = all.cloned().collect();
        // Those with an arrow or no key at all are the ones to remember, so they come first
        all.sort_by_key(|binding| (rank(binding), binding.to_string()));
        all
    }

    /// The combination of an action that is best to remember
    pub fn first(&self, action: &Action) -> Option<Binding> {
        self.bindings(action).into_iter().next()
    }

    fn shortcut(&self, action: Action) -> Shortcut {
        let is_changed = self.changes.shortcuts(&action).next().is_some()
            || self
                .system
                .shortcuts(&action)
                .any(|binding| self.changes.0.contains_key(binding));
        Shortcut {
            name: self.name(&action),
            bindings: self.bindings(&action),
            is_changed: is_changed && !matches!(action, Action::Spawn(_)),
            action,
        }
    }

    pub fn of(&self, category: Category) -> Vec<Shortcut> {
        if category != Category::Custom {
            let actions = category.actions().into_iter();
            return actions.map(|action| self.shortcut(action)).collect();
        }
        let both = [&self.system, &self.changes];
        let actions = both.into_iter().flat_map(|list| list.0.values());
        let own = actions.filter(|action| matches!(action, Action::Spawn(_)));
        let own: BTreeMap<_, ()> = own.map(|action| (action.clone(), ())).collect();
        let mut own: Vec<_> = own
            .into_keys()
            .map(|action| self.shortcut(action))
            .filter(|shortcut| !shortcut.bindings.is_empty())
            .collect();
        own.sort_by_key(|shortcut| shortcut.name.to_lowercase());
        own
    }

    /// Gives a combination to an action. Whatever had it before loses it.
    pub fn give(&mut self, action: Action, binding: Binding) {
        let description = match &action {
            Action::Spawn(_) => Some(self.name(&action)),
            _ => None,
        };
        self.put(
            action,
            Binding {
                description,
                ..binding
            },
        );
    }

    fn put(&mut self, action: Action, binding: Binding) {
        // Equal combinations can have different names, and the list would keep the old one
        self.changes.0.remove(&binding);
        if self.system.0.get(&binding) != Some(&action) {
            self.changes.0.insert(binding, action);
        }
    }

    /// Adds one of the user's own.
    pub fn add(&mut self, name: &str, command: &str, binding: Binding) {
        self.put(
            Action::Spawn(command.to_owned()),
            Binding {
                description: Some(name.to_owned()),
                ..binding
            },
        );
    }

    pub fn take_away(&mut self, binding: &Binding) {
        self.changes.0.remove(binding);
        if self.system.0.contains_key(binding) {
            let bare = Binding {
                description: None,
                ..binding.clone()
            };
            self.changes.0.insert(bare, Action::Disable);
        }
    }

    /// Takes away every combination of an action.
    pub fn remove(&mut self, action: &Action) {
        for binding in self.bindings(action) {
            self.take_away(&binding);
        }
    }

    /// Goes back to what the system came with.
    pub fn reset(&mut self, action: &Action) {
        let system = &self.system;
        let own = |binding: &Binding| system.0.get(binding) == Some(action);
        self.changes
            .0
            .retain(|binding, now| now != action && !own(binding));
    }
}

fn rank(binding: &Binding) -> u8 {
    match binding.key {
        None => 0,
        Some(Keysym::Left | Keysym::Right | Keysym::Up | Keysym::Down) => 1,
        Some(_) => 2,
    }
}

/// The keys of a combination, each as it is called
pub fn caps(binding: &Binding) -> Vec<String> {
    let held = &binding.modifiers;
    let held = [
        (held.logo, "Super"),
        (held.ctrl, "Ctrl"),
        (held.alt, "Alt"),
        (held.shift, "Shift"),
    ];
    let mut keys: Vec<_> = held
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, name)| name.to_owned())
        .collect();
    keys.extend(binding.key.map(key_name));
    keys
}

pub fn words(binding: &Binding) -> String {
    caps(binding).join("+")
}

fn key_name(key: Keysym) -> String {
    let name = match key {
        Keysym::space => "Space",
        Keysym::Return => "Enter",
        Keysym::Prior => "Page Up",
        Keysym::Next => "Page Down",
        Keysym::ISO_Left_Tab => "Tab",
        Keysym::XF86_AudioRaiseVolume => "Volume up",
        Keysym::XF86_AudioLowerVolume => "Volume down",
        Keysym::XF86_AudioMute => "Mute",
        Keysym::XF86_AudioMicMute => "Mic mute",
        Keysym::XF86_AudioPlay => "Play",
        Keysym::XF86_AudioNext => "Next",
        Keysym::XF86_AudioPrev => "Previous",
        Keysym::XF86_MonBrightnessUp => "Brightness up",
        Keysym::XF86_MonBrightnessDown => "Brightness down",
        Keysym::XF86_KbdBrightnessUp => "Keyboard light up",
        Keysym::XF86_KbdBrightnessDown => "Keyboard light down",
        Keysym::XF86_TouchpadToggle => "Touchpad key",
        Keysym::XF86_PowerOff => "Power",
        Keysym::XF86_LaunchA => "Launch A",
        key => {
            let typed = xkb::keysym_to_utf8(key);
            return match typed.trim_end_matches('\0').chars().next() {
                Some(letter) if !letter.is_control() => capital(letter),
                _ => {
                    let name = xkb::keysym_get_name(key);
                    name.trim_start_matches("XF86").replace('_', " ")
                }
            };
        }
    };
    name.to_owned()
}

/// What a pressed key adds to a combination
#[derive(Debug, Clone, PartialEq)]
pub enum Pressed {
    /// Only keys such as Super and Shift so far
    Held(Modifiers),
    Whole(Binding),
    /// A key that is no shortcut by itself
    Alone,
}

pub fn modifiers(held: keyboard::Modifiers) -> Modifiers {
    Modifiers {
        ctrl: held.control(),
        alt: held.alt(),
        shift: held.shift(),
        logo: held.logo(),
    }
}

/// The combination of a key, without what is held down with it changing it, and what is held down
pub fn pressed(key: &keyboard::Key, location: Location, held: keyboard::Modifiers) -> Pressed {
    let mut modifiers = modifiers(held);
    if let keyboard::Key::Named(named) = key {
        // They count from when they are pressed
        let held = match named {
            Named::Super | Named::Meta => Some(&mut modifiers.logo),
            Named::Control => Some(&mut modifiers.ctrl),
            Named::Alt => Some(&mut modifiers.alt),
            Named::Shift => Some(&mut modifiers.shift),
            _ => None,
        };
        if let Some(held) = held {
            *held = true;
            return Pressed::Held(modifiers);
        }
    }
    let Some(key) = keysym(key, location) else {
        return Pressed::Alone;
    };
    let binding = Binding::new(modifiers, Some(key));
    // Nobody could delete a letter any more if Backspace by itself did something else
    let alone = is_forbidden_unmodified_keysym(key) || key == Keysym::BackSpace;
    // With only Shift, a key still types something
    let typed = !binding.modifiers.logo && !binding.modifiers.ctrl && !binding.modifiers.alt;
    if alone && typed {
        Pressed::Alone
    } else {
        Pressed::Whole(binding)
    }
}

/// Super by itself, which is a shortcut too
pub fn only_super() -> Binding {
    Binding::new(Modifiers::new().logo(), None)
}

fn keysym(key: &keyboard::Key, location: Location) -> Option<Keysym> {
    let named = match key {
        keyboard::Key::Character(letters) => {
            let letter = letters.chars().next()?;
            if location == Location::Numpad {
                let name = format!("KP_{letter}");
                let key = xkb::keysym_from_name(&name, xkb::KEYSYM_NO_FLAGS);
                if key != Keysym::NoSymbol {
                    return Some(key);
                }
            }
            // The small letter, because Shift is there as a key of its own
            let mut small = letter.to_lowercase();
            return Some(Keysym::from_char(small.next().unwrap_or(letter)));
        }
        keyboard::Key::Named(named) => named,
        keyboard::Key::Unidentified => return None,
    };
    Some(match named {
        Named::Space => Keysym::space,
        Named::Enter if location == Location::Numpad => Keysym::KP_Enter,
        Named::Enter => Keysym::Return,
        Named::Tab => Keysym::Tab,
        Named::Escape => Keysym::Escape,
        Named::Backspace => Keysym::BackSpace,
        Named::Delete => Keysym::Delete,
        Named::Insert => Keysym::Insert,
        Named::Home => Keysym::Home,
        Named::End => Keysym::End,
        Named::PageUp => Keysym::Prior,
        Named::PageDown => Keysym::Next,
        Named::ArrowLeft => Keysym::Left,
        Named::ArrowRight => Keysym::Right,
        Named::ArrowUp => Keysym::Up,
        Named::ArrowDown => Keysym::Down,
        Named::PrintScreen => Keysym::Print,
        Named::ScrollLock => Keysym::Scroll_Lock,
        Named::Pause => Keysym::Pause,
        Named::ContextMenu => Keysym::Menu,
        Named::CapsLock => Keysym::Caps_Lock,
        Named::NumLock => Keysym::Num_Lock,
        Named::AudioVolumeUp => Keysym::XF86_AudioRaiseVolume,
        Named::AudioVolumeDown => Keysym::XF86_AudioLowerVolume,
        Named::AudioVolumeMute => Keysym::XF86_AudioMute,
        Named::MicrophoneVolumeMute => Keysym::XF86_AudioMicMute,
        Named::MediaPlayPause | Named::MediaPlay => Keysym::XF86_AudioPlay,
        Named::MediaPause => Keysym::XF86_AudioPause,
        Named::MediaStop => Keysym::XF86_AudioStop,
        Named::MediaTrackNext => Keysym::XF86_AudioNext,
        Named::MediaTrackPrevious => Keysym::XF86_AudioPrev,
        Named::BrightnessUp => Keysym::XF86_MonBrightnessUp,
        Named::BrightnessDown => Keysym::XF86_MonBrightnessDown,
        named => {
            // F1 to F35 have the same name here and there
            let name = format!("{named:?}");
            let key = xkb::keysym_from_name(&name, xkb::KEYSYM_NO_FLAGS);
            return (key != Keysym::NoSymbol).then_some(key);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all() -> All {
        let system = r#"{
            (modifiers: [Super], key: "q"): Close,
            (modifiers: [Alt], key: "F4"): Close,
            (modifiers: [Super], key: "t"): System(Terminal),
            (modifiers: [Super], key: "h"): Focus(Left),
            (modifiers: [Super], key: "Left"): Focus(Left),
            (modifiers: [Super]): System(Launcher),
        }"#;
        All {
            system: ron::from_str(system).unwrap(),
            changes: Shortcuts::default(),
        }
    }

    fn binding(words: &str) -> Binding {
        words.parse().unwrap()
    }

    fn shown(all: &All, action: &Action) -> Vec<String> {
        all.bindings(action).iter().map(words).collect()
    }

    #[test]
    fn takes_away_and_goes_back() {
        let mut all = all();
        assert_eq!(shown(&all, &Action::Close), ["Alt+F4", "Super+Q"]);
        all.take_away(&binding("Super+q"));
        assert_eq!(shown(&all, &Action::Close), ["Alt+F4"]);
        assert_eq!(all.user_of(&binding("Super+q")), None);
        assert!(all.shortcut(Action::Close).is_changed);
        all.give(Action::Close, binding("Super+F9"));
        assert_eq!(shown(&all, &Action::Close), ["Alt+F4", "Super+F9"]);
        all.reset(&Action::Close);
        assert_eq!(all, self::all());
    }

    #[test]
    fn replaces_and_gives_back() {
        let terminal = Action::System(System::Terminal);
        let mut all = all();
        all.give(Action::Close, binding("Super+t"));
        assert!(shown(&all, &terminal).is_empty());
        assert_eq!(all.user_of(&binding("Super+t")), Some(&Action::Close));
        // Giving it back leaves no trace
        all.give(terminal.clone(), binding("Super+t"));
        assert_eq!(all, self::all());
        all.give(Action::Close, binding("Super+t"));
        all.reset(&terminal);
        assert_eq!(all, self::all(), "the other one loses it again");
    }

    #[test]
    fn keeps_the_users_own() {
        let mut all = all();
        all.add("Notes", "gedit notes.txt", binding("Super+n"));
        let own = all.of(Category::Custom);
        assert_eq!(own.len(), 1);
        assert_eq!((own[0].name.as_str(), own[0].is_changed), ("Notes", false));
        all.give(own[0].action.clone(), binding("Super+Shift+n"));
        let own = all.of(Category::Custom);
        assert_eq!((own.len(), own[0].bindings.len()), (1, 2));
        assert!(own[0].bindings.iter().all(|one| one.description.is_some()));
        assert_eq!(
            all.named_user_of(&binding("Super+n")),
            Some(("Notes".to_owned(), Some(Category::Custom)))
        );
        all.remove(&own[0].action);
        assert_eq!(all, self::all());
    }

    #[test]
    fn writes_what_cosmic_reads() {
        let mut all = all();
        all.take_away(&binding("Super+t"));
        let written = ron::to_string(&all.changes).unwrap();
        assert_eq!(written, r#"{(modifiers:[Super],key:"t"):Disable}"#);
        assert_eq!(ron::from_str::<Shortcuts>(&written).unwrap(), all.changes);
    }

    #[test]
    fn important_ones_come_first() {
        let left = Action::Focus(FocusDirection::Left);
        assert_eq!(shown(&all(), &left), ["Super+Left", "Super+H"]);
    }

    #[test]
    fn every_action_is_in_one_group() {
        let all: Vec<_> = Category::ALL
            .into_iter()
            .flat_map(|category| category.actions())
            .collect();
        for action in &all {
            assert_eq!(all.iter().filter(|other| *other == action).count(), 1);
        }
    }

    #[test]
    fn reads_what_is_pressed() {
        use keyboard::{Key, Modifiers as Held};
        let press = |key, held| pressed(&key, Location::Standard, held);
        let letter = |letter: &str| Key::Character(letter.into());
        assert_eq!(
            press(letter("t"), Held::LOGO),
            Pressed::Whole(binding("Super+t"))
        );
        assert_eq!(press(letter("t"), Held::empty()), Pressed::Alone);
        assert_eq!(press(letter("t"), Held::SHIFT), Pressed::Alone);
        assert_eq!(
            press(Key::Named(Named::Shift), Held::LOGO),
            Pressed::Held(Modifiers::new().logo().shift())
        );
        assert_eq!(
            press(Key::Named(Named::F5), Held::empty()),
            Pressed::Whole(binding("F5"))
        );
        assert_eq!(
            press(Key::Named(Named::Backspace), Held::empty()),
            Pressed::Alone
        );
        assert_eq!(
            press(Key::Named(Named::ArrowUp), Held::LOGO | Held::CTRL),
            Pressed::Whole(binding("Super+Ctrl+Up"))
        );
    }

    #[test]
    fn names_keys() {
        assert_eq!(words(&binding("Super+equal")), "Super+=");
        assert_eq!(words(&binding("Super+Shift+Escape")), "Super+Shift+Escape");
        assert_eq!(words(&binding("XF86AudioRaiseVolume")), "Volume up");
        assert_eq!(words(&only_super()), "Super");
        assert_eq!(words(&binding("Super+Print")), "Super+Print");
    }
}
