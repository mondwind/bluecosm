//! The song that plays, whichever program plays it. Programs tell about it over MPRIS.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use futures::{Stream, StreamExt, channel::mpsc, stream};
use iced::widget::image;
use zbus::{Connection, MatchRule, MessageStream, ObjectPath, OwnedVariant, Proxy, message::Type};

use crate::pictures;
use bluecosm_core::bus;
use bluecosm_core::desktop::files::path_of;

const PREFIX: &str = "org.mpris.MediaPlayer2.";
const PATH: &str = "/org/mpris/MediaPlayer2";
const PLAYER: &str = "org.mpris.MediaPlayer2.Player";
/// How large covers are kept, in pixels
const COVER: u32 = 256;

#[derive(Debug, Clone, PartialEq)]
pub struct Song {
    /// The program's name on the bus
    pub player: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<image::Handle>,
    pub is_playing: bool,
    pub length: Option<Duration>,
    /// Where it was, and when
    pub place: Duration,
    pub at: Instant,
    /// What the player calls it, to go to a place in it. None if it can't.
    pub track: Option<String>,
    pub has_next: bool,
    pub has_previous: bool,
}

impl Song {
    pub fn place(&self, now: Instant) -> Duration {
        let passed = if self.is_playing {
            now.saturating_duration_since(self.at)
        } else {
            Duration::ZERO
        };
        let place = self.place + passed;
        self.length.map_or(place, |length| place.min(length))
    }

    /// Shows a change before the player has made it.
    pub fn expect(&mut self, wish: &Wish, now: Instant) {
        self.place = self.place(now);
        self.at = now;
        match wish {
            Wish::PlayOrPause => self.is_playing = !self.is_playing,
            Wish::Go(place) => self.place = *place,
            Wish::Next | Wish::Previous => {}
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    PlayOrPause,
    Next,
    Previous,
    /// To this place in the song
    Go(Duration),
}

pub async fn ask(song: Song, wish: Wish) -> zbus::Result<()> {
    let bus = bus::session().await?;
    let player = Proxy::new(&bus, song.player, PATH, PLAYER).await?;
    match wish {
        Wish::PlayOrPause => player.call("PlayPause", &()).await,
        Wish::Next => player.call("Next", &()).await,
        Wish::Previous => player.call("Previous", &()).await,
        Wish::Go(place) => {
            let Some(track) = song.track else {
                return Ok(());
            };
            let track = ObjectPath::try_from(track)?;
            let place = i64::try_from(place.as_micros()).unwrap_or(i64::MAX);
            player.call("SetPosition", &(track, place)).await
        }
    }
}

/// The song that plays, or the one that was paused last, whenever something about it changes
pub fn follow() -> impl Stream<Item = Option<Song>> {
    let (sender, receiver) = mpsc::unbounded();
    let work = stream::once(async move {
        if let Err(why) = listen(sender).await {
            eprintln!("Songs can't be followed: {why}");
        }
    });
    // The work itself has nothing to tell
    stream::select(receiver, work.filter_map(async |()| None))
}

async fn listen(sender: mpsc::UnboundedSender<Option<Song>>) -> zbus::Result<()> {
    let bus = bus::session().await?;
    let signal = || MatchRule::builder().msg_type(Type::Signal);
    let about = signal().path(PATH).build()?;
    let programs = signal()
        .sender("org.freedesktop.DBus")
        .member("NameOwnerChanged")
        .arg0ns("org.mpris.MediaPlayer2")
        .build()?;
    let about = MessageStream::for_match_rule(about, &bus, None).await?;
    let programs = MessageStream::for_match_rule(programs, &bus, None).await?;
    let changes = stream::select(about, programs).map(|_| ());
    let mut changes = std::pin::pin!(bus::together(changes));
    let mut last: Option<Song> = None;
    let mut covers = Covers::default();
    loop {
        let songs = songs(&bus, &mut covers).await?;
        let song = choose(songs, last.as_ref());
        let is_news = match (&song, &last) {
            (Some(song), Some(last)) => !is_same(song, last),
            (None, None) => false,
            _ => true,
        };
        if is_news && sender.unbounded_send(song.clone()).is_err() {
            return Ok(());
        }
        last = song;
        if changes.next().await.is_none() {
            return Ok(());
        }
    }
}

/// Whether somebody would see and hear the same
fn is_same(one: &Song, other: &Song) -> bool {
    /// Players round
    const NEAR: Duration = Duration::from_millis(700);
    let moved = Song {
        place: other.place,
        at: other.at,
        ..one.clone()
    };
    moved == *other && one.place(one.at).abs_diff(other.place(one.at)) < NEAR
}

/// What plays comes first, then what was there before.
fn choose(songs: Vec<Song>, last: Option<&Song>) -> Option<Song> {
    let rank = |song: &Song| {
        let was_there = last.is_some_and(|last| last.player == song.player);
        (song.is_playing, was_there)
    };
    songs.into_iter().max_by_key(rank)
}

async fn songs(bus: &Connection, covers: &mut Covers) -> zbus::Result<Vec<Song>> {
    const BUS: &str = "org.freedesktop.DBus";
    let service = Proxy::new(bus, BUS, "/org/freedesktop/DBus", BUS).await?;
    let names: Vec<String> = service.call("ListNames", &()).await?;
    let mut songs = Vec::new();
    for name in names.into_iter().filter(|name| name.starts_with(PREFIX)) {
        // One that has just closed isn't worth a word
        songs.extend(song(bus, name, covers).await.ok().flatten());
    }
    Ok(songs)
}

type Properties = HashMap<String, OwnedVariant>;

async fn song(bus: &Connection, player: String, covers: &mut Covers) -> zbus::Result<Option<Song>> {
    const ALL: &str = "org.freedesktop.DBus.Properties";
    let at = Instant::now();
    let properties = Proxy::new(bus, player.clone(), PATH, ALL).await?;
    let about: Properties = properties.call("GetAll", &PLAYER).await?;
    let Some(mut song) = read(player, &about, at) else {
        return Ok(None);
    };
    let about = metadata(&about);
    if let Some(address) = about.get("mpris:artUrl").and_then(words) {
        song.cover = covers.find(address).await;
    }
    Ok(Some(song))
}

fn metadata(about: &Properties) -> Properties {
    let about = about.get("Metadata").cloned();
    about
        .and_then(|about| about.try_into().ok())
        .unwrap_or_default()
}

fn words(value: &OwnedVariant) -> Option<&str> {
    value.try_into().ok()
}

/// None if there is no song
fn read(player: String, properties: &Properties, at: Instant) -> Option<Song> {
    let is = |name: &str| -> bool {
        let value = properties.get(name);
        value.is_some_and(|value| value.try_into().unwrap_or(false))
    };
    let status = properties.get("PlaybackStatus").and_then(words)?;
    if status == "Stopped" {
        return None;
    }
    let about = metadata(properties);
    let title = about.get("xesam:title").and_then(words).unwrap_or_default();
    let title = if title.is_empty() {
        // Such as "firefox.instance_1_23"
        let name = player.trim_start_matches(PREFIX);
        name.split('.').next().unwrap_or(name)
    } else {
        title
    };
    let artists = about.get("xesam:artist").cloned();
    let artists: Vec<String> = artists
        .and_then(|artists| artists.try_into().ok())
        .unwrap_or_default();
    let track = about.get("mpris:trackid");
    let track = track.and_then(|track| {
        let path = <&ObjectPath<'_>>::try_from(track).ok();
        path.map(|path| path.to_string())
            .or_else(|| words(track).map(ToOwned::to_owned))
    });
    let length = about.get("mpris:length").and_then(micros);
    Some(Song {
        title: title.to_owned(),
        artist: artists.join(", "),
        cover: None,
        is_playing: status == "Playing",
        length: length.filter(|length| !length.is_zero()),
        place: properties
            .get("Position")
            .and_then(micros)
            .unwrap_or_default(),
        at,
        track: track.filter(|_| is("CanSeek")),
        has_next: is("CanGoNext"),
        has_previous: is("CanGoPrevious"),
        player,
    })
}

/// Some players use another kind of number than they should
fn micros(value: &OwnedVariant) -> Option<Duration> {
    let signed: Option<i64> = value.try_into().ok();
    let micros = signed
        .and_then(|micros| u64::try_from(micros).ok())
        .or_else(|| value.try_into().ok())?;
    Some(Duration::from_micros(micros))
}

/// The last cover, so that it isn't read again for every change
#[derive(Default)]
struct Covers {
    last: Option<(String, Option<image::Handle>)>,
}

impl Covers {
    /// Only covers that are files. One on the internet isn't fetched.
    async fn find(&mut self, address: &str) -> Option<image::Handle> {
        if let Some((_, cover)) = self.last.as_ref().filter(|(last, _)| last == address) {
            return cover.clone();
        }
        let cover = match path_of(address) {
            Some(path) => {
                let read = tokio::task::spawn_blocking(move || {
                    let cover = pictures::square(&path, COVER).ok()?;
                    Some(pictures::handle(
                        ::image::DynamicImage::from(cover).into_rgba8(),
                    ))
                });
                read.await.ok().flatten()
            }
            None => None,
        };
        self.last = Some((address.to_owned(), cover.clone()));
        cover
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(player: &str, is_playing: bool) -> Song {
        Song {
            player: player.to_owned(),
            title: "Night Ferry".to_owned(),
            artist: "Halden".to_owned(),
            cover: None,
            is_playing,
            length: Some(Duration::from_secs(238)),
            place: Duration::from_secs(100),
            at: Instant::now(),
            track: None,
            has_next: true,
            has_previous: true,
        }
    }

    #[test]
    fn what_plays_comes_first() {
        let paused = song("one", false);
        let songs = vec![song("one", false), song("two", true)];
        assert_eq!(choose(songs, Some(&paused)).unwrap().player, "two");
        let songs = vec![song("one", false), song("two", false)];
        assert_eq!(choose(songs, Some(&paused)).unwrap().player, "one");
        assert_eq!(choose(Vec::new(), Some(&paused)), None);
    }

    #[test]
    fn a_song_that_only_goes_on_is_no_news() {
        let before = song("one", true);
        let mut later = before.clone();
        later.at += Duration::from_secs(10);
        later.place += Duration::from_secs(10);
        assert!(is_same(&later, &before));
        later.place += Duration::from_secs(30);
        assert!(!is_same(&later, &before), "somebody went to another place");
        assert_eq!(
            later.place(later.at + Duration::from_secs(900)),
            later.length.unwrap()
        );
    }
}
