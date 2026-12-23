//! Wi-Fi, through NetworkManager.

use std::{
    cmp::Reverse,
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use futures::future::join_all;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

const NETWORK: &str = "org.freedesktop.NetworkManager";
const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const DEVICE_WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const ACCESS_POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";

const WIFI_DEVICE: u32 = 2;
/// States of an active connection
const CONNECTED: u32 = 2;
const DISCONNECTING: u32 = 3;
/// The state of a device that waits for a password
const NEEDS_PASSWORD: u32 = 60;

#[derive(Debug, Clone, PartialEq)]
pub struct Wifi {
    pub on: bool,
    /// The name of the network in use, once it is connected
    pub connected: Option<String>,
    /// The one in use first, then the strongest, then saved ones that are out of range.
    /// Empty when they weren't asked for.
    pub networks: Vec<Network>,
    /// The names of all Wi-Fi adapters in this computer, and of the one this is about
    pub adapters: Vec<String>,
    pub adapter: String,
    device: OwnedObjectPath,
}

/// How a network is protected
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Security {
    Open,
    Wep,
    /// WPA with one password for everyone. It covers WPA2, and WPA3 where both are allowed.
    Password,
    /// WPA3 only
    Wpa3,
    /// Everyone has their own name and password
    Enterprise,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Network {
    pub name: String,
    pub security: Security,
    pub connected: bool,
    strength: u8,
    /// None when it is out of range
    access_point: Option<OwnedObjectPath>,
    /// The saved connections for it, if this computer has used it before
    saved: Vec<Saved>,
}

#[derive(Debug, Clone, PartialEq)]
struct Saved {
    path: OwnedObjectPath,
    id: String,
    /// When it was last used
    used: u64,
    security: Security,
}

impl Network {
    pub fn is_secured(&self) -> bool {
        self.security != Security::Open
    }

    pub fn is_known(&self) -> bool {
        self.connected || !self.saved.is_empty()
    }

    pub fn is_in_range(&self) -> bool {
        self.access_point.is_some()
    }

    /// A new network with a password can't be joined with one click.
    pub fn needs_password(&self) -> bool {
        self.is_secured() && !self.is_known()
    }

    /// How many of the three signal arcs are lit
    pub fn arcs(&self) -> usize {
        match self.strength {
            0..=24 => 0,
            25..=49 => 1,
            50..=74 => 2,
            _ => 3,
        }
    }

    /// What `NetworkManager`'s own editor calls its saved connection
    pub fn saved_id(&self) -> Option<&str> {
        self.saved.first().map(|saved| saved.id.as_str())
    }
}

/// What someone typed to join a network
#[derive(Clone, Default)]
pub struct Secret {
    pub identity: String,
    pub password: String,
}

/// Never shows a password in a log.
impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Secret")
    }
}

async fn manager(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, NETWORK, NETWORK_PATH, NETWORK).await
}

pub async fn switch(bus: &Connection, on: bool) -> zbus::Result<()> {
    let network = manager(bus).await?;
    Ok(network.set_property("WirelessEnabled", on).await?)
}

pub async fn switch_mobile(bus: &Connection, on: bool) -> zbus::Result<()> {
    let network = manager(bus).await?;
    Ok(network.set_property("WwanEnabled", on).await?)
}

/// Joins a network, and waits until that worked. Without a secret it uses the saved password.
pub async fn join(
    bus: &Connection,
    wifi: &Wifi,
    network: &Network,
    secret: Option<&Secret>,
) -> zbus::Result<bool> {
    let manager = manager(bus).await?;
    let nowhere = OwnedObjectPath::try_from("/")?;
    let point = network.access_point.as_ref().unwrap_or(&nowhere);
    if let (Some(saved), None) = (network.saved.first(), secret) {
        let active: OwnedObjectPath = manager
            .call("ActivateConnection", &(&saved.path, &wifi.device, point))
            .await?;
        return Ok(is_joined(bus, &wifi.device, &active).await);
    }
    // NetworkManager fills in the rest from the access point
    let settings = secret_settings(network.security, secret);
    let (new, active): (OwnedObjectPath, OwnedObjectPath) = manager
        .call("AddAndActivateConnection", &(settings, &wifi.device, point))
        .await?;
    let joined = is_joined(bus, &wifi.device, &active).await;
    // Keep only what works: the new password, or else what was saved before
    if joined {
        forget(bus, network).await?;
    } else {
        delete(bus, &new).await?;
    }
    Ok(joined)
}

type Settings<'a> = HashMap<&'a str, HashMap<&'a str, Variant<'a>>>;

fn secret_settings(security: Security, secret: Option<&Secret>) -> Settings<'_> {
    let mut settings = Settings::new();
    let Some(secret) = secret else {
        return settings;
    };
    let password = || Variant::from(secret.password.as_str());
    let protection = match security {
        Security::Open => return settings,
        Security::Wep => HashMap::from([("key-mgmt", "none".into()), ("wep-key0", password())]),
        Security::Password => HashMap::from([("key-mgmt", "wpa-psk".into()), ("psk", password())]),
        Security::Wpa3 => HashMap::from([("key-mgmt", "sae".into()), ("psk", password())]),
        Security::Enterprise => {
            // What most companies and universities use, and all that COSMIC offers here
            let login = HashMap::from([
                ("eap", vec!["peap"].into()),
                ("phase2-auth", "mschapv2".into()),
                ("identity", secret.identity.as_str().into()),
                ("password", password()),
            ]);
            settings.insert("802-1x", login);
            HashMap::from([("key-mgmt", "wpa-eap".into())])
        }
    };
    settings.insert("802-11-wireless-security", protection);
    settings
}

/// Waits for a connection to work or fail.
async fn is_joined(bus: &Connection, device: &OwnedObjectPath, active: &OwnedObjectPath) -> bool {
    const PAUSE: Duration = Duration::from_millis(250);
    const LONGEST: Duration = Duration::from_secs(45);
    /// It asks for the saved password for a moment each time. Longer means that it was wrong.
    const PATIENCE: Duration = Duration::from_secs(4);

    let start = Instant::now();
    let mut waiting_since = None;
    while start.elapsed() < LONGEST {
        match number(bus, active, ACTIVE, "State").await {
            Ok(CONNECTED) => return true,
            Ok(state) if state < DISCONNECTING => {}
            // It is gone once it has failed
            _ => return false,
        }
        if number(bus, device, DEVICE, "State").await == Ok(NEEDS_PASSWORD) {
            if waiting_since.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                break;
            }
        } else {
            waiting_since = None;
        }
        tokio::time::sleep(PAUSE).await;
    }
    if let Ok(manager) = manager(bus).await {
        let _ = manager
            .call_method("DeactivateConnection", &(active,))
            .await;
    }
    false
}

async fn number(
    bus: &Connection,
    path: &OwnedObjectPath,
    interface: &str,
    name: &str,
) -> zbus::Result<u32> {
    let proxy = Proxy::new(bus, NETWORK, path, interface).await?;
    proxy.get_property(name).await
}

pub async fn leave(bus: &Connection, wifi: &Wifi) -> zbus::Result<()> {
    let device = Proxy::new(bus, NETWORK, &wifi.device, DEVICE).await?;
    device.call_method("Disconnect", &()).await?;
    Ok(())
}

/// Forgets everything that is saved for a network.
pub async fn forget(bus: &Connection, network: &Network) -> zbus::Result<()> {
    for saved in &network.saved {
        delete(bus, &saved.path).await?;
    }
    Ok(())
}

async fn delete(bus: &Connection, connection: &OwnedObjectPath) -> zbus::Result<()> {
    let connection = Proxy::new(bus, NETWORK, connection, SAVED).await?;
    connection.call_method("Delete", &()).await?;
    Ok(())
}

/// The saved password of a network, and the identity that goes with it. None if it has none, or
/// if another program keeps it.
pub async fn secret(bus: &Connection, network: &Network) -> Option<Secret> {
    type Settings = HashMap<String, HashMap<String, OwnedVariant>>;
    let saved = network.saved.first()?;
    let (setting, key) = match network.security {
        Security::Open => return None,
        Security::Wep => ("802-11-wireless-security", "wep-key0"),
        Security::Password | Security::Wpa3 => ("802-11-wireless-security", "psk"),
        Security::Enterprise => ("802-1x", "password"),
    };
    let connection = Proxy::new(bus, NETWORK, &saved.path, SAVED).await.ok()?;
    let mut secrets: Settings = connection.call("GetSecrets", &(setting,)).await.ok()?;
    let password = secrets.get_mut(setting)?.remove(key)?.try_into().ok()?;
    let settings: Settings = connection.call("GetSettings", &()).await.ok()?;
    let identity = settings
        .get("802-1x")
        .and_then(|login| <&str>::try_from(login.get("identity")?).ok())
        .unwrap_or_default()
        .to_owned();
    Some(Secret { identity, password })
}

/// The words in a QR code that let a phone join a network
pub fn qr_words(network: &Network, secret: Option<&Secret>) -> String {
    let escape = |words: &str| {
        let special = |c| matches!(c, '\\' | ';' | ',' | ':' | '"');
        words.chars().fold(String::new(), |mut escaped, c| {
            if special(c) {
                escaped.push('\\');
            }
            escaped.push(c);
            escaped
        })
    };
    let name = escape(&network.name);
    let Some(secret) = secret else {
        return format!("WIFI:T:nopass;S:{name};;");
    };
    let password = escape(&secret.password);
    let kind = match network.security {
        Security::Wep => "WEP",
        Security::Enterprise => {
            let identity = escape(&secret.identity);
            return format!(
                "WIFI:T:WPA2-EAP;S:{name};E:PEAP;PH2:MSCHAPV2;I:{identity};P:{password};;"
            );
        }
        _ => "WPA",
    };
    format!("WIFI:T:{kind};S:{name};P:{password};;")
}

/// Reads the state of Wi-Fi. None if this computer has none. Without the name of an adapter it is
/// about the first one.
pub async fn read(
    bus: &Connection,
    adapter: Option<&str>,
    with_networks: bool,
) -> zbus::Result<Option<Wifi>> {
    let manager = manager(bus).await?;
    let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
    let mut found = Vec::new();
    for path in devices {
        let device = Proxy::new(bus, NETWORK, path.clone(), DEVICE).await?;
        if device.get_property::<u32>("DeviceType").await? == WIFI_DEVICE {
            let name: String = device.get_property("Interface").await?;
            found.push((name, path, device));
        }
    }
    let adapters: Vec<String> = found.iter().map(|(name, ..)| name.clone()).collect();
    let chosen = found
        .iter()
        .position(|(name, ..)| Some(name.as_str()) == adapter)
        .unwrap_or(0);
    if found.is_empty() {
        return Ok(None);
    }
    let (adapter, path, device) = found.swap_remove(chosen);
    let connected = read_connected(bus, &device).await.ok().flatten();
    let networks = if with_networks {
        read_networks(bus, &device, &adapter, connected.as_deref())
            .await
            .unwrap_or_default()
    } else {
        Vec::new()
    };
    Ok(Some(Wifi {
        on: manager.get_property("WirelessEnabled").await?,
        connected,
        networks,
        adapters,
        adapter,
        device: path,
    }))
}

/// The name of the network this device is connected to. None while it is still connecting.
async fn read_connected(bus: &Connection, device: &Proxy<'_>) -> zbus::Result<Option<String>> {
    let active: OwnedObjectPath = device.get_property("ActiveConnection").await?;
    if active.as_str() == "/" {
        return Ok(None);
    }
    let connection = Proxy::new(bus, NETWORK, active, ACTIVE).await?;
    if connection.get_property::<u32>("State").await? != CONNECTED {
        return Ok(None);
    }
    let wifi = Proxy::new(bus, NETWORK, device.path().to_owned(), DEVICE_WIFI).await?;
    let in_use: OwnedObjectPath = wifi.get_property("ActiveAccessPoint").await?;
    let point = Proxy::new(bus, NETWORK, in_use, ACCESS_POINT).await?;
    match point.get_property::<Vec<u8>>("Ssid").await {
        Ok(name) if !name.is_empty() => Ok(Some(String::from_utf8_lossy(&name).into_owned())),
        // Its saved connection has a name too, which is nearly always the same
        _ => Ok(Some(connection.get_property("Id").await?)),
    }
}

async fn read_networks(
    bus: &Connection,
    device: &Proxy<'_>,
    adapter: &str,
    connected: Option<&str>,
) -> zbus::Result<Vec<Network>> {
    let wifi = Proxy::new(bus, NETWORK, device.path().to_owned(), DEVICE_WIFI).await?;
    look_around(&wifi).await;

    let access_points: Vec<OwnedObjectPath> = wifi.get_property("AccessPoints").await?;
    let path = "/org/freedesktop/NetworkManager/Settings";
    let interface = "org.freedesktop.NetworkManager.Settings";
    let settings = Proxy::new(bus, NETWORK, path, interface).await?;
    let connections: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;

    let (points, saved) = futures::join!(
        join_all(
            access_points
                .into_iter()
                .map(|path| read_access_point(bus, path))
        ),
        join_all(
            connections
                .into_iter()
                .map(|path| read_saved(bus, path, adapter))
        ),
    );
    let points = points.into_iter().flatten().collect();
    Ok(combine(
        points,
        saved.into_iter().flatten().collect(),
        connected,
    ))
}

/// Asks for a new look at what is in range, but not all the time, because that slows Wi-Fi down.
async fn look_around(wifi: &Proxy<'_>) {
    const PAUSE: Duration = Duration::from_secs(10);
    static LAST: Mutex<Option<Instant>> = Mutex::new(None);
    {
        let mut last = LAST.lock().unwrap_or_else(|broken| broken.into_inner());
        if last.is_some_and(|last| last.elapsed() < PAUSE) {
            return;
        }
        *last = Some(Instant::now());
    }
    // It refuses when it has only just looked, and then the list is fresh anyway
    let options: HashMap<&str, Variant> = HashMap::new();
    let _ = wifi.call_method("RequestScan", &(options,)).await;
}

/// A saved connection for this adapter, with the name of its network
async fn read_saved(
    bus: &Connection,
    path: OwnedObjectPath,
    adapter: &str,
) -> Option<(String, Saved)> {
    type Settings = HashMap<String, HashMap<String, OwnedVariant>>;
    let connection = Proxy::new(bus, NETWORK, path.clone(), SAVED).await.ok()?;
    let mut settings: Settings = connection.call("GetSettings", &()).await.ok()?;
    let words = |setting: &str, key: &str| {
        let value = settings.get(setting)?.get(key)?;
        <&str>::try_from(value).ok().map(str::to_owned)
    };
    // This computer's own hotspot is not a network to join
    if words("802-11-wireless", "mode").is_some_and(|mode| mode != "infrastructure")
        || words("connection", "interface-name").is_some_and(|name| name != adapter)
    {
        return None;
    }
    let security = match words("802-11-wireless-security", "key-mgmt").as_deref() {
        None | Some("owe") => Security::Open,
        Some("none" | "ieee8021x") => Security::Wep,
        Some("sae") => Security::Wpa3,
        Some("wpa-eap" | "wpa-eap-suite-b-192") => Security::Enterprise,
        Some(_) => Security::Password,
    };
    let saved = Saved {
        path,
        id: words("connection", "uuid").unwrap_or_default(),
        used: settings
            .get("connection")
            .and_then(|connection| u64::try_from(connection.get("timestamp")?).ok())
            .unwrap_or(0),
        security,
    };
    let name: Vec<u8> = settings
        .get_mut("802-11-wireless")?
        .remove("ssid")?
        .try_into()
        .ok()?;
    Some((String::from_utf8_lossy(&name).into_owned(), saved))
}

struct Point {
    name: String,
    security: Security,
    strength: u8,
    path: OwnedObjectPath,
}

async fn read_access_point(bus: &Connection, path: OwnedObjectPath) -> Option<Point> {
    let point = Proxy::new(bus, NETWORK, path.clone(), ACCESS_POINT)
        .await
        .ok()?;
    let name: Vec<u8> = point.get_property("Ssid").await.ok()?;
    let flags: u32 = point.get_property("Flags").await.ok()?;
    let wpa: u32 = point.get_property("WpaFlags").await.ok()?;
    let rsn: u32 = point.get_property("RsnFlags").await.ok()?;
    Some(Point {
        name: String::from_utf8_lossy(&name).into_owned(),
        security: security(flags, wpa | rsn),
        strength: point.get_property("Strength").await.ok()?,
        path,
    })
}

/// How an access point is protected, from the flags it sends out
fn security(flags: u32, keys: u32) -> Security {
    const PRIVACY: u32 = 0x1;
    const PASSWORD: u32 = 0x100;
    const ENTERPRISE: u32 = 0x200 | 0x2000;
    const WPA3: u32 = 0x400;
    /// Encrypted, but with no password
    const OPEN: u32 = 0x800 | 0x1000;
    if keys & PASSWORD != 0 {
        Security::Password
    } else if keys & WPA3 != 0 {
        Security::Wpa3
    } else if keys & ENTERPRISE != 0 {
        Security::Enterprise
    } else if keys & OPEN != 0 {
        Security::Open
    } else if keys != 0 {
        Security::Password
    } else if flags & PRIVACY != 0 {
        Security::Wep
    } else {
        Security::Open
    }
}

/// Lists each network once. A network often has several access points, and the strongest counts.
fn combine(
    mut points: Vec<Point>,
    mut saved: Vec<(String, Saved)>,
    connected: Option<&str>,
) -> Vec<Network> {
    points.sort_by_key(|point| Reverse(point.strength));
    saved.sort_by_key(|(_, saved)| Reverse(saved.used));
    let mut networks: Vec<Network> = Vec::new();
    for point in points {
        // Hidden networks have no name
        if point.name.is_empty() || networks.iter().any(|known| known.name == point.name) {
            continue;
        }
        networks.push(Network {
            connected: connected == Some(point.name.as_str()),
            name: point.name,
            security: point.security,
            strength: point.strength,
            access_point: Some(point.path),
            saved: Vec::new(),
        });
    }
    for (name, saved) in saved {
        if let Some(network) = networks.iter_mut().find(|network| network.name == name) {
            network.saved.push(saved);
        } else {
            networks.push(Network {
                connected: connected == Some(name.as_str()),
                name,
                security: saved.security,
                strength: 0,
                access_point: None,
                saved: vec![saved],
            });
        }
    }
    networks.sort_by_key(|network| !network.connected);
    networks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(name: &str) -> OwnedObjectPath {
        OwnedObjectPath::try_from(format!("/{name}")).unwrap()
    }

    fn point(name: &str, strength: u8) -> Point {
        Point {
            name: name.into(),
            security: Security::Password,
            strength,
            path: path("point"),
        }
    }

    fn saved(name: &str, id: &str, used: u64) -> (String, Saved) {
        let saved = Saved {
            path: path("saved"),
            id: id.into(),
            used,
            security: Security::Password,
        };
        (name.into(), saved)
    }

    #[test]
    fn lists_each_network_once() {
        let networks = combine(
            vec![
                point("Cafe", 70),
                point("Home", 40),
                point("", 95),
                point("Cafe", 80),
                point("Home", 60),
            ],
            vec![
                saved("Cabin", "a", 5),
                saved("Home", "b", 1),
                saved("Home", "c", 9),
            ],
            Some("Home"),
        );
        let names: Vec<_> = networks
            .iter()
            .map(|network| (network.name.as_str(), network.strength))
            .collect();
        assert_eq!(names, [("Home", 60), ("Cafe", 80), ("Cabin", 0)]);
        assert_eq!(networks[0].saved_id(), Some("c"), "the last one used");
        assert!(networks[1].needs_password() && !networks[1].is_known());
        assert!(networks[2].is_known() && !networks[2].is_in_range());
    }

    #[test]
    fn tells_how_a_network_is_protected() {
        assert_eq!(security(0, 0), Security::Open);
        assert_eq!(security(1, 0), Security::Wep);
        assert_eq!(security(1, 0x188), Security::Password);
        assert_eq!(security(1, 0x588), Security::Password, "WPA2 and WPA3");
        assert_eq!(security(1, 0x488), Security::Wpa3);
        assert_eq!(security(1, 0x288), Security::Enterprise);
        assert_eq!(security(0, 0x888), Security::Open);
    }

    #[test]
    fn writes_the_words_a_phone_reads() {
        let mut network = combine(vec![point("My; \"home\"", 80)], vec![], None).remove(0);
        let secret = Secret {
            identity: "jo".into(),
            password: r"a:b\c".into(),
        };
        assert_eq!(
            qr_words(&network, Some(&secret)),
            r#"WIFI:T:WPA;S:My\; \"home\";P:a\:b\\c;;"#
        );
        network.security = Security::Enterprise;
        assert!(qr_words(&network, Some(&secret)).contains(";I:jo;P:"));
        assert_eq!(
            qr_words(&network, None),
            r#"WIFI:T:nopass;S:My\; \"home\";;"#
        );
    }
}
