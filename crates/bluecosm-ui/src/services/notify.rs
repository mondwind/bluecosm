//! The service that apps send their notifications to. The panel is that service where COSMIC's own
//! doesn't run, and then their buttons work too. Where it does run, the panel only listens to what
//! arrives there.

use futures::{Stream, StreamExt, channel::mpsc, stream};
use zbus::{
    Connection, fdo::RequestNameFlags, fdo::RequestNameReply, object_server::SignalEmitter,
};

use crate::services::inbox::{self, Note, Sent, Update};

const NAME: &str = "org.freedesktop.Notifications";
/// What this service calls itself
const OWN: &str = "Bluecosm";
const PATH: &str = "/org/freedesktop/Notifications";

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
    Update(Update),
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

async fn serve(sender: mpsc::UnboundedSender<News>) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let desk = Desk {
        last: 0,
        sender: sender.clone(),
    };
    bus.object_server().at(PATH, desk).await?;
    let dbus = zbus::fdo::DBusProxy::new(&bus).await?;
    let acquired = dbus.receive_name_acquired().await?;
    // Without a flag it waits in line, and gets the name when COSMIC's service ends
    let reply = bus
        .request_name_with_flags(NAME, RequestNameFlags::empty())
        .await?;
    if reply == RequestNameReply::InQueue {
        let gets_it = acquired.any(async |signal| {
            let name = signal.args().map(|args| args.name.as_str() == NAME);
            name.unwrap_or(false)
        });
        let listens = inbox::follow().for_each(async |update| {
            let _ = sender.unbounded_send(News::Update(update));
        });
        tokio::select! {
            _ = gets_it => {}
            () = listens => {}
        }
    }
    let service = Service { bus: bus.clone() };
    let _ = sender.unbounded_send(News::Serves(service));
    std::future::pending().await
}

/// Tells apps what became of their notifications
#[derive(Debug, Clone)]
pub struct Service {
    bus: Connection,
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
        let end = async {
            let emitter = SignalEmitter::new(&self.bus, PATH)?;
            for id in ids {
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
    /// The number that was given last
    last: u32,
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
        &mut self,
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
        let note = tokio::task::block_in_place(|| inbox::note(&sent));
        let id = if replaces == 0 {
            self.last = self.last.checked_add(1).unwrap_or(1);
            self.last
        } else {
            replaces
        };
        self.tell(Update::Arrived(Box::new(Note { id, ..note })));
        id
    }

    async fn close_notification(
        &self,
        id: u32,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> zbus::fdo::Result<()> {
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
