//! Everything that the system tells and changes over D-Bus. A service that is missing, or a device
//! this computer doesn't have, leaves its part empty.

use futures::{Stream, StreamExt, stream};
use zbus::{Connection, OwnedObjectPath, Proxy};

use crate::attempt::{self, News};
use crate::bus::{self, Signals};
use crate::hardware::bluetooth::{self, BLUEZ, Bluetooth};
use crate::hardware::manager::{NETWORK, NETWORK_PATH};
use crate::hardware::network::{self, ActiveVpn, Connections};
use crate::hardware::power::{self, Mode, Power, UPOWER};
use crate::hardware::wifi::{self, Network, Wifi};
use crate::icon::Icon;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct System {
    pub wifi: Option<Wifi>,
    /// Cable and VPN. None if they weren't asked for.
    pub connections: Option<Connections>,
    /// The VPNs that are on
    pub vpns: Vec<ActiveVpn>,
    /// Whether there is a connection over cable
    pub wired: bool,
    pub bluetooth: Option<Bluetooth>,
    pub power: Option<Power>,
    /// Screen brightness in percent
    pub brightness: Option<u32>,
    pub keyboard: Option<KeyboardLight>,
}

/// Keyboards have only a few steps of light, so this counts steps.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyboardLight {
    pub level: u32,
    pub max: u32,
}

impl KeyboardLight {
    /// A few levels to choose from, with their names. Never more than the keyboard has.
    pub fn choices(self) -> Vec<(&'static str, u32)> {
        let names: &[_] = match self.max {
            0 | 1 => &["Off", "On"],
            2 => &["Off", "Low", "High"],
            _ => &["Off", "Low", "Medium", "High"],
        };
        let steps = names.len() as u32 - 1;
        let level = |step| (self.max * step + steps / 2) / steps;
        names.iter().copied().zip((0..).map(level)).collect()
    }

    /// The level of the choice that is nearest to the light now
    pub fn nearest(self) -> u32 {
        let choices = self.choices().into_iter().map(|(_, level)| level);
        // Any light at all is on
        let lit = choices.filter(|level| (*level > 0) == (self.level > 0));
        lit.min_by_key(|level| level.abs_diff(self.level))
            .unwrap_or(0)
    }
}

#[derive(Debug, Clone)]
pub enum Change {
    Wifi(bool),
    /// Joins the network, or leaves it when it is in use
    Network(Network),
    /// All Bluetooth adapters
    Bluetooth(bool),
    /// One of several
    BluetoothAdapter(OwnedObjectPath, bool),
    /// Turns off a VPN
    VpnOff(OwnedObjectPath),
    /// Connects the device, or disconnects it
    Device(bluetooth::Device),
    Airplane(bool),
    PowerMode(Mode),
    Brightness(u32),
    KeyboardLight(u32),
}

/// What can change by itself. A program only follows what it shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Part {
    /// Whether Wi-Fi is on, what it is connected to, and the VPNs that are on
    Network,
    /// The networks in range. The computer keeps looking for them while somebody follows this.
    Networks,
    Bluetooth,
    PowerMode,
    KeyboardLight,
    Brightness,
}

impl Part {
    pub const ALL: [Self; 6] = [
        Self::Network,
        Self::Networks,
        Self::Bluetooth,
        Self::PowerMode,
        Self::KeyboardLight,
        Self::Brightness,
    ];

    fn signals(self) -> &'static [Signals] {
        use Signals::{About, Below};
        match self {
            // How strong networks are changes all the time, but only the list of them shows that
            Self::Network => &[
                About(NETWORK, NETWORK_PATH),
                Below(NETWORK, "/org/freedesktop/NetworkManager/ActiveConnection"),
            ],
            Self::Networks => &[Below(NETWORK, NETWORK_PATH)],
            // Devices that come and go are told about at the root
            Self::Bluetooth => &[About(BLUEZ, "/"), Below(BLUEZ, "/org/bluez")],
            Self::PowerMode => &[
                About(power::MODES, power::MODES_PATH),
                About(power::SYSTEM76, power::SYSTEM76_PATH),
            ],
            Self::KeyboardLight => &[About(UPOWER, KEYBOARD_PATH)],
            Self::Brightness => &[About(DAEMON, DAEMON_PATH)],
        }
    }
}

/// Says it whenever this part may have changed, and once at the start. So whoever hears it can
/// read the part, and doesn't have to look again by itself.
pub fn follow(part: &Part) -> impl Stream<Item = Part> + use<> {
    let part = *part;
    let start = async move {
        let bus = match part {
            Part::Brightness => bus::session().await,
            _ => bus::system().await,
        }?;
        bus::changes(&bus, part.signals()).await
    };
    stream::once(start).flat_map(move |changes| {
        let changes = match changes {
            Ok(changes) => changes.boxed(),
            Err(why) => {
                eprintln!("{part:?} can't be followed: {why}");
                stream::empty().boxed()
            }
        };
        stream::once(async {}).chain(changes).map(move |()| part)
    })
}

impl Change {
    /// What it changes
    pub fn parts(&self) -> &'static [Part] {
        match self {
            Self::Wifi(_) | Self::Network(_) | Self::VpnOff(_) => &[Part::Network],
            Self::Bluetooth(_) | Self::BluetoothAdapter(..) | Self::Device(_) => &[Part::Bluetooth],
            Self::Airplane(_) => &[Part::Network, Part::Bluetooth],
            Self::PowerMode(_) => &[Part::PowerMode],
            Self::Brightness(_) => &[Part::Brightness],
            Self::KeyboardLight(_) => &[Part::KeyboardLight],
        }
    }
}

const KEYBOARD_PATH: &str = "/org/freedesktop/UPower/KbdBacklight";
const DAEMON: &str = "com.system76.CosmicSettingsDaemon";
const DAEMON_PATH: &str = "/com/system76/CosmicSettingsDaemon";

impl System {
    /// Whether every radio is off. None if there is no Wi-Fi, so nothing worth switching.
    pub fn airplane(&self) -> Option<bool> {
        let bluetooth_off = self.bluetooth_is_off();
        self.wifi.as_ref().map(|wifi| !wifi.on && bluetooth_off)
    }

    /// Also true if there is no Bluetooth
    pub fn bluetooth_is_off(&self) -> bool {
        self.bluetooth.as_ref().is_none_or(|radio| !radio.is_on())
    }

    /// Shows a change before the services have made it, so the menu answers at once.
    pub fn expect(&mut self, change: &Change) {
        match change {
            Change::Wifi(on) => self.expect_wifi(*on),
            Change::Bluetooth(on) => self.expect_bluetooth(None, *on),
            Change::BluetoothAdapter(adapter, on) => self.expect_bluetooth(Some(adapter), *on),
            Change::Airplane(on) => {
                self.expect_wifi(!on);
                self.expect_bluetooth(None, !on);
            }
            Change::PowerMode(mode) => {
                if let Some(power) = &mut self.power {
                    power.mode = *mode;
                }
            }
            Change::Brightness(percent) => self.brightness = Some(*percent),
            Change::KeyboardLight(level) => {
                if let Some(keyboard) = &mut self.keyboard {
                    keyboard.level = *level;
                }
            }
            Change::VpnOff(off) => self.vpns.retain(|vpn| vpn.active != *off),
            // Connecting can fail, so these show when they have happened
            Change::Network(_) | Change::Device(_) => {}
        }
    }

    /// How the computer is connected. A cable counts when Wi-Fi isn't connected. None if it has
    /// neither.
    pub fn network_icon(&self) -> Option<Icon> {
        match self.wifi.as_ref().map(Wifi::icon) {
            Some(Icon::Wifi) => Some(Icon::Wifi),
            _ if self.wired => Some(Icon::Ethernet),
            icon => icon,
        }
    }

    /// Takes over a part of what was read.
    pub fn take(&mut self, part: Part, new: &Self) {
        match part {
            Part::Network | Part::Networks => {
                let mut wifi = new.wifi.clone();
                // Keep the networks from last time, so their list opens at its full height
                if let (Some(new), Some(old)) = (&mut wifi, self.wifi.take())
                    && new.networks.is_empty()
                {
                    new.networks = old.networks;
                }
                self.wifi = wifi;
                if part == Part::Network {
                    self.vpns.clone_from(&new.vpns);
                    self.wired = new.wired;
                }
            }
            Part::Bluetooth => self.bluetooth.clone_from(&new.bluetooth),
            Part::PowerMode => self.power.clone_from(&new.power),
            Part::KeyboardLight => self.keyboard = new.keyboard,
            Part::Brightness => self.brightness = new.brightness,
        }
    }

    fn expect_wifi(&mut self, on: bool) {
        if let Some(wifi) = &mut self.wifi {
            wifi.on = on;
        }
    }

    fn expect_bluetooth(&mut self, only: Option<&OwnedObjectPath>, on: bool) {
        if let Some(bluetooth) = &mut self.bluetooth {
            bluetooth.expect(only, on);
        }
    }
}

/// What to read beyond how things are, because it takes longer
#[derive(Debug, Clone, Default)]
pub struct Details {
    /// Only this part, if not everything
    pub only: Option<Part>,
    /// The Wi-Fi adapter it is about, if not the first
    pub adapter: Option<String>,
    pub networks: bool,
    pub connections: bool,
}

pub async fn read(details: Details) -> System {
    let wants = |part| details.only.is_none_or(|only| only == part);
    let networks = details.networks || details.only == Some(Part::Networks);
    let mut state = System::default();
    if details.only != Some(Part::Brightness)
        && let Ok(bus) = &bus::system().await
    {
        let (wifi, connections, running, bluetooth, power, keyboard) = tokio::join!(
            when(
                wants(Part::Network) || wants(Part::Networks),
                wifi::read(bus, details.adapter.as_deref(), networks)
            ),
            when(details.connections, network::read(bus)),
            when(wants(Part::Network), network::read_running(bus)),
            when(wants(Part::Bluetooth), bluetooth::read(bus)),
            when(wants(Part::PowerMode), async {
                Ok(power::read_mode(bus).await)
            }),
            when(wants(Part::KeyboardLight), read_keyboard(bus)),
        );
        state.wifi = wifi.flatten();
        state.connections = connections;
        (state.vpns, state.wired) = running.unwrap_or_default();
        state.bluetooth = bluetooth;
        state.power = power.flatten();
        state.keyboard = keyboard.flatten();
    }
    if wants(Part::Brightness)
        && let Ok(bus) = &bus::session().await
    {
        state.brightness = read_brightness(bus).await.ok().flatten();
    }
    state
}

/// None if nobody wants it, or if it can't be read
async fn when<T>(wanted: bool, read: impl Future<Output = zbus::Result<T>>) -> Option<T> {
    if wanted { read.await.ok() } else { None }
}

pub async fn change(change: Change) {
    if let Err(why) = try_change(&change).await {
        eprintln!("{change:?} failed: {why}");
    }
}

async fn try_change(change: &Change) -> zbus::Result<()> {
    if let Change::Brightness(percent) = change {
        let bus = bus::session().await?;
        let daemon = Proxy::new(&bus, DAEMON, DAEMON_PATH, DAEMON).await?;
        let max: i32 = daemon.get_property("MaxDisplayBrightness").await?;
        daemon
            .set_property("DisplayBrightness", from_percent(*percent, max))
            .await?;
        return Ok(());
    }
    let bus = bus::system().await?;
    match change {
        Change::Wifi(on) => wifi::switch(&bus, *on).await?,
        Change::Bluetooth(on) => bluetooth::switch(&bus, None, *on).await?,
        Change::BluetoothAdapter(adapter, on) => {
            bluetooth::switch(&bus, Some(adapter), *on).await?;
        }
        Change::Airplane(on) => {
            // One radio that fails shouldn't leave the others as they were
            let (wifi, mobile, bluetooth) = tokio::join!(
                wifi::switch(&bus, !on),
                wifi::switch_mobile(&bus, !on),
                async {
                    match bluetooth::read(&bus).await {
                        Ok(_) => bluetooth::switch(&bus, None, !on).await,
                        // Without BlueZ there is nothing to switch
                        Err(_) => Ok(()),
                    }
                }
            );
            wifi.and(mobile).and(bluetooth)?;
        }
        Change::Network(network) => join_or_leave(&bus, network).await?,
        Change::VpnOff(active) => network::turn_off(&bus, active).await?,
        Change::Device(device) => {
            if device.connected {
                bluetooth::disconnect(&bus, &device.path).await?;
            } else {
                bluetooth::connect(&bus, &device.path).await?;
            }
        }
        Change::PowerMode(mode) => power::choose(&bus, *mode).await?,
        Change::KeyboardLight(level) => {
            keyboard_light(&bus)
                .await?
                .call_method("SetBrightness", &(*level as i32))
                .await?;
        }
        Change::Brightness(_) => {}
    }
    Ok(())
}

async fn join_or_leave(bus: &Connection, network: &Network) -> zbus::Result<()> {
    let Some(wifi) = wifi::read(bus, None, false).await? else {
        return Ok(());
    };
    if network.connected {
        return wifi::leave(bus, &wifi).await;
    }
    let join =
        attempt::follow(|steps| async move { wifi::join(bus, &wifi, network, None, &steps).await });
    if let Some(News::Ended(Err(failure))) = join.collect::<Vec<_>>().await.pop() {
        eprintln!("{} can't be joined: {}", network.name, failure.why);
    }
    Ok(())
}

pub(crate) async fn keyboard_light(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    let interface = "org.freedesktop.UPower.KbdBacklight";
    Proxy::new(bus, UPOWER, KEYBOARD_PATH, interface).await
}

async fn read_keyboard(bus: &Connection) -> zbus::Result<Option<KeyboardLight>> {
    let light = keyboard_light(bus).await?;
    let max: i32 = light.call("GetMaxBrightness", &()).await?;
    let level: i32 = light.call("GetBrightness", &()).await?;
    Ok((max > 0).then(|| KeyboardLight {
        level: level.clamp(0, max) as u32,
        max: max as u32,
    }))
}

/// COSMIC's settings daemon, which changes the brightness of the screen
pub(crate) async fn daemon(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, DAEMON, DAEMON_PATH, DAEMON).await
}

async fn read_brightness(bus: &Connection) -> zbus::Result<Option<u32>> {
    let daemon = daemon(bus).await?;
    let max: i32 = daemon.get_property("MaxDisplayBrightness").await?;
    let now: i32 = daemon.get_property("DisplayBrightness").await?;
    Ok(to_percent(now, max))
}

pub fn to_percent(now: i32, max: i32) -> Option<u32> {
    (max > 0 && now >= 0).then(|| (f64::from(now) * 100.0 / f64::from(max)).round() as u32)
}

/// Never fully dark, because some screens switch off at zero.
fn from_percent(percent: u32, max: i32) -> i32 {
    ((f64::from(max) * f64::from(percent.min(100)) / 100.0).round() as i32).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_part_that_was_read() {
        let light = KeyboardLight { level: 1, max: 2 };
        let mut system = System {
            brightness: Some(40),
            keyboard: Some(light),
            ..System::default()
        };
        let new = System {
            brightness: Some(60),
            ..System::default()
        };
        system.take(Part::Brightness, &new);
        assert_eq!(
            (system.brightness, system.keyboard),
            (Some(60), Some(light))
        );
        system.take(Part::KeyboardLight, &new);
        assert_eq!(system.keyboard, None, "it was unplugged");
    }

    #[test]
    fn brightness_in_percent() {
        assert_eq!(to_percent(200, 400), Some(50));
        assert_eq!(to_percent(-1, -1), None);
        assert_eq!(to_percent(0, 0), None);
        assert_eq!(from_percent(50, 400), 200);
        assert_eq!(from_percent(0, 400), 1);
        assert_eq!(from_percent(300, 400), 400);
    }

    #[test]
    fn keyboard_light_in_a_few_steps() {
        let light = |level, max| KeyboardLight { level, max };
        let levels = |max| -> Vec<u32> {
            let choices = light(0, max).choices().into_iter();
            choices.map(|(_, level)| level).collect()
        };
        assert_eq!(levels(1), [0, 1]);
        assert_eq!(levels(2), [0, 1, 2]);
        assert_eq!(levels(3), [0, 1, 2, 3]);
        assert_eq!(levels(100), [0, 33, 67, 100]);
        assert_eq!(light(60, 100).nearest(), 67);
        assert_eq!(light(1, 100).nearest(), 33);
        assert_eq!(light(0, 100).nearest(), 0);
    }
}
