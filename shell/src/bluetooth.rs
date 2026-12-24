//! Bluetooth, through `BlueZ`.

use std::{
    collections::HashMap,
    fmt,
    process::Stdio,
    sync::{Arc, Mutex, PoisonError},
    time::Duration,
};

use futures::{
    FutureExt, Stream, StreamExt,
    channel::{mpsc, oneshot},
    future::{BoxFuture, join_all, ready},
    stream,
};
use tokio::{process::Command, time::sleep};
use zbus::{Connection, ObjectPath, OwnedObjectPath, OwnedVariant, Proxy};

use crate::{attempt::Failure, kit::Icon};

pub(crate) const BLUEZ: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
const DEVICE: &str = "org.bluez.Device1";
const BATTERY: &str = "org.bluez.Battery1";
const AGENTS: &str = "org.bluez.AgentManager1";
const AGENT_PATH: &str = "/com/bluecosm/BluetoothAgent";

/// How often something is tried when `BlueZ` is busy
const ATTEMPTS: u64 = 5;
/// Trying again doesn't help after these
const FINAL_ERRORS: [&str; 6] = [
    "org.bluez.Error.AuthenticationCanceled",
    "org.bluez.Error.AuthenticationFailed",
    "org.bluez.Error.AuthenticationRejected",
    "org.bluez.Error.AuthenticationTimeout",
    "org.bluez.Error.DoesNotExist",
    "org.freedesktop.DBus.Error.UnknownObject",
];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bluetooth {
    pub adapters: Vec<Adapter>,
    /// Every device that is paired or in range: connected ones first, then by name
    pub devices: Vec<Device>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Adapter {
    pub path: OwnedObjectPath,
    /// The name that other devices see
    pub name: String,
    pub on: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Device {
    pub path: OwnedObjectPath,
    pub adapter: OwnedObjectPath,
    /// Its address, if it doesn't say its name
    pub name: String,
    pub icon: Icon,
    pub connected: bool,
    pub paired: bool,
    /// In percent, for devices that tell
    pub battery: Option<u8>,
    named: bool,
}

/// Why there is no Bluetooth
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Trouble {
    Missing,
    Disabled,
    Inactive,
}

impl Bluetooth {
    pub fn is_on(&self) -> bool {
        self.adapters.iter().any(|adapter| adapter.on)
    }

    pub fn paired(&self) -> impl Iterator<Item = &Device> {
        self.devices.iter().filter(|device| device.paired)
    }

    /// Shows one adapter as on or off before it is, or all of them.
    pub fn expect(&mut self, only: Option<&OwnedObjectPath>, on: bool) {
        for adapter in &mut self.adapters {
            if only.is_none_or(|only| *only == adapter.path) {
                adapter.on = on;
            }
        }
    }
}

impl Device {
    /// Whether this computer knows it, rather than having only seen it nearby
    pub fn is_known(&self) -> bool {
        self.paired || self.connected
    }

    /// Whether it says what it is. Most devices nearby don't, and are no use to anyone.
    pub fn is_recognizable(&self) -> bool {
        self.named || self.icon != Icon::Bluetooth
    }
}

type Properties = HashMap<String, OwnedVariant>;

fn is(properties: &Properties, name: &str) -> bool {
    let value = properties.get(name).map(bool::try_from);
    value.and_then(Result::ok).unwrap_or(false)
}

fn words<'a>(properties: &'a Properties, name: &str) -> Option<&'a str> {
    let words = <&str>::try_from(properties.get(name)?).ok()?;
    (!words.is_empty()).then_some(words)
}

pub async fn read(bus: &Connection) -> zbus::Result<Bluetooth> {
    type Objects = HashMap<OwnedObjectPath, HashMap<String, Properties>>;
    let manager = Proxy::new(bus, BLUEZ, "/", "org.freedesktop.DBus.ObjectManager").await?;
    let objects: Objects = manager.call("GetManagedObjects", &()).await?;
    let mut bluetooth = Bluetooth::default();
    for (path, interfaces) in objects {
        if let Some(adapter) = interfaces.get(ADAPTER) {
            bluetooth.adapters.push(Adapter {
                name: words(adapter, "Alias").unwrap_or("Bluetooth").to_owned(),
                on: is(adapter, "Powered"),
                path,
            });
        } else if let Some(device) = interfaces.get(DEVICE) {
            let battery = interfaces.get(BATTERY);
            bluetooth.devices.extend(device_from(path, device, battery));
        }
    }
    bluetooth.adapters.sort_by(|a, b| a.path.cmp(&b.path));
    let order = |device: &Device| (!device.connected, device.name.to_lowercase());
    bluetooth.devices.sort_by_cached_key(order);
    Ok(bluetooth)
}

fn device_from(
    path: OwnedObjectPath,
    device: &Properties,
    battery: Option<&Properties>,
) -> Option<Device> {
    let address = words(device, "Address")?;
    // BlueZ makes up a name from the address for devices that have none
    let name = words(device, "Alias")
        .filter(|name| *name != address.replace(':', "-"))
        .or_else(|| words(device, "Name"));
    let class = device.get("Class").and_then(|class| class.try_into().ok());
    let connected = is(device, "Connected");
    let percent = battery.and_then(|battery| battery.get("Percentage")?.try_into().ok());
    Some(Device {
        adapter: device.get("Adapter")?.clone().try_into().ok()?,
        name: name.unwrap_or(address).to_owned(),
        named: name.is_some(),
        icon: icon(words(device, "Icon").unwrap_or_default(), class),
        connected,
        paired: is(device, "Paired"),
        battery: percent.filter(|_| connected),
        path,
    })
}

/// The symbol for a kind of device. `BlueZ` names the kind, but calls car kits a headset.
fn icon(kind: &str, class: Option<u32>) -> Icon {
    /// The bits for "audio in a car"
    const CAR: u32 = 0x420;
    if class.is_some_and(|class| class & 0x1ffc == CAR) {
        return Icon::Car;
    }
    match kind {
        "computer" => Icon::Laptop,
        "phone" => Icon::Phone,
        "audio-headset" | "audio-headphones" => Icon::Headphones,
        "audio-card" => Icon::Speaker,
        "camera-photo" | "camera-video" => Icon::Screenshot,
        "input-gaming" => Icon::Gamepad,
        "input-keyboard" => Icon::Keyboard,
        "input-mouse" => Icon::Mouse,
        "input-tablet" => Icon::Tablet,
        "network-wireless" => Icon::Wifi,
        "printer" => Icon::Printer,
        _ => Icon::Bluetooth,
    }
}

/// Tries something again, a bit later each time, unless that is pointless.
async fn persist<'a>(attempt: impl Fn() -> BoxFuture<'a, zbus::Result<()>>) -> zbus::Result<()> {
    for count in 1..ATTEMPTS {
        match attempt().await {
            Err(why) if !is_final(&why) => sleep(Duration::from_secs(count)).await,
            done => return done,
        }
    }
    attempt().await
}

fn is_final(why: &zbus::Error) -> bool {
    matches!(why, zbus::Error::MethodError(name, ..) if FINAL_ERRORS.contains(&name.as_str()))
}

/// Switches one adapter, or all of them.
pub async fn switch(
    bus: &Connection,
    only: Option<&OwnedObjectPath>,
    on: bool,
) -> zbus::Result<()> {
    let adapters = read(bus).await?.adapters.into_iter();
    let chosen = adapters.filter(|adapter| only.is_none_or(|only| *only == adapter.path));
    let switched = join_all(chosen.map(|adapter| async move {
        // Airplane mode can have blocked it, and BlueZ can't undo that
        if block(&adapter.path, !on).await && !on {
            return Ok(());
        }
        let adapter = Proxy::new(bus, BLUEZ, &adapter.path, ADAPTER).await?;
        persist(|| async { Ok(adapter.set_property("Powered", on).await?) }.boxed()).await
    }));
    switched.await.into_iter().collect()
}

/// Blocks the radio of an adapter, or allows it. Says whether that worked.
async fn block(adapter: &OwnedObjectPath, blocked: bool) -> bool {
    let Some((_, name)) = adapter.as_str().rsplit_once('/') else {
        return false;
    };
    let list = Command::new("rfkill")
        .args(["--noheadings", "--output", "ID,DEVICE"])
        .output();
    let Ok(list) = list.await else {
        return false;
    };
    let list = String::from_utf8_lossy(&list.stdout).into_owned();
    let id = list.lines().find_map(|line| {
        let (id, device) = line.trim().split_once(char::is_whitespace)?;
        (device.trim() == name).then_some(id)
    });
    let Some(id) = id else {
        return false;
    };
    let verb = if blocked { "block" } else { "unblock" };
    let done = Command::new("rfkill").args([verb, id]).status().await;
    done.is_ok_and(|status| status.success())
}

/// Connects a device, after pairing with it if needed.
pub async fn connect(bus: &Connection, device: &OwnedObjectPath) -> zbus::Result<()> {
    let device = Proxy::new(bus, BLUEZ, device, DEVICE).await?;
    persist(|| {
        async {
            if !is_now(&device, "Paired").await? {
                device.call_method("Pair", &()).await?;
            }
            // So that it may connect by itself from now on
            device.set_property("Trusted", true).await?;
            if !is_now(&device, "Connected").await? {
                device.call_method("Connect", &()).await?;
            }
            Ok(())
        }
        .boxed()
    })
    .await
}

/// Says in words why a device didn't connect.
pub fn failure(why: &zbus::Error) -> Failure {
    const SILENT: &str = "The device didn’t answer. Check that it is on and nearby.";
    let zbus::Error::MethodError(name, details, _) = why else {
        return Failure::new(SILENT);
    };
    let name = name.as_str().rsplit('.').next().unwrap_or_default();
    let details = details.as_deref().unwrap_or_default();
    Failure::new(match name {
        "AuthenticationFailed" => "Pairing failed. The code may have been wrong.",
        "AuthenticationRejected" => "The device refused to pair.",
        "AuthenticationCanceled" => "Pairing was cancelled.",
        "AuthenticationTimeout" => "Nobody confirmed the pairing in time.",
        "NotReady" => "Bluetooth isn’t ready yet. Try again in a moment.",
        // Such as "br-connection-profile-unavailable", or "Protocol not available"
        _ if details.contains("profile-unavailable") || details.contains("not available") => {
            "This computer can’t use this kind of device."
        }
        _ if details.contains("key-missing") => {
            "The device has forgotten this computer. Forget it here too, then pair again."
        }
        _ => SILENT,
    })
}

/// Asks `BlueZ` itself, since what a proxy remembers can be old.
async fn is_now(of: &Proxy<'_>, name: &str) -> zbus::Result<bool> {
    let properties = Proxy::new(
        of.connection(),
        BLUEZ,
        of.path(),
        "org.freedesktop.DBus.Properties",
    )
    .await?;
    let value: OwnedVariant = properties.call("Get", &(of.interface(), name)).await?;
    value.try_into()
}

pub async fn disconnect(bus: &Connection, device: &OwnedObjectPath) -> zbus::Result<()> {
    let device = Proxy::new(bus, BLUEZ, device, DEVICE).await?;
    persist(|| {
        async {
            if is_now(&device, "Connected").await? {
                device.call_method("Disconnect", &()).await?;
            }
            Ok(())
        }
        .boxed()
    })
    .await
}

pub async fn forget(bus: &Connection, device: &Device) -> zbus::Result<()> {
    disconnect(bus, &device.path).await?;
    let adapter = Proxy::new(bus, BLUEZ, &device.adapter, ADAPTER).await?;
    persist(|| {
        async {
            adapter.call_method("RemoveDevice", &(&device.path)).await?;
            Ok(())
        }
        .boxed()
    })
    .await
}

pub async fn rename(bus: &Connection, device: &OwnedObjectPath, name: &str) -> zbus::Result<()> {
    let device = Proxy::new(bus, BLUEZ, device, DEVICE).await?;
    persist(|| async { Ok(device.set_property("Alias", name).await?) }.boxed()).await
}

/// Stops pairing with a device that shows no question, only a code to type on it.
pub async fn cancel_pairing(bus: &Connection, device: &OwnedObjectPath) -> zbus::Result<()> {
    let device = Proxy::new(bus, BLUEZ, device, DEVICE).await?;
    device.call_method("CancelPairing", &()).await?;
    Ok(())
}

/// Finds out why `BlueZ` doesn't answer.
pub async fn trouble() -> Trouble {
    let succeeds = async |question| {
        let asked = Command::new("systemctl")
            .args([question, "bluetooth.service"])
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        asked.await.is_ok_and(|status| status.success())
    };
    if !succeeds("cat").await {
        Trouble::Missing
    } else if !succeeds("is-enabled").await {
        Trouble::Disabled
    } else {
        Trouble::Inactive
    }
}

/// Starts `BlueZ`, and from now on with the computer if it was disabled. Asks for a password.
pub async fn start(trouble: Trouble) {
    let verb: &[_] = match trouble {
        Trouble::Disabled => &["systemctl", "enable", "--now"],
        Trouble::Inactive => &["systemctl", "start"],
        Trouble::Missing => return,
    };
    let command = Command::new("pkexec")
        .args(verb)
        .arg("bluetooth.service")
        .status();
    match command.await {
        Ok(status) if status.success() => {}
        Ok(status) => eprintln!("Bluetooth didn't start: {status}"),
        Err(why) => eprintln!("Bluetooth didn't start: {why}"),
    }
}

/// What happens while the page is open
#[derive(Debug, Clone)]
pub enum Event {
    /// Pairing has to go through this connection, because it is the one that gets the questions
    Ready(Connection),
    Asks(Request),
    /// The question doesn't need an answer any more
    Cancelled,
}

/// What a device needs from you to pair with it
#[derive(Debug, Clone)]
pub struct Request {
    pub device: OwnedObjectPath,
    pub question: Question,
}

#[derive(Debug, Clone)]
pub enum Question {
    /// Whether the device shows the same code
    Matches(String, Reply),
    /// Whether it may pair at all. It has nothing to compare.
    Allows(Reply),
    /// A code to type on a keyboard, and how many of its digits are typed
    Passkey(String, u16),
    Pin(String),
}

/// Answers a question, once. Without an answer it counts as a no.
#[derive(Clone)]
pub struct Reply(Arc<Mutex<Option<oneshot::Sender<bool>>>>);

impl Reply {
    fn new() -> (Self, oneshot::Receiver<bool>) {
        let (sender, answer) = oneshot::channel();
        (Self(Arc::new(Mutex::new(Some(sender)))), answer)
    }

    pub fn give(&self, yes: bool) {
        let sender = self.0.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(sender) = sender {
            // BlueZ may have stopped waiting
            let _ = sender.send(yes);
        }
    }
}

impl fmt::Debug for Reply {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Reply")
    }
}

/// Lets others see these adapters, looks for devices, and answers those that want to pair. It ends
/// when the stream is dropped, except for what `hide` does.
pub fn session(adapters: Vec<OwnedObjectPath>) -> impl Stream<Item = Event> {
    let (sender, events) = mpsc::unbounded();
    let work = stream::once(open_session(adapters, sender)).filter_map(|ended| {
        if let Err(why) = ended {
            eprintln!("Looking for Bluetooth devices ended: {why}");
        }
        ready(None)
    });
    stream::select(events, work)
}

async fn open_session(
    adapters: Vec<OwnedObjectPath>,
    events: mpsc::UnboundedSender<Event>,
) -> zbus::Result<()> {
    let bus = Connection::system().await?;
    let agent = Agent {
        events: events.clone(),
    };
    if let Err(why) = register(&bus, agent).await {
        eprintln!("Devices that ask for a code can't pair: {why}");
    }
    let _ = events.unbounded_send(Event::Ready(bus.clone()));
    let mut warned = false;
    loop {
        // BlueZ stops both by itself after a while, and when another program says so
        let shown = join_all(adapters.iter().map(|adapter| show(&bus, adapter))).await;
        for why in shown.into_iter().filter_map(Result::err) {
            if !std::mem::replace(&mut warned, true) {
                eprintln!("Looking for Bluetooth devices failed: {why}");
            }
        }
        sleep(Duration::from_secs(3)).await;
    }
}

async fn register(bus: &Connection, agent: Agent) -> zbus::Result<()> {
    bus.object_server().at(AGENT_PATH, agent).await?;
    let path = ObjectPath::try_from(AGENT_PATH)?;
    let agents = Proxy::new(bus, BLUEZ, "/org/bluez", AGENTS).await?;
    agents
        .call_method("RegisterAgent", &(&path, "KeyboardDisplay"))
        .await?;
    // Before COSMIC's own, for devices that start pairing themselves
    agents.call_method("RequestDefaultAgent", &(&path)).await?;
    Ok(())
}

async fn show(bus: &Connection, adapter: &OwnedObjectPath) -> zbus::Result<()> {
    let adapter = Proxy::new(bus, BLUEZ, adapter, ADAPTER).await?;
    for visible in ["Pairable", "Discoverable"] {
        if !is_now(&adapter, visible).await? {
            adapter.set_property(visible, true).await?;
        }
    }
    if !is_now(&adapter, "Discovering").await? {
        adapter.call_method("StartDiscovery", &()).await?;
    }
    Ok(())
}

/// Makes this computer invisible again and stops looking for devices, for when the page closes.
pub async fn hide(bus: Connection, adapters: Vec<OwnedObjectPath>) {
    join_all(adapters.iter().map(|adapter| {
        let bus = &bus;
        async move {
            let adapter = Proxy::new(bus, BLUEZ, adapter, ADAPTER).await?;
            for visible in ["Discoverable", "Pairable"] {
                adapter.set_property(visible, false).await?;
            }
            adapter.call_method("StopDiscovery", &()).await?;
            zbus::Result::Ok(())
        }
    }))
    .await;
    // Its questions would have nobody to answer them. BlueZ also notices when the program ends.
    let _ = bus.object_server().remove::<Agent, _>(AGENT_PATH).await;
    if let Ok(path) = ObjectPath::try_from(AGENT_PATH)
        && let Ok(agents) = Proxy::new(&bus, BLUEZ, "/org/bluez", AGENTS).await
    {
        let _ = agents.call_method("UnregisterAgent", &(&path)).await;
    }
}

/// Gets `BlueZ`'s questions
struct Agent {
    events: mpsc::UnboundedSender<Event>,
}

#[derive(Debug, zbus::DBusError)]
#[zbus(prefix = "org.bluez.Error")]
enum Refusal {
    #[zbus(error)]
    ZBus(zbus::Error),
    Rejected(String),
}

impl Agent {
    fn tell(&self, device: OwnedObjectPath, question: Question) {
        let request = Request { device, question };
        let _ = self.events.unbounded_send(Event::Asks(request));
    }

    async fn ask(
        &self,
        device: OwnedObjectPath,
        question: impl FnOnce(Reply) -> Question,
    ) -> Result<(), Refusal> {
        let (reply, answer) = Reply::new();
        self.tell(device, question(reply));
        if answer.await == Ok(true) {
            Ok(())
        } else {
            Err(refused())
        }
    }
}

fn refused() -> Refusal {
    Refusal::Rejected("Not allowed".to_owned())
}

fn six_digits(passkey: u32) -> String {
    format!("{passkey:06}")
}

#[zbus::interface(name = "org.bluez.Agent1")]
#[expect(clippy::unused_self, reason = "an interface has only methods")]
impl Agent {
    fn release(&self) {}

    fn cancel(&self) {
        let _ = self.events.unbounded_send(Event::Cancelled);
    }

    async fn request_confirmation(
        &self,
        device: OwnedObjectPath,
        passkey: u32,
    ) -> Result<(), Refusal> {
        let question = |reply| Question::Matches(six_digits(passkey), reply);
        self.ask(device, question).await
    }

    async fn request_authorization(&self, device: OwnedObjectPath) -> Result<(), Refusal> {
        self.ask(device, Question::Allows).await
    }

    fn display_passkey(&self, device: OwnedObjectPath, passkey: u32, entered: u16) {
        self.tell(device, Question::Passkey(six_digits(passkey), entered));
    }

    fn display_pin_code(&self, device: OwnedObjectPath, pin: String) {
        self.tell(device, Question::Pin(pin));
    }

    /// Only devices that are paired may use a service.
    async fn authorize_service(
        &self,
        device: OwnedObjectPath,
        _uuid: String,
        #[zbus(connection)] bus: &Connection,
    ) -> Result<(), Refusal> {
        let device = Proxy::new(bus, BLUEZ, device, DEVICE).await?;
        if is_now(&device, "Paired").await? {
            Ok(())
        } else {
            Err(refused())
        }
    }

    // Old devices with a code of their own. COSMIC has no way to type it either.
    fn request_pin_code(&self, _device: OwnedObjectPath) -> Result<String, Refusal> {
        Err(refused())
    }

    fn request_passkey(&self, _device: OwnedObjectPath) -> Result<u32, Refusal> {
        Err(refused())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zbus::Variant;

    fn device(properties: &[(&str, Variant<'static>)]) -> Option<Device> {
        let adapter = ObjectPath::try_from("/org/bluez/hci0").unwrap();
        let all = [("Adapter", Variant::from(adapter))].into_iter();
        let all = all.chain(properties.iter().cloned());
        let all: Properties = all
            .map(|(name, value)| (name.to_owned(), value.try_into().unwrap()))
            .collect();
        let path = ObjectPath::try_from("/org/bluez/hci0/dev").unwrap();
        device_from(path.into(), &all, None)
    }

    #[test]
    fn a_name_made_from_the_address_is_no_name() {
        let address = ("Address", Variant::from("AA:BB:CC:DD:EE:FF"));
        let made_up = ("Alias", Variant::from("AA-BB-CC-DD-EE-FF"));
        let unknown = device(&[address.clone(), made_up]).unwrap();
        assert_eq!(unknown.name, "AA:BB:CC:DD:EE:FF");
        assert!(!unknown.is_recognizable());
        let keys = device(&[address, ("Alias", Variant::from("MX Keys"))]).unwrap();
        assert_eq!(keys.name, "MX Keys");
        assert!(keys.is_recognizable());
        assert!(device(&[]).is_none());
    }

    #[test]
    fn knows_cars_from_headsets() {
        assert_eq!(icon("audio-headset", Some(0x0024_0420)), Icon::Car);
        assert_eq!(icon("audio-headset", Some(0x0024_0404)), Icon::Headphones);
        assert_eq!(icon("something-new", None), Icon::Bluetooth);
    }

    #[test]
    fn passkeys_keep_their_zeros() {
        assert_eq!(six_digits(42), "000042");
    }

    #[test]
    fn an_answer_counts_once() {
        let (reply, mut answer) = Reply::new();
        reply.give(true);
        reply.give(false);
        assert_eq!(answer.try_recv(), Ok(Some(true)));
    }
}
