//! What apps say about themselves to a dock: how much of something is done, and how many things are
//! new. They use a signal that Ubuntu's launcher started and that browsers, mail apps and stores send.

use std::collections::HashMap;

use futures::{Stream, StreamExt as _, stream};
use zbus::{MatchRule, Message, MessageStream, OwnedVariant, message::Type};

use crate::bus;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub count: Option<u32>,
    /// From 0 to 1
    pub progress: Option<f32>,
}

/// The id of an app with what it says about itself, whenever one does
pub fn follow() -> impl Stream<Item = (String, Entry)> {
    let start = async {
        let rule = MatchRule::builder()
            .msg_type(Type::Signal)
            .interface("com.canonical.Unity.LauncherEntry")
            .member("Update")
            .build()?;
        MessageStream::for_match_rule(rule, &bus::session().await?, None).await
    };
    stream::once(start).flat_map(|messages| match messages {
        Ok(messages) => messages
            .filter_map(async |message| read(&message.ok()?))
            .boxed(),
        Err(why) => {
            eprintln!("Apps can't tell the dock about themselves: {why}");
            stream::empty().boxed()
        }
    })
}

fn read(message: &Message) -> Option<(String, Entry)> {
    let body = message.body();
    let (app, says): (String, HashMap<String, OwnedVariant>) = body.deserialize().ok()?;
    let app = app.strip_prefix("application://")?;
    let app = app.strip_suffix(".desktop").unwrap_or(app).to_owned();
    let is = |name: &str| {
        says.get(name)
            .is_some_and(|it| bool::try_from(it).unwrap_or(false))
    };
    let count = says.get("count").and_then(|it| i64::try_from(it).ok());
    let progress = says.get("progress").and_then(|it| f64::try_from(it).ok());
    let entry = Entry {
        count: count
            .filter(|count| *count > 0 && is("count-visible"))
            .map(|count| u32::try_from(count).unwrap_or(u32::MAX)),
        progress: progress
            .filter(|_| is("progress-visible"))
            .map(|progress| progress.clamp(0.0, 1.0) as f32),
    };
    Some((app, entry))
}
