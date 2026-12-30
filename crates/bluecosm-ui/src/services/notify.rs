// SPDX-License-Identifier: GPL-3.0-only
//! The service that apps send their notifications to. The panel is that service where COSMIC's own
//! doesn't run, and then their buttons work too. Where it does run, the panel only listens to what
//! arrives there.

use std::{
    collections::HashSet,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use futures::{Stream, StreamExt, channel::mpsc, stream};
use tokio::time::sleep;
use zbus::{
    Connection,
    fdo::{NameAcquiredStream, NameLostStream, RequestNameFlags, RequestNameReply},
    object_server::SignalEmitter,
};

use crate::services::inbox::{self, Note, Sent, Update};

const NAME: &str = "org.freedesktop.Notifications";
/// What this service calls itself
const OWN: &str = "Bluecosm";
const PATH: &str = "/org/freedesktop/Notifications";
const FIRST_BACKOFF: Duration = Duration::from_secs(1);
const MAX_BACKOFF: Duration = Duration::from_secs(30);

/// Whether the panel receives notifications now, and not COSMIC
pub async fn is_own() -> bool {
    let name = async {
        let bus = Connection::session().await?;
        let service = zbus::Proxy::new(&bus, NAME, PATH, NAME).await?;
        let about: (String, String, String, String) =
            service.call("GetServerInformation", &()).await?;
        zbus::Result::Ok(about.0)
    };
    name.await.is_ok_and(|name| name == OWN)
}

/// Why a notification is gone, as apps are told
#[derive(Debug, Clone, Copy)]
pub enum Why {
    Over = 1,
    Dismissed = 2,
    TakenBack = 3,
}

#[derive(Debug, Clone)]
pub enum News {
    /// From now on this is the service
    Serves(Service),
    /// Another service took over the bus name
    Lost,
    Update(Update),
}

/// Shared ID tracking between `Desk` and `Service` so IDs stay unique and unknown closes fail cleanly.
#[derive(Debug, Default)]
struct DeskState {
    last: u32,
    active: HashSet<u32>,
}

impl DeskState {
    fn assign(&mut self, replaces: u32) -> u32 {
        if replaces != 0 {
            self.last = self.last.max(replaces);
            self.active.insert(replaces);
            return replaces;
        }
        loop {
            self.last = match self.last.checked_add(1) {
                Some(next) if next != 0 => next,
                _ => 1,
            };
            if self.active.insert(self.last) {
                return self.last;
            }
        }
    }

    fn remove(&mut self, id: u32) -> bool {
        self.active.remove(&id)
    }

    fn clear(&mut self) {
        self.active.clear();
    }
}

/// Notifications as they come and go, from this service or from COSMIC's
pub fn follow() -> impl Stream<Item = News> {
    let (sender, receiver) = mpsc::unbounded();
    let work = stream::once(async move {
        if let Err(why) = serve(sender).await {
            eprintln!("Apps can't send notifications here: {why}");
        }
    });
    // The work itself has nothing to tell
    stream::select(receiver, work.filter_map(async |()| None))
}

fn owns_reply(reply: RequestNameReply) -> bool {
    matches!(
        reply,
        RequestNameReply::PrimaryOwner | RequestNameReply::AlreadyOwner
    )
}

async fn wait_for_acquired(stream: &mut NameAcquiredStream) -> bool {
    while let Some(signal) = stream.next().await {
        if signal.args().is_ok_and(|args| args.name.as_str() == NAME) {
            return true;
        }
    }
    false
}

async fn wait_for_lost(stream: &mut NameLostStream) -> bool {
    while let Some(signal) = stream.next().await {
        if signal.args().is_ok_and(|args| args.name.as_str() == NAME) {
            return true;
        }
    }
    false
}

async fn listen_with_backoff(sender: &mpsc::UnboundedSender<News>) {
    let mut backoff = FIRST_BACKOFF;
    loop {
        let started = Instant::now();
        let mut updates = std::pin::pin!(inbox::follow());
        while let Some(update) = updates.next().await {
            if sender.unbounded_send(News::Update(update)).is_err() {
                return;
            }
        }
        if started.elapsed() > MAX_BACKOFF {
            backoff = FIRST_BACKOFF;
        }
        sleep(backoff).await;
        backoff = MAX_BACKOFF.min(backoff * 2);
    }
}

async fn serve(sender: mpsc::UnboundedSender<News>) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let state = Arc::new(Mutex::new(DeskState::default()));
    let desk = Desk {
        state: Arc::clone(&state),
        sender: sender.clone(),
    };
    bus.object_server().at(PATH, desk).await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await?;
    // Subscribe before requesting the name so we can't miss an immediate NameAcquired/NameLost.
    let mut acquired = dbus.receive_name_acquired().await?;
    let mut lost = dbus.receive_name_lost().await?;
    // Without a flag it waits in line, and gets the name when COSMIC's service ends.
    let reply = bus
        .request_name_with_flags(NAME, RequestNameFlags::empty())
        .await?;
    let mut owns = owns_reply(reply);

    loop {
        if owns {
            let service = Service {
                bus: bus.clone(),
                state: Arc::clone(&state),
            };
            if sender.unbounded_send(News::Serves(service)).is_err() {
                return Ok(());
            }
            if !wait_for_lost(&mut lost).await {
                return Ok(());
            }
            state.lock().unwrap_or_else(PoisonError::into_inner).clear();
            if sender.unbounded_send(News::Lost).is_err() {
                return Ok(());
            }
            let reply = bus
                .request_name_with_flags(NAME, RequestNameFlags::empty())
                .await?;
            owns = owns_reply(reply);
        } else {
            let got_name = tokio::select! {
                got = wait_for_acquired(&mut acquired) => got,
                () = listen_with_backoff(&sender) => false,
            };
            if !got_name {
                return Ok(());
            }
            owns = true;
        }
    }
}

/// Tells apps what became of their notifications
#[derive(Debug, Clone)]
pub struct Service {
    bus: Connection,
    state: Arc<Mutex<DeskState>>,
}

impl Service {
    /// Somebody chose one of the actions. With the token, the app may bring its window to the front.
    pub async fn act(self, id: u32, action: String, token: Option<String>) {
        let act = async {
            let emitter = SignalEmitter::new(&self.bus, PATH)?;
            if let Some(token) = token {
                Desk::activation_token(&emitter, id, &token).await?;
            }
            Desk::action_invoked(&emitter, id, &action).await
        };
        if let Err(why) = act.await {
            eprintln!("An app doesn't hear what was chosen: {why}");
        }
    }

    pub async fn end(self, ids: Vec<u32>, why: Why) {
        let active_ids: Vec<u32> = {
            let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            ids.into_iter().filter(|id| state.remove(*id)).collect()
        };
        if active_ids.is_empty() {
            return;
        }
        let end = async {
            let emitter = SignalEmitter::new(&self.bus, PATH)?;
            for id in active_ids {
                Desk::notification_closed(&emitter, id, why as u32).await?;
            }
            zbus::Result::Ok(())
        };
        if let Err(why) = end.await {
            eprintln!("An app doesn't hear that its notification is gone: {why}");
        }
    }
}

struct Desk {
    state: Arc<Mutex<DeskState>>,
    sender: mpsc::UnboundedSender<News>,
}

impl Desk {
    fn tell(&self, update: Update) {
        // The panel may be about to end
        let _ = self.sender.unbounded_send(News::Update(update));
    }
}

#[zbus::interface(name = "org.freedesktop.Notifications")]
impl Desk {
    #[expect(clippy::too_many_arguments, reason = "apps send all of this")]
    async fn notify(
        &self,
        app: &str,
        replaces: u32,
        icon: &str,
        title: &str,
        words: &str,
        actions: Vec<&str>,
        hints: std::collections::HashMap<&str, zbus::Variant<'_>>,
        shows: i32,
    ) -> u32 {
        let sent: Sent<'_> = (app, replaces, icon, title, words, actions, hints, shows);
        let raw = inbox::extract_raw(&sent);
        let note = match tokio::task::spawn_blocking(move || inbox::finish_note(raw)).await {
            Ok(note) => note,
            Err(why) => {
                eprintln!("Could not build notification: {why}");
                return 0;
            }
        };
        let id = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .assign(replaces);
        self.tell(Update::Arrived(Box::new(Note { id, ..note })));
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
        let existed = self
            .state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(id);
        if !existed {
            return Err(zbus::fdo::Error::Failed(String::new()));
        }
        self.tell(Update::Gone(id));
        Self::notification_closed(&emitter, id, Why::TakenBack as u32).await?;
        Ok(())
    }

    /// An array would be sent as something else than a list.
    fn get_capabilities(&self) -> Vec<&'static str> {
        vec![
            "actions",
            "body",
            "body-markup",
            "icon-static",
            "persistence",
        ]
    }

    fn get_server_information(&self) -> (&'static str, &'static str, &'static str, &'static str) {
        (OWN, OWN, env!("CARGO_PKG_VERSION"), "1.2")
    }

    #[zbus(signal)]
    async fn notification_closed(
        emitter: &SignalEmitter<'_>,
        id: u32,
        reason: u32,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn action_invoked(emitter: &SignalEmitter<'_>, id: u32, action: &str)
    -> zbus::Result<()>;

    #[zbus(signal)]
    async fn activation_token(
        emitter: &SignalEmitter<'_>,
        id: u32,
        token: &str,
    ) -> zbus::Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assigns_unique_ids_and_advances_past_replaces() {
        let mut state = DeskState::default();
        assert_eq!(state.assign(0), 1);
        assert_eq!(state.assign(0), 2);
        // Replacing a higher ID advances `last` so subsequent IDs don't collide.
        assert_eq!(state.assign(10), 10);
        assert_eq!(state.assign(0), 11);
        // Replacing an existing active ID returns it without advancing `last`.
        assert_eq!(state.assign(2), 2);
        assert_eq!(state.assign(0), 12);
    }

    #[test]
    fn wraps_and_skips_active_ids() {
        let mut state = DeskState {
            last: u32::MAX,
            active: HashSet::from([1]),
        };
        assert_eq!(state.assign(0), 2);
    }

    #[test]
    fn tracks_removal_for_close_notification() {
        let mut state = DeskState::default();
        let id = state.assign(0);
        assert!(state.remove(id));
        assert!(!state.remove(id));
        assert!(!state.remove(999));
    }
}
