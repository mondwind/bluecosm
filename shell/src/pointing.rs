//! Mice, touchpads and drawing tablets: how COSMIC has them set up, and which ones there are.

use std::{
    collections::{BTreeMap, HashMap},
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::config::{self, COMPOSITOR, Setting};

const MOUSE: &str = "input_default";
const TOUCHPAD: &str = "input_touchpad";
const DEVICES: &str = "input_devices";
const TOUCHPAD_FILE: &str = "input_touchpad_override";
/// A key on many laptops turns the touchpad off with this, whatever else is set.
const TOUCHPAD_KEY: Setting<Override> = Setting::new(COMPOSITOR, TOUCHPAD_FILE, Override::None);
const WORKSPACES: &str = "workspaces";
/// What libwacom knows about tablets, which libinput goes by
const TABLETS: &str = "/usr/share/libwacom";

/// Where the speed is on its line: from slow to fast, and what the system starts with
pub const SPEED: u32 = 57;
pub const SCROLL_SPEED: u32 = 50;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Override {
    None,
    ForceDisable,
}

/// The folder and the file that say so
pub(crate) fn key_place() -> (PathBuf, Option<&'static str>) {
    (TOUCHPAD_KEY.folder(), Some(TOUCHPAD_FILE))
}

/// Whether the key for that turned the touchpad off
pub fn touchpad_is_off() -> bool {
    TOUCHPAD_KEY.read() == Override::ForceDisable
}

/// How a device is set up. The names are those in COSMIC's files, and None is for what the system
/// starts with.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Setup {
    pub state: Power,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    acceleration: Option<Acceleration>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    calibration: Option<[f32; 6]>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    click_method: Option<Clicks>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    disable_while_typing: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    left_handed: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    middle_button_emulation: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    rotation_angle: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    scroll_config: Option<Scrolling>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    tap_config: Option<Taps>,
    /// The screen that a drawing tablet is for
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub map_to_output: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub enum Power {
    #[default]
    Enabled,
    Disabled,
    DisabledOnExternalMouse,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
struct Acceleration {
    profile: Option<Profile>,
    speed: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum Profile {
    Flat,
    Adaptive,
}

/// What opens a menu on a touchpad: a place on it, or how many fingers are there
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Clicks {
    ButtonAreas,
    Clickfinger,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
struct Scrolling {
    method: Option<ScrollBy>,
    natural_scroll: Option<bool>,
    scroll_button: Option<u32>,
    scroll_factor: Option<f64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum ScrollBy {
    NoScroll,
    TwoFinger,
    Edge,
    OnButtonDown,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Taps {
    pub enabled: bool,
    button_map: Option<TapButtons>,
    pub drag: bool,
    pub drag_lock: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
enum TapButtons {
    LeftRightMiddle,
    LeftMiddleRight,
}

impl Taps {
    const USUAL: Self = Self {
        enabled: true,
        button_map: Some(TapButtons::LeftRightMiddle),
        drag: true,
        drag_lock: false,
    };
}

impl Setup {
    /// A touchpad as COSMIC has it before anyone changes something
    fn touchpad() -> Self {
        Self {
            click_method: Some(Clicks::Clickfinger),
            disable_while_typing: Some(true),
            tap_config: Some(Taps::USUAL),
            ..Self::default()
        }
    }

    pub fn is_left_handed(&self) -> bool {
        self.left_handed.unwrap_or(false)
    }

    pub fn set_left_handed(&mut self, on: bool) {
        self.left_handed = Some(on);
    }

    /// From 0 to 100
    pub fn speed(&self) -> u32 {
        let speed = self.acceleration.unwrap_or_default().speed;
        ((speed + 0.81) * 70.71).round().clamp(0.0, 100.0) as u32
    }

    pub fn set_speed(&mut self, speed: u32) {
        let acceleration = self.acceleration.get_or_insert_default();
        acceleration.speed = (f64::from(speed) / 70.71 - 0.81).clamp(-1.0, 1.0);
    }

    pub fn accelerates(&self) -> bool {
        let profile = self.acceleration.and_then(|all| all.profile);
        profile != Some(Profile::Flat)
    }

    pub fn set_accelerates(&mut self, on: bool) {
        let profile = if on { Profile::Adaptive } else { Profile::Flat };
        self.acceleration.get_or_insert_default().profile = Some(profile);
    }

    fn scrolling(&self) -> Scrolling {
        self.scroll_config.unwrap_or_default()
    }

    /// From 1 to 100. Ten steps are twice as fast.
    pub fn scroll_speed(&self) -> u32 {
        let factor = self.scrolling().scroll_factor.unwrap_or(1.0);
        (factor.log2() * 10.0 + f64::from(SCROLL_SPEED))
            .round()
            .clamp(1.0, 100.0) as u32
    }

    pub fn set_scroll_speed(&mut self, speed: u32) {
        let factor = ((f64::from(speed) - f64::from(SCROLL_SPEED)) / 10.0).exp2();
        self.scroll_config.get_or_insert_default().scroll_factor = Some(factor);
    }

    /// Whether the content follows the fingers. A touchpad starts that way, and a mouse doesn't.
    pub fn is_natural(&self, usual: bool) -> bool {
        self.scrolling().natural_scroll.unwrap_or(usual)
    }

    pub fn set_natural(&mut self, on: bool) {
        self.scroll_config.get_or_insert_default().natural_scroll = Some(on);
    }

    pub fn scrolls_at_edge(&self) -> bool {
        self.scrolling().method == Some(ScrollBy::Edge)
    }

    pub fn set_scroll_by(&mut self, method: ScrollBy) {
        self.scroll_config.get_or_insert_default().method = Some(method);
    }

    pub fn has_areas(&self) -> bool {
        self.click_method == Some(Clicks::ButtonAreas)
    }

    pub fn set_clicks(&mut self, clicks: Clicks) {
        self.click_method = Some(clicks);
    }

    pub fn rests_while_typing(&self) -> bool {
        self.disable_while_typing.unwrap_or(true)
    }

    pub fn set_rests_while_typing(&mut self, on: bool) {
        self.disable_while_typing = Some(on);
    }

    pub fn taps(&self) -> Taps {
        // Without these, libinput leaves tapping off
        self.tap_config.unwrap_or(Taps {
            enabled: false,
            ..Taps::USUAL
        })
    }

    pub fn change_taps(&mut self, change: impl FnOnce(&mut Taps)) {
        let mut taps = self.taps();
        change(&mut taps);
        self.tap_config = Some(taps);
    }
}

/// All settings of the page
#[derive(Debug, Clone, PartialEq)]
pub struct Pointing {
    pub mouse: Setup,
    pub touchpad: Setup,
    /// Those that have settings of their own, by name
    pub devices: HashMap<String, Setup>,
    /// Whether workspaces are above each other
    pub is_vertical: bool,
}

/// The part of COSMIC's workspace settings that is needed here
#[derive(Deserialize)]
struct Workspaces {
    #[serde(default)]
    workspace_layout: Direction,
}

#[derive(Default, PartialEq, Deserialize)]
enum Direction {
    #[default]
    Vertical,
    Horizontal,
}

impl Pointing {
    pub fn read() -> Self {
        let mut touchpad: Setup =
            config::read(COMPOSITOR, TOUCHPAD).unwrap_or_else(Setup::touchpad);
        if TOUCHPAD_KEY.read() == Override::ForceDisable {
            touchpad.state = Power::Disabled;
        }
        let workspaces: Option<Workspaces> = config::read(COMPOSITOR, WORKSPACES);
        let direction = workspaces.map(|all| all.workspace_layout);
        Self {
            mouse: config::read(COMPOSITOR, MOUSE).unwrap_or_default(),
            touchpad,
            devices: config::read(COMPOSITOR, DEVICES).unwrap_or_default(),
            is_vertical: direction.unwrap_or_default() == Direction::Vertical,
        }
    }

    pub fn save_mouse(&self) -> io::Result<()> {
        config::write(COMPOSITOR, MOUSE, &self.mouse)
    }

    pub fn save_touchpad(&self) -> io::Result<()> {
        config::write(COMPOSITOR, TOUCHPAD, &self.touchpad)
    }

    /// Turns the touchpad on or off, also when the key had it off.
    pub fn turn_touchpad(&mut self, power: Power) -> io::Result<()> {
        self.touchpad.state = power;
        self.save_touchpad()?;
        if TOUCHPAD_KEY.read() == Override::None {
            return Ok(());
        }
        TOUCHPAD_KEY.write(Override::None)
    }

    pub fn device(&self, name: &str) -> Setup {
        self.devices.get(name).cloned().unwrap_or_default()
    }

    /// Changes one device, and leaves the others as they are in the file.
    pub fn change_device(&mut self, name: &str, change: impl FnOnce(&mut Setup)) -> io::Result<()> {
        self.devices = config::read(COMPOSITOR, DEVICES).unwrap_or_default();
        change(self.devices.entry(name.to_owned()).or_default());
        config::write(COMPOSITOR, DEVICES, &self.devices)
    }
}

/// What is plugged in or built in
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Plugged {
    pub has_touchpad: bool,
    /// A mouse on a cable or on Bluetooth, which is what can turn the touchpad off
    pub has_mouse: bool,
    pub tablets: Vec<Tablet>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tablet {
    /// As COSMIC knows it
    pub id: String,
    pub name: String,
    /// Whether it also works upside down
    pub can_turn: bool,
    /// Its width divided by its height, if that is known
    pub shape: Option<f32>,
}

impl Plugged {
    /// `known` is what there was before, so that what is still there isn't looked up again.
    pub fn read(known: &[Tablet]) -> Self {
        Self::read_from(Path::new("/"), known)
    }

    fn read_from(root: &Path, known: &[Tablet]) -> Self {
        let inputs = root.join("sys/class/input");
        let mut names: Vec<PathBuf> = fs::read_dir(inputs)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("event"))
            })
            .collect();
        // event10 is after event9
        names.sort_by_key(|path| (path.as_os_str().len(), path.clone()));
        let mut plugged = Self::default();
        // A tablet can be several devices, such as its pen, its buttons and its touch surface
        let mut tablets: BTreeMap<String, Tablet> = BTreeMap::new();
        for path in names {
            let read = |file: &str| {
                let words = fs::read_to_string(path.join(file)).unwrap_or_default();
                words.trim().to_owned()
            };
            let about = root.join("run/udev/data/c").to_string_lossy().into_owned() + &read("dev");
            let about = fs::read_to_string(about).unwrap_or_default();
            let about: HashMap<&str, &str> = about
                .lines()
                .filter_map(|line| line.strip_prefix("E:")?.split_once('='))
                .collect();
            let is = |kind: &str| about.get(kind) == Some(&"1");
            let is_outside = ["0003", "0005"].contains(&read("device/id/bustype").as_str());
            if is("ID_INPUT_TOUCHPAD") {
                // Some drawing tablets have one, which isn't what a laptop has
                plugged.has_touchpad |= !is("ID_INPUT_TABLET");
            } else if is("ID_INPUT_TABLET") && !is("ID_INPUT_TABLET_PAD") {
                let id = read("device/name");
                let group = about.get("LIBINPUT_DEVICE_GROUP");
                let group = group.map_or_else(|| id.clone(), |group| (*group).to_owned());
                let maker = [read("device/id/vendor"), read("device/id/product")];
                let known = known.iter().find(|tablet| tablet.id == id);
                tablets.entry(group).or_insert_with(|| {
                    if let Some(known) = known {
                        return known.clone();
                    }
                    let (can_turn, shape) = look_up(&root.join(&TABLETS[1..]), &maker);
                    Tablet {
                        name: id.replace('_', " "),
                        id,
                        can_turn,
                        shape,
                    }
                });
            } else if is("ID_INPUT_MOUSE") && !is("ID_INPUT_POINTINGSTICK") {
                plugged.has_mouse |= is_outside;
            }
        }
        plugged.tablets = tablets.into_values().collect();
        plugged.tablets.sort_by(|a, b| a.name.cmp(&b.name));
        plugged
    }
}

/// Whether libwacom has this tablet as one that works both ways, and its shape
fn look_up(folder: &Path, [vendor, product]: &[String; 2]) -> (bool, Option<f32>) {
    let code = format!("|{vendor}|{product}|");
    let files = fs::read_dir(folder).into_iter().flatten().flatten();
    let about = files
        .map(|file| file.path())
        .filter(|path| path.extension().is_some_and(|end| end == "tablet"))
        .filter_map(|path| fs::read_to_string(path).ok())
        .find(|words| {
            let mut lines = words.lines();
            lines
                .find_map(|line| line.strip_prefix("DeviceMatch="))
                .is_some_and(|all| all.split(';').any(|one| format!("{one}|").contains(&code)))
        })
        .unwrap_or_default();
    let value = |name: &str| {
        let line = about.lines().find_map(|line| line.strip_prefix(name))?;
        // Some have a remark after the value
        line.strip_prefix('=')?.split_whitespace().next()
    };
    let length = |name| {
        value(name)?
            .parse()
            .ok()
            .filter(|length: &f32| *length > 0.0)
    };
    let shape = length("Width").zip(length("Height"));
    (
        value("Reversible") == Some("true"),
        shape.map(|(width, height)| width / height),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_and_writes_like_cosmic() {
        let words = "(state:Enabled,acceleration:Some((profile:Some(Flat),speed:0.2)),\
                     scroll_config:Some((method:Some(Edge),natural_scroll:None,\
                     scroll_button:None,scroll_factor:Some(2.0))))";
        let setup: Setup = ron::from_str(words).unwrap();
        assert!(!setup.accelerates());
        assert_eq!(setup.speed(), 71);
        assert_eq!(setup.scroll_speed(), 60);
        assert!(setup.scrolls_at_edge());
        assert!(setup.is_natural(true));
        assert_eq!(ron::to_string(&setup).unwrap(), words);
    }

    #[test]
    fn speeds_stay_where_they_are_put() {
        let mut setup = Setup::default();
        assert_eq!((setup.speed(), setup.scroll_speed()), (SPEED, SCROLL_SPEED));
        for speed in 1..=100 {
            setup.set_speed(speed);
            setup.set_scroll_speed(speed);
            assert_eq!((setup.speed(), setup.scroll_speed()), (speed, speed));
        }
    }

    #[test]
    fn a_change_of_taps_keeps_the_rest() {
        let mut setup = Setup::touchpad();
        setup.change_taps(|taps| taps.drag_lock = true);
        assert!(setup.taps().enabled && setup.taps().drag && setup.taps().drag_lock);
        assert!(!Setup::default().taps().enabled);
    }

    /// Makes a computer with these devices: name, bus, maker and what udev says
    fn computer(name: &str, devices: &[(&str, &str, [&str; 2], &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("bluecosm-{name}-{}", std::process::id()));
        let write = |path: String, words: &str| {
            let path = root.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, words).unwrap();
        };
        for (at, (name, bus, [vendor, product], about)) in devices.iter().enumerate() {
            let input = format!("sys/class/input/event{at}");
            write(format!("{input}/dev"), &format!("13:{at}\n"));
            write(format!("{input}/device/name"), &format!("{name}\n"));
            write(format!("{input}/device/id/bustype"), &format!("{bus}\n"));
            write(format!("{input}/device/id/vendor"), &format!("{vendor}\n"));
            write(
                format!("{input}/device/id/product"),
                &format!("{product}\n"),
            );
            write(format!("run/udev/data/c13:{at}"), about);
        }
        write(
            "usr/share/libwacom/one.tablet".into(),
            "[Device]\nDeviceMatch=usb|256c|006e||GM001;usb|256c|006d\nWidth=240 # guess\n\
             Height=150\n[Features]\nReversible=true\n",
        );
        root
    }

    #[test]
    fn finds_what_is_plugged_in() {
        let root = computer(
            "laptop",
            &[
                (
                    "ELAN Touchpad",
                    "0018",
                    ["04f3", "1"],
                    "E:ID_INPUT_TOUCHPAD=1\n",
                ),
                ("ELAN Mouse", "0018", ["04f3", "1"], "E:ID_INPUT_MOUSE=1\n"),
                (
                    "Huion_Tablet Pad",
                    "0003",
                    ["256c", "006d"],
                    "E:ID_INPUT_TABLET=1\nE:ID_INPUT_TABLET_PAD=1\nE:LIBINPUT_DEVICE_GROUP=3/a\n",
                ),
                (
                    "Huion_Tablet Pen",
                    "0003",
                    ["256c", "006d"],
                    "E:ID_INPUT_TABLET=1\nE:LIBINPUT_DEVICE_GROUP=3/a\n",
                ),
            ],
        );
        let plugged = Plugged::read_from(&root, &[]);
        fs::remove_dir_all(&root).unwrap();
        assert!(plugged.has_touchpad && !plugged.has_mouse);
        let tablet = Tablet {
            id: "Huion_Tablet Pen".into(),
            name: "Huion Tablet Pen".into(),
            can_turn: true,
            shape: Some(1.6),
        };
        assert_eq!(plugged.tablets, [tablet]);
    }

    #[test]
    fn a_mouse_on_a_cable_counts() {
        let mouse = ("Mouse", "0003", ["046d", "1"], "E:ID_INPUT_MOUSE=1\n");
        let root = computer("desktop", &[mouse]);
        let plugged = Plugged::read_from(&root, &[]);
        fs::remove_dir_all(&root).unwrap();
        assert!(plugged.has_mouse && !plugged.has_touchpad && plugged.tablets.is_empty());
    }
}
