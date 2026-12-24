//! Small things that the panel looks after itself: how busy the computer is, keeping it awake, and the
//! on-screen keyboard.

use std::{fs, io};

use bluecosm_shell::config::SCREEN_KEYBOARD_ALWAYS;

/// How busy the computer is, in parts of what it can do
#[derive(Debug, Clone, Default)]
pub struct Load {
    pub processor: f32,
    pub memory: f32,
    /// In bytes
    pub memory_used: u64,
    pub memory_all: u64,
    /// The time that it was idle, and all time, at the last look
    before: (u64, u64),
}

impl Load {
    pub fn measure(&mut self) {
        if let Ok(words) = fs::read_to_string("/proc/stat")
            && let Some(now) = processor(&words)
        {
            let (idle, all) = (
                now.0 - self.before.0.min(now.0),
                now.1 - self.before.1.min(now.1),
            );
            if all > 0 {
                self.processor = 1.0 - idle as f32 / all as f32;
            }
            self.before = now;
        }
        if let Ok(words) = fs::read_to_string("/proc/meminfo")
            && let Some((free, all)) = memory(&words)
        {
            self.memory_all = all;
            self.memory_used = all.saturating_sub(free);
            self.memory = self.memory_used as f32 / all.max(1) as f32;
        }
    }
}

/// The idle time and all time of all processors together
fn processor(words: &str) -> Option<(u64, u64)> {
    let line = words.lines().next()?.strip_prefix("cpu ")?;
    let times: Vec<u64> = line
        .split_whitespace()
        .map_while(|time| time.parse().ok())
        // What guests take is in the first ones already
        .take(8)
        .collect();
    let idle = times.get(3)? + times.get(4).copied().unwrap_or(0);
    Some((idle, times.iter().sum()))
}

/// What is available of the memory, and all of it, in bytes
fn memory(words: &str) -> Option<(u64, u64)> {
    let value = |name: &str| {
        let line = words.lines().find_map(|line| line.strip_prefix(name))?;
        let kilobytes: u64 = line.split_whitespace().next()?.parse().ok()?;
        Some(kilobytes * 1024)
    };
    Some((value("MemAvailable:")?, value("MemTotal:")?))
}

/// Keeps the screen on and the computer awake for as long as it exists.
pub struct Awake {
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl Awake {
    pub fn start() -> Result<Self, tokio::runtime::TryCurrentError> {
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        tokio::runtime::Handle::try_current()?.spawn(async move {
            if let Err(why) = hold(stopped).await {
                eprintln!("The computer can't be kept awake: {why}");
            }
        });
        Ok(Self { _stop: stop })
    }
}

async fn hold(stopped: tokio::sync::oneshot::Receiver<()>) -> zbus::Result<()> {
    let session = zbus::Connection::session().await?;
    let saver = zbus::Proxy::new(
        &session,
        "org.freedesktop.ScreenSaver",
        "/org/freedesktop/ScreenSaver",
        "org.freedesktop.ScreenSaver",
    )
    .await?;
    let cookie: u32 = saver
        .call("Inhibit", &("Bluecosm panel", "Stay awake is on"))
        .await?;
    // The other end closes when it is turned off
    let _ = stopped.await;
    saver.call("UnInhibit", &(cookie,)).await
}

/// Shows or hides COSMIC's on-screen keyboard. It may not run yet, and once it does it follows the
/// setting.
pub fn show_keyboard(shows: bool) -> io::Result<()> {
    if shows {
        // If one runs already, that shows up instead
        tokio::process::Command::new("cosmic-osk")
            .arg("show")
            .spawn()?;
    }
    SCREEN_KEYBOARD_ALWAYS.write(shows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_the_kernel_tells() {
        let words = "cpu  10 0 20 60 10 0 0 0 5 0\ncpu0 1 1 1 1\n";
        assert_eq!(processor(words), Some((70, 100)));
        let words = "MemTotal:  2000 kB\nMemFree: 100 kB\nMemAvailable:  500 kB\n";
        assert_eq!(memory(words), Some((500 * 1024, 2000 * 1024)));
    }
}
