//! The displays: what they can do, how they are set up, and where they are next to each other.
//! COSMIC's own tool reads and changes them.

use std::io;

use iced::{Rectangle, Size};

const TOOL: &str = "cosmic-randr";
/// The scale goes from this to that, in percent, in steps
pub const SCALES: (u32, u32) = (50, 320);
pub const SCALE_STEP: u32 = 5;
/// Edges that are this close to each other line up, in the pixels that windows see
const SNAP: f32 = 100.0;
/// How much of their edges two displays share at least
const SHARED: f32 = 80.0;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Display {
    /// The name of its connector
    pub id: String,
    pub is_on: bool,
    /// The display whose picture it shows
    pub mirrors: Option<String>,
    /// In millimetres, if it says so
    pub physical: (u32, u32),
    pub position: (i32, i32),
    /// In percent
    pub scale: u32,
    pub turn: Turn,
    pub modes: Vec<Mode>,
    pub mode: Option<Mode>,
    pub adaptive: Adaptive,
    pub adapts: Adapts,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub size: (u32, u32),
    /// In thousandths of a hertz
    pub rate: u32,
}

/// How a display is turned
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Turn {
    #[default]
    Normal,
    Quarter,
    Half,
    ThreeQuarters,
    /// Flipped too, which nobody can choose here
    Flipped {
        is_upright: bool,
    },
}

/// When the refresh rate follows what is on screen
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Adaptive {
    Always,
    Automatic,
    #[default]
    Off,
}

/// Whether the refresh rate can follow
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Adapts {
    #[default]
    Never,
    /// Only if it does so all the time
    Always,
    Freely,
}

impl Turn {
    pub const ALL: [(Self, &str); 4] = [
        (Self::Normal, "Standard"),
        (Self::Quarter, "Rotate 90°"),
        (Self::Half, "Rotate 180°"),
        (Self::ThreeQuarters, "Rotate 270°"),
    ];

    pub fn label(self) -> &'static str {
        let known = Self::ALL.iter().find(|(turn, _)| *turn == self);
        known.map_or("Flipped", |(_, label)| label)
    }

    fn read(word: &str) -> Self {
        match word {
            "rotate90" => Self::Quarter,
            "rotate180" => Self::Half,
            "rotate270" => Self::ThreeQuarters,
            "flipped" | "flipped180" => Self::Flipped { is_upright: false },
            "flipped90" | "flipped270" => Self::Flipped { is_upright: true },
            _ => Self::Normal,
        }
    }

    fn word(self) -> Option<&'static str> {
        match self {
            Self::Normal => Some("normal"),
            Self::Quarter => Some("rotate90"),
            Self::Half => Some("rotate180"),
            Self::ThreeQuarters => Some("rotate270"),
            Self::Flipped { .. } => None,
        }
    }

    fn is_upright(self) -> bool {
        matches!(
            self,
            Self::Quarter | Self::ThreeQuarters | Self::Flipped { is_upright: true }
        )
    }
}

impl Adaptive {
    fn word(self) -> &'static str {
        match self {
            Self::Always => "true",
            Self::Automatic => "automatic",
            Self::Off => "false",
        }
    }
}

impl Display {
    pub fn is_built_in(&self) -> bool {
        let built_in = ["eDP-", "LVDS-", "DSI-"];
        built_in.iter().any(|kind| self.id.starts_with(kind))
    }

    /// Whether it has a place of its own next to the others
    pub fn is_placed(&self) -> bool {
        self.is_on && self.mirrors.is_none() && self.mode.is_some()
    }

    /// Its diagonal, such as `13.3″ `
    fn inches(&self) -> String {
        let (width, height) = (self.physical.0 as f32, self.physical.1 as f32);
        let inches = width.hypot(height) / 25.4;
        if inches < 1.0 {
            String::new()
        } else if (inches - inches.round()).abs() < 0.15 {
            format!("{inches:.0}″ ")
        } else {
            format!("{inches:.1}″ ")
        }
    }

    pub fn name(&self) -> String {
        let inches = self.inches();
        if !self.is_built_in() {
            format!("{inches}{} external display", self.id)
        } else if inches.is_empty() {
            "Laptop display".to_owned()
        } else {
            format!("{inches}laptop display")
        }
    }

    pub fn short_name(&self) -> String {
        let inches = self.inches();
        if !self.is_built_in() {
            format!("{inches}{}", self.id)
        } else if inches.is_empty() {
            "Laptop".to_owned()
        } else {
            format!("{inches}laptop")
        }
    }

    /// Where it is, in the pixels that windows see
    pub fn area(&self) -> Rectangle {
        let (width, height) = self.mode.map_or((0, 0), |mode| mode.size);
        let scale = self.scale.max(1) as f32 / 100.0;
        let size = Size::new(width as f32, height as f32) * (1.0 / scale);
        let (width, height) = if self.turn.is_upright() {
            (size.height, size.width)
        } else {
            (size.width, size.height)
        };
        Rectangle {
            x: self.position.0 as f32,
            y: self.position.1 as f32,
            width: width.round(),
            height: height.round(),
        }
    }

    /// The scale that COSMIC gives a new display like this one
    pub fn usual_scale(&self) -> u32 {
        const INCH: f32 = 25.4;
        let Some(mode) = self.modes.iter().max_by_key(|mode| mode.size) else {
            return 100;
        };
        let (across, down) = mode.size;
        let shorter = across.min(down);
        let (width, height) = (self.physical.0 as f32 / INCH, self.physical.1 as f32 / INCH);
        if width <= 0.0 || height <= 0.0 {
            return if shorter <= 1600 { 100 } else { 200 };
        }
        // A television is far away
        if !self.is_built_in() && height >= 19.0 {
            return if shorter <= 1200 { 100 } else { 200 };
        }
        let dots = (across as f32 / width + down as f32 / height) / 2.0;
        let usual = if self.is_built_in() { 144.0 } else { 120.0 };
        let scale = ((dots / usual * 100.0).round() as u32).next_multiple_of(50);
        match shorter {
            ..=1200 => 100,
            1201..=1600 => scale.clamp(100, 150),
            1601..2000 => scale.clamp(100, 200),
            _ => 200,
        }
    }

    /// All resolutions, the largest first
    pub fn sizes(&self) -> Vec<(u32, u32)> {
        let mut sizes: Vec<_> = self.modes.iter().map(|mode| mode.size).collect();
        sizes.sort_unstable();
        sizes.dedup();
        sizes.reverse();
        sizes
    }

    /// The refresh rates at this resolution, the fastest first
    pub fn rates(&self, size: (u32, u32)) -> Vec<u32> {
        let modes = self.modes.iter().filter(|mode| mode.size == size);
        let mut rates: Vec<_> = modes.map(|mode| mode.rate).collect();
        rates.sort_unstable();
        rates.dedup();
        rates.reverse();
        rates
    }

    /// Takes this resolution, and stays at the refresh rate if there is about the same.
    pub fn resize(&mut self, size: (u32, u32)) {
        let rates = self.rates(size);
        let hertz = |rate: u32| (rate + 500) / 1000;
        let now = self.mode.map(|mode| hertz(mode.rate));
        let same = rates.iter().find(|rate| Some(hertz(**rate)) == now);
        if let Some(&rate) = same.or(rates.first()) {
            self.mode = Some(Mode { size, rate });
        }
    }
}

/// How a rate is written among others. Two that are nearly the same get decimals.
pub fn rate_label(rate: u32, all: &[u32]) -> String {
    let hertz = |rate: u32| (rate + 500) / 1000;
    let same = all.iter().filter(|other| hertz(**other) == hertz(rate));
    if same.count() > 1 {
        format!("{:.2} Hz", f64::from(rate) / 1000.0)
    } else {
        format!("{} Hz", hertz(rate))
    }
}

// Reading and changing

/// All displays that are connected, the built-in ones first
pub async fn list() -> io::Result<Vec<Display>> {
    let mut command = tokio::process::Command::new(TOOL);
    let list = command.args(["list", "--kdl"]).output().await?;
    if list.status.success() {
        Ok(read(&String::from_utf8_lossy(&list.stdout)))
    } else {
        let why = String::from_utf8_lossy(&list.stderr).trim().to_owned();
        Err(io::Error::other(why))
    }
}

fn read(list: &str) -> Vec<Display> {
    let mut displays: Vec<Display> = Vec::new();
    for line in list.lines().map(str::trim) {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        // Yes and no are written in two ways
        let is_true = |words: &str| words.trim_start_matches('#').starts_with("true");
        let quoted = || rest.split('"').nth(1).unwrap_or_default();
        if word == "output" {
            displays.push(Display {
                id: quoted().to_owned(),
                is_on: rest.split("enabled=").nth(1).is_some_and(is_true),
                scale: 100,
                ..Display::default()
            });
            continue;
        }
        let Some(display) = displays.last_mut() else {
            continue;
        };
        let mut numbers = rest.split(' ').filter_map(|part| part.parse::<i32>().ok());
        let mut pair = || Some((numbers.next()?, numbers.next()?));
        match word {
            "physical" => {
                let (width, height) = pair().unwrap_or_default();
                display.physical = (width.max(0) as u32, height.max(0) as u32);
            }
            "position" => display.position = pair().unwrap_or_default(),
            "scale" => {
                let scale = rest.parse::<f32>().unwrap_or(1.0);
                display.scale = (scale * 100.0).round() as u32;
            }
            "transform" => display.turn = Turn::read(quoted()),
            "mirroring" => display.mirrors = Some(quoted().to_owned()),
            "adaptive_sync_support" => {
                display.adapts = match quoted() {
                    "requires_modeset" => Adapts::Always,
                    _ if is_true(rest) => Adapts::Freely,
                    _ => Adapts::Never,
                };
            }
            "adaptive_sync" => {
                display.adaptive = match quoted() {
                    "automatic" => Adaptive::Automatic,
                    _ if is_true(rest) => Adaptive::Always,
                    _ => Adaptive::Off,
                };
            }
            "mode" => {
                let mut numbers = rest.split(' ').filter_map(|part| part.parse::<u32>().ok());
                let mut next = || numbers.next();
                if let (Some(width), Some(height), Some(rate)) = (next(), next(), next()) {
                    let size = (width, height);
                    let mode = Mode { size, rate };
                    display.modes.push(mode);
                    if rest.split("current=").nth(1).is_some_and(is_true) {
                        display.mode = Some(mode);
                    }
                }
            }
            _ => {}
        }
    }
    displays.sort_by_key(|display| (!display.is_built_in(), display.id.clone()));
    displays
}

/// What to tell COSMIC's tool to get from one setup to another, one after the other
fn steps(from: &[Display], to: &[Display]) -> Vec<Vec<String>> {
    let mut steps = Vec::new();
    // What turns on comes first, since one display has to stay on
    let mut last = Vec::new();
    for new in to {
        let Some(old) = from.iter().find(|old| old.id == new.id) else {
            continue;
        };
        let id = new.id.as_str();
        if !new.is_on {
            if old.is_on {
                last.push(vec!["disable".to_owned(), id.to_owned()]);
            }
            continue;
        }
        if let Some(other) = &new.mirrors {
            if old.mirrors != new.mirrors || !old.is_on {
                last.push(vec!["mirror".to_owned(), id.to_owned(), other.clone()]);
            }
            continue;
        }
        let is_new = !old.is_on || old.mirrors.is_some();
        if is_new {
            steps.push(vec!["enable".to_owned(), id.to_owned()]);
        }
        let Some(mode) = new.mode else {
            continue;
        };
        let mut options = Vec::new();
        let mut add = |name: &str, value: String| options.extend([name.to_owned(), value]);
        if new.scale != old.scale {
            add(
                "--scale",
                format!("{}.{:02}", new.scale / 100, new.scale % 100),
            );
        }
        if new.turn != old.turn
            && let Some(word) = new.turn.word()
        {
            add("--transform", word.to_owned());
        }
        if new.adaptive != old.adaptive {
            add("--adaptive-sync", new.adaptive.word().to_owned());
        }
        if new.position != old.position {
            add("--pos-x", new.position.0.to_string());
            add("--pos-y", new.position.1.to_string());
        }
        if new.mode == old.mode && options.is_empty() {
            continue;
        }
        let mut step = vec!["mode".to_owned()];
        step.append(&mut options);
        // Without the rate it takes any at this resolution
        let rate = format!("{}.{:03}", mode.rate / 1000, mode.rate % 1000);
        step.extend(["--refresh".to_owned(), rate, id.to_owned()]);
        step.extend([mode.size.0.to_string(), mode.size.1.to_string()]);
        steps.push(step);
    }
    steps.append(&mut last);
    steps
}

/// Goes from one setup to another. What comes back is how the displays are afterwards, whether or
/// not all of it worked.
pub async fn change(from: Vec<Display>, to: Vec<Display>) -> (io::Result<()>, Vec<Display>) {
    let mut result = Ok(());
    for step in steps(&from, &to) {
        let done = tokio::process::Command::new(TOOL).args(&step).output();
        let why = match done.await {
            Ok(done) if done.status.success() => continue,
            Ok(done) => String::from_utf8_lossy(&done.stderr).trim().to_owned(),
            Err(why) => why.to_string(),
        };
        result = Err(io::Error::other(format!("{}: {why}", step.join(" "))));
        break;
    }
    match list().await {
        Ok(now) => (result, now),
        Err(why) => (result.and(Err(why)), from),
    }
}

// Where they are

fn overlaps(one: &Rectangle, other: &Rectangle) -> bool {
    one.x < other.x + other.width
        && other.x < one.x + one.width
        && one.y < other.y + other.height
        && other.y < one.y + one.height
}

/// Whether the pointer can easily go from one to the other
fn touches(one: &Rectangle, other: &Rectangle) -> bool {
    let shares = |start: f32, end: f32, from: f32, to: f32| end.min(to) - start.max(from) >= SHARED;
    let (right, bottom) = (one.x + one.width, one.y + one.height);
    let (other_right, other_bottom) = (other.x + other.width, other.y + other.height);
    let beside = right == other.x || other_right == one.x;
    let above = bottom == other.y || other_bottom == one.y;
    beside && shares(one.y, bottom, other.y, other_bottom)
        || above && shares(one.x, right, other.x, other_right)
}

/// The nearest place next to one of the others where it covers none of them
fn next_to(area: Rectangle, others: &[Rectangle]) -> Rectangle {
    // Along an edge it lines up with an end of the other one if it is close to it
    let along = |at: f32, size: f32, start: f32, room: f32| {
        let at = at.clamp(start - size + SHARED, (start + room - SHARED).max(start));
        let end = start + room - size;
        if (at - start).abs() <= SNAP {
            start
        } else if (at - end).abs() <= SNAP {
            end
        } else {
            at.round()
        }
    };
    let places = others.iter().flat_map(|other| {
        let y = along(area.y, area.height, other.y, other.height);
        let x = along(area.x, area.width, other.x, other.width);
        [
            (other.x - area.width, y),
            (other.x + other.width, y),
            (x, other.y - area.height),
            (x, other.y + other.height),
        ]
    });
    let places = places.map(|(x, y)| Rectangle { x, y, ..area });
    let free = places.filter(|place| others.iter().all(|other| !overlaps(place, other)));
    let far = |place: &Rectangle| (place.x - area.x).hypot(place.y - area.y);
    free.min_by(|one, other| far(one).total_cmp(&far(other)))
        .unwrap_or(area)
}

/// Brings displays together after one of them went somewhere, or has another size than it had
/// before. They touch, and none covers another. The one that was moved goes to the others, and the
/// others make room for one that has another size.
pub fn settle(displays: &mut [Display], changed: &str, before: Option<Rectangle>) {
    let was_moved = before.is_none();
    let now = displays.iter().find(|display| display.id == changed);
    if let (Some(before), Some(now)) = (before, now.map(Display::area)) {
        let more = now.size() - before.size();
        for other in displays.iter_mut().filter(|display| display.id != changed) {
            if other.position.0 as f32 >= before.x + before.width {
                other.position.0 += more.width as i32;
            } else if other.position.1 as f32 >= before.y + before.height {
                other.position.1 += more.height as i32;
            }
        }
    }
    let areas = |displays: &[Display]| {
        let placed = displays.iter().enumerate();
        let placed = placed.filter(|(_, display)| display.is_placed());
        placed
            .map(|(at, display)| (at, display.area()))
            .collect::<Vec<_>>()
    };
    let mut open = areas(displays);
    let is_last = |at: usize| (displays[at].id == changed) == was_moved;
    open.sort_by(|(one, a), (other, b)| {
        let order = is_last(*one).cmp(&is_last(*other));
        order.then(a.x.total_cmp(&b.x)).then(a.y.total_cmp(&b.y))
    });
    let mut done: Vec<Rectangle> = Vec::new();
    let mut places = Vec::new();
    while !open.is_empty() {
        let fits = |area: &Rectangle| {
            done.iter().any(|other| touches(area, other))
                && !done.iter().any(|other| overlaps(area, other))
        };
        // Those that are fine where they are stay there
        let next = open.iter().position(|(at, area)| {
            fits(area) && !(was_moved && displays[*at].id == changed && open.len() > 1)
        });
        let (at, area) = open.remove(next.unwrap_or(0));
        let area = if done.is_empty() || next.is_some() {
            area
        } else {
            next_to(area, &done)
        };
        done.push(area);
        places.push((at, area));
    }
    let left = done.iter().map(|area| area.x).fold(f32::MAX, f32::min);
    let top = done.iter().map(|area| area.y).fold(f32::MAX, f32::min);
    for (at, area) in places {
        displays[at].position = ((area.x - left) as i32, (area.y - top) as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r#"output "DP-2" enabled=#true {
  description make="Dell Inc." model="DELL U2720Q"
  physical 600 340
  position 1504 0
  scale 1.00
  transform "normal"
  adaptive_sync_support #true
  adaptive_sync "automatic"
  modes {
    mode 2560 1440 59951
    mode 2560 1440 143912 current=#true preferred=#true
    mode 1920 1080 60000
    mode 1920 1080 59940
  }
}
output "HDMI-A-1" enabled=#false {
  physical 0 0
  modes {
    mode 1920 1080 60000 preferred=#true
  }
}
output "eDP-1" enabled=#true {
  physical 285 190
  position 0 437
  scale 1.50
  transform "normal"
  adaptive_sync_support "requires_modeset"
  adaptive_sync #false
  modes {
    mode 2256 1504 59999 current=#true preferred=#true
  }
}
"#;

    fn position(displays: &[Display], id: &str) -> (i32, i32) {
        let display = displays.iter().find(|display| display.id == id);
        display.unwrap().position
    }

    #[test]
    fn reads_what_cosmics_tool_lists() {
        let all = read(LIST);
        let ids: Vec<_> = all.iter().map(|display| display.id.as_str()).collect();
        assert_eq!(ids, ["eDP-1", "DP-2", "HDMI-A-1"]);
        assert_eq!(all[0].name(), "13.5″ laptop display");
        assert_eq!(all[1].name(), "27.2″ DP-2 external display");
        assert_eq!(all[2].short_name(), "HDMI-A-1");
        assert_eq!((all[0].scale, all[0].adapts), (150, Adapts::Always));
        assert_eq!(all[1].adaptive, Adaptive::Automatic);
        assert!(all[1].is_on && !all[2].is_on);
        assert_eq!(all[0].area().size(), Size::new(1504.0, 1003.0));
        assert_eq!((all[0].usual_scale(), all[1].usual_scale()), (150, 100));
        assert_eq!(all[1].sizes(), [(2560, 1440), (1920, 1080)]);
        let rates = all[1].rates((1920, 1080));
        assert_eq!(rate_label(rates[1], &rates), "59.94 Hz");
        assert_eq!(rate_label(143_912, &[143_912, 59_951]), "144 Hz");
    }

    #[test]
    fn says_only_what_changes() {
        let before = read(LIST);
        assert!(steps(&before, &before).is_empty());
        let mut after = before.clone();
        after[1].scale = 125;
        after[1].resize((1920, 1080));
        let told = |from: &[Display], to: &[Display]| -> Vec<String> {
            steps(from, to).iter().map(|step| step.join(" ")).collect()
        };
        assert_eq!(
            told(&before, &after),
            ["mode --scale 1.25 --refresh 60.000 DP-2 1920 1080"]
        );
        assert_eq!(
            told(&after, &before),
            ["mode --scale 1.00 --refresh 143.912 DP-2 2560 1440"]
        );
        // One turns on before another one turns off
        let mut after = before.clone();
        after[0].is_on = false;
        after[2].is_on = true;
        assert_eq!(told(&before, &after), ["enable HDMI-A-1", "disable eDP-1"]);
        let mut mirrored = before.clone();
        mirrored[1].mirrors = Some("eDP-1".to_owned());
        assert_eq!(told(&before, &mirrored), ["mirror DP-2 eDP-1"]);
        assert_eq!(told(&mirrored, &before), ["enable DP-2"]);
    }

    #[test]
    fn displays_stay_together() {
        let mut all = read(LIST);
        // Dropped somewhere to the left, nearly in line with the top
        all[1].position = (-3000, 390);
        settle(&mut all, "DP-2", None);
        assert_eq!(position(&all, "DP-2"), (0, 0));
        assert_eq!(position(&all, "eDP-1"), (2560, 0));
        // It gets larger, and the other one makes room
        let before = Some(all[1].area());
        all[1].scale = 50;
        settle(&mut all, "DP-2", before);
        assert_eq!(position(&all, "eDP-1"), (5120, 0));
        let before = Some(all[1].area());
        all[1].scale = 200;
        settle(&mut all, "DP-2", before);
        assert_eq!(position(&all, "eDP-1"), (1280, 0));
        // Only a corner would touch
        let mut all = read(LIST);
        let before = Some(all[1].area());
        all[1].scale = 315;
        settle(&mut all, "DP-2", before);
        assert!(touches(&all[0].area(), &all[1].area()));
    }

    #[test]
    fn no_gap_stays_behind() {
        let mut all = read(LIST);
        all[2].is_on = true;
        all[2].mode = Some(all[2].modes[0]);
        all[2].position = (1504 + 2560, 0);
        // The one in the middle goes to the right end
        all[1].position = (6500, 0);
        settle(&mut all, "DP-2", None);
        let areas: Vec<_> = all.iter().map(Display::area).collect();
        assert!(touches(&areas[0], &areas[2]) && touches(&areas[2], &areas[1]));
        assert!(areas[1].x > areas[2].x);
    }
}
