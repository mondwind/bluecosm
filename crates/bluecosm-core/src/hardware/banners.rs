//! The banners of notifications: how long they stay, how many there are, where COSMIC shows them, and
//! one to try it with.

use std::collections::HashMap;

use futures::{Stream, StreamExt};
use zbus::{Connection, Variant};

use crate::config::{self, Setting};
use crate::desktop::panel::{self, Panel};

const COSMIC: &str = "com.system76.CosmicNotifications";
/// How many are on screen at once, and how many of them can be from one app
pub const MOST: Setting<u32> = Setting::new(COSMIC, "max_notifications", 3);
pub const MOST_PER_APP: Setting<u32> = Setting::new(COSMIC, "max_per_app", 2);
/// How long each kind stays at most, in milliseconds. None is as long as the app wants.
pub const LOW: Setting<Option<u32>> = Setting::new(COSMIC, "max_timeout_low", Some(3000));
pub const NORMAL: Setting<Option<u32>> = Setting::new(COSMIC, "max_timeout_normal", Some(5000));
pub const URGENT: Setting<Option<u32>> = Setting::new(COSMIC, "max_timeout_urgent", None);

/// The times to choose from, in seconds. After the last one there is no limit.
const TIMES: [u32; 11] = [1, 2, 3, 4, 5, 8, 10, 15, 20, 30, 60];
pub const NO_LIMIT: u32 = TIMES.len() as u32;

/// The place of a time on its line
pub fn time_place(time: Option<u32>) -> u32 {
    let Some(time) = time else {
        return NO_LIMIT;
    };
    let far = |seconds: u32| (seconds * 1000).abs_diff(time);
    (0..NO_LIMIT)
        .min_by_key(|place| far(TIMES[*place as usize]))
        .unwrap_or(NO_LIMIT)
}

/// The time at a place on the line
pub fn time_at(place: u32) -> Option<u32> {
    Some(TIMES.get(place as usize)? * 1000)
}

/// "5 s"
pub fn time_name(place: u32) -> String {
    TIMES
        .get(place as usize)
        .map_or_else(|| "No limit".to_owned(), |seconds| format!("{seconds} s"))
}

/// An edge of the screen. The names are those in COSMIC's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

/// A place on the screen: 0 is left or top, and 2 is right or bottom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    pub across: u8,
    pub down: u8,
    /// Whether they are there because the panel's bell is
    pub by_bell: bool,
}

impl Place {
    /// COSMIC shows them next to the bell, wherever that is.
    pub fn read() -> Self {
        const BELL: &str = "com.system76.CosmicAppletNotifications";
        let panels = [
            "com.system76.CosmicPanel.Panel",
            "com.system76.CosmicPanel.Dock",
        ];
        let place = panels.into_iter().find_map(|panel| {
            let has_bell = |applets: &Vec<String>| applets.iter().any(|applet| applet == BELL);
            let edge = config::read(panel, "anchor")?;
            let wings: Option<(Vec<String>, Vec<String>)> =
                config::read(panel, "plugins_wings").flatten();
            let middle: Option<Vec<String>> = config::read(panel, "plugins_center").flatten();
            let along = match wings {
                Some((start, _)) if has_bell(&start) => 0,
                Some((_, end)) if has_bell(&end) => 2,
                _ if middle.as_ref().is_some_and(has_bell) => 1,
                _ => return None,
            };
            Some(Self::on(edge, along))
        });
        place.unwrap_or(Self {
            across: 1,
            down: 0,
            by_bell: false,
        })
    }

    fn on(edge: Edge, along: u8) -> Self {
        let (across, down) = match edge {
            Edge::Left => (0, along),
            Edge::Right => (2, along),
            Edge::Top => (along, 0),
            Edge::Bottom => (along, 2),
        };
        Self {
            across,
            down,
            by_bell: true,
        }
    }

    /// The clock of Bluecosm's panel
    pub fn of_clock() -> Self {
        let edge = match Panel::read().edge {
            panel::Edge::Top => Edge::Top,
            panel::Edge::Bottom => Edge::Bottom,
        };
        Self {
            by_bell: false,
            ..Self::on(edge, 1)
        }
    }

    /// "at the top right"
    pub fn words(self) -> &'static str {
        match (self.across, self.down) {
            (0, 0) => "at the top left",
            (1, 0) => "at the top",
            (_, 0) => "at the top right",
            (0, 1) => "on the left",
            (1, 1) => "in the middle",
            (_, 1) => "on the right",
            (0, _) => "at the bottom left",
            (1, _) => "at the bottom",
            _ => "at the bottom right",
        }
    }
}

#[zbus::proxy(
    interface = "org.freedesktop.Notifications",
    default_service = "org.freedesktop.Notifications",
    default_path = "/org/freedesktop/Notifications"
)]
trait Notifications {
    #[allow(clippy::too_many_arguments)]
    fn notify(
        &self,
        app: &str,
        replaces: u32,
        icon: &str,
        title: &str,
        words: &str,
        actions: &[&str],
        hints: HashMap<&str, Variant<'_>>,
        timeout: i32,
    ) -> zbus::Result<u32>;

    fn close_notification(&self, id: u32) -> zbus::Result<()>;

    #[zbus(signal)]
    fn notification_closed(&self, id: u32, reason: u32) -> zbus::Result<()>;
}

/// Shows a real banner that stays as long as a normal one can, and returns its number.
pub async fn send_test() -> zbus::Result<u32> {
    let bus = Connection::session().await?;
    let hints = HashMap::from([("urgency", Variant::from(1_u8))]);
    // 0 is as long as nobody closes it
    let time = NORMAL.read().unwrap_or(0);
    let time = i32::try_from(time).unwrap_or(i32::MAX);
    let notifications = NotificationsProxy::new(&bus).await?;
    let (title, words) = ("Test notification", "This is what a banner looks like.");
    notifications
        .notify(
            "Settings",
            0,
            "preferences-system",
            title,
            words,
            &[],
            hints,
            time,
        )
        .await
}

pub async fn close(ids: Vec<u32>) {
    let close = async {
        let bus = Connection::session().await?;
        let notifications = NotificationsProxy::new(&bus).await?;
        for id in ids {
            // It may be gone already
            let _ = notifications.close_notification(id).await;
        }
        zbus::Result::Ok(())
    };
    if let Err(why) = close.await {
        eprintln!("The notifications didn't close: {why}");
    }
}

/// The numbers of banners that go away
pub fn closed() -> impl Stream<Item = u32> {
    let signals = async {
        let bus = Connection::session().await?;
        let notifications = NotificationsProxy::new(&bus).await?;
        notifications.receive_notification_closed().await
    };
    let ids = async {
        match signals.await {
            Ok(signals) => signals
                .filter_map(async |signal| signal.args().ok().map(|args| args.id))
                .left_stream(),
            Err(why) => {
                eprintln!("Nobody says when a banner goes away: {why}");
                futures::stream::pending().right_stream()
            }
        }
    };
    futures::stream::once(ids).flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_time_has_its_place() {
        for place in 0..=NO_LIMIT {
            assert_eq!(time_place(time_at(place)), place);
        }
        assert_eq!(time_name(time_place(Some(5000))), "5 s");
        assert_eq!(time_name(time_place(Some(11_000))), "10 s");
        assert_eq!(time_name(time_place(None)), "No limit");
    }

    #[test]
    fn banners_are_next_to_the_bell() {
        assert_eq!(Place::on(Edge::Top, 2).words(), "at the top right");
        assert_eq!(Place::on(Edge::Bottom, 1).words(), "at the bottom");
        assert_eq!(Place::on(Edge::Left, 0).words(), "at the top left");
        let edge: Edge = ron::from_str("Bottom").unwrap();
        assert_eq!(edge, Edge::Bottom);
    }
}
