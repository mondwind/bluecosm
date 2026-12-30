//! The connections to D-Bus that everything in a program shares, and how to be told when something
//! changes there instead of asking again and again.

use std::{collections::HashSet, time::Duration};

use futures::{
    Stream, StreamExt,
    stream::{self, BoxStream},
};
use tokio::{
    sync::OnceCell,
    time::{Instant, sleep_until},
};
use zbus::{Connection, MatchRule, MessageStream, message::Type};

/// Things rarely change alone, so what changes within this time counts as one change.
const TOGETHER: Duration = Duration::from_millis(150);
/// Between two times that changes are told
const PAUSE: Duration = Duration::from_secs(1);

pub async fn system() -> zbus::Result<Connection> {
    static BUS: OnceCell<Connection> = OnceCell::const_new();
    BUS.get_or_try_init(Connection::system).await.cloned()
}

pub async fn session() -> zbus::Result<Connection> {
    static BUS: OnceCell<Connection> = OnceCell::const_new();
    BUS.get_or_try_init(Connection::session).await.cloned()
}

/// Signals to hear, with the program that they come from
#[derive(Debug, Clone, Copy)]
pub enum Signals {
    /// About one object
    About(&'static str, &'static str),
    /// About an object and all that is below it
    Below(&'static str, &'static str),
}

/// Something for each time that any of these arrives, or that one of the programs starts or stops.
/// Others don't wake this program up.
pub async fn changes(
    bus: &Connection,
    signals: &[Signals],
) -> zbus::Result<impl Stream<Item = ()> + use<>> {
    const BUS: &str = "org.freedesktop.DBus";
    let mut heard: Vec<BoxStream<'static, ()>> = Vec::new();
    let mut programs = HashSet::new();
    for signals in signals {
        let rule = MatchRule::builder().msg_type(Type::Signal);
        let (program, rule) = match *signals {
            Signals::About(program, object) => (program, rule.path(object)),
            Signals::Below(program, object) => (program, rule.path_namespace(object)),
        };
        programs.insert(program);
        let rule = rule.sender(program).build()?;
        let stream = MessageStream::for_match_rule(rule, bus, None).await?;
        let news = stream.filter_map(async move |message| {
            let message = message.ok()?;
            is_change(program, message.header().interface()?).then_some(())
        });
        heard.push(news.boxed());
    }
    for program in programs {
        let rule = MatchRule::builder().msg_type(Type::Signal).sender(BUS);
        let rule = rule.interface(BUS).member("NameOwnerChanged");
        let rule = rule.arg(0, program).build()?;
        let stream = MessageStream::for_match_rule(rule, bus, None).await?;
        heard.push(stream.map(|_| ()).boxed());
    }
    Ok(together(stream::select_all(heard)))
}

/// Whether a signal of this kind tells about a change. Others may come because somebody asked, and
/// asking again because of them would never end.
fn is_change(program: &str, kind: &str) -> bool {
    kind == "org.freedesktop.DBus.Properties"
        || kind == "org.freedesktop.DBus.ObjectManager"
        || kind.starts_with(program)
}

/// Several changes in a row as one, once they have settled a little. The first one is told right
/// away, but then there is a pause, however much goes on.
pub fn together(changes: impl Stream<Item = ()>) -> impl Stream<Item = ()> {
    let start = (Box::pin(changes), None);
    stream::unfold(start, |(mut changes, last)| async move {
        changes.next().await?;
        let soon = Instant::now() + TOGETHER;
        let end = last.map_or(soon, |last: Instant| soon.max(last + PAUSE));
        let pause = sleep_until(end);
        tokio::pin!(pause);
        loop {
            tokio::select! {
                () = &mut pause => break,
                change = changes.next() => if change.is_none() {
                    break;
                },
            }
        }
        Some(((), (changes, Some(Instant::now()))))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changes_count() {
        let is_change = |kind| is_change("org.freedesktop.UPower", kind);
        assert!(is_change("org.freedesktop.DBus.Properties"));
        assert!(is_change("org.freedesktop.UPower.KbdBacklight"));
        assert!(!is_change("org.freedesktop.DBus.Mock"));
    }

    #[tokio::test]
    async fn many_changes_at_once_are_one() {
        let (sender, receiver) = futures::channel::mpsc::unbounded();
        let mut changes = Box::pin(together(receiver));
        for _ in 0..20 {
            sender.unbounded_send(()).unwrap();
        }
        assert_eq!(changes.next().await, Some(()));
        let first = Instant::now();
        sender.unbounded_send(()).unwrap();
        assert_eq!(changes.next().await, Some(()));
        assert!(first.elapsed() > PAUSE / 2, "not all the time");
        drop(sender);
        assert_eq!(changes.next().await, None);
    }
}
