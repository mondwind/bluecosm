//! Wi-Fi, Bluetooth, power mode and brightness, over D-Bus. A service that is missing, or a device
//! this computer doesn't have, leaves its part empty.

use std::collections::HashMap;

use futures::future::join_all;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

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
pub struct Wifi {
    pub on: bool,
    /// The name of the network in use, once it is connected
    pub connected: Option<String>,
    /// Networks in range, strongest first. Empty when they weren't asked for.
    pub networks: Vec<Network>,
    device: OwnedObjectPath,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    pub name: String,
    pub secured: bool,
    pub connected: bool,
    strength: u8,
    access_point: OwnedObjectPath,
    /// The saved connection for it, if this computer has used it before
    saved: Option<OwnedObjectPath>,
}

impl Network {
    /// A new network with a password can't be joined with one click.
    pub fn needs_password(&self) -> bool {
        self.secured && self.saved.is_none()
    }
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

const NETWORK: &str = "org.freedesktop.NetworkManager";
const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";
const NETWORK_DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const NETWORK_WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const BLUEZ: &str = "org.bluez";
const UPOWER: &str = "org.freedesktop.UPower";
const POWER_MODES: &str = "org.freedesktop.UPower.PowerProfiles";
const DAEMON: &str = "com.system76.CosmicSettingsDaemon";
const DAEMON_PATH: &str = "/com/system76/CosmicSettingsDaemon";
const WIFI_DEVICE: u32 = 2;

impl System {
    /// Whether every radio is off. None if there is no Wi-Fi, so nothing worth switching.
    pub fn airplane(&self) -> Option<bool> {
        let bluetooth_off = self.bluetooth.as_ref().is_none_or(|radio| !radio.on);
        self.wifi.as_ref().map(|wifi| !wifi.on && bluetooth_off)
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

pub async fn read(with_networks: bool) -> System {
    let (system, session) = tokio::join!(Connection::system(), Connection::session());
    let mut state = System::default();
    if let Ok(bus) = &system {
        let (wifi, bluetooth, power, keyboard) = tokio::join!(
            read_wifi(bus, with_networks),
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
        Change::Wifi(on) => set_wifi(&bus, *on).await?,
        Change::Bluetooth(on) => set_bluetooth(&bus, *on).await?,
        Change::Airplane(on) => {
            // One radio that fails shouldn't leave the others as they were
            let (wifi, mobile, bluetooth) = tokio::join!(
                set_wifi(&bus, !on),
                set_mobile(&bus, !on),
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

async fn network_manager(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, NETWORK, NETWORK_PATH, NETWORK).await
}

async fn set_wifi(bus: &Connection, on: bool) -> zbus::Result<()> {
    let network = network_manager(bus).await?;
    Ok(network.set_property("WirelessEnabled", on).await?)
}

async fn set_mobile(bus: &Connection, on: bool) -> zbus::Result<()> {
    let network = network_manager(bus).await?;
    Ok(network.set_property("WwanEnabled", on).await?)
}

async fn set_bluetooth(bus: &Connection, on: bool) -> zbus::Result<()> {
    let Ok(Some(bluetooth)) = read_bluetooth(bus).await else {
        return Ok(());
    };
    let adapter = Proxy::new(bus, BLUEZ, bluetooth.adapter, "org.bluez.Adapter1").await?;
    Ok(adapter.set_property("Powered", on).await?)
}

async fn join_or_leave(bus: &Connection, network: &Network) -> zbus::Result<()> {
    let Some(wifi) = read_wifi(bus, false).await? else {
        return Ok(());
    };
    let device = wifi.device;
    let manager = network_manager(bus).await?;
    if network.connected {
        Proxy::new(bus, NETWORK, device, NETWORK_DEVICE)
            .await?
            .call_method("Disconnect", &())
            .await?;
    } else if let Some(saved) = &network.saved {
        manager
            .call_method(
                "ActivateConnection",
                &(saved, device, &network.access_point),
            )
            .await?;
    } else {
        // NetworkManager fills in the rest from the access point
        let settings: HashMap<&str, HashMap<&str, Variant>> = HashMap::new();
        manager
            .call_method(
                "AddAndActivateConnection",
                &(settings, device, &network.access_point),
            )
            .await?;
    }
    Ok(())
}

async fn read_wifi(bus: &Connection, with_networks: bool) -> zbus::Result<Option<Wifi>> {
    let manager = network_manager(bus).await?;
    let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
    for path in devices {
        let device = Proxy::new(bus, NETWORK, path.clone(), NETWORK_DEVICE).await?;
        if device.get_property::<u32>("DeviceType").await? != WIFI_DEVICE {
            continue;
        }
        let connected = read_connected(bus, &device).await.ok().flatten();
        let networks = if with_networks {
            read_networks(bus, &device).await.unwrap_or_default()
        } else {
            Vec::new()
        };
        return Ok(Some(Wifi {
            on: manager.get_property("WirelessEnabled").await?,
            connected,
            networks,
            device: path,
        }));
    }
    Ok(None)
}

/// The name of the network this device is connected to. None while it is still connecting.
async fn read_connected(bus: &Connection, device: &Proxy<'_>) -> zbus::Result<Option<String>> {
    const CONNECTED: u32 = 2;
    let active: OwnedObjectPath = device.get_property("ActiveConnection").await?;
    if active.as_str() == "/" {
        return Ok(None);
    }
    let interface = "org.freedesktop.NetworkManager.Connection.Active";
    let connection = Proxy::new(bus, NETWORK, active, interface).await?;
    if connection.get_property::<u32>("State").await? != CONNECTED {
        return Ok(None);
    }
    let wifi = Proxy::new(bus, NETWORK, device.path().to_owned(), NETWORK_WIFI).await?;
    let in_use: OwnedObjectPath = wifi.get_property("ActiveAccessPoint").await?;
    let interface = "org.freedesktop.NetworkManager.AccessPoint";
    let point = Proxy::new(bus, NETWORK, in_use, interface).await?;
    match point.get_property::<Vec<u8>>("Ssid").await {
        Ok(name) if !name.is_empty() => Ok(Some(String::from_utf8_lossy(&name).into_owned())),
        // Its saved connection has a name too, which is nearly always the same
        _ => Ok(Some(connection.get_property("Id").await?)),
    }
}

async fn read_networks(bus: &Connection, device: &Proxy<'_>) -> zbus::Result<Vec<Network>> {
    let wifi = Proxy::new(bus, NETWORK, device.path().to_owned(), NETWORK_WIFI).await?;
    // It refuses when it has only just looked, and then the list is fresh anyway
    let options: HashMap<&str, Variant> = HashMap::new();
    let _ = wifi.call_method("RequestScan", &(options,)).await;

    let access_points: Vec<OwnedObjectPath> = wifi.get_property("AccessPoints").await?;
    let in_use: OwnedObjectPath = wifi.get_property("ActiveAccessPoint").await?;
    let connections: Vec<OwnedObjectPath> = device.get_property("AvailableConnections").await?;
    let saved: HashMap<Vec<u8>, OwnedObjectPath> = join_all(
        connections
            .into_iter()
            .map(|path| async { Some((saved_name(bus, &path).await?, path)) }),
    )
    .await
    .into_iter()
    .flatten()
    .collect();
    let found = join_all(
        access_points
            .into_iter()
            .map(|path| read_access_point(bus, path, &in_use, &saved)),
    )
    .await;
    Ok(one_per_name(found.into_iter().flatten().collect()))
}

/// The network name in a saved connection
async fn saved_name(bus: &Connection, path: &OwnedObjectPath) -> Option<Vec<u8>> {
    type Settings = HashMap<String, HashMap<String, OwnedVariant>>;
    let interface = "org.freedesktop.NetworkManager.Settings.Connection";
    let connection = Proxy::new(bus, NETWORK, path, interface).await.ok()?;
    let mut settings: Settings = connection.call("GetSettings", &()).await.ok()?;
    let name = settings.get_mut("802-11-wireless")?.remove("ssid")?;
    name.try_into().ok()
}

async fn read_access_point(
    bus: &Connection,
    path: OwnedObjectPath,
    in_use: &OwnedObjectPath,
    saved: &HashMap<Vec<u8>, OwnedObjectPath>,
) -> Option<Network> {
    const PRIVACY: u32 = 1;
    let interface = "org.freedesktop.NetworkManager.AccessPoint";
    let point = Proxy::new(bus, NETWORK, path.clone(), interface)
        .await
        .ok()?;
    let name: Vec<u8> = point.get_property("Ssid").await.ok()?;
    let flags: u32 = point.get_property("Flags").await.ok()?;
    let wpa: u32 = point.get_property("WpaFlags").await.ok()?;
    let rsn: u32 = point.get_property("RsnFlags").await.ok()?;
    Some(Network {
        saved: saved.get(&name).cloned(),
        name: String::from_utf8_lossy(&name).into_owned(),
        secured: flags & PRIVACY != 0 || wpa != 0 || rsn != 0,
        connected: path == *in_use,
        strength: point.get_property("Strength").await.ok()?,
        access_point: path,
    })
}

/// A network often has several access points. Keeps the one in use, or else the strongest.
fn one_per_name(mut found: Vec<Network>) -> Vec<Network> {
    found.sort_by_key(|network| std::cmp::Reverse((network.connected, network.strength)));
    let mut networks: Vec<Network> = Vec::new();
    for network in found {
        // Hidden networks have no name
        if !network.name.is_empty() && networks.iter().all(|known| known.name != network.name) {
            networks.push(network);
        }
    }
    networks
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
    fn lists_each_network_once() {
        let network = |name: &str, strength, connected| Network {
            name: name.into(),
            secured: true,
            connected,
            strength,
            access_point: OwnedObjectPath::try_from("/").unwrap(),
            saved: None,
        };
        let networks = one_per_name(vec![
            network("Home", 90, false),
            network("Cafe", 70, false),
            network("", 95, false),
            network("Home", 40, true),
            network("Cafe", 80, false),
        ]);
        assert_eq!(
            networks,
            [network("Home", 40, true), network("Cafe", 80, false)]
        );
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
