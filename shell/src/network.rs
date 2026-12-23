//! Connections over cable and VPN, through `NetworkManager`.

use std::{
    collections::HashMap,
    fmt, io,
    net::IpAddr,
    path::{Path, PathBuf},
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
};

use futures::{StreamExt, future::join_all};
use tokio::process::Command;
use zbus::{Connection, OwnedObjectPath, OwnedVariant, Proxy, Variant};

use crate::{
    attempt::{Failure, Steps},
    manager::{
        ACTIVE, CONNECTED, Changes, DEVICE, NETWORK, Over, SAVED, Settings, deactivate, delete,
        manager, saved_connections, words,
    },
};

const DEVICE_WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const AGENTS: &str = "org.freedesktop.NetworkManager.AgentManager";
const AGENTS_PATH: &str = "/org/freedesktop/NetworkManager/AgentManager";
const AGENT_PATH: &str = "/org/freedesktop/NetworkManager/SecretAgent";

const WIRED_DEVICE: u32 = 1;
/// `NetworkManager` leaves these devices alone
const UNMANAGED: u32 = 10;

/// The kinds of connection, as `NetworkManager` names them
const WIRED: &str = "802-3-ethernet";
const VPN: &str = "vpn";
const WIREGUARD: &str = "wireguard";

/// The longest name for a network device
pub const LONGEST_DEVICE: usize = 15;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Connections {
    pub adapters: Vec<Adapter>,
    /// By name
    pub vpns: Vec<Vpn>,
}

/// A socket for a network cable
#[derive(Debug, Clone, PartialEq)]
pub struct Adapter {
    pub name: String,
    pub plugged: bool,
    /// By name
    pub profiles: Vec<Profile>,
    device: OwnedObjectPath,
}

/// How to connect over cable
#[derive(Debug, Clone, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    /// This computer's address, if it has one
    pub address: Option<String>,
    path: OwnedObjectPath,
    active: Option<OwnedObjectPath>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Vpn {
    pub id: String,
    pub name: String,
    /// The name to log in with, if it is saved
    pub user: String,
    /// Whether it needs a password each time
    pub asks: bool,
    path: OwnedObjectPath,
    active: Option<OwnedObjectPath>,
    /// The program that runs it. None for `WireGuard`, which needs no other program.
    service: Option<String>,
}

/// A VPN that is on
#[derive(Debug, Clone, PartialEq)]
pub struct ActiveVpn {
    pub name: String,
    pub active: OwnedObjectPath,
}

impl Profile {
    pub fn is_connected(&self) -> bool {
        self.active.is_some()
    }
}

impl Vpn {
    pub fn is_connected(&self) -> bool {
        self.active.is_some()
    }
}

/// What someone typed to log in to a VPN
#[derive(Clone, Default)]
pub struct Login {
    pub user: String,
    pub password: String,
}

/// Never shows a password in a log.
impl fmt::Debug for Login {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Login")
    }
}

/// A connection that runs or starts
struct Active {
    path: OwnedObjectPath,
    saved: OwnedObjectPath,
    name: String,
    kind: String,
    connected: bool,
}

async fn read_active(bus: &Connection) -> zbus::Result<Vec<Active>> {
    let manager = manager(bus).await?;
    let paths: Vec<OwnedObjectPath> = manager.get_property("ActiveConnections").await?;
    let read = paths.into_iter().map(|path| async move {
        let active = Proxy::new(bus, NETWORK, path.clone(), ACTIVE).await?;
        zbus::Result::Ok(Active {
            saved: active.get_property("Connection").await?,
            name: active.get_property("Id").await?,
            kind: active.get_property("Type").await?,
            connected: active.get_property::<u32>("State").await? == CONNECTED,
            path,
        })
    });
    // One can end while it is read
    Ok(join_all(read).await.into_iter().flatten().collect())
}

/// The VPNs that are on
pub async fn read_vpns(bus: &Connection) -> zbus::Result<Vec<ActiveVpn>> {
    let active = read_active(bus).await?.into_iter();
    let vpns = active
        .filter(|active| active.connected && [VPN, WIREGUARD].contains(&active.kind.as_str()));
    let mut vpns: Vec<_> = vpns
        .map(|active| ActiveVpn {
            name: active.name,
            active: active.path,
        })
        .collect();
    vpns.sort_by_cached_key(|vpn| vpn.name.to_lowercase());
    Ok(vpns)
}

pub async fn read(bus: &Connection) -> zbus::Result<Connections> {
    let manager = manager(bus).await?;
    let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &()).await?;
    let (saved, active) = tokio::try_join!(saved_connections(bus), read_active(bus))?;
    let mut adapters = Vec::new();
    for path in devices {
        // One can be unplugged while it is read
        if let Ok(Some(adapter)) = read_adapter(bus, path, &saved, &active).await {
            adapters.push(adapter);
        }
    }
    adapters.sort_by(|a, b| a.name.cmp(&b.name));
    let vpns = saved.into_iter().filter_map(|(path, settings)| {
        let connected = active
            .iter()
            .find(|active| active.connected && active.saved == path);
        vpn(path, &settings, connected.map(|active| active.path.clone()))
    });
    let mut vpns: Vec<_> = vpns.collect();
    vpns.sort_by_cached_key(|vpn| vpn.name.to_lowercase());
    Ok(Connections { adapters, vpns })
}

async fn read_adapter(
    bus: &Connection,
    path: OwnedObjectPath,
    saved: &[(OwnedObjectPath, Settings)],
    active: &[Active],
) -> zbus::Result<Option<Adapter>> {
    let device = Proxy::new(bus, NETWORK, path.clone(), DEVICE).await?;
    if device.get_property::<u32>("DeviceType").await? != WIRED_DEVICE
        || device.get_property::<u32>("State").await? == UNMANAGED
    {
        return Ok(None);
    }
    let name: String = device.get_property("Interface").await?;
    let wired = Proxy::new(bus, NETWORK, path.clone(), DEVICE_WIRED).await?;
    let plugged = wired.get_property("Carrier").await.unwrap_or(true);
    let available: Vec<OwnedObjectPath> = device.get_property("AvailableConnections").await?;
    let in_use: OwnedObjectPath = device.get_property("ActiveConnection").await?;
    let mut profiles = Vec::new();
    for (saved, settings) in saved {
        if words(settings, "connection", "type").as_deref() != Some(WIRED) {
            continue;
        }
        let elsewhere = words(settings, "connection", "interface-name")
            .is_some_and(|device| !device.is_empty() && device != name);
        // Without a cable none is available, and then only the name of the adapter can tell
        let fits = if plugged {
            available.contains(saved)
        } else {
            !elsewhere
        };
        let active = active
            .iter()
            .find(|active| active.connected && active.path == in_use && active.saved == *saved);
        if !fits && active.is_none() {
            continue;
        }
        let address = match active {
            Some(active) => read_address(bus, &active.path).await,
            None => None,
        };
        profiles.push(Profile {
            id: words(settings, "connection", "uuid").unwrap_or_default(),
            name: words(settings, "connection", "id").unwrap_or_default(),
            address,
            path: saved.clone(),
            active: active.map(|active| active.path.clone()),
        });
    }
    profiles.sort_by_cached_key(|profile| profile.name.to_lowercase());
    Ok(Some(Adapter {
        name,
        plugged,
        profiles,
        device: path,
    }))
}

/// The address of this computer: the older, shorter kind if there is one
async fn read_address(bus: &Connection, active: &OwnedObjectPath) -> Option<String> {
    type Addresses = Vec<HashMap<String, OwnedVariant>>;
    let active = Proxy::new(bus, NETWORK, active, ACTIVE).await.ok()?;
    for (config, interface) in [
        ("Ip4Config", "org.freedesktop.NetworkManager.IP4Config"),
        ("Ip6Config", "org.freedesktop.NetworkManager.IP6Config"),
    ] {
        let Ok(path) = active.get_property::<OwnedObjectPath>(config).await else {
            continue;
        };
        let Ok(config) = Proxy::new(bus, NETWORK, path, interface).await else {
            continue;
        };
        let Ok(addresses) = config.get_property::<Addresses>("AddressData").await else {
            continue;
        };
        let addresses = addresses
            .iter()
            .filter_map(|address| <&str>::try_from(address.get("address")?).ok());
        if let Some(address) = best_address(addresses) {
            return Some(address.to_owned());
        }
    }
    None
}

/// Leaves out addresses that only work on the same cable.
fn best_address<'a>(mut addresses: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    addresses.find(|address| match address.parse() {
        Ok(IpAddr::V4(_)) => true,
        Ok(IpAddr::V6(address)) => !address.is_unicast_link_local(),
        Err(_) => false,
    })
}

fn vpn(path: OwnedObjectPath, settings: &Settings, active: Option<OwnedObjectPath>) -> Option<Vpn> {
    let kind = words(settings, "connection", "type")?;
    let service = match kind.as_str() {
        VPN => Some(words(settings, VPN, "service-type").unwrap_or_default()),
        WIREGUARD => None,
        _ => return None,
    };
    let data = data_of(settings);
    let keys = service.as_deref().map(keys);
    let user = keys.and_then(|(user, _)| data.get(user).cloned());
    Some(Vpn {
        id: words(settings, "connection", "uuid")?,
        name: words(settings, "connection", "id")?,
        user: user.unwrap_or_default(),
        asks: service
            .as_deref()
            .is_some_and(|service| asks(service, &data)),
        path,
        active,
        service,
    })
}

/// What a VPN's program keeps about it
fn data_of(settings: &Settings) -> HashMap<String, String> {
    let data = settings.get(VPN).and_then(|vpn| vpn.get("data"));
    data.and_then(|data| data.clone().try_into().ok())
        .unwrap_or_default()
}

/// What programs call the name and the password to log in with
fn keys(service: &str) -> (&'static str, &'static str) {
    match service.rsplit('.').next().unwrap_or_default() {
        "vpnc" => ("Xauth username", "Xauth password"),
        "pptp" | "l2tp" | "strongswan" => ("user", "password"),
        _ => ("username", "password"),
    }
}

/// Whether the password isn't saved with the VPN, so that it has to be typed
fn asks(service: &str, data: &HashMap<String, String>) -> bool {
    /// Someone else keeps it, or nobody does
    const NOT_HERE: u32 = 0x1 | 0x2;
    // OpenVPN can also use a certificate alone
    let kind = data.get("connection-type").map(String::as_str);
    if service.ends_with(".openvpn") && !matches!(kind, Some("password" | "password-tls")) {
        return false;
    }
    let (_, password) = keys(service);
    let flags = data.get(&format!("{password}-flags"));
    flags.is_some_and(|flags| flags.parse().is_ok_and(|flags: u32| flags & NOT_HERE != 0))
}

pub async fn connect_wired(
    bus: &Connection,
    adapter: &Adapter,
    profile: &Profile,
    steps: &Steps,
) -> Result<(), Failure> {
    let changes = Changes::listen(bus).await?;
    let nothing = OwnedObjectPath::default();
    let active: OwnedObjectPath = manager(bus)
        .await?
        .call(
            "ActivateConnection",
            &(&profile.path, &adapter.device, &nothing),
        )
        .await?;
    let over = Over::Device(&adapter.device);
    changes.follow(bus, &active, over, steps).await
}

/// Connects a VPN. The failure says so if it needs a password, or another one.
pub async fn connect_vpn(vpn: &Vpn, login: Option<Login>, steps: &Steps) -> Result<(), Failure> {
    // A connection of its own, because NetworkManager first asks the one that starts a VPN
    let bus = Connection::system().await?;
    if let (Some(login), Some(service)) = (&login, &vpn.service) {
        save_user(&bus, vpn, keys(service).0, &login.user).await?;
    }
    let answers = Arc::new(Mutex::new(Answers {
        password: login.map(|login| login.password),
        unanswered: false,
    }));
    if vpn.service.is_some() {
        let agent = Agent {
            answers: answers.clone(),
        };
        if let Err(why) = register(&bus, agent).await {
            eprintln!("Another program will have to ask for the password: {why}");
        }
    }
    let changes = Changes::listen(&bus).await?;
    // One that was just added may have started by itself
    let mut running = read_active(&bus).await?.into_iter();
    let running = running.find(|active| active.saved == vpn.path);
    let active = match running {
        Some(active) => active.path,
        None => {
            let nothing = OwnedObjectPath::default();
            let request = (&vpn.path, &nothing, &nothing);
            manager(&bus)
                .await?
                .call("ActivateConnection", &request)
                .await?
        }
    };
    let over = if vpn.service.is_some() {
        Over::Vpn
    } else {
        Over::Tunnel
    };
    let connected = changes.follow(&bus, &active, over, steps).await;
    let answers = answers.lock().unwrap_or_else(PoisonError::into_inner);
    connected.map_err(|failure| Failure {
        // Without a program to log in to, there is no password that could be wrong
        password: vpn.service.is_some() && (failure.password || answers.unanswered),
        ..failure
    })
}

/// Saves the name to log in with, if it is new.
async fn save_user(bus: &Connection, vpn: &Vpn, key: &'static str, user: &str) -> zbus::Result<()> {
    if user.is_empty() || user == vpn.user {
        return Ok(());
    }
    let saved = Proxy::new(bus, NETWORK, &vpn.path, SAVED).await?;
    let mut settings: Settings = saved.call("GetSettings", &()).await?;
    let mut data = data_of(&settings);
    data.insert(key.to_owned(), user.to_owned());
    let data = OwnedVariant::try_from(Variant::from(data))?;
    let setting = settings.entry(VPN.to_owned()).or_default();
    setting.insert("data".to_owned(), data);
    // Saved passwords aren't in here, and stay when none are given
    saved.call_method("Update", &(settings,)).await?;
    Ok(())
}

pub async fn disconnect_wired(bus: &Connection, profile: &Profile) -> zbus::Result<()> {
    match &profile.active {
        Some(active) => deactivate(bus, active).await,
        None => Ok(()),
    }
}

pub async fn disconnect_vpn(bus: &Connection, vpn: &Vpn) -> zbus::Result<()> {
    match &vpn.active {
        Some(active) => deactivate(bus, active).await,
        None => Ok(()),
    }
}

/// Turns off a VPN that is on.
pub async fn turn_off(bus: &Connection, active: &OwnedObjectPath) -> zbus::Result<()> {
    deactivate(bus, active).await
}

pub async fn remove_wired(bus: &Connection, profile: &Profile) -> zbus::Result<()> {
    delete(bus, &profile.path).await
}

pub async fn remove_vpn(bus: &Connection, vpn: &Vpn) -> zbus::Result<()> {
    delete(bus, &vpn.path).await
}

/// What this program tells `NetworkManager` when it asks for a password
struct Answers {
    password: Option<String>,
    /// Whether it asked for something that this program doesn't know
    unanswered: bool,
}

struct Agent {
    answers: Arc<Mutex<Answers>>,
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.freedesktop.NetworkManager.SecretAgent")]
enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    NoSecrets(String),
    UserCanceled(String),
}

async fn register(bus: &Connection, agent: Agent) -> zbus::Result<()> {
    bus.object_server().at(AGENT_PATH, agent).await?;
    let agents = Proxy::new(bus, NETWORK, AGENTS_PATH, AGENTS).await?;
    agents
        .call_method("Register", &("com.bluecosm.Settings",))
        .await?;
    Ok(())
}

impl Answers {
    /// The secrets for a VPN, by their names
    fn answer(&mut self, hints: &[String], flags: u32) -> Result<HashMap<String, String>, Refusal> {
        const MAY_ASK: u32 = 0x1;
        /// What it got before was wrong
        const ASKS_AGAIN: u32 = 0x2;
        if let Some(password) = &self.password
            && flags & ASKS_AGAIN == 0
        {
            // Hints with a colon carry messages, the others name what is needed
            let key = hints.iter().find(|hint| !hint.contains(':'));
            let key = key.map_or("password", String::as_str);
            return Ok(HashMap::from([(key.to_owned(), password.clone())]));
        }
        if flags & (MAY_ASK | ASKS_AGAIN) == 0 {
            return Err(Refusal::NoSecrets("Not known".to_owned()));
        }
        // The page asks once this attempt is over. A plain no would make other programs ask.
        self.unanswered = true;
        Err(Refusal::UserCanceled("Asking in the settings".to_owned()))
    }
}

#[zbus::interface(name = "org.freedesktop.NetworkManager.SecretAgent")]
#[expect(clippy::unused_self, reason = "an interface has only methods")]
impl Agent {
    fn get_secrets(
        &self,
        _connection: Settings,
        _path: OwnedObjectPath,
        setting: &str,
        hints: Vec<String>,
        flags: u32,
    ) -> Result<HashMap<String, HashMap<String, OwnedVariant>>, Refusal> {
        if setting != VPN {
            return Err(Refusal::NoSecrets("Only for VPNs".to_owned()));
        }
        let mut answers = self.answers.lock().unwrap_or_else(PoisonError::into_inner);
        let secrets = Variant::from(answers.answer(&hints, flags)?);
        let secrets = OwnedVariant::try_from(secrets)?;
        let secrets = HashMap::from([("secrets".to_owned(), secrets)]);
        Ok(HashMap::from([(VPN.to_owned(), secrets)]))
    }

    fn cancel_get_secrets(&self, _path: OwnedObjectPath, _setting: &str) {}

    /// It asks each time, so there is nothing to keep
    fn save_secrets(&self, _connection: Settings, _path: OwnedObjectPath) {}

    fn delete_secrets(&self, _connection: Settings, _path: OwnedObjectPath) {}
}

/// Asks for a file with the settings of a VPN, in the system's own window. None if that was closed.
pub async fn choose_file() -> zbus::Result<Option<PathBuf>> {
    const PORTAL: &str = "org.freedesktop.portal.Desktop";
    const TOKEN: &str = "bluecosm_vpn";
    type Filter<'a> = (&'a str, Vec<(u32, &'a str)>);
    let bus = Connection::session().await?;
    // The answer comes on an object whose name is known before, so that it can't be missed
    let sender = bus.unique_name().map(ToString::to_string);
    let sender = sender.unwrap_or_default();
    let sender = sender.trim_start_matches(':').replace('.', "_");
    let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{TOKEN}");
    let request = Proxy::new(&bus, PORTAL, request, "org.freedesktop.portal.Request").await?;
    let mut responses = request.receive_signal("Response").await?;

    let path = "/org/freedesktop/portal/desktop";
    let chooser = "org.freedesktop.portal.FileChooser";
    let chooser = Proxy::new(&bus, PORTAL, path, chooser).await?;
    let filters: Vec<Filter<'_>> = vec![("VPN configuration", vec![(0, "*.ovpn"), (0, "*.conf")])];
    let options: HashMap<&str, Variant<'_>> =
        HashMap::from([("handle_token", TOKEN.into()), ("filters", filters.into())]);
    let title = "Select a VPN configuration file";
    chooser
        .call_method("OpenFile", &("", title, options))
        .await?;
    let Some(response) = responses.next().await else {
        return Ok(None);
    };
    let body = response.body();
    let (_, mut results): (u32, HashMap<String, OwnedVariant>) = body.deserialize()?;
    let files: Vec<String> = match results.remove("uris") {
        Some(files) => files.try_into()?,
        None => return Ok(None),
    };
    Ok(files.first().and_then(|file| file_path(file)))
}

/// The path in a `file://` address
fn file_path(address: &str) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let mut bytes = address.strip_prefix("file://")?.bytes();
    let mut path = Vec::new();
    while let Some(byte) = bytes.next() {
        path.push(if byte == b'%' {
            let digits = [bytes.next()?, bytes.next()?];
            u8::from_str_radix(std::str::from_utf8(&digits).ok()?, 16).ok()?
        } else {
            byte
        });
    }
    Some(std::ffi::OsString::from_vec(path).into())
}

pub fn is_wireguard(file: &Path) -> bool {
    file.extension().is_some_and(|kind| kind == "conf")
}

/// Keeps what a name for a network device can have.
pub fn device_name(words: &str) -> String {
    let fitting = words.chars().filter(char::is_ascii_alphanumeric);
    fitting.take(LONGEST_DEVICE).collect()
}

/// Adds a VPN from a file, and says its ID. `WireGuard` needs a name for its device.
pub async fn import(file: &Path, device: Option<&str>) -> Result<String, String> {
    let Some(device) = device else {
        return import_as("openvpn", file).await;
    };
    // nmcli takes the name of the device from the name of the file
    let folder = std::env::var_os("XDG_RUNTIME_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let folder = folder.join(format!("bluecosm-vpn-{}", std::process::id()));
    let copy = folder.join(format!("{device}.conf"));
    let imported = match copy_private(file, &folder, &copy) {
        Ok(()) => import_as("wireguard", &copy).await,
        Err(why) => Err(format!("The file could not be read: {why}")),
    };
    // It holds a key
    if let Err(why) = std::fs::remove_dir_all(&folder) {
        eprintln!("{} is still there: {why}", folder.display());
    }
    imported
}

/// Copies a file to a folder that nobody else can look into.
fn copy_private(file: &Path, folder: &Path, copy: &Path) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;
    std::fs::DirBuilder::new().mode(0o700).create(folder)?;
    std::fs::copy(file, copy)?;
    Ok(())
}

async fn import_as(kind: &str, file: &Path) -> Result<String, String> {
    let nmcli = |arguments: &[&str]| {
        let mut command = Command::new("nmcli");
        command.env("LC_ALL", "C.UTF-8").args(arguments);
        command.stdin(Stdio::null());
        command
    };
    let mut import = nmcli(&["connection", "import", "type", kind, "file"]);
    let ended = import.arg(file).output().await;
    let ended = ended.map_err(|why| format!("nmcli didn’t start: {why}"))?;
    if !ended.status.success() {
        let why = String::from_utf8_lossy(&ended.stderr);
        return Err(as_sentence(why.trim().trim_start_matches("Error: ")));
    }
    let said = String::from_utf8_lossy(&ended.stdout);
    let id = id_in(&said).ok_or("nmcli didn’t say what it added.")?;
    // As in COSMIC, it is on only when you say so
    let settings = ["connection", "modify", id, "connection.autoconnect", "no"];
    match nmcli(&settings).status().await {
        Ok(status) if status.success() => {}
        _ => eprintln!("The new VPN will connect by itself"),
    }
    Ok(id.to_owned())
}

fn as_sentence(words: &str) -> String {
    let mut letters = words.chars();
    let first = letters.next().map(|first| first.to_uppercase());
    first.into_iter().flatten().chain(letters).collect()
}

/// The ID in "Connection 'home' (4ad06b27-…) successfully added."
fn id_in(said: &str) -> Option<&str> {
    let (_, rest) = said.rsplit_once('(')?;
    Some(rest.split_once(')')?.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knows_when_a_vpn_needs_a_password() {
        let data = |pairs: &[(&str, &str)]| -> HashMap<String, String> {
            let pairs = pairs.iter();
            pairs
                .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
                .collect()
        };
        let openvpn = "org.freedesktop.NetworkManager.openvpn";
        let flags = ("password-flags", "1");
        assert!(asks(
            openvpn,
            &data(&[("connection-type", "password"), flags])
        ));
        assert!(!asks(openvpn, &data(&[("connection-type", "tls"), flags])));
        assert!(!asks(openvpn, &data(&[("connection-type", "password")])));
        let vpnc = "org.freedesktop.NetworkManager.vpnc";
        assert!(asks(vpnc, &data(&[("Xauth password-flags", "2")])));
        assert!(!asks(vpnc, &data(&[("Xauth password-flags", "4")])));
    }

    #[test]
    fn answers_once_and_never_leaves_it_to_others() {
        let mut answers = Answers {
            password: Some("secret".into()),
            unanswered: false,
        };
        let hints = ["x-vpn-message:Hello".to_owned(), "otp".to_owned()];
        assert_eq!(answers.answer(&[], 0).unwrap()["password"], "secret");
        assert_eq!(answers.answer(&hints, 1).unwrap()["otp"], "secret");
        assert!(!answers.unanswered);
        assert!(matches!(
            answers.answer(&[], 3),
            Err(Refusal::UserCanceled(_))
        ));
        assert!(answers.unanswered);
        answers.password = None;
        assert!(matches!(answers.answer(&[], 0), Err(Refusal::NoSecrets(_))));
    }

    #[test]
    fn finds_an_address_that_others_can_reach() {
        let addresses = ["fe80::1", "2001:db8::7"];
        assert_eq!(best_address(addresses.into_iter()), Some("2001:db8::7"));
        assert_eq!(best_address(["10.0.0.12"].into_iter()), Some("10.0.0.12"));
        assert_eq!(best_address(["fe80::1"].into_iter()), None);
    }

    #[test]
    fn reads_files_and_names() {
        let path = file_path("file:///home/jo/My%20VPN%C3%A9.conf").unwrap();
        assert_eq!(path, Path::new("/home/jo/My VPNé.conf"));
        assert!(is_wireguard(&path));
        assert_eq!(file_path("https://example.com/a.conf"), None);
        assert_eq!(device_name("My home-server.2026"), "Myhomeserver202");
        let said = "Connection 'home (new)' (4ad06b27-0000) successfully added.\n";
        assert_eq!(id_in(said), Some("4ad06b27-0000"));
    }
}
