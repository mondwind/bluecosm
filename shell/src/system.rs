//! Everything that the system tells and changes over D-Bus. A service that is missing, or a device
//! this computer doesn't have, leaves its part empty.

use std::collections::HashMap;

use futures::StreamExt;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy};

use crate::{
    attempt::{News, follow},
    bluetooth::{self, Bluetooth},
    network::{self, ActiveVpn, Connections},
    wifi::{self, Network, Wifi},
};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct System {
    pub wifi: Option<Wifi>,
    /// Cable and VPN. None if they weren't asked for.
    pub connections: Option<Connections>,
    /// The VPNs that are on
    pub vpns: Vec<ActiveVpn>,
    pub bluetooth: Option<Bluetooth>,
    pub power: Option<Power>,
    /// Screen brightness in percent
    pub brightness: Option<u32>,
    pub keyboard: Option<KeyboardLight>,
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
    /// All Bluetooth adapters
    Bluetooth(bool),
    /// One of several
    BluetoothAdapter(OwnedObjectPath, bool),
    /// Turns off a VPN
    VpnOff(OwnedObjectPath),
    /// Connects the device, or disconnects it
    Device(bluetooth::Device),
    Airplane(bool),
    PowerMode(String),
    Brightness(u32),
    KeyboardLight(u32),
}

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
                    power.mode.clone_from(mode);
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
    /// The Wi-Fi adapter it is about, if not the first
    pub adapter: Option<String>,
    pub networks: bool,
    pub connections: bool,
}

pub async fn read(details: Details) -> System {
    let (system, session) = tokio::join!(Connection::system(), Connection::session());
    let mut state = System::default();
    if let Ok(bus) = &system {
        let connections = async {
            if details.connections {
                network::read(bus).await.map(Some)
            } else {
                Ok(None)
            }
        };
        let (wifi, connections, vpns, bluetooth, power, keyboard) = tokio::join!(
            wifi::read(bus, details.adapter.as_deref(), details.networks),
            connections,
            network::read_vpns(bus),
            bluetooth::read(bus),
            read_power(bus),
            read_keyboard(bus),
        );
        state.wifi = wifi.ok().flatten();
        state.connections = connections.ok().flatten();
        state.vpns = vpns.unwrap_or_default();
        state.bluetooth = bluetooth.ok();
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

async fn join_or_leave(bus: &Connection, network: &Network) -> zbus::Result<()> {
    let Some(wifi) = wifi::read(bus, None, false).await? else {
        return Ok(());
    };
    if network.connected {
        return wifi::leave(bus, &wifi).await;
    }
    let join = follow(|steps| async move { wifi::join(bus, &wifi, network, None, &steps).await });
    if let Some(News::Ended(Err(failure))) = join.collect::<Vec<_>>().await.pop() {
        eprintln!("{} can't be joined: {}", network.name, failure.why);
    }
    Ok(())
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
