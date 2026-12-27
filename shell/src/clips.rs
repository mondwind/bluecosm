//! What was copied lately. It stays in memory only, and passwords from password managers are left out.

use std::{
    io::{Read, Write},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
};

use futures::{Stream, channel::mpsc};
use iced::widget::image;
use jiff::Timestamp;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::{self, ExtDataControlOfferV1},
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};

use crate::apps::Picture;

/// Password managers mark what they copy with this
const SECRET: &str = "x-kde-passwordManagerHint";
/// The names that plain words go by, the best first
const WORDS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "UTF8_STRING",
    "text/plain",
    "TEXT",
    "STRING",
];
const FILES: &str = "text/uri-list";
/// What else is worth keeping, so that it can be pasted as it was
const KINDS: [&str; 6] = [
    FILES,
    "x-special/gnome-copied-files",
    "text/html",
    "image/png",
    "image/jpeg",
    "image/webp",
];
/// How many there are at most, and how large one of them and all of them can be
const MOST: usize = 30;
const LARGEST: usize = 24 << 20;
const ALL: usize = 96 << 20;
/// As much of the words as a row can show
const SHOWN: usize = 200;
/// Pictures are shown no larger than this
const SMALL: u32 = 480;

/// Something that was copied
#[derive(Debug, Clone)]
pub struct Clip {
    /// Everything that it can be pasted as, under the names of the kinds
    forms: Vec<(String, Arc<[u8]>)>,
    /// What tells it from others
    pub words: String,
    pub picture: Option<Picture>,
    pub at: Timestamp,
}

impl Clip {
    /// None if it can't be shown
    fn of(forms: Vec<(String, Arc<[u8]>)>) -> Option<Self> {
        let form = |kind: &str| {
            let form = forms.iter().find(|(name, _)| name == kind)?;
            Some(&*form.1)
        };
        let words = form(WORDS[0]).map(String::from_utf8_lossy);
        let words = words.map(|words| short(&words)).unwrap_or_default();
        let files = form(FILES).map(|files| names(&String::from_utf8_lossy(files)));
        let words = files
            .filter(|files| !files.is_empty())
            .map_or(words, |files| short(&files));
        let picture = || {
            let mut pictures = forms.iter().filter(|(kind, _)| kind.starts_with("image/"));
            let (_, bytes) = pictures.next()?;
            let picture = ::image::load_from_memory(bytes).ok()?;
            let picture = picture.thumbnail(SMALL, SMALL).into_rgba8();
            let (width, height) = picture.dimensions();
            let handle = image::Handle::from_rgba(width, height, picture.into_raw());
            Some(Picture::Image(handle))
        };
        // Offices send a picture of words along
        let picture = if words.is_empty() { picture() } else { None };
        (!words.is_empty() || picture.is_some()).then_some(Self {
            forms,
            words,
            picture,
            at: Timestamp::now(),
        })
    }

    fn size(&self) -> usize {
        self.forms.iter().map(|(_, bytes)| bytes.len()).sum()
    }
}

/// Words on one line
fn short(words: &str) -> String {
    // Most of a long text need not be looked at
    let start: String = words.trim_start().chars().take(SHOWN * 4).collect();
    let words: Vec<_> = start.split_whitespace().collect();
    words.join(" ").chars().take(SHOWN).collect()
}

/// The names of the files in a list of addresses
fn names(files: &str) -> String {
    let files = files.lines().filter_map(|line| {
        let path = crate::files::path_of(line.trim_end())?;
        Some(path.file_name()?.to_string_lossy().into_owned())
    });
    files.collect::<Vec<_>>().join(", ")
}

#[derive(Debug, Clone)]
pub enum Update {
    Ready(Board),
    /// What a paste would give now. None if that is nothing, or a secret.
    Now(Option<Clip>),
}

/// Follows the clipboard, from what it has now.
pub fn follow() -> impl Stream<Item = Update> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || {
        if let Err(why) = listen(sender) {
            eprintln!("What is copied can't be kept: {why}");
        }
    });
    receiver
}

fn listen(sender: mpsc::UnboundedSender<Update>) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events): (_, EventQueue<Listener>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let seat: WlSeat = globals.bind(&queue, 1..=1, ())?;
    let manager: ExtDataControlManagerV1 = globals.bind(&queue, 1..=1, ())?;
    let device = manager.get_data_device(&seat, &queue, ());
    let board = Board {
        connection: connection.clone(),
        manager,
        device,
        queue,
    };
    let _ = sender.unbounded_send(Update::Ready(board));
    let mut listener = Listener {
        connection,
        sender,
        offer: None,
        turn: Arc::default(),
    };
    while !listener.sender.is_closed() {
        events.blocking_dispatch(&mut listener)?;
    }
    Ok(())
}

/// Puts things in the clipboard. It can be copied freely.
#[derive(Debug, Clone)]
pub struct Board {
    connection: Connection,
    manager: ExtDataControlManagerV1,
    device: ExtDataControlDeviceV1,
    queue: QueueHandle<Listener>,
}

impl Board {
    pub fn copy(&self, clip: &Clip) {
        let forms = Forms(clip.forms.clone());
        let source = self.manager.create_data_source(&self.queue, forms);
        for (kind, _) in &clip.forms {
            if kind == WORDS[0] {
                for name in WORDS {
                    source.offer(name.to_owned());
                }
            } else {
                source.offer(kind.clone());
            }
        }
        self.device.set_selection(Some(&source));
        self.flush();
    }

    pub fn empty(&self) {
        self.device.set_selection(None);
        self.flush();
    }

    fn flush(&self) {
        if let Err(why) = self.connection.flush() {
            eprintln!("The clipboard didn't change: {why}");
        }
    }
}

#[derive(Debug)]
struct Forms(Vec<(String, Arc<[u8]>)>);

/// The kinds that something can be pasted as
#[derive(Default)]
struct Kinds(Mutex<Vec<String>>);

struct Listener {
    connection: Connection,
    sender: mpsc::UnboundedSender<Update>,
    offer: Option<ExtDataControlOfferV1>,
    /// Counts what was copied, so that a slow app can't come after a later one
    turn: Arc<AtomicU64>,
}

impl Listener {
    fn select(&mut self, offer: Option<ExtDataControlOfferV1>) {
        let turn = self.turn.fetch_add(1, Ordering::SeqCst) + 1;
        if let Some(old) = std::mem::replace(&mut self.offer, offer) {
            old.destroy();
        }
        let kinds = self.offer.as_ref().and_then(|offer| offer.data::<Kinds>());
        let kinds = kinds.map(|kinds| {
            let kinds = kinds.0.lock();
            kinds.unwrap_or_else(PoisonError::into_inner).clone()
        });
        let Some((offer, wanted)) = self.offer.as_ref().zip(kinds.map(|kinds| wanted(&kinds)))
        else {
            let _ = self.sender.unbounded_send(Update::Now(None));
            return;
        };
        let mut readers = Vec::new();
        for (asked, name) in wanted {
            match std::io::pipe() {
                Ok((reader, writer)) => {
                    offer.receive(asked, std::os::fd::AsFd::as_fd(&writer));
                    readers.push((name, reader));
                }
                Err(why) => eprintln!("What was copied can't be read: {why}"),
            }
        }
        // The app writes only once it has been asked
        let _ = self.connection.flush();
        let (sender, now) = (self.sender.clone(), Arc::clone(&self.turn));
        thread::spawn(move || {
            let mut forms = Vec::new();
            for (name, reader) in readers {
                let mut bytes = Vec::new();
                let read = reader.take(LARGEST as u64 + 1).read_to_end(&mut bytes);
                if read.is_ok() && !bytes.is_empty() && bytes.len() <= LARGEST {
                    forms.push((name, Arc::from(bytes)));
                }
            }
            let clip = Clip::of(forms);
            if now.load(Ordering::SeqCst) == turn {
                let _ = sender.unbounded_send(Update::Now(clip));
            }
        });
    }
}

/// What to ask for, and the name to keep it under. It is empty for a secret.
fn wanted(kinds: &[String]) -> Vec<(String, String)> {
    let has = |kind: &str| kinds.iter().any(|it| it == kind);
    if has(SECRET) {
        return Vec::new();
    }
    let words = WORDS.into_iter().find(|kind| has(kind));
    let words = words.map(|kind| (kind.to_owned(), WORDS[0].to_owned()));
    let others = KINDS.into_iter().filter(|kind| has(kind));
    // One picture is enough
    let mut has_picture = false;
    let others = others
        .filter(|kind| !kind.starts_with("image/") || !std::mem::replace(&mut has_picture, true));
    let others = others.map(|kind| (kind.to_owned(), kind.to_owned()));
    words.into_iter().chain(others).collect()
}

impl Dispatch<ExtDataControlDeviceV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &ExtDataControlDeviceV1,
        event: ext_data_control_device_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_device_v1::Event::Selection { id } => listener.select(id),
            // What is only marked
            ext_data_control_device_v1::Event::PrimarySelection { id: Some(offer) } => {
                offer.destroy();
            }
            _ => {}
        }
    }

    event_created_child!(Self, ExtDataControlDeviceV1, [
        ext_data_control_device_v1::EVT_DATA_OFFER_OPCODE => (ExtDataControlOfferV1, Kinds::default()),
    ]);
}

impl Dispatch<ExtDataControlOfferV1, Kinds> for Listener {
    fn event(
        _: &mut Self,
        _: &ExtDataControlOfferV1,
        event: ext_data_control_offer_v1::Event,
        kinds: &Kinds,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_data_control_offer_v1::Event::Offer { mime_type } = event {
            let mut kinds = kinds.0.lock().unwrap_or_else(PoisonError::into_inner);
            kinds.push(mime_type);
        }
    }
}

impl Dispatch<ExtDataControlSourceV1, Forms> for Listener {
    fn event(
        _: &mut Self,
        source: &ExtDataControlSourceV1,
        event: ext_data_control_source_v1::Event,
        Forms(forms): &Forms,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_data_control_source_v1::Event::Send { mime_type, fd } => {
                let name = if WORDS.contains(&mime_type.as_str()) {
                    WORDS[0]
                } else {
                    &mime_type
                };
                if let Some((_, bytes)) = forms.iter().find(|(kind, _)| kind == name) {
                    let bytes = Arc::clone(bytes);
                    thread::spawn(move || {
                        // An app may stop when it has seen enough
                        let _ = std::fs::File::from(fd).write_all(&bytes);
                    });
                }
            }
            ext_data_control_source_v1::Event::Cancelled => source.destroy(),
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Listener {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(Listener: ignore WlSeat);
delegate_noop!(Listener: ExtDataControlManagerV1);

/// What was copied lately, and what was cleared but can still come back
#[derive(Debug, Default)]
pub struct Clips {
    /// The newest is first
    clips: Vec<Clip>,
    /// Whether the first one is what a paste would give
    is_current: bool,
    cleared: Option<Cleared>,
}

#[derive(Debug)]
struct Cleared {
    clips: Vec<Clip>,
    was_current: bool,
    count: usize,
}

impl Clips {
    pub fn update(&mut self, now: Option<Clip>) {
        self.is_current = now.is_some();
        let Some(clip) = now else {
            return;
        };
        self.clips.retain(|known| known.forms != clip.forms);
        self.clips.insert(0, clip);
        self.clips.truncate(MOST);
        // The newest stays, however large it is
        while self.clips.len() > 1 && self.clips.iter().map(Clip::size).sum::<usize>() > ALL {
            self.clips.pop();
        }
    }

    /// All of them, and whether a paste would give this one
    pub fn all(&self) -> impl Iterator<Item = (&Clip, bool)> {
        let clips = self.clips.iter().enumerate();
        clips.map(|(index, clip)| (clip, index == 0 && self.is_current))
    }

    pub fn get(&self, index: usize) -> Option<&Clip> {
        self.clips.get(index)
    }

    pub fn is_empty(&self) -> bool {
        self.clips.is_empty()
    }

    pub fn cleared(&self) -> usize {
        self.cleared.as_ref().map_or(0, |cleared| cleared.count)
    }

    /// Clears one or all of them, and says whether the clipboard itself is to be emptied.
    pub fn clear(&mut self, index: Option<usize>) -> bool {
        let is_current = self.is_current && index.is_none_or(|index| index == 0);
        let before = self.clips.clone();
        let count = match index {
            Some(index) if index < self.clips.len() => {
                self.clips.remove(index);
                1
            }
            Some(_) => return false,
            None => std::mem::take(&mut self.clips).len(),
        };
        // Undoing goes back to before the first of them
        let cleared = self.cleared.get_or_insert(Cleared {
            clips: before,
            was_current: false,
            count: 0,
        });
        cleared.was_current |= is_current;
        cleared.count += count;
        if is_current {
            self.is_current = false;
        }
        is_current
    }

    /// Brings everything back that was cleared, and says what to copy again.
    pub fn undo(&mut self) -> Option<Clip> {
        let cleared = self.cleared.take()?;
        let is_old = |clip: &Clip| cleared.clips.iter().any(|old| old.forms == clip.forms);
        // Something may have been copied in the meantime
        self.clips.retain(|clip| !is_old(clip));
        let is_new = !self.clips.is_empty();
        let first = cleared.clips.first().cloned();
        self.clips.extend(cleared.clips);
        first.filter(|_| cleared.was_current && !is_new)
    }

    /// Loses what was copied before this.
    pub fn tidy(&mut self, oldest: Timestamp) {
        let first = self.clips.first().map(|clip| clip.at);
        self.clips.retain(|clip| clip.at > oldest);
        self.is_current &= self.clips.first().map(|clip| clip.at) == first;
    }

    /// What was cleared doesn't come back any more.
    pub fn forget(&mut self) {
        self.cleared = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clip(words: &str) -> Clip {
        let forms = vec![(WORDS[0].to_owned(), Arc::from(words.as_bytes()))];
        Clip::of(forms).expect("it has words")
    }

    fn clips() -> Clips {
        let mut clips = Clips::default();
        for words in ["one", "two", "three"] {
            clips.update(Some(clip(words)));
        }
        clips
    }

    fn words(clips: &Clips) -> Vec<String> {
        clips.clips.iter().map(|clip| clip.words.clone()).collect()
    }

    fn kinds(kinds: &[&str]) -> Vec<String> {
        let kinds: Vec<_> = kinds.iter().map(|&kind| kind.to_owned()).collect();
        wanted(&kinds).into_iter().map(|(asked, _)| asked).collect()
    }

    #[test]
    fn secrets_are_left_out() {
        assert!(kinds(&["text/plain", SECRET]).is_empty());
        assert_eq!(
            kinds(&[
                "image/jpeg",
                "image/png",
                "STRING",
                "text/plain",
                "text/html",
                "other"
            ]),
            ["text/plain", "text/html", "image/png"]
        );
    }

    #[test]
    fn words_are_on_one_line() {
        assert_eq!(
            clip("  fn main() {\n    go();\n}\n").words,
            "fn main() { go(); }"
        );
        let blank = vec![(WORDS[0].to_owned(), Arc::from(&b" \n"[..]))];
        assert!(Clip::of(blank).is_none());
    }

    #[test]
    fn files_go_by_their_names() {
        let list = "file:///home/me/A%20b.txt\r\nfile:///home/me/c.png\r\n";
        let words = (
            "text/plain;charset=utf-8",
            "/home/me/A b.txt\n/home/me/c.png",
        );
        let forms = [words, (FILES, list)];
        let forms = forms.map(|(kind, bytes)| (kind.to_owned(), Arc::from(bytes.as_bytes())));
        let clip = Clip::of(forms.into()).expect("it has files");
        assert_eq!(clip.words, "A b.txt, c.png");
    }

    #[test]
    fn copying_again_moves_to_the_front() {
        let mut clips = clips();
        clips.update(Some(clip("one")));
        assert_eq!(words(&clips), ["one", "three", "two"]);
        clips.update(None);
        assert!(clips.all().all(|(_, is_current)| !is_current));
        for number in 0..MOST {
            clips.update(Some(clip(&number.to_string())));
        }
        assert_eq!(clips.clips.len(), MOST);
    }

    #[test]
    fn clearing_can_be_undone() {
        let mut clips = clips();
        assert!(!clips.clear(Some(1)));
        assert!(clips.clear(None));
        assert_eq!((words(&clips).len(), clips.cleared()), (0, 3));
        // The clipboard says that it is empty
        clips.update(None);
        let again = clips.undo().expect("the first was in the clipboard");
        assert_eq!(again.words, "three");
        clips.update(Some(again));
        assert_eq!(words(&clips), ["three", "two", "one"]);
    }

    #[test]
    fn something_new_stays_when_clearing_is_undone() {
        let mut clips = clips();
        clips.clear(None);
        clips.update(Some(clip("new")));
        assert!(clips.undo().is_none());
        assert_eq!(words(&clips), ["new", "three", "two", "one"]);
        assert!(clips.all().next().is_some_and(|(_, is_current)| is_current));
    }
}
