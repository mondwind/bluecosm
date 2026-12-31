//! The notifications that arrived, for the list in the panel.
//!
//! COSMIC hands them only to the panel that its session starts. So this listens on the bus, where
//! apps send them, and works next to COSMIC's own panel too.

use std::{
    collections::{HashMap, VecDeque},
    time::{Duration, SystemTime},
};

use futures::{Stream, StreamExt, channel::mpsc, stream};
use iced::widget::image;
use zbus::{
    Connection, MatchRule, Message, MessageStream, Variant, fdo::MonitoringProxy, message::Type,
};

use crate::apps::{self, Picture};
use bluecosm_core::desktop::files::path_of;

const SERVICE: &str = "org.freedesktop.Notifications";
/// COSMIC keeps this many too
const MOST: usize = 200;
/// Notifications that nobody has given a number yet
const WAITING: usize = 50;
/// More than this is never shown
const WORDS: usize = 400;

#[derive(Debug, Clone)]
pub struct Note {
    /// What the notification service calls it
    pub id: u32,
    pub app: String,
    /// The name of the app's desktop file, if it says so
    pub desktop: Option<String>,
    pub title: String,
    pub words: String,
    pub picture: Option<Picture>,
    pub time: SystemTime,
    /// What its app can do about it: what to say to the app, and what to call that
    pub actions: Vec<(String, String)>,
    pub rank: Rank,
    /// How long its app wants it to show, in milliseconds. 0 is until somebody has seen it, and less is
    /// no wish.
    pub shows: i32,
    /// It isn't meant to be kept once it has shown
    pub is_brief: bool,
    /// It stays when one of its actions is chosen
    pub stays: bool,
}

/// How much it matters
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rank {
    Low,
    #[default]
    Normal,
    Urgent,
}

#[derive(Debug, Clone)]
pub enum Update {
    Arrived(Box<Note>),
    /// It was dismissed, or its app took it back. One whose banner only ran out stays.
    Gone(u32),
}

/// What an app says to send a notification. The number is of the one it takes the place of.
pub(crate) type Sent<'a> = (
    &'a str,
    u32,
    &'a str,
    &'a str,
    &'a str,
    Vec<&'a str>,
    HashMap<&'a str, Variant<'a>>,
    i32,
);

/// Notifications as they come and go, from now on
pub fn follow() -> impl Stream<Item = Update> {
    let (sender, receiver) = mpsc::unbounded();
    let work = stream::once(async move {
        if let Err(why) = listen(sender).await {
            eprintln!("The list of notifications stays empty: {why}");
        }
    });
    // The work itself has nothing to tell
    stream::select(receiver, work.filter_map(async |()| None))
}

async fn listen(sender: mpsc::UnboundedSender<Update>) -> zbus::Result<()> {
    let bus = Connection::session().await?;
    let rules = [
        MatchRule::builder()
            .msg_type(Type::MethodCall)
            .interface(SERVICE)
            .member("Notify")
            .build()?,
        // The answers have the numbers
        MatchRule::builder()
            .msg_type(Type::MethodReturn)
            .sender(SERVICE)
            .build()?,
        MatchRule::builder()
            .msg_type(Type::Signal)
            .interface(SERVICE)
            .member("NotificationClosed")
            .build()?,
    ];
    let monitor = MonitoringProxy::new(&bus).await?;
    monitor.become_monitor(&rules, 0).await?;
    let mut messages = MessageStream::from(bus);
    // By who asked, and the number of that question
    let mut waiting: VecDeque<((String, u32), Note)> = VecDeque::new();
    while let Some(message) = messages.next().await {
        let message = message?;
        let update = match message.message_type() {
            Type::MethodCall => {
                let asked = asked(&message);
                let read = tokio::task::spawn_blocking(move || read(&message)).await;
                if let Some((asked, note)) = asked.zip(read.ok().flatten()) {
                    waiting.push_back((asked, note));
                    if waiting.len() > WAITING {
                        waiting.pop_front();
                    }
                }
                None
            }
            Type::MethodReturn => numbered(&message, &mut waiting)
                .map(Box::new)
                .map(Update::Arrived),
            Type::Signal => {
                let closed = message.body().deserialize::<(u32, u32)>();
                closed.ok().map(|(id, _)| Update::Gone(id))
            }
            Type::Error => None,
        };
        if let Some(update) = update
            && sender.unbounded_send(update).is_err()
        {
            break;
        }
    }
    Ok(())
}

fn asked(message: &Message) -> Option<(String, u32)> {
    let header = message.header();
    let number = header.primary().serial_num().get();
    Some((header.sender()?.to_string(), number))
}

/// The notification that this is the answer to, with its number
fn numbered(message: &Message, waiting: &mut VecDeque<((String, u32), Note)>) -> Option<Note> {
    let header = message.header();
    let asked = (
        header.destination()?.to_string(),
        header.reply_serial()?.get(),
    );
    let index = waiting.iter().position(|(known, _)| *known == asked)?;
    let (_, note) = waiting.remove(index)?;
    let id = message.body().deserialize().ok()?;
    Some(Note { id, ..note })
}

/// None if it isn't meant to be kept
fn read(message: &Message) -> Option<Note> {
    if message.header().member()?.as_str() != "Notify" {
        return None;
    }
    Some(note(&message.body().deserialize().ok()?)).filter(|note| !note.is_brief)
}

/// Owned representation extracted from a D-Bus `Notify` call without disk I/O.
pub(crate) struct RawNote {
    app: String,
    icon: String,
    title: String,
    words: String,
    actions: Vec<(String, String)>,
    shows: i32,
    desktop: Option<String>,
    image_path: Option<String>,
    drawn_pixels: Option<Picture>,
    rank: Rank,
    is_brief: bool,
    stays: bool,
}

/// Extracts owned fields from `sent` without touching the filesystem.
pub(crate) fn extract_raw(sent: &Sent<'_>) -> RawNote {
    let (app, _, icon, title, words, actions, hints, shows) = sent;
    let is = |name| matches!(hints.get(name), Some(Variant::Bool(true)));
    let said = |name| match hints.get(name) {
        Some(Variant::Str(words)) if !words.is_empty() => Some(words.as_str()),
        _ => None,
    };
    let desktop = said("desktop-entry").map(|name| name.trim_end_matches(".desktop").to_owned());
    let image_path = said("image-path")
        .or_else(|| said("image_path"))
        .map(str::to_owned);
    let drawn_pixels = ["image-data", "image_data", "icon_data"]
        .iter()
        .find_map(|name| pixels(hints.get(name)?));
    let (pairs, _) = actions.as_chunks();
    let actions = pairs
        .iter()
        .map(|[id, name]| ((*id).to_owned(), (*name).to_owned()))
        .collect();
    RawNote {
        app: (*app).to_owned(),
        icon: (*icon).to_owned(),
        title: (*title).to_owned(),
        words: (*words).to_owned(),
        actions,
        shows: *shows,
        desktop,
        image_path,
        drawn_pixels,
        rank: match hints.get("urgency") {
            Some(Variant::U8(0)) => Rank::Low,
            Some(Variant::U8(2)) => Rank::Urgent,
            _ => Rank::Normal,
        },
        is_brief: is("transient"),
        stays: is("resident"),
    }
}

/// Finishes building a [`Note`] (icon lookup + markup stripping). Safe to run inside `spawn_blocking`.
pub(crate) fn finish_note(raw: RawNote) -> Note {
    let picture = raw
        .drawn_pixels
        .or_else(|| raw.image_path.as_deref().and_then(named))
        .or_else(|| named(&raw.icon))
        .or_else(|| apps::icon(std::slice::from_ref(raw.desktop.as_ref()?)));
    let actions = raw
        .actions
        .into_iter()
        .map(|(id, name)| (id, plain(&name)))
        .collect();
    Note {
        id: 0,
        app: raw.app,
        desktop: raw.desktop,
        title: plain(raw.title.lines().next().unwrap_or_default()),
        words: plain(&raw.words),
        picture,
        time: SystemTime::now(),
        actions,
        rank: raw.rank,
        shows: raw.shows,
        is_brief: raw.is_brief,
        stays: raw.stays,
    }
}

/// What an app sent, without a number yet. It may take a moment, since it looks for the picture.
pub(crate) fn note(sent: &Sent<'_>) -> Note {
    finish_note(extract_raw(sent))
}

/// An icon by its name, or by where its file is
fn named(icon: &str) -> Option<Picture> {
    if icon.is_empty() {
        return None;
    }
    if icon.starts_with("file://") {
        return apps::open(&path_of(icon)?);
    }
    apps::named(icon)
}

/// A picture that an app has drawn itself
fn pixels(drawn: &Variant<'_>) -> Option<Picture> {
    let Variant::Structure(drawn) = drawn else {
        return None;
    };
    let [
        Variant::I32(width),
        Variant::I32(height),
        Variant::I32(stride),
        Variant::Bool(_),
        Variant::I32(8),
        Variant::I32(channels),
        Variant::Array(bytes),
    ] = drawn.fields()
    else {
        return None;
    };
    let bytes: Vec<u8> = bytes
        .iter()
        .map(|byte| match byte {
            Variant::U8(byte) => *byte,
            _ => 0,
        })
        .collect();
    let size = |number: &i32| usize::try_from(*number).ok().filter(|number| *number > 0);
    let (across, down) = (size(width)?, size(height)?);
    let bytes = to_rgba(&bytes, across, down, size(stride)?, size(channels)?)?;
    let handle = image::Handle::from_rgba(across as u32, down as u32, bytes);
    Some(Picture::Image(handle))
}

/// Lines may have room at their end, and opacity is only there with four channels.
fn to_rgba(
    bytes: &[u8],
    width: usize,
    height: usize,
    stride: usize,
    channels: usize,
) -> Option<Vec<u8>> {
    let line = width.checked_mul(channels)?;
    if !(3..=4).contains(&channels) || stride < line {
        return None;
    }
    // The last line may lack the room at its end
    if bytes.len() < stride.checked_mul(height - 1)?.checked_add(line)? {
        return None;
    }
    let lines = bytes.chunks(stride).take(height);
    let pixels = lines.flat_map(|bytes| bytes[..line].chunks_exact(channels));
    let rgba = pixels.flat_map(|pixel| {
        let opacity = pixel.get(3).copied().unwrap_or(u8::MAX);
        [pixel[0], pixel[1], pixel[2], opacity]
    });
    Some(rgba.collect())
}

/// Words without the few tags they can have, on one line
fn plain(words: &str) -> String {
    let mut plain = String::new();
    let mut rest = words;
    while let Some(next) = rest.chars().next() {
        let after = &rest[next.len_utf8()..];
        let is_tag = next == '<' && after.starts_with(|it: char| it.is_alphabetic() || it == '/');
        if is_tag && let Some(end) = after.find('>') {
            // Lines may be all that keeps words apart
            if after.starts_with("br") {
                plain.push(' ');
            }
            rest = &after[end + 1..];
            continue;
        }
        let known = [
            ("&amp;", '&'),
            ("&lt;", '<'),
            ("&gt;", '>'),
            ("&quot;", '"'),
            ("&apos;", '\''),
            ("&#39;", '\''),
        ];
        if let Some((name, letter)) = known.iter().find(|(name, _)| rest.starts_with(name)) {
            plain.push(*letter);
            rest = &rest[name.len()..];
            continue;
        }
        plain.push(next);
        rest = after;
    }
    let words: Vec<_> = plain.split_whitespace().collect();
    words.join(" ").chars().take(WORDS).collect()
}

/// The notifications in the list, and those that were cleared but can still come back
#[derive(Debug, Default)]
pub struct Inbox {
    /// The newest is first
    notes: Vec<Note>,
    cleared: Vec<Note>,
}

impl Inbox {
    pub fn update(&mut self, update: Update) {
        let gone = match &update {
            Update::Arrived(note) => note.id,
            Update::Gone(id) => *id,
        };
        self.notes.retain(|note| note.id != gone);
        self.cleared.retain(|note| note.id != gone);
        if let Update::Arrived(note) = update {
            self.notes.insert(0, *note);
            self.notes.truncate(MOST);
        }
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// How many can come back
    pub fn cleared(&self) -> usize {
        self.cleared.len()
    }

    /// The notifications of each app. The app with the newest is first.
    pub fn by_app(&self) -> Vec<(&str, Vec<&Note>)> {
        let mut apps: Vec<(&str, Vec<&Note>)> = Vec::new();
        for note in &self.notes {
            match apps.iter_mut().find(|(app, _)| *app == note.app) {
                Some((_, notes)) => notes.push(note),
                None => apps.push((&note.app, vec![note])),
            }
        }
        apps
    }

    /// Takes one out for good.
    pub fn take(&mut self, id: u32) -> Option<Note> {
        let index = self.notes.iter().position(|note| note.id == id)?;
        Some(self.notes.remove(index))
    }

    pub fn clear(&mut self, is_meant: impl Fn(&Note) -> bool) {
        self.cleared
            .extend(self.notes.extract_if(.., |it| is_meant(it)));
    }

    pub fn undo(&mut self) {
        self.notes.append(&mut self.cleared);
        self.notes.sort_by_key(|note| std::cmp::Reverse(note.time));
    }

    /// The numbers of those that were cleared, which don't come back any more
    pub fn forget(&mut self) -> Vec<u32> {
        self.cleared.drain(..).map(|note| note.id).collect()
    }
}

/// "2 min"
pub fn age(time: SystemTime) -> String {
    let age = time.elapsed().unwrap_or(Duration::ZERO).as_secs() / 60;
    match age {
        0 => crate::fl!("common-age-now"),
        1..60 => crate::fl!("common-age-min", minutes = age),
        60..1440 => {
            let hours = age / 60;
            crate::fl!("common-age-hours", hours = hours)
        }
        _ => {
            let days = age / 1440;
            crate::fl!("common-age-days", days = days)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: u32, app: &str) -> Note {
        Note {
            id,
            app: app.to_owned(),
            desktop: None,
            title: String::new(),
            words: String::new(),
            picture: None,
            time: SystemTime::UNIX_EPOCH + Duration::from_secs(id.into()),
            actions: Vec::new(),
            rank: Rank::Normal,
            shows: -1,
            is_brief: false,
            stays: false,
        }
    }

    fn inbox() -> Inbox {
        let mut inbox = Inbox::default();
        for (id, app) in [(1, "Mail"), (2, "Files"), (3, "Mail")] {
            inbox.update(Update::Arrived(Box::new(note(id, app))));
        }
        inbox
    }

    fn ids(inbox: &Inbox) -> Vec<u32> {
        inbox.notes.iter().map(|note| note.id).collect()
    }

    #[test]
    fn words_lose_their_tags() {
        assert_eq!(
            plain("<b>Bold</b> &amp; <a href=\"x\">a link</a>"),
            "Bold & a link"
        );
        assert_eq!(plain("One<br/>two\n three"), "One two three");
        assert_eq!(plain("1 < 2, I <3 you, <b"), "1 < 2, I <3 you, <b");
        assert_eq!(plain("&amp;lt;"), "&lt;");
    }

    #[test]
    fn apps_go_by_their_newest() {
        let inbox = inbox();
        let apps = inbox.by_app();
        let apps: Vec<_> = apps
            .iter()
            .map(|(app, notes)| (*app, notes.len()))
            .collect();
        assert_eq!(apps, [("Mail", 2), ("Files", 1)]);
    }

    #[test]
    fn a_new_one_takes_the_place_of_the_old() {
        let mut inbox = inbox();
        inbox.update(Update::Arrived(Box::new(note(1, "Mail"))));
        assert_eq!(ids(&inbox), [1, 3, 2]);
        inbox.update(Update::Gone(3));
        assert_eq!(ids(&inbox), [1, 2]);
    }

    #[test]
    fn cleared_ones_can_come_back() {
        let mut inbox = inbox();
        inbox.clear(|note| note.app == "Mail");
        assert_eq!((ids(&inbox), inbox.cleared()), (vec![2], 2));
        // Its app takes it back in the meantime
        inbox.update(Update::Gone(1));
        inbox.undo();
        assert_eq!(ids(&inbox), [3, 2]);
        inbox.clear(|_| true);
        assert_eq!(inbox.forget(), [3, 2]);
        assert!(inbox.is_empty() && inbox.cleared() == 0);
    }

    #[test]
    fn pictures_get_opacity_and_lose_room() {
        let bytes = [1, 2, 3, 0, 4, 5, 6];
        assert_eq!(
            to_rgba(&bytes, 1, 2, 4, 3),
            Some(vec![1, 2, 3, 255, 4, 5, 6, 255])
        );
        assert_eq!(to_rgba(&bytes, 1, 3, 4, 3), None);
        assert_eq!(to_rgba(&bytes, 2, 1, 4, 3), None);
    }
}
