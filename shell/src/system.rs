//! Wi-Fi, Bluetooth, power mode and brightness, over D-Bus. A service that is missing, or a device
//! this computer doesn't have, leaves its part empty.

use std::collections::HashMap;

use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy};

use crate::wifi::{self, Network, Wifi};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct System {
    pub wifi: Option<Wifi>,
    pub bluetooth: Option<Bluetooth>,
    pub power: Option<Power>,
    /// Screen brightness in percent
    pub brightness: Option<u32>,
    pub keyboard: Option<KeyboardLight>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bluetooth {
    pub on: bool,
    /// Paired devices, connected ones first
    pub devices: Vec<Device>,
    adapter: OwnedObjectPath,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub name: String,
    pub connected: bool,
    path: OwnedObjectPath,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Power {
    pub mode: String,
    /// The modes this computer has, from least to most power
    pub modes: Vec<String>,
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
    Bluetooth(bool),
    /// Connects the device, or disconnects it
    Device(Device),
    Airplane(bool),
    PowerMode(String),
    Brightness(u32),
    KeyboardLight(u32),
}

const BLUEZ: &str = "org.bluez";
const UPOWER: &str = "org.freedesktop.UPower";
const POWER_MODES: &str = "org.freedesktop.UPower.PowerProfiles";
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
        self.bluetooth.as_ref().is_none_or(|radio| !radio.on)
    }

    /// Shows a change before the services have made it, so the menu answers at once.
    pub fn expect(&mut self, change: &Change) {
        match change {
            Change::Wifi(on) => self.expect_wifi(*on),
            Change::Bluetooth(on) => self.expect_bluetooth(*on),
            Change::Airplane(on) => {
                self.expect_wifi(!on);
                self.expect_bluetooth(!on);
            }
            Change::PowerMode(mode) => {
                if let Some(power) = &mut self.power {
                    power.mode.clone_from(mode);
                }
            }
            Change::Brightness(percent) => self.brightness = Some(*percent),
            Change::KeyboardLight(level) => {
                if let Some(keyboard) = &mut self.keyboard {
                    keyboard.level = *level;
                }
            }
            // Connecting can fail, so these show when they have happened
            Change::Network(_) | Change::Device(_) => {}
        }
    }

    fn expect_wifi(&mut self, on: bool) {
        if let Some(wifi) = &mut self.wifi {
            wifi.on = on;
        }
    }

    fn expect_bluetooth(&mut self, on: bool) {
        if let Some(bluetooth) = &mut self.bluetooth {
            bluetooth.on = on;
        }
    }
}

/// Reads everything. Wi-Fi can be about another adapter than the first, and with its networks.
pub async fn read(adapter: Option<String>, with_networks: bool) -> System {
    let (system, session) = tokio::join!(Connection::system(), Connection::session());
    let mut state = System::default();
    if let Ok(bus) = &system {
        let (wifi, bluetooth, power, keyboard) = tokio::join!(
            wifi::read(bus, adapter.as_deref(), with_networks),
            read_bluetooth(bus),
            read_power(bus),
            read_keyboard(bus),
        );
        state.wifi = wifi.ok().flatten();
        state.bluetooth = bluetooth.ok().flatten();
        state.power = power.ok();
        state.keyboard = keyboard.ok().flatten();
    }
    if let Ok(bus) = &session {
        state.brightness = read_brightness(bus).await.ok().flatten();
    }
    state
}

pub async fn change(change: Change) {
    if let Err(why) = try_change(&change).await {
        eprintln!("{change:?} failed: {why}");
    }
}

async fn try_change(change: &Change) -> zbus::Result<()> {
    if let Change::Brightness(percent) = change {
        let bus = Connection::session().await?;
        let daemon = Proxy::new(&bus, DAEMON, DAEMON_PATH, DAEMON).await?;
        let max: i32 = daemon.get_property("MaxDisplayBrightness").await?;
        daemon
            .set_property("DisplayBrightness", from_percent(*percent, max))
            .await?;
        return Ok(());
    }
    let bus = Connection::system().await?;
    match change {
        Change::Wifi(on) => wifi::switch(&bus, *on).await?,
        Change::Bluetooth(on) => set_bluetooth(&bus, *on).await?,
        Change::Airplane(on) => {
            // One radio that fails shouldn't leave the others as they were
            let (wifi, mobile, bluetooth) = tokio::join!(
                wifi::switch(&bus, !on),
                wifi::switch_mobile(&bus, !on),
                set_bluetooth(&bus, !on)
            );
            wifi.and(mobile).and(bluetooth)?;
        }
        Change::Network(network) => join_or_leave(&bus, network).await?,
        Change::Device(device) => {
            let method = if device.connected {
                "Disconnect"
            } else {
                "Connect"
            };
            Proxy::new(&bus, BLUEZ, &device.path, "org.bluez.Device1")
                .await?
                .call_method(method, &())
                .await?;
        }
        Change::PowerMode(mode) => {
            power_modes(&bus)
                .await?
                .set_property("ActiveProfile", mode.as_str())
                .await?;
        }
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

async fn set_bluetooth(bus: &Connection, on: bool) -> zbus::Result<()> {
    let Ok(Some(bluetooth)) = read_bluetooth(bus).await else {
        return Ok(());
    };
    let adapter = Proxy::new(bus, BLUEZ, bluetooth.adapter, "org.bluez.Adapter1").await?;
    Ok(adapter.set_property("Powered", on).await?)
}

async fn join_or_leave(bus: &Connection, network: &Network) -> zbus::Result<()> {
    let Some(wifi) = wifi::read(bus, None, false).await? else {
        return Ok(());
    };
    if network.connected {
        return wifi::leave(bus, &wifi).await;
    }
    if !wifi::join(bus, &wifi, network, None).await? {
        eprintln!("{} can't be joined", network.name);
    }
    Ok(())
}

async fn read_bluetooth(bus: &Connection) -> zbus::Result<Option<Bluetooth>> {
    type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;
    let manager = Proxy::new(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager").await?;
    let objects: Objects = manager.call("GetManagedObjects", &()).await?;
    let is =
        |value: Option<&OwnedVariant>| value.and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
    let mut adapter = None;
    let mut devices = Vec::new();
    for (path, interfaces) in objects {
        if let Some(found) = interfaces.get("org.bluez.Adapter1")
            && adapter.is_none()
        {
            adapter = Some((path, is(found.get("Powered"))));
        } else if let Some(device) = interfaces.get("org.bluez.Device1")
            && is(device.get("Paired"))
            && let Some(name) = device
                .get("Alias")
                .and_then(|name| <&str>::try_from(name).ok())
        {
            devices.push(Device {
                name: name.to_owned(),
                connected: is(device.get("Connected")),
                path,
            });
        }
    }
    devices.sort_by(|a, b| (!a.connected, &a.name).cmp(&(!b.connected, &b.name)));
    Ok(adapter.map(|(adapter, on)| Bluetooth {
        on,
        devices,
        adapter,
    }))
}

async fn power_modes(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    let path = "/org/freedesktop/UPower/PowerProfiles";
    Proxy::new(bus, POWER_MODES, path, POWER_MODES).await
}

async fn read_power(bus: &Connection) -> zbus::Result<Power> {
    let service = power_modes(bus).await?;
    let modes: Vec<HashMap<String, OwnedVariant>> = service.get_property("Profiles").await?;
    Ok(Power {
        mode: service.get_property("ActiveProfile").await?,
        modes: modes
            .iter()
            .filter_map(|mode| <&str>::try_from(mode.get("Profile")?).ok())
            .map(str::to_owned)
            .collect(),
    })
}

async fn keyboard_light(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    let path = "/org/freedesktop/UPower/KbdBacklight";
    Proxy::new(bus, UPOWER, path, "org.freedesktop.UPower.KbdBacklight").await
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

async fn read_brightness(bus: &Connection) -> zbus::Result<Option<u32>> {
    let daemon = Proxy::new(bus, DAEMON, DAEMON_PATH, DAEMON).await?;
    let max: i32 = daemon.get_property("MaxDisplayBrightness").await?;
    let now: i32 = daemon.get_property("DisplayBrightness").await?;
    Ok(to_percent(now, max))
}

fn to_percent(now: i32, max: i32) -> Option<u32> {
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
