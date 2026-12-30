//! The battery and its past, power modes, the times until the computer rests, and saving power
//! once the battery is low.

use std::{
    collections::HashMap,
    io,
    time::{Duration, SystemTime},
};

use futures::{Stream, StreamExt as _, stream};
use serde::{Deserialize, Serialize};
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, fdo::PropertiesProxy};

use crate::{
    bus::{self, Signals},
    config::Setting,
    kit::Icon,
};

pub(crate) const UPOWER: &str = "org.freedesktop.UPower";
const UPOWER_PATH: &str = "/org/freedesktop/UPower";
const DEVICE: &str = "org.freedesktop.UPower.Device";
/// All batteries as one
const ALL: &str = "/org/freedesktop/UPower/devices/DisplayDevice";
pub(crate) const MODES: &str = "org.freedesktop.UPower.PowerProfiles";
pub(crate) const MODES_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";
/// What computers from System76 have
pub(crate) const SYSTEM76: &str = "com.system76.PowerDaemon";
pub(crate) const SYSTEM76_PATH: &str = "/com/system76/PowerDaemon";

const IDLE: &str = "com.system76.CosmicIdle";
/// In milliseconds, as COSMIC keeps them. None is never.
pub const SCREEN_OFF: Setting<Option<u32>> =
    Setting::new(IDLE, "screen_off_time", Some(15 * MINUTE));
pub const SLEEP_ON_BATTERY: Setting<Option<u32>> =
    Setting::new(IDLE, "suspend_on_battery_time", Some(15 * MINUTE));
pub const SLEEP_PLUGGED_IN: Setting<Option<u32>> =
    Setting::new(IDLE, "suspend_on_ac_time", Some(30 * MINUTE));
pub const MINUTE: u32 = 60 * 1000;

const OWN: &str = "org.bluecosm.Power";
/// Whether a low battery switches to the mode that saves power
pub const SAVE_WHEN_LOW: Setting<bool> = Setting::new(OWN, "save_when_low", false);
/// The mode to go back to once the computer is plugged in
pub const BEFORE: Setting<Option<Mode>> = Setting::for_this_computer(OWN, "mode_before", None);
/// Whether somebody chose another mode although the battery is low
const LEAVE_IT: Setting<bool> = Setting::for_this_computer(OWN, "leave_it", false);
/// From here on the battery is low, in percent
pub const LOW: f64 = 20.0;

/// How much power the computer uses, from least to most
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    Saver,
    Balanced,
    Performance,
}

impl Mode {
    fn of(name: &str) -> Option<Self> {
        match name {
            "power-saver" | "Battery" => Some(Self::Saver),
            "balanced" | "Balanced" => Some(Self::Balanced),
            "performance" | "Performance" => Some(Self::Performance),
            _ => None,
        }
    }

    fn id(self) -> &'static str {
        match self {
            Self::Saver => "power-saver",
            Self::Balanced => "balanced",
            Self::Performance => "performance",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Saver => "Extended battery life",
            Self::Balanced => "Balanced",
            Self::Performance => "High performance",
        }
    }

    /// How long a full battery lasts in this mode, compared with the others. How much power a mode
    /// uses can't be known before it is on, so this is a guess.
    fn endurance(self) -> f32 {
        match self {
            Self::Saver => 1.35,
            Self::Balanced => 1.0,
            Self::Performance => 0.6,
        }
    }

    /// How long the battery lasts in this mode if it lasts this long in another.
    pub fn estimate(self, now: Self, left: Duration) -> Duration {
        left.mul_f32(self.endurance() / now.endurance())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Power {
    pub mode: Mode,
    /// The modes this computer has, from least to most power
    pub modes: Vec<Mode>,
}

async fn proxy(
    bus: &Connection,
    path: &str,
    interface: &'static str,
) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, UPOWER, path.to_owned(), interface).await
}

async fn modes(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, MODES, MODES_PATH, MODES).await
}

async fn system76(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, SYSTEM76, SYSTEM76_PATH, SYSTEM76).await
}

/// The power mode. None if no service for it runs.
pub async fn read_mode(bus: &Connection) -> Option<Power> {
    if let Ok(power) = read_common(bus).await {
        return Some(power);
    }
    let mode: String = system76(bus)
        .await
        .ok()?
        .call("GetProfile", &())
        .await
        .ok()?;
    Some(Power {
        mode: Mode::of(&mode)?,
        modes: vec![Mode::Saver, Mode::Balanced, Mode::Performance],
    })
}

async fn read_common(bus: &Connection) -> zbus::Result<Power> {
    let service = modes(bus).await?;
    let known: Vec<HashMap<String, OwnedVariant>> = service.get_property("Profiles").await?;
    let mode: String = service.get_property("ActiveProfile").await?;
    let known = known.iter().filter_map(|mode| {
        let name = <&str>::try_from(mode.get("Profile")?).ok()?;
        Mode::of(name)
    });
    Ok(Power {
        mode: Mode::of(&mode).unwrap_or(Mode::Balanced),
        modes: known.collect(),
    })
}

async fn set_mode(bus: &Connection, mode: Mode) -> zbus::Result<()> {
    let set = modes(bus)
        .await?
        .set_property("ActiveProfile", mode.id())
        .await;
    let Err(why) = set else {
        return Ok(());
    };
    let method = match mode {
        Mode::Saver => "Battery",
        Mode::Balanced => "Balanced",
        Mode::Performance => "Performance",
    };
    let set = system76(bus).await?.call_method(method, &()).await;
    set.map(drop).map_err(|_| why.into())
}

/// Somebody chose this mode, so it stays, however low the battery is.
pub async fn choose(bus: &Connection, mode: Mode) -> zbus::Result<()> {
    BEFORE.write(None).map_err(failed)?;
    LEAVE_IT.write(true).map_err(failed)?;
    set_mode(bus, mode).await
}

/// Whether a low battery saves power by itself. This takes effect right away.
pub async fn save_when_low(save: bool) -> zbus::Result<()> {
    SAVE_WHEN_LOW.write(save).map_err(failed)?;
    LEAVE_IT.write(false).map_err(failed)?;
    if let Some(before) = BEFORE.read().filter(|_| !save) {
        set_mode(&Connection::system().await?, before).await?;
        BEFORE.write(None).map_err(failed)?;
    }
    look_after().await;
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Flow {
    Discharging,
    Charging,
    Full,
    /// Plugged in, but it doesn't charge, for example because of a limit
    Waiting,
}

impl Flow {
    fn of(state: u32) -> Self {
        match state {
            1 => Self::Charging,
            4 => Self::Full,
            5 => Self::Waiting,
            _ => Self::Discharging,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub percent: f64,
    pub flow: Flow,
    /// Until it is empty, or full while it charges, if that is known
    pub left: Option<Duration>,
    pub health: Option<Health>,
}

impl Battery {
    pub fn is_plugged_in(&self) -> bool {
        self.flow != Flow::Discharging
    }

    pub fn icon(&self) -> Icon {
        match self.percent {
            _ if self.is_plugged_in() => Icon::BatteryCharging,
            ..=LOW => Icon::BatteryLow,
            ..=60.0 => Icon::Battery,
            _ => Icon::BatteryFull,
        }
    }

    pub fn is_low(&self) -> bool {
        !self.is_plugged_in() && self.percent <= LOW
    }
}

/// What is left of what the battery could hold when it was new
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Health {
    pub percent: f64,
    /// What it holds now, and what it held when it was new, in watt hours
    pub holds: f64,
    pub held: f64,
    pub cycles: Option<i32>,
}

/// Something with a battery of its own, such as a mouse
#[derive(Debug, Clone, PartialEq)]
pub struct Gadget {
    pub name: String,
    pub icon: Icon,
    pub percent: f64,
    pub flow: Flow,
    pub left: Option<Duration>,
}

/// The charge at a moment
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sample {
    /// Seconds since 1970
    time: u64,
    percent: f64,
    /// None if the computer was off
    flow: Option<Flow>,
}

/// The charge around a moment in the past, and whether it was charging. None if nobody knows.
pub type Slot = Option<(f64, bool)>;
/// How many slots there are, and how long each is in seconds
pub const SLOTS: usize = 24;
const SLOT: u64 = 30 * 60;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Batteries {
    /// None if the computer has no battery
    pub own: Option<Battery>,
    pub gadgets: Vec<Gadget>,
    /// The last twelve hours. None if they weren't asked for.
    pub past: Option<[Slot; SLOTS]>,
}

pub async fn read(past: bool) -> Batteries {
    match try_read(past).await {
        Ok(batteries) => batteries,
        Err(why) => {
            eprintln!("The batteries can't be read: {why}");
            Batteries::default()
        }
    }
}

/// The batteries, now and whenever something about them changes
pub fn follow() -> impl Stream<Item = Batteries> {
    let start = async {
        let bus = bus::system().await?;
        let signals = [
            Signals::About(UPOWER, UPOWER_PATH),
            Signals::Below(UPOWER, "/org/freedesktop/UPower/devices"),
        ];
        bus::changes(&bus, &signals).await
    };
    stream::once(start).flat_map(|changes| match changes {
        Ok(changes) => stream::once(async {})
            .chain(changes)
            .then(|()| read(false))
            .boxed(),
        Err(why) => {
            eprintln!("The batteries can't be followed: {why}");
            stream::empty().boxed()
        }
    })
}

async fn try_read(past: bool) -> zbus::Result<Batteries> {
    let bus = bus::system().await?;
    let mut batteries = Batteries {
        own: read_own(&bus).await?,
        ..Batteries::default()
    };
    let upower = proxy(&bus, UPOWER_PATH, UPOWER).await?;
    let devices: Vec<OwnedObjectPath> = upower.call("EnumerateDevices", &()).await?;
    let mut parts = Vec::new();
    let mut main = None;
    for path in devices {
        let device = proxy(&bus, &path, DEVICE).await?;
        // One that has just gone doesn't matter
        let Ok(kind) = device.get_property::<u32>("Type").await else {
            continue;
        };
        if kind != 2 {
            batteries.gadgets.extend(read_gadget(&device, kind).await);
        } else if device.get_property("PowerSupply").await.unwrap_or(false) {
            parts.extend(read_health(&device).await);
            main.get_or_insert(device);
        }
    }
    batteries
        .gadgets
        .sort_by(|one, other| one.name.cmp(&other.name));
    if let Some(own) = &mut batteries.own {
        own.health = together(&parts);
        if past && let Some(main) = main {
            let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH);
            let now = now.unwrap_or_default().as_secs();
            batteries.past = Some(slots(&read_past(&main).await, now));
        }
    }
    Ok(batteries)
}

/// The battery of the computer, or all of them as one
async fn read_own(bus: &Connection) -> zbus::Result<Option<Battery>> {
    let all = proxy(bus, ALL, DEVICE).await?;
    let kind: u32 = all.get_property("Type").await?;
    if kind != 2 || !all.get_property("IsPresent").await? {
        return Ok(None);
    }
    let flow = Flow::of(all.get_property("State").await?);
    Ok(Some(Battery {
        percent: all
            .get_property::<f64>("Percentage")
            .await?
            .clamp(0.0, 100.0),
        flow,
        left: read_left(&all, flow).await,
        health: None,
    }))
}

async fn read_left(device: &Proxy<'_>, flow: Flow) -> Option<Duration> {
    let name = if flow == Flow::Charging {
        "TimeToFull"
    } else {
        "TimeToEmpty"
    };
    let seconds: i64 = device.get_property(name).await.ok()?;
    let seconds = u64::try_from(seconds).ok()?;
    (seconds > 0).then(|| Duration::from_secs(seconds))
}

/// The numbers are those of `UpDeviceKind` in UPower
fn gadget_icon(kind: u32) -> Icon {
    match kind {
        3 => Icon::Battery,
        4 | 20 => Icon::Display,
        5 => Icon::Mouse,
        6 => Icon::Keyboard,
        7..=9 => Icon::Phone,
        10 => Icon::Tablet,
        11 => Icon::Laptop,
        12 => Icon::Gamepad,
        13 => Icon::Pencil,
        14 => Icon::Touchpad,
        15 | 16 => Icon::Ethernet,
        17 | 19 => Icon::Headphones,
        18 | 21 => Icon::Speaker,
        23 | 24 => Icon::Printer,
        25 => Icon::Screenshot,
        26 => Icon::Clock,
        _ => Icon::Bluetooth,
    }
}

async fn read_gadget(device: &Proxy<'_>, kind: u32) -> Option<Gadget> {
    // Nothing that UPower knows, and the charger
    if kind < 2 {
        return None;
    }
    let percent: f64 = device.get_property("Percentage").await.ok()?;
    let flow = Flow::of(device.get_property("State").await.unwrap_or(0));
    let name: String = device.get_property("Model").await.unwrap_or_default();
    Some(Gadget {
        name: if name.is_empty() {
            "Unknown device".to_owned()
        } else {
            name
        },
        icon: gadget_icon(kind),
        percent: percent.clamp(0.0, 100.0),
        flow,
        left: read_left(device, flow).await,
    })
}

async fn read_health(device: &Proxy<'_>) -> Option<Health> {
    let holds: f64 = device.get_property("EnergyFull").await.ok()?;
    let held: f64 = device.get_property("EnergyFullDesign").await.ok()?;
    if holds <= 0.0 || held <= 0.0 {
        return None;
    }
    let cycles: i32 = device.get_property("ChargeCycles").await.unwrap_or(-1);
    Some(Health {
        percent: holds / held * 100.0,
        holds,
        held,
        cycles: (cycles >= 0).then_some(cycles),
    })
}

/// Several batteries as one
fn together(parts: &[Health]) -> Option<Health> {
    let (holds, held) = parts.iter().fold((0.0, 0.0), |(holds, held), part| {
        (holds + part.holds, held + part.held)
    });
    (held > 0.0).then(|| Health {
        percent: (holds / held * 100.0).min(100.0),
        holds,
        held,
        cycles: parts.iter().filter_map(|part| part.cycles).max(),
    })
}

async fn read_past(device: &Proxy<'_>) -> Vec<Sample> {
    /// About how many samples to get at most
    const DETAIL: u32 = 1000;
    // A bit more than what shows, so that the first slot knows how it began
    let length = (SLOTS as u32 + 4) * SLOT as u32;
    let samples: zbus::Result<Vec<(u32, f64, u32)>> =
        device.call("GetHistory", &("charge", length, DETAIL)).await;
    let samples = samples.unwrap_or_default().into_iter();
    let samples = samples.map(|(time, percent, state)| Sample {
        time: time.into(),
        percent,
        flow: (state != 0).then(|| Flow::of(state)),
    });
    samples.collect()
}

/// Sorts samples into slots of half an hour. UPower only takes one when something changes, so a slot
/// without any is like the one before.
fn slots(samples: &[Sample], now: u64) -> [Slot; SLOTS] {
    let mut samples = samples.to_vec();
    samples.sort_by_key(|sample| sample.time);
    let start = now.saturating_sub(SLOTS as u64 * SLOT);
    let mut slots = [None; SLOTS];
    let mut before: Slot = None;
    let mut samples = samples.into_iter().peekable();
    for (index, slot) in slots.iter_mut().enumerate() {
        let end = start + (index as u64 + 1) * SLOT;
        let begin = end - SLOT;
        let mut last = before;
        let mut charged = false;
        while let Some(sample) = samples.next_if(|sample| sample.time <= end) {
            last = sample.flow.map(|flow| {
                let charges = flow != Flow::Discharging;
                charged |= charges && sample.time > begin;
                (sample.percent, charges)
            });
        }
        before = last;
        *slot = last.map(|(percent, charges)| (percent, charges || charged));
    }
    slots
}

/// The light of the power button on a Thelio
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LightAt {
    On,
    Off,
    Sleep,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ButtonLight {
    pub brightness: u8,
    /// 1 if it pulses
    pub pulse: u8,
}

impl LightAt {
    pub const ALL: [Self; 3] = [Self::On, Self::Off, Self::Sleep];
    pub const BRIGHTEST: u32 = 31;

    fn id(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Sleep => "suspend",
        }
    }
}

/// The lights of the power button. Empty on computers without one.
pub async fn read_lights() -> Vec<(LightAt, ButtonLight)> {
    let mut lights = Vec::new();
    let read = async {
        let bus = Connection::system().await?;
        let service = system76(&bus).await?;
        for at in LightAt::ALL {
            let (brightness, pulse) = service.call("GetThelioLed", &at.id()).await?;
            lights.push((at, ButtonLight { brightness, pulse }));
        }
        zbus::Result::Ok(())
    };
    // Most computers don't have it, which isn't worth a word
    let _ = read.await;
    lights
}

/// Changes a light, for good or only for now.
pub async fn set_light(at: LightAt, light: ButtonLight, keep: bool) {
    let method = if keep {
        "SetThelioLed"
    } else {
        "SetThelioLedNoSave"
    };
    let set = async {
        let bus = Connection::system().await?;
        let light = (at.id(), light.brightness, light.pulse);
        system76(&bus).await?.call_method(method, &light).await
    };
    if let Err(why) = set.await {
        eprintln!("The light of the power button didn't change: {why}");
    }
}

/// What a low battery means for the power mode
#[derive(Debug, Clone, Copy, PartialEq)]
enum Step {
    Nothing,
    /// Saves power, and remembers this mode
    Save(Mode),
    GoBack(Mode),
    /// Somebody chose another mode, which stays
    LeaveIt,
    /// The next time counts again
    Forget,
}

fn step(battery: &Battery, mode: Mode, auto: bool, before: Option<Mode>, leave: bool) -> Step {
    match before {
        Some(before) if battery.is_plugged_in() => Step::GoBack(before),
        Some(_) if mode != Mode::Saver => Step::LeaveIt,
        None if leave && !battery.is_low() => Step::Forget,
        None if auto && !leave && battery.is_low() && mode != Mode::Saver => Step::Save(mode),
        _ => Step::Nothing,
    }
}

/// Saves power if the battery is low and that is wanted, or goes back to how it was.
pub async fn look_after() {
    if let Err(why) = try_look_after().await {
        eprintln!("The power mode can't follow the battery: {why}");
    }
}

async fn try_look_after() -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let (Some(battery), Some(power)) = (read_own(&bus).await?, read_mode(&bus).await) else {
        return Ok(());
    };
    let auto = SAVE_WHEN_LOW.read();
    let step = step(&battery, power.mode, auto, BEFORE.read(), LEAVE_IT.read());
    let write = |before, leave| -> io::Result<()> {
        BEFORE.write(before)?;
        LEAVE_IT.write(leave)
    };
    match step {
        Step::Nothing => {}
        Step::Save(mode) => save_power(mode).await?,
        // The mode goes first, so that somebody else who looks after it sees no choice in between
        Step::GoBack(mode) => {
            set_mode(&bus, mode).await?;
            write(None, false).map_err(failed)?;
        }
        Step::LeaveIt => write(None, true).map_err(failed)?,
        Step::Forget => write(None, false).map_err(failed)?,
    }
    Ok(())
}

fn failed(why: io::Error) -> zbus::Error {
    zbus::Error::Failure(why.to_string())
}

/// Saves power until the computer is plugged in, and then goes back to this mode.
pub async fn save_power(now: Mode) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    set_mode(&bus, Mode::Saver).await?;
    BEFORE.write(Some(now)).map_err(failed)
}

/// Looks after the power mode whenever the battery or the mode changes. It sleeps in between.
pub async fn keep_looking_after() -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let device = PropertiesProxy::new(&bus, UPOWER, ALL).await?;
    let battery = device.receive_properties_changed().await?;
    let modes = PropertiesProxy::new(&bus, MODES, MODES_PATH).await?;
    let modes = modes.receive_properties_changed().await?;
    let mut changes = stream::select(battery, modes);
    loop {
        look_after().await;
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn battery(percent: f64, flow: Flow) -> Battery {
        Battery {
            percent,
            flow,
            left: None,
            health: None,
        }
    }

    #[test]
    fn knows_devices_by_their_numbers() {
        let icons = [
            (5, Icon::Mouse),
            (10, Icon::Tablet),
            (14, Icon::Touchpad),
            (17, Icon::Headphones),
            (23, Icon::Printer),
            (25, Icon::Screenshot),
            (28, Icon::Bluetooth),
        ];
        for (kind, icon) in icons {
            assert_eq!(gadget_icon(kind), icon, "{kind}");
        }
    }

    #[test]
    fn the_battery_icon_shows_how_full_it_is() {
        let icon = |percent, flow| battery(percent, flow).icon();
        assert_eq!(icon(20.0, Flow::Discharging), Icon::BatteryLow);
        assert_eq!(icon(20.5, Flow::Discharging), Icon::Battery);
        assert_eq!(icon(85.0, Flow::Discharging), Icon::BatteryFull);
        assert_eq!(icon(10.0, Flow::Charging), Icon::BatteryCharging);
    }

    #[test]
    fn saves_power_until_it_is_plugged_in() {
        let low = battery(18.0, Flow::Discharging);
        let plugged = battery(18.0, Flow::Charging);
        let balanced = Mode::Balanced;
        assert_eq!(step(&low, balanced, false, None, false), Step::Nothing);
        assert_eq!(
            step(&low, balanced, true, None, false),
            Step::Save(balanced)
        );
        let before = Some(balanced);
        assert_eq!(step(&low, Mode::Saver, true, before, false), Step::Nothing);
        assert_eq!(
            step(&plugged, Mode::Saver, true, before, false),
            Step::GoBack(balanced)
        );
        // Another choice counts until the battery isn't low any more
        assert_eq!(step(&low, balanced, true, before, false), Step::LeaveIt);
        assert_eq!(step(&low, balanced, true, None, true), Step::Nothing);
        assert_eq!(step(&plugged, balanced, true, None, true), Step::Forget);
    }

    #[test]
    fn sorts_the_past_into_half_hours() {
        let now = 1_000_000;
        let sample = |minutes: u64, percent, flow| Sample {
            time: now - minutes * 60,
            percent,
            flow,
        };
        let samples = [
            sample(10, 80.0, Some(Flow::Discharging)),
            sample(100, 90.0, Some(Flow::Full)),
            sample(130, 85.0, Some(Flow::Charging)),
            sample(200, 40.0, Some(Flow::Discharging)),
            sample(290, 60.0, None),
            sample(800, 70.0, Some(Flow::Discharging)),
        ];
        let slots = slots(&samples, now);
        assert_eq!(slots[0], Some((70.0, false)));
        assert_eq!(slots[13], Some((70.0, false)));
        // Off
        assert_eq!(slots[14], None);
        assert_eq!(slots[17], Some((40.0, false)));
        assert_eq!(slots[19], Some((85.0, true)));
        assert_eq!(slots[22], Some((90.0, true)));
        assert_eq!(slots[23], Some((80.0, false)));
    }

    #[test]
    fn two_batteries_count_as_one() {
        let part = |holds, cycles| Health {
            percent: holds / 25.0 * 100.0,
            holds,
            held: 25.0,
            cycles,
        };
        let both = together(&[part(20.0, None), part(15.0, Some(300))]).unwrap();
        assert_eq!((both.percent, both.cycles), (70.0, Some(300)));
        assert_eq!(together(&[]), None);
    }

    #[test]
    fn a_mode_that_saves_power_lasts_longer() {
        let hours = |hours: u64| Duration::from_secs(hours * 3600);
        assert_eq!(Mode::Balanced.estimate(Mode::Balanced, hours(4)), hours(4));
        assert!(Mode::Saver.estimate(Mode::Balanced, hours(4)) > hours(5));
        assert!(Mode::Performance.estimate(Mode::Saver, hours(4)) < hours(2));
    }
}
