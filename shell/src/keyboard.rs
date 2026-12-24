//! How the keyboard types: the layouts, what some keys do, and how fast a held key repeats.
//! COSMIC's compositor reads all of it from its settings.

use std::{cmp::Ordering, io, path::PathBuf};

use serde::{Deserialize, Serialize};
use xkb_data::KeyboardLayout;
use xkbcommon::xkb::{self, Keysym};

use crate::config::{self, COMPOSITOR, Setting};

/// How long a key is held before it repeats, in milliseconds, and how often per second it does
pub const DELAY: Range = Range {
    least: 200,
    most: 1000,
    step: 50,
    usual: 600,
};
pub const RATE: Range = Range {
    least: 5,
    most: 45,
    step: 5,
    usual: 25,
};

pub const NUMLOCK: Setting<KeyboardConfig> = Setting::new(
    COMPOSITOR,
    "keyboard_config",
    KeyboardConfig {
        numlock_state: Numlock::BootOff,
    },
);

/// The numbers that a setting can have
#[derive(Debug, Clone, Copy)]
pub struct Range {
    pub least: u32,
    pub most: u32,
    pub step: u32,
    pub usual: u32,
}

/// COSMIC's settings for the keyboard as a device. The names are those in its file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct KeyboardConfig {
    pub numlock_state: Numlock,
}

/// Whether Numlock is on after the start
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Numlock {
    BootOff,
    BootOn,
    LastBoot,
}

/// COSMIC's settings for what the keys type. The names are those in its file.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Typing {
    #[serde(default)]
    rules: String,
    #[serde(default)]
    model: String,
    /// Layouts, with commas between them, and the variant of each
    #[serde(default)]
    layout: String,
    #[serde(default)]
    variant: String,
    #[serde(default)]
    options: Option<String>,
    #[serde(default = "usual_delay")]
    pub repeat_delay: u32,
    #[serde(default = "usual_rate")]
    pub repeat_rate: u32,
}

fn usual_delay() -> u32 {
    DELAY.usual
}

fn usual_rate() -> u32 {
    RATE.usual
}

impl Default for Typing {
    fn default() -> Self {
        Self {
            rules: String::new(),
            model: String::new(),
            layout: String::new(),
            variant: String::new(),
            options: None,
            repeat_delay: DELAY.usual,
            repeat_rate: RATE.usual,
        }
    }
}

/// A keyboard layout. The variant is empty for its main form.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Source {
    pub layout: String,
    pub variant: String,
}

impl Source {
    fn new(layout: &str, variant: &str) -> Self {
        Self {
            layout: layout.to_owned(),
            variant: variant.to_owned(),
        }
    }
}

/// A key that can get another job
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    CapsLock,
    LeftAlt,
    RightAlt,
    LeftSuper,
    RightSuper,
    LeftCtrl,
    RightCtrl,
    Menu,
    ScrollLock,
    PrintScreen,
}

impl Key {
    pub fn name(self) -> &'static str {
        match self {
            Self::CapsLock => "Caps Lock",
            Self::LeftAlt => "Left Alt",
            Self::RightAlt => "Right Alt",
            Self::LeftSuper => "Left Super",
            Self::RightSuper => "Right Super",
            Self::LeftCtrl => "Left Ctrl",
            Self::RightCtrl => "Right Ctrl",
            Self::Menu => "Menu key",
            Self::ScrollLock => "Scroll Lock",
            Self::PrintScreen => "Print Screen",
        }
    }
}

/// What Caps Lock does instead
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Caps {
    Escape,
    SwapEscape,
    Backspace,
    Super,
    Control,
    SwapControl,
}

/// The names of the options that XKB has for these, as COSMIC saves them
pub const LEVELS: [(Key, &str); 6] = [
    (Key::LeftAlt, "lv3:lalt_switch"),
    (Key::RightAlt, "lv3:ralt_switch"),
    (Key::LeftSuper, "lv3:lwin_switch"),
    (Key::RightSuper, "lv3:rwin_switch"),
    (Key::Menu, "lv3:menu_switch"),
    (Key::CapsLock, "lv3:caps_switch"),
];
pub const COMPOSES: [(Key, &str); 8] = [
    (Key::RightAlt, "compose:ralt"),
    (Key::LeftSuper, "compose:lwin"),
    (Key::RightSuper, "compose:rwin"),
    (Key::Menu, "compose:menu"),
    (Key::RightCtrl, "compose:rctrl"),
    (Key::CapsLock, "compose:caps"),
    (Key::ScrollLock, "compose:sclk"),
    (Key::PrintScreen, "compose:prsc"),
];
pub const CAPS: [(Caps, &str); 6] = [
    (Caps::Escape, "caps:escape"),
    (Caps::SwapEscape, "caps:swapescape"),
    (Caps::Backspace, "caps:backspace"),
    (Caps::Super, "caps:super"),
    (Caps::Control, "caps:ctrl_modifier"),
    (Caps::SwapControl, "ctrl:swapcaps"),
];

impl Caps {
    pub fn name(self) -> &'static str {
        match self {
            Self::Escape => "Escape",
            Self::SwapEscape => "Swap with Escape",
            Self::Backspace => "Backspace",
            Self::Super => "Super",
            Self::Control => "Control",
            Self::SwapControl => "Swap with Control",
        }
    }
}

/// What keys do instead of what is printed on them. None is the usual.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Jobs {
    /// Types the third character of a key
    pub level: Option<Key>,
    pub compose: Option<Key>,
    pub caps: Option<Caps>,
}

impl Jobs {
    /// What a key says now, if that is different, and what it does
    pub fn on(self, key: Key) -> Option<(&'static str, &'static str)> {
        if self.level == Some(key) {
            return Some(("AltGr", "the alternate characters key"));
        }
        if self.compose == Some(key) {
            return Some(("Compose", "the Compose key"));
        }
        self.caps_job(key)
    }

    fn caps_job(self, key: Key) -> Option<(&'static str, &'static str)> {
        match (key, self.caps?) {
            (Key::CapsLock, Caps::Escape | Caps::SwapEscape) => Some(("Esc", "Escape")),
            (Key::CapsLock, Caps::Backspace) => Some(("⌫", "Backspace")),
            (Key::CapsLock, Caps::Super) => Some(("Super", "Super")),
            (Key::CapsLock, Caps::Control | Caps::SwapControl) => Some(("Ctrl", "Control")),
            (Key::LeftCtrl, Caps::SwapControl) => Some(("Caps", "Caps Lock")),
            _ => None,
        }
    }

    /// Says so if a key has two jobs, since only one of them works.
    pub fn clash(self) -> Option<String> {
        let level = self.level.map(|key| (key, "the alternate characters key"));
        let compose = self.compose.map(|key| (key, "the Compose key"));
        let caps = self
            .caps_job(Key::CapsLock)
            .map(|(_, job)| (Key::CapsLock, job));
        let jobs = [caps, compose, level];
        let all = || jobs.into_iter().flatten().enumerate();
        let mut pairs = all().flat_map(|first| all().map(move |second| (first, second)));
        let ((_, (key, first)), (_, (_, second))) =
            pairs.find(|((at, (one, _)), (next, (other, _)))| at < next && one == other)?;
        let name = match key {
            Key::Menu => "The Menu key",
            key => key.name(),
        };
        Some(format!(
            "{name} is set as both {first} and {second}. Only one will work."
        ))
    }
}

const FILE: &str = "xkb_config";

/// The folder with COSMIC's file for it, and the name of that
pub(crate) fn place() -> (PathBuf, Option<&'static str>) {
    (NUMLOCK.folder(), Some(FILE))
}

impl Typing {
    pub fn read() -> Self {
        config::read(COMPOSITOR, FILE).unwrap_or_default()
    }

    pub fn write(&self) -> io::Result<()> {
        config::write(COMPOSITOR, FILE, self)
    }

    pub fn sources(&self) -> Vec<Source> {
        let layouts = if self.layout.is_empty() {
            "us"
        } else {
            &self.layout
        };
        // There can be fewer variants than layouts
        let variants = self.variant.split(',').chain(std::iter::repeat(""));
        let layouts = layouts.split(',').zip(variants);
        layouts
            .filter(|(layout, _)| !layout.is_empty())
            .map(|(layout, variant)| Source::new(layout, variant))
            .collect()
    }

    pub fn set_sources(&mut self, sources: &[Source]) {
        let join = |part: fn(&Source) -> &str| {
            let parts: Vec<_> = sources.iter().map(part).collect();
            parts.join(",")
        };
        self.layout = join(|source| &source.layout);
        self.variant = if sources.iter().all(|source| source.variant.is_empty()) {
            String::new()
        } else {
            join(|source| &source.variant)
        };
    }

    fn options(&self) -> impl Iterator<Item = &str> {
        self.options.as_deref().unwrap_or_default().split(',')
    }

    pub fn jobs(&self) -> Jobs {
        // Whatever comes later has no effect on a key any more
        fn first<T: Copy>(typing: &Typing, all: &[(T, &str)]) -> Option<T> {
            typing
                .options()
                .find_map(|option| Some(all.iter().find(|(_, name)| *name == option)?.0))
        }
        Jobs {
            level: first(self, &LEVELS),
            compose: first(self, &COMPOSES),
            caps: first(self, &CAPS),
        }
    }

    pub fn set_jobs(&mut self, jobs: Jobs) {
        fn name<T: PartialEq>(all: &[(T, &'static str)], job: Option<T>) -> Option<&'static str> {
            let job = job?;
            Some(all.iter().find(|(known, _)| *known == job)?.1)
        }
        let before = self.jobs();
        let mut options: Vec<&str> = self.options().filter(|option| !option.is_empty()).collect();
        let changes: [(bool, &[&str], Option<&str>); 3] = [
            (
                before.level != jobs.level,
                &["lv3:"],
                name(&LEVELS, jobs.level),
            ),
            (
                before.compose != jobs.compose,
                &["compose:"],
                name(&COMPOSES, jobs.compose),
            ),
            (
                before.caps != jobs.caps,
                &["caps:", "ctrl:"],
                name(&CAPS, jobs.caps),
            ),
        ];
        for (changed, starts, option) in changes {
            if changed {
                options.retain(|known| !starts.iter().any(|start| known.starts_with(start)));
                options.extend(option);
            }
        }
        let options = options.join(",");
        self.options = (!options.is_empty()).then_some(options);
    }
}

/// A layout that can be added
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub source: Source,
    pub name: String,
    /// One that few people use
    pub is_extended: bool,
}

impl Layout {
    /// Whether it is another form of the layout above it
    pub fn is_variant(&self) -> bool {
        !self.source.variant.is_empty()
    }
}

/// Every layout that this computer knows, each with its variants after it
pub fn layouts() -> Vec<Layout> {
    let sets = [
        (xkb_data::keyboard_layouts(), false),
        (xkb_data::extra_keyboard_layouts(), true),
        (xkb_data::user_keyboard_layouts(), false),
    ];
    let mut found = Vec::new();
    for (set, is_extended) in sets {
        match set {
            Ok(set) => {
                let set = set.layouts().iter().cloned();
                found.extend(set.map(|layout| (layout, is_extended)));
            }
            Err(why) => eprintln!("Some keyboard layouts are missing: {why}"),
        }
    }
    sorted(found)
}

fn sorted(found: Vec<(KeyboardLayout, bool)>) -> Vec<Layout> {
    let mut groups: Vec<(Layout, Vec<Layout>)> = Vec::new();
    for (layout, is_extended) in found {
        let one = |variant: &str, name: &str| Layout {
            source: Source::new(layout.name(), variant),
            name: name.to_owned(),
            is_extended,
        };
        let variants = layout.variants().into_iter().flatten();
        let variants = variants.map(|variant| one(variant.name(), variant.description()));
        // The rarer variants of a layout come in a list of their own
        let known = groups
            .iter_mut()
            .find(|(group, _)| group.source.layout == layout.name());
        match known {
            Some((_, group)) => group.extend(variants),
            None => groups.push((one("", layout.description()), variants.collect())),
        }
    }
    groups.sort_by(|(one, _), (other, _)| {
        match (one.source.layout.as_str(), other.source.layout.as_str()) {
            ("us", _) | (_, "custom") => Ordering::Less,
            (_, "us") | ("custom", _) => Ordering::Greater,
            _ => one.name.cmp(&other.name),
        }
    });
    groups
        .into_iter()
        .flat_map(|(layout, mut variants)| {
            variants.sort_by(|one, other| one.name.cmp(&other.name));
            std::iter::once(layout).chain(variants)
        })
        .collect()
}

/// What is on the keys that type something: four rows, from left to right
pub type Letters = [Vec<String>; 4];

/// The numbers of those keys
fn keys() -> [Vec<u32>; 4] {
    let row = |first: u32, last: u32| first..=last;
    [
        std::iter::once(49).chain(row(10, 21)).collect(),
        row(24, 35).chain([51]).collect(),
        row(38, 48).collect(),
        row(52, 61).collect(),
    ]
}

/// The letters of a layout. None if this computer doesn't know it.
pub fn letters(source: &Source) -> Option<Letters> {
    let context = xkb::Context::new(xkb::CONTEXT_NO_FLAGS);
    let keymap = xkb::Keymap::new_from_names(
        &context,
        "",
        "",
        &source.layout,
        &source.variant,
        None,
        xkb::KEYMAP_COMPILE_NO_FLAGS,
    )?;
    let letter = |key: u32| {
        let symbols = keymap.key_get_syms_by_level(xkb::Keycode::new(key), 0, 0);
        symbols.first().map_or_else(String::new, |&key| print(key))
    };
    Some(keys().map(|row| row.into_iter().map(letter).collect()))
}

/// What is printed on a key that types this
fn print(key: Keysym) -> String {
    let accent = match key {
        Keysym::dead_grave => '`',
        Keysym::dead_acute => '´',
        Keysym::dead_circumflex => '^',
        Keysym::dead_tilde => '~',
        Keysym::dead_macron => '¯',
        Keysym::dead_breve => '˘',
        Keysym::dead_abovedot => '˙',
        Keysym::dead_diaeresis => '¨',
        Keysym::dead_abovering => '˚',
        Keysym::dead_doubleacute => '˝',
        Keysym::dead_caron => 'ˇ',
        Keysym::dead_cedilla => '¸',
        Keysym::dead_ogonek => '˛',
        key => match xkb::keysym_to_utf8(key)
            .trim_end_matches('\0')
            .chars()
            .next()
        {
            Some(letter) if !letter.is_control() => letter,
            _ => return String::new(),
        },
    };
    capital(accent)
}

/// A letter as it is on a key. Some, such as ß, have no capital of their own.
pub(crate) fn capital(letter: char) -> String {
    let capital: String = letter.to_uppercase().collect();
    if capital.chars().count() == 1 {
        capital
    } else {
        letter.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_language_of_cosmics_file() {
        let file = r#"(rules: "", model: "", layout: "no,us", variant: "", options: Some("compose:ralt,terminate:ctrl_alt_bksp"), repeat_delay: 400, repeat_rate: 30)"#;
        let mut typing: Typing = ron::from_str(file).unwrap();
        assert_eq!(
            typing.sources(),
            [Source::new("no", ""), Source::new("us", "")]
        );
        let mut jobs = typing.jobs();
        assert_eq!(jobs.compose, Some(Key::RightAlt));
        jobs.caps = Some(Caps::SwapControl);
        typing.set_jobs(jobs);
        assert_eq!(typing.jobs(), jobs);
        let all = Some("compose:ralt,terminate:ctrl_alt_bksp,ctrl:swapcaps".to_owned());
        assert_eq!(typing.options, all, "what it doesn't know stays");
        typing.set_sources(&[Source::new("us", ""), Source::new("us", "colemak")]);
        assert_eq!(
            (typing.layout.as_str(), typing.variant.as_str()),
            ("us,us", ",colemak")
        );
        let again: Typing = ron::from_str(&ron::to_string(&typing).unwrap()).unwrap();
        assert_eq!(again, typing);
        assert_eq!(Typing::default().sources(), [Source::new("us", "")]);
    }

    #[test]
    fn no_options_are_none() {
        let mut typing = Typing::default();
        typing.set_jobs(Jobs {
            level: Some(Key::RightAlt),
            ..Jobs::default()
        });
        assert_eq!(typing.options.as_deref(), Some("lv3:ralt_switch"));
        typing.set_jobs(Jobs::default());
        assert_eq!(typing.options, None);
    }

    #[test]
    fn warns_about_two_jobs() {
        let mut jobs = Jobs {
            caps: Some(Caps::SwapEscape),
            compose: Some(Key::RightAlt),
            level: Some(Key::Menu),
        };
        assert_eq!(jobs.clash(), None);
        assert_eq!(jobs.on(Key::CapsLock).unwrap().0, "Esc");
        jobs.compose = Some(Key::CapsLock);
        assert_eq!(
            jobs.clash().unwrap(),
            "Caps Lock is set as both Escape and the Compose key. Only one will work."
        );
        jobs.compose = Some(Key::Menu);
        assert!(jobs.clash().unwrap().starts_with("The Menu key is set as"));
    }

    #[test]
    fn prints_letters_as_on_a_key() {
        assert_eq!(print(Keysym::a), "A");
        assert_eq!(print(Keysym::ssharp), "ß");
        assert_eq!(print(Keysym::dead_diaeresis), "¨");
        assert_eq!(print(Keysym::oslash), "Ø");
        assert_eq!(print(Keysym::Return), "");
    }

    #[test]
    fn knows_where_the_letters_are() {
        // Only where the layouts are installed
        let Some(letters) = letters(&Source::new("fr", "")) else {
            return;
        };
        assert_eq!(letters[1][..6], ["A", "Z", "E", "R", "T", "Y"]);
        assert_eq!(letters[0].len(), 13);
        let all = layouts();
        assert_eq!(all[0].source, Source::new("us", ""));
        let same = |one: &Layout| {
            all.iter()
                .filter(|other| other.source == one.source)
                .count()
        };
        assert!(all.iter().all(|layout| same(layout) == 1));
    }
}
