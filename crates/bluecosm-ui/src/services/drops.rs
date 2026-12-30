//! What is dragged from other windows onto the panel, and from the panel to other windows.
//!
//! What draws the panel knows nothing about that, so this listens on the same connection.

mod carry;

use std::{
    io::Read as _,
    os::fd::AsFd as _,
    path::PathBuf,
    sync::{Mutex, PoisonError, atomic::Ordering},
    thread,
    time::{Duration, Instant},
};

use futures::{Stream, channel::mpsc};
use iced::Point;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy as _, QueueHandle, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_data_device::{self, WlDataDevice},
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_offer::{self, WlDataOffer},
        wl_pointer::{self, WlPointer},
        wl_registry::{self, WlRegistry},
        wl_seat::{self, WlSeat},
        wl_surface::WlSurface,
        wl_touch::{self, WlTouch},
    },
};

use bluecosm_core::desktop::files;

pub use carry::{Hand, Look};
use carry::{Held, Press};

const FILES: &str = "text/uri-list";
/// The longest list of files that is read, in bytes
const LARGEST: u64 = 1 << 20;
/// What is let go also leaves, right before or after that
const AT_ONCE: Duration = Duration::from_millis(40);

#[derive(Debug, Clone)]
pub enum Event {
    /// Things can be dragged out from now on
    Ready(Box<Hand>),
    /// Which files are over the window, a moment after the first place, if it was asked for
    Files(Vec<PathBuf>),
    /// Files are held over the window, here
    Over(Point),
    Away,
    Dropped(Vec<PathBuf>),
    /// What is dragged out of the panel is over it, or over something else
    Carries(bool),
    /// It was let go, and whether that was over the panel
    Carried(bool),
}

/// Follows what is dragged over the windows of this connection.
pub fn follow(connection: Connection) -> impl Stream<Item = Event> {
    start(connection, false)
}

/// The same, and says which files are held as soon as they are.
pub fn follow_closely(connection: Connection) -> impl Stream<Item = Event> {
    start(connection, true)
}

fn start(connection: Connection, asks_early: bool) -> impl Stream<Item = Event> {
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
    sender: mpsc::UnboundedSender<Event>,
    asks_early: bool,
) -> Result<(), Box<dyn std::error::Error>> {
    let (globals, mut events): (_, EventQueue<Listener>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let seat: WlSeat = globals.bind(&queue, 1..=1, ())?;
    let manager: WlDataDeviceManager = globals.bind(&queue, 3..=3, ())?;
    let device = manager.get_data_device(&seat, &queue, ());
    let held = Held::default();
    let _ = sender.unbounded_send(Event::Ready(Box::new(Hand {
        connection: connection.clone(),
        manager,
        device: device.clone(),
        // Later versions don't take a picture with an offset
        compositor: globals.bind(&queue, 3..=4, ())?,
        memory: globals.bind(&queue, 1..=1, ())?,
        queue: queue.clone(),
        held: held.clone(),
    })));
    let mut listener = Listener {
        connection,
        sender,
        offer: None,
        asks_early,
        has_files: false,
        held,
        left: None,
        below: None,
        pointer: None,
        touch: None,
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
    sender: mpsc::UnboundedSender<Event>,
    /// What is held over the panel now
    offer: Option<WlDataOffer>,
    asks_early: bool,
    has_files: bool,
    held: Held,
    /// When what is dragged out of the panel was over it last
    left: Option<Instant>,
    /// The surface that the pointer is on
    below: Option<WlSurface>,
    pointer: Option<WlPointer>,
    touch: Option<WlTouch>,
}

impl Listener {
    fn tell(&self, event: Event) {
        // The panel may have stopped listening
        let _ = self.sender.unbounded_send(event);
    }

    fn enter(&mut self, offer: WlDataOffer, serial: u32) -> bool {
        // What comes from here isn't dropped here
        let is_own = self.held.is_carried.load(Ordering::SeqCst);
        let has_files = !is_own
            && offer.data::<Kinds>().is_some_and(|kinds| {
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
        self.has_files = has_files;
        has_files
    }

    fn press(&self, serial: u32, surface: Option<&WlSurface>) {
        let press = self.held.press.lock();
        let mut press = press.unwrap_or_else(PoisonError::into_inner);
        *press = surface.map(|surface| Press {
            serial,
            surface: surface.clone(),
        });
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
                        Event::Dropped(paths)
                    } else {
                        Event::Files(paths)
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
                    listener.tell(Event::Over(Point::new(x as f32, y as f32)));
                    if let Some(offer) = listener.offer.clone().filter(|_| listener.asks_early) {
                        listener.read(offer, false);
                    }
                } else if listener.held.is_carried.load(Ordering::SeqCst) {
                    listener.tell(Event::Carries(true));
                }
                let _ = listener.connection.flush();
            }
            wl_data_device::Event::Motion { x, y, .. } if listener.has_files => {
                listener.tell(Event::Over(Point::new(x as f32, y as f32)));
            }
            wl_data_device::Event::Leave => {
                if let Some(offer) = listener.offer.take() {
                    offer.destroy();
                    if std::mem::take(&mut listener.has_files) {
                        listener.tell(Event::Away);
                    } else if listener.held.is_carried.load(Ordering::SeqCst) {
                        listener.left = Some(Instant::now());
                        listener.tell(Event::Carries(false));
                    }
                }
            }
            wl_data_device::Event::Drop if std::mem::take(&mut listener.has_files) => {
                listener.drop_files();
            }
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

/// Only what is pressed can be dragged, so this knows what was pressed last
impl Dispatch<WlSeat, ()> for Listener {
    fn event(
        listener: &mut Self,
        seat: &WlSeat,
        event: wl_seat::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities { capabilities } = event {
            let capabilities = capabilities
                .into_result()
                .unwrap_or(wl_seat::Capability::empty());
            if capabilities.contains(wl_seat::Capability::Pointer) {
                let new = || seat.get_pointer(queue, ());
                listener.pointer.get_or_insert_with(new);
            } else {
                listener.pointer = None;
            }
            if capabilities.contains(wl_seat::Capability::Touch) {
                let new = || seat.get_touch(queue, ());
                listener.touch.get_or_insert_with(new);
            } else {
                listener.touch = None;
            }
        }
    }
}

impl Dispatch<WlPointer, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &WlPointer,
        event: wl_pointer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter { surface, .. } => listener.below = Some(surface),
            wl_pointer::Event::Leave { .. } => listener.below = None,
            wl_pointer::Event::Button { serial, state, .. } => {
                let is_down = matches!(state.into_result(), Ok(wl_pointer::ButtonState::Pressed));
                listener.press(serial, listener.below.as_ref().filter(|_| is_down));
            }
            _ => {}
        }
    }
}

impl Dispatch<WlTouch, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &WlTouch,
        event: wl_touch::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_touch::Event::Down {
                serial, surface, ..
            } => listener.press(serial, Some(&surface)),
            wl_touch::Event::Up { serial, .. } => listener.press(serial, None),
            _ => {}
        }
    }
}

delegate_noop!(Listener: WlDataDeviceManager);
