//! What the system says about this session: that it is to lock, that the computer goes to sleep, and
//! whether it was locked when this program stopped.

use std::{env, fs, os::fd::OwnedFd as File, path::PathBuf, sync::Arc};

use bluecosm_shell::bus;
use futures::{Stream, StreamExt, channel::mpsc, future, stream};
use zbus::{Connection, OwnedFd, OwnedObjectPath, Proxy};

const LOGIN: &str = "org.freedesktop.login1";
const SESSION: &str = "org.freedesktop.login1.Session";

#[derive(Debug, Clone)]
pub enum Wish {
    Lock,
    /// Somebody who may do that has unlocked it, with `loginctl unlock-session`
    Unlock,
    /// It sleeps once this is let go, or after a few seconds
    Sleep(Arc<File>),
    Woke,
}

/// What it is to do, from now on
pub fn follow() -> impl Stream<Item = Wish> {
    let (sender, receiver) = mpsc::unbounded();
    let work = stream::once(async move {
        if let Err(why) = listen(sender).await {
            eprintln!("The system can't lock the screen: {why}");
        }
    });
    // The work itself has nothing to tell
    stream::select(receiver, work.filter_map(async |()| None))
}

async fn manager(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    let path = "/org/freedesktop/login1";
    Proxy::new(bus, LOGIN, path, "org.freedesktop.login1.Manager").await
}

async fn session(bus: &Connection) -> zbus::Result<Proxy<'static>> {
    let id = env::var("XDG_SESSION_ID").unwrap_or_else(|_| "auto".to_owned());
    let path: OwnedObjectPath = manager(bus).await?.call("GetSession", &(id,)).await?;
    Proxy::new(bus, LOGIN, path, SESSION).await
}

async fn listen(sender: mpsc::UnboundedSender<Wish>) -> zbus::Result<()> {
    let bus = bus::system().await?;
    let (manager, session) = (manager(&bus).await?, session(&bus).await?);
    let sleeps = manager.receive_signal("PrepareForSleep").await?;
    let locks = session.receive_signal("Lock").await?;
    let unlocks = session.receive_signal("Unlock").await?;
    let sleeps = sleeps.map(|signal| signal.body().deserialize::<bool>().ok());
    let sleeps = sleeps.filter_map(future::ready).map(Heard::Sleeps);
    let locks = locks.map(|_| Heard::Lock);
    let unlocks = unlocks.map(|_| Heard::Unlock);
    let mut all = std::pin::pin!(stream::select(sleeps, stream::select(locks, unlocks)));
    // As long as this exists, sleep waits until the screen is locked
    let mut hold = delay(&manager).await;
    while let Some(heard) = all.next().await {
        let wish = match heard {
            Heard::Lock => Some(Wish::Lock),
            Heard::Unlock => Some(Wish::Unlock),
            Heard::Sleeps(true) => Some(hold.take().map_or(Wish::Lock, Wish::Sleep)),
            Heard::Sleeps(false) => {
                hold = delay(&manager).await;
                Some(Wish::Woke)
            }
        };
        if wish.is_some_and(|wish| sender.unbounded_send(wish).is_err()) {
            break;
        }
    }
    Ok(())
}

enum Heard {
    Lock,
    Unlock,
    Sleeps(bool),
}

async fn delay(manager: &Proxy<'_>) -> Option<Arc<File>> {
    let why = ("sleep", "Bluecosm", "The screen locks first", "delay");
    let hold: zbus::Result<OwnedFd> = manager.call("Inhibit", &why).await;
    hold.inspect_err(|why| eprintln!("The computer may sleep before the screen is locked: {why}"))
        .ok()
        .map(|hold| Arc::new(hold.into()))
}

/// Tells the system whether the screen is locked, for programs that want to know.
pub async fn tell(is_locked: bool) {
    let tell = async {
        let bus = bus::system().await?;
        let session = session(&bus).await?;
        session
            .call::<_, _, ()>("SetLockedHint", &(is_locked,))
            .await
    };
    if let Err(why) = tell.await {
        eprintln!("The system doesn't know that the screen is locked or not: {why}");
    }
}

pub async fn sleep() {
    let sleep = async {
        let bus = bus::system().await?;
        manager(&bus)
            .await?
            .call::<_, _, ()>("Suspend", &(false,))
            .await
    };
    if let Err(why) = sleep.await {
        eprintln!("The computer can't sleep: {why}");
    }
}

/// This file exists while the screen is locked, so that it still is if this program has to start
/// again. COSMIC's lock screen looks for the same one, in case it has to take over.
fn mark() -> Option<PathBuf> {
    let folder = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?);
    let id = env::var("XDG_SESSION_ID").unwrap_or_default();
    Some(folder.join(format!("cosmic-greeter-{id}.lock")))
}

pub fn was_locked() -> bool {
    mark().is_some_and(|mark| mark.exists())
}

pub fn remember(is_locked: bool) {
    let Some(mark) = mark() else {
        return;
    };
    let done = if is_locked {
        fs::write(&mark, "")
    } else {
        fs::remove_file(&mark)
    };
    if let Err(why) = done {
        eprintln!("{} can't be changed: {why}", mark.display());
    }
}
