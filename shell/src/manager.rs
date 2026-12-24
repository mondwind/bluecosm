//! What Wi-Fi, cable and VPN connections have in common: `NetworkManager`, and how it tells
//! whether a connection works.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use futures::{StreamExt, stream};
use zbus::{
    Connection, MatchRule, Message, MessageStream, OwnedObjectPath, OwnedVariant, Proxy,
    message::Type,
};

use crate::attempt::{Failure, LONGEST, Step, Steps};

pub(crate) const NETWORK: &str = "org.freedesktop.NetworkManager";
pub(crate) const NETWORK_PATH: &str = "/org/freedesktop/NetworkManager";
pub(crate) const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
pub(crate) const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const VPN: &str = "org.freedesktop.NetworkManager.VPN.Connection";
const VPN_PROGRAM: &str = "org.freedesktop.NetworkManager.VPN.Plugin";
pub(crate) const SAVED: &str = "org.freedesktop.NetworkManager.Settings.Connection";

/// States of an active connection
pub(crate) const CONNECTED: u32 = 2;
const DISCONNECTING: u32 = 3;
/// States of a device
const NEEDS_PASSWORD: u32 = 60;
const GETS_ADDRESS: u32 = 70;
const FAILED: u32 = 120;
/// The state of a VPN that gets its address
const VPN_GETS_ADDRESS: u32 = 4;

/// The settings of a saved connection
pub(crate) type Settings = HashMap<String, HashMap<String, OwnedVariant>>;

/// A piece of text in the settings of a connection
pub(crate) fn words(settings: &Settings, setting: &str, key: &str) -> Option<String> {
    let value = settings.get(setting)?.get(key)?;
    <&str>::try_from(value).ok().map(str::to_owned)
}

pub(crate) async fn manager(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(bus, NETWORK, NETWORK_PATH, NETWORK).await
}

/// All saved connections, with their settings
pub(crate) async fn saved_connections(
    bus: &Connection,
) -> zbus::Result<Vec<(OwnedObjectPath, Settings)>> {
    let path = "/org/freedesktop/NetworkManager/Settings";
    let interface = "org.freedesktop.NetworkManager.Settings";
    let settings = Proxy::new(bus, NETWORK, path, interface).await?;
    let paths: Vec<OwnedObjectPath> = settings.call("ListConnections", &()).await?;
    let read = paths.into_iter().map(|path| async move {
        let connection = Proxy::new(bus, NETWORK, path.clone(), SAVED).await.ok()?;
        Some((path, connection.call("GetSettings", &()).await.ok()?))
    });
    let read = futures::future::join_all(read).await;
    Ok(read.into_iter().flatten().collect())
}

pub(crate) async fn delete(bus: &Connection, connection: &OwnedObjectPath) -> zbus::Result<()> {
    let connection = Proxy::new(bus, NETWORK, connection, SAVED).await?;
    connection.call_method("Delete", &()).await?;
    Ok(())
}

pub(crate) async fn deactivate(bus: &Connection, active: &OwnedObjectPath) -> zbus::Result<()> {
    let manager = manager(bus).await?;
    manager
        .call_method("DeactivateConnection", &(active,))
        .await?;
    Ok(())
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

/// What a connection runs on, which tells how far it is
pub(crate) enum Over<'a> {
    Device(&'a OwnedObjectPath),
    /// A VPN with a device of its own, which exists only while it runs
    Tunnel,
    /// Another program
    Vpn,
}

/// What `NetworkManager` says about changes. It has to listen before a connection starts, because
/// a connection that fails is gone at once, and with it the reason.
pub(crate) struct Changes(stream::Select<MessageStream, MessageStream>);

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Reasons {
    active: Option<u32>,
    device: Option<u32>,
    /// From the program that runs a VPN
    program: Option<u32>,
}

impl Changes {
    pub(crate) async fn listen(bus: &Connection) -> zbus::Result<Self> {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .sender(NETWORK)
            .member("StateChanged")
            .build()?;
        let changes = MessageStream::for_match_rule(rule, bus, None).await?;
        // NetworkManager itself doesn't tell a wrong password from a server that is silent
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(VPN_PROGRAM)
            .member("Failure")
            .build()?;
        let failures = MessageStream::for_match_rule(rule, bus, None).await?;
        Ok(Self(stream::select(changes, failures)))
    }

    /// Waits for a connection to work or fail.
    pub(crate) async fn follow(
        mut self,
        bus: &Connection,
        active: &OwnedObjectPath,
        over: Over<'_>,
        steps: &Steps,
    ) -> Result<(), Failure> {
        const PAUSE: Duration = Duration::from_millis(250);
        /// It asks for the saved password for a moment each time. Longer means that it was wrong.
        const PATIENCE: Duration = Duration::from_secs(4);

        let start = Instant::now();
        let mut waiting_since = None;
        let mut reasons = Reasons::default();
        let mut tunnel = None;
        while start.elapsed() < LONGEST {
            match number(bus, active, ACTIVE, "State").await {
                Ok(CONNECTED) => return Ok(()),
                Ok(state) if state < DISCONNECTING => {}
                // It is gone once it has failed
                _ => {
                    let device = match over {
                        Over::Device(device) => Some(device),
                        _ => tunnel.as_ref(),
                    };
                    self.hear(active, device, &mut reasons, PAUSE).await;
                    return Err(reasons.failure());
                }
            }
            if tunnel.is_none() && matches!(over, Over::Tunnel) {
                tunnel = device_of(bus, active).await;
            }
            let device = match over {
                Over::Device(device) => Some(device),
                _ => tunnel.as_ref(),
            };
            let state = match device {
                Some(device) => number(bus, device, DEVICE, "State").await.ok(),
                None => None,
            };
            let gets_address = match over {
                Over::Vpn => number(bus, active, VPN, "VpnState").await == Ok(VPN_GETS_ADDRESS),
                _ => state.is_some_and(|state| (GETS_ADDRESS..FAILED).contains(&state)),
            };
            if gets_address {
                steps.tell(Step::Address);
            }
            if state == Some(NEEDS_PASSWORD) {
                if waiting_since.get_or_insert_with(Instant::now).elapsed() > PATIENCE {
                    let _ = deactivate(bus, active).await;
                    return Err(wrong_password());
                }
            } else {
                waiting_since = None;
            }
            self.hear(active, device, &mut reasons, PAUSE).await;
        }
        let _ = deactivate(bus, active).await;
        Err(Failure::new("It took too long to connect."))
    }

    /// Listens for this long, and remembers the reasons that belong to a connection.
    async fn hear(
        &mut self,
        active: &OwnedObjectPath,
        device: Option<&OwnedObjectPath>,
        reasons: &mut Reasons,
        time: Duration,
    ) {
        let listen = async {
            while let Some(message) = self.0.next().await {
                if let Ok(message) = message {
                    reasons.note(&message, active, device);
                }
            }
        };
        // It goes on for as long as there is a bus
        let _ = tokio::time::timeout(time, listen).await;
    }
}

async fn device_of(bus: &Connection, active: &OwnedObjectPath) -> Option<OwnedObjectPath> {
    let active = Proxy::new(bus, NETWORK, active, ACTIVE).await.ok()?;
    let devices: Vec<OwnedObjectPath> = active.get_property("Devices").await.ok()?;
    devices.into_iter().next()
}

impl Reasons {
    fn note(
        &mut self,
        message: &Message,
        active: &OwnedObjectPath,
        device: Option<&OwnedObjectPath>,
    ) {
        let header = message.header();
        let Some(path) = header.path().map(|path| path.as_str()) else {
            return;
        };
        if header.interface().is_some_and(|name| name == VPN_PROGRAM) {
            self.program = message.body().deserialize().ok();
        } else if path == active.as_str() {
            if let Ok((state, reason)) = message.body().deserialize::<(u32, u32)>()
                && state >= DISCONNECTING
            {
                self.active = Some(reason);
            }
        } else if device.is_some_and(|device| device.as_str() == path)
            && let Ok((FAILED, _, reason)) = message.body().deserialize::<(u32, u32, u32)>()
        {
            self.device = Some(reason);
        }
    }

    /// Says it in words. The numbers are from `NetworkManager`'s documentation.
    fn failure(self) -> Failure {
        if self.program == Some(0) {
            return wrong_password();
        }
        let why = match self.device {
            Some(7..=11) => return wrong_password(),
            Some(5 | 15..=17) => "It didn’t get an address. Restarting the router may help.",
            Some(40) => "The cable was unplugged.",
            Some(53) => "The network is out of reach.",
            Some(39 | 60) => "It was stopped before it was connected.",
            _ => match self.active {
                Some(9 | 10) => return wrong_password(),
                Some(2) => "It was stopped before it was connected.",
                Some(3) => "The network it uses was disconnected.",
                Some(5) => "The server gave an address that doesn’t work.",
                Some(6) => "The server did not answer. Check that you are online.",
                Some(7 | 8) => "The VPN program on this computer didn’t start.",
                Some(4) => "The server ended the connection. Check that you are online.",
                Some(12) => "Another connection that it needs didn’t work.",
                _ => UNCLEAR,
            },
        };
        Failure::new(why)
    }
}

const UNCLEAR: &str = "The reason isn’t known. Its settings may need a look.";

fn wrong_password() -> Failure {
    Failure {
        why: "The password was not accepted.".to_owned(),
        password: true,
    }
}

/// For a connection that didn't even start
impl From<zbus::Error> for Failure {
    fn from(why: zbus::Error) -> Self {
        eprintln!("Connecting failed: {why}");
        let why = why.to_string();
        Self::new(if why.contains("not installed") {
            "The program for this kind of VPN isn’t installed."
        } else if why.contains("source connection") {
            "This computer isn’t online, and a VPN needs that."
        } else {
            UNCLEAR
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_a_wrong_password_from_other_reasons() {
        let failure = |active, device| {
            let program = None;
            Reasons {
                active,
                device,
                program,
            }
            .failure()
        };
        assert!(failure(Some(10), None).password);
        assert!(failure(None, Some(7)).password);
        assert!(!failure(Some(6), None).password);
        let refused = Reasons {
            active: Some(6),
            device: None,
            program: Some(0),
        };
        assert!(refused.failure().password);
        assert!(failure(None, Some(17)).why.contains("address"));
        assert_eq!(failure(None, None).why, UNCLEAR);
        assert_eq!(failure(Some(99), Some(1)).why, UNCLEAR);
    }
}
