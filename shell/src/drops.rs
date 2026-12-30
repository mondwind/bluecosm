//! Files that are dragged from other windows onto the panel.
//!
//! What draws the panel doesn't tell about them, so this listens on the same connection.

use std::{io::Read as _, os::fd::AsFd as _, path::PathBuf, sync::Mutex, thread};

use futures::{Stream, StreamExt as _, channel::mpsc};
use iced::Point;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy as _, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};

use crate::files;

const FILES: &str = "text/uri-list";
/// The longest list of files that is read, in bytes
const LARGEST: u64 = 1 << 20;

#[derive(Debug, Clone)]
pub enum Event {
    /// Files are held over the panel, this far from its left edge
    Over(f32),
    Away,
    Dropped(Vec<PathBuf>),
}

/// The same with more about it, for something that wants to know what is held before it is dropped
#[derive(Debug, Clone)]
pub enum Held {
    /// Which files are over the window. Comes a moment after the first place.
    Files(Vec<PathBuf>),
    Over(Point),
    Away,
    Dropped(Vec<PathBuf>),
}

/// Follows what is dragged over the windows of this connection.
pub fn follow(connection: Connection) -> impl Stream<Item = Event> {
    start(connection, false).filter_map(async |held| match held {
        Held::Files(_) => None,
        Held::Over(at) => Some(Event::Over(at.x)),
        Held::Away => Some(Event::Away),
        Held::Dropped(files) => Some(Event::Dropped(files)),
    })
}

/// The same, and says which files are held as soon as they are.
pub fn follow_closely(connection: Connection) -> impl Stream<Item = Held> {
    start(connection, true)
}

fn start(connection: Connection, asks_early: bool) -> impl Stream<Item = Held> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || {
        if let Err(why) = listen(connection, sender, asks_early) {
            eprintln!("Files can't be dropped here: {why}");
        }
    });
    receiver
}

fn listen(
    connection: Connection,
    sender: mpsc::UnboundedSender<Held>,
    asks_early: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (globals, mut events): (_, EventQueue<Listener>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let seat: WlSeat = globals.bind(&queue, 1..=1, ())?;
    let manager: WlDataDeviceManager = globals.bind(&queue, 3..=3, ())?;
    let device = manager.get_data_device(&seat, &queue, ());
    let mut listener = Listener {
        connection,
        sender,
        offer: None,
        asks_early,
    };
    while !listener.sender.is_closed() {
        events.blocking_dispatch(&mut listener)?;
    }
    device.release();
    listener.connection.flush()?;
    Ok(())
}

/// The kinds that something can be dropped as
#[derive(Default)]
struct Kinds(Mutex<Vec<String>>);

struct Listener {
    connection: Connection,
    sender: mpsc::UnboundedSender<Held>,
    /// What is held over the panel now
    offer: Option<WlDataOffer>,
    asks_early: bool,
}

impl Listener {
    fn tell(&self, event: Held) {
        // The panel may have stopped listening
        let _ = self.sender.unbounded_send(event);
    }

    fn enter(&mut self, offer: WlDataOffer, serial: u32) -> bool {
        let has_files = offer.data::<Kinds>().is_some_and(|kinds| {
            let kinds = kinds.0.lock();
            kinds.is_ok_and(|kinds| kinds.iter().any(|kind| kind == FILES))
        });
        if has_files {
            offer.accept(serial, Some(FILES.to_owned()));
            offer.set_actions(DndAction::Copy, DndAction::Copy);
        } else {
            offer.accept(serial, None);
        }
        self.offer = Some(offer);
        has_files
    }

    fn drop_files(&mut self) {
        if let Some(offer) = self.offer.take() {
            self.read(offer, true);
        }
    }

    /// Asks for the names of the files, now that they were dropped or already before.
    fn read(&self, offer: WlDataOffer, is_dropped: bool) {
        let (reader, writer) = match std::io::pipe() {
            Ok(pipe) => pipe,
            Err(why) => {
                eprintln!("What was dropped can't be read: {why}");
                if is_dropped {
                    offer.destroy();
                }
                return;
            }
        };
        offer.receive(FILES.to_owned(), writer.as_fd());
        drop(writer);
        let (connection, sender) = (self.connection.clone(), self.sender.clone());
        // The other app writes only once it has been asked
        let _ = connection.flush();
        thread::spawn(move || {
            let mut words = String::new();
            let read = reader.take(LARGEST).read_to_string(&mut words);
            if is_dropped {
                offer.finish();
                offer.destroy();
                let _ = connection.flush();
            }
            match read {
                Ok(_) => {
                    let paths = words
                        .lines()
                        .filter_map(|line| files::path_of(line.trim_end()))
                        .collect();
                    let _ = sender.unbounded_send(if is_dropped {
                        Held::Dropped(paths)
                    } else {
                        Held::Files(paths)
                    });
                }
                Err(why) => eprintln!("What was dropped can't be read: {why}"),
            }
        });
    }
}

impl Dispatch<WlDataDevice, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter {
                serial,
                x,
                y,
                id: Some(offer),
                ..
            } => {
                if listener.enter(offer, serial) {
                    listener.tell(Held::Over(Point::new(x as f32, y as f32)));
                    if let Some(offer) = listener.offer.clone().filter(|_| listener.asks_early) {
                        listener.read(offer, false);
                    }
                }
                let _ = listener.connection.flush();
            }
            wl_data_device::Event::Motion { x, y, .. } if listener.offer.is_some() => {
                listener.tell(Held::Over(Point::new(x as f32, y as f32)));
            }
            wl_data_device::Event::Leave => {
                if let Some(offer) = listener.offer.take() {
                    offer.destroy();
                    listener.tell(Held::Away);
                }
            }
            wl_data_device::Event::Drop => listener.drop_files(),
            // What was copied is followed elsewhere
            wl_data_device::Event::Selection { id: Some(offer) } => offer.destroy(),
            _ => {}
        }
    }

    event_created_child!(Self, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, Kinds::default()),
    ]);
}

impl Dispatch<WlDataOffer, Kinds> for Listener {
    fn event(
        _: &mut Self,
        _: &WlDataOffer,
        event: wl_data_offer::Event,
        kinds: &Kinds,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let (wl_data_offer::Event::Offer { mime_type }, Ok(mut kinds)) = (event, kinds.0.lock())
        {
            kinds.push(mime_type);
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
delegate_noop!(Listener: WlDataDeviceManager);
