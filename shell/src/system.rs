//! Wi-Fi, Bluetooth, battery and screen brightness, over D-Bus. A service that is missing,
//! or a device this computer doesn't have, leaves its part empty.

use std::collections::HashMap;

use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct System {
    pub wifi: Option<Radio>,
    pub bluetooth: Option<Radio>,
    pub battery: Option<Battery>,
    /// Screen brightness in percent
    pub brightness: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Radio {
    pub on: bool,
    /// The network or device it is connected to
    pub connected: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Battery {
    pub percent: u32,
    pub charging: bool,
}

#[derive(Debug, Clone, Copy)]
pub enum Change {
    Wifi(bool),
    Bluetooth(bool),
    Brightness(u32),
}

const NETWORK: &str = "org.freedesktop.NetworkManager";
const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";
const BLUEZ: &str = "org.bluez";
const DAEMON: &str = "com.system76.CosmicSettingsDaemon";
const DAEMON_PATH: &str = "/com/system76/CosmicSettingsDaemon";
const WIFI_DEVICE: u32 = 2;
/// UPower's numbers for charging, full and waiting to charge: all mean plugged in
const PLUGGED_IN: [u32; 3] = [1, 4, 5];

pub async fn read() -> System {
    let (system, session) = tokio::join!(Connection::system(), Connection::session());
    let mut state = System::default();
    if let Ok(bus) = &system {
        let (wifi, bluetooth, battery) =
            tokio::join!(read_wifi(bus), read_bluetooth(bus), read_battery(bus));
        state.wifi = wifi.ok().flatten();
        state.bluetooth = bluetooth.ok().flatten();
        state.battery = battery.ok().flatten();
    }
    if let Ok(bus) = &session {
        state.brightness = read_brightness(bus).await.ok().flatten();
    }
    state
}

pub async fn change(change: Change) {
    if let Err(why) = try_change(change).await {
        eprintln!("{change:?} failed: {why}");
    }
}

async fn try_change(change: Change) -> zbus::Result<()> {
    match change {
        Change::Wifi(on) => {
            let bus = Connection::system().await?;
            let network = Proxy::new(&bus, NETWORK, NETWORK_PATH, NETWORK).await?;
            network.set_property("WirelessEnabled", on).await?;
        }
        Change::Bluetooth(on) => {
            let bus = Connection::system().await?;
            if let Some(path) = bluetooth_objects(&bus).await?.adapter {
                let adapter = Proxy::new(&bus, BLUEZ, path, "org.bluez.Adapter1").await?;
                adapter.set_property("Powered", on).await?;
            }
        }
        Change::Brightness(percent) => {
            let bus = Connection::session().await?;
            let daemon = Proxy::new(&bus, DAEMON, DAEMON_PATH, DAEMON).await?;
            let max: i32 = daemon.get_property("MaxDisplayBrightness").await?;
            daemon
                .set_property("DisplayBrightness", from_percent(percent, max))
                .await?;
        }
    }
    Ok(())
}

async fn read_wifi(bus: &Connection) -> zbus::Result<Option<Radio>> {
    let network = Proxy::new(bus, NETWORK, NETWORK_PATH, NETWORK).await?;
    let devices: Vec<OwnedObjectPath> = network.call("GetDevices", &()).await?;
    for path in devices {
        let device =
            Proxy::new(bus, NETWORK, path, "org.freedesktop.NetworkManager.Device").await?;
        if device.get_property::<u32>("DeviceType").await? != WIFI_DEVICE {
            continue;
        }
        let active: OwnedObjectPath = device.get_property("ActiveConnection").await?;
        let connected = if active.as_str() == "/" {
            None
        } else {
            let interface = "org.freedesktop.NetworkManager.Connection.Active";
            let connection = Proxy::new(bus, NETWORK, active, interface).await?;
            connection.get_property("Id").await.ok()
        };
        let on = network.get_property("WirelessEnabled").await?;
        return Ok(Some(Radio { on, connected }));
    }
    Ok(None)
}

#[derive(Default)]
struct BluetoothObjects {
    adapter: Option<OwnedObjectPath>,
    on: bool,
    connected: Option<String>,
}

async fn bluetooth_objects(bus: &Connection) -> zbus::Result<BluetoothObjects> {
    type Objects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedVariant>>>;
    let manager = Proxy::new(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager").await?;
    let objects: Objects = manager.call("GetManagedObjects", &()).await?;
    let is =
        |value: Option<&OwnedVariant>| value.and_then(|v| bool::try_from(v).ok()).unwrap_or(false);
    let mut found = BluetoothObjects::default();
    for (path, interfaces) in objects {
        if let Some(adapter) = interfaces.get("org.bluez.Adapter1")
            && found.adapter.is_none()
        {
            found.on = is(adapter.get("Powered"));
            found.adapter = Some(path);
        } else if let Some(device) = interfaces.get("org.bluez.Device1")
            && is(device.get("Connected"))
        {
            found.connected = device
                .get("Alias")
                .and_then(|name| <&str>::try_from(name).ok())
                .map(str::to_owned);
        }
    }
    Ok(found)
}

async fn read_bluetooth(bus: &Connection) -> zbus::Result<Option<Radio>> {
    let found = bluetooth_objects(bus).await?;
    Ok(found.adapter.map(|_| Radio {
        on: found.on,
        connected: found.connected,
    }))
}

async fn read_battery(bus: &Connection) -> zbus::Result<Option<Battery>> {
    let device = Proxy::new(
        bus,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )
    .await?;
    if !device.get_property::<bool>("IsPresent").await? {
        return Ok(None);
    }
    let percent: f64 = device.get_property("Percentage").await?;
    let state: u32 = device.get_property("State").await?;
    Ok(Some(Battery {
        percent: percent.round() as u32,
        charging: PLUGGED_IN.contains(&state),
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
}
