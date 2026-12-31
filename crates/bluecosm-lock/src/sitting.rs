//! What the system says about this session: that it is to lock, that the computer goes to sleep, and
//! whether it was locked when this program stopped.

use std::{
    env, fs,
    os::fd::OwnedFd as File,
    path::PathBuf,
    sync::Arc,
    time::{Duration, Instant},
};

use bluecosm_core::bus;
use futures::{Stream, StreamExt, channel::mpsc, future, stream};
use zbus::{Connection, OwnedFd, OwnedObjectPath, Proxy};

const LOGIN: &str = "org.freedesktop.login1";
const SESSION: &str = "org.freedesktop.login1.Session";
/// Wait between reconnect attempts to login1; doubles on repeated failures.
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_mins(30);

#[derive(Debug, Clone)]
pub enum Wish {
    Lock,
    /// Somebody who may do that has unlocked it, with `loginctl unlock-session`
    Unlock,
    /// It sleeps once this is let go, or after a few seconds
    Sleep(Arc<File>),
    Woke,
}

/// What it is to do, from now on. Retries with exponential backoff if login1 disconnects or fails.
pub fn follow() -> impl Stream<Item = Wish> {
    follow_with(FIRST_PAUSE, LONGEST_PAUSE, listen)
}

fn follow_with<F, Fut, E>(
    first_pause: Duration,
    longest_pause: Duration,
    listen_fn: F,
) -> impl Stream<Item = Wish>
where
    F: Fn(mpsc::UnboundedSender<Wish>) -> Fut + Send + 'static,
    Fut: Future<Output = Result<(), E>> + Send + 'static,
    E: std::fmt::Display + Send + 'static,
{
    let (sender, receiver) = mpsc::unbounded();
    let work = stream::once(async move {
        let mut pause = first_pause;
        loop {
            if sender.is_closed() {
                return;
            }
            let started = Instant::now();
            let outcome = listen_fn(sender.clone()).await;
            if sender.is_closed() {
                return;
            }
            let why = match outcome {
                Ok(()) => "the connection ended".to_owned(),
                Err(why) => why.to_string(),
            };
            if started.elapsed() > longest_pause {
                pause = first_pause;
            }
            eprintln!(
                "The system can't lock the screen: {why}. Next try in {} s",
                pause.as_secs()
            );
            tokio::time::sleep(pause).await;
            pause = longest_pause.min(pause * 2);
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

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn retries_after_error_and_delivers_wishes() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&attempts);
        let mut wishes = std::pin::pin!(follow_with(
            Duration::from_millis(5),
            Duration::from_millis(20),
            move |sender| {
                let n = count.fetch_add(1, Ordering::SeqCst);
                async move {
                    if n == 0 {
                        return Err("bus unavailable");
                    }
                    let _ = sender.unbounded_send(Wish::Lock);
                    Ok(())
                }
            },
        ));
        assert!(matches!(wishes.next().await, Some(Wish::Lock)));
        assert!(attempts.load(Ordering::SeqCst) >= 2);
    }

    #[tokio::test]
    async fn retries_when_stream_ends_unexpectedly() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&attempts);
        let mut wishes = std::pin::pin!(follow_with(
            Duration::from_millis(5),
            Duration::from_millis(20),
            move |sender| {
                let n = count.fetch_add(1, Ordering::SeqCst);
                async move {
                    if n == 0 {
                        return Ok::<_, &str>(());
                    }
                    let _ = sender.unbounded_send(Wish::Unlock);
                    Ok(())
                }
            },
        ));
        assert!(matches!(wishes.next().await, Some(Wish::Unlock)));
        assert!(attempts.load(Ordering::SeqCst) >= 2);
    }

    #[tokio::test]
    async fn stops_retrying_once_receiver_drops() {
        let attempts = Arc::new(AtomicUsize::new(0));
        let count = Arc::clone(&attempts);
        let stream = follow_with(
            Duration::from_millis(5),
            Duration::from_millis(20),
            move |_sender| {
                count.fetch_add(1, Ordering::SeqCst);
                async { Err::<(), _>("still down") }
            },
        );
        drop(stream);
        tokio::time::sleep(Duration::from_millis(30)).await;
        assert_eq!(attempts.load(Ordering::SeqCst), 0);
    }
}
