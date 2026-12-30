//! How hard a pen presses on its drawing tablet.
//!
//! The compositor makes a mouse pointer of a pen for windows that don't know pens, like this one.
//! While a window asks for its pressure, it gets both.

use std::sync::Mutex;

use iced::window::Window;
use raw_window_handle::RawDisplayHandle;
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle,
    backend::Backend,
    delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::wp::tablet::zv2::client::{
    zwp_tablet_manager_v2::ZwpTabletManagerV2,
    zwp_tablet_pad_group_v2::{self, ZwpTabletPadGroupV2},
    zwp_tablet_pad_ring_v2::ZwpTabletPadRingV2,
    zwp_tablet_pad_strip_v2::ZwpTabletPadStripV2,
    zwp_tablet_pad_v2::{self, ZwpTabletPadV2},
    zwp_tablet_seat_v2::{self, ZwpTabletSeatV2},
    zwp_tablet_tool_v2::{self, ZwpTabletToolV2},
    zwp_tablet_v2::ZwpTabletV2,
};

const HARDEST: f32 = 65535.0;

/// The pens of a window
#[derive(Debug)]
pub struct Pens(Mutex<Asking>);

#[derive(Debug)]
struct Asking {
    events: EventQueue<Reading>,
    connection: Connection,
    manager: ZwpTabletManagerV2,
    seat: WlSeat,
    reading: Reading,
}

/// What the compositor has told, and what has to be given back afterwards
#[derive(Debug, Default)]
struct Reading {
    pressure: Option<f32>,
    asked: Vec<Given>,
}

#[derive(Debug)]
enum Given {
    Seat(ZwpTabletSeatV2),
    Tablet(ZwpTabletV2),
    Tool(ZwpTabletToolV2),
    Pad(ZwpTabletPadV2),
    Group(ZwpTabletPadGroupV2),
    Ring(ZwpTabletPadRingV2),
    Strip(ZwpTabletPadStripV2),
}

impl Given {
    fn give_back(self) {
        match self {
            Self::Seat(seat) => seat.destroy(),
            Self::Tablet(tablet) => tablet.destroy(),
            Self::Tool(tool) => tool.destroy(),
            Self::Pad(pad) => pad.destroy(),
            Self::Group(group) => group.destroy(),
            Self::Ring(ring) => ring.destroy(),
            Self::Strip(strip) => strip.destroy(),
        }
    }
}

impl Pens {
    /// For a window that stays until the program ends. None if the compositor doesn't know pens.
    pub fn of(window: &dyn Window) -> Option<&'static Self> {
        let RawDisplayHandle::Wayland(display) = window.display_handle().ok()?.as_raw() else {
            return None;
        };
        // SAFETY: the window has just given it out, and it stays for as long as this is in use
        let backend = unsafe { Backend::from_foreign_display(display.display.as_ptr().cast()) };
        let connection = Connection::from_backend(backend);
        let (globals, events): (_, EventQueue<Reading>) = registry_queue_init(&connection).ok()?;
        let queue = events.handle();
        let manager = globals.bind(&queue, 1..=1, ()).ok()?;
        let seat = globals.bind(&queue, 1..=1, ()).ok()?;
        // Nothing here may outlive the connection, so it stays until the program ends
        Some(Box::leak(Box::new(Self(Mutex::new(Asking {
            events,
            connection,
            manager,
            seat,
            reading: Reading::default(),
        })))))
    }

    /// Asks for the pressure from now on, or not any more. While it is asked for, a pen that comes
    /// near the tablet again isn't a pointer in this window, so ask only while one draws.
    pub fn ask(&self, wants: bool) {
        let Ok(mut asking) = self.0.lock() else {
            return;
        };
        let has = !asking.reading.asked.is_empty();
        if wants && !has {
            let queue = asking.events.handle();
            let seat = asking.manager.get_tablet_seat(&asking.seat, &queue, ());
            asking.reading.asked.push(Given::Seat(seat));
        } else if !wants && has {
            // The last ones first, since they come from the others
            for given in asking.reading.asked.drain(..).rev() {
                given.give_back();
            }
            asking.reading.pressure = None;
        }
        if let Err(why) = asking.connection.flush() {
            eprintln!("How hard a pen presses stays unknown: {why}");
        }
    }

    /// From 0 to 1. None if what draws isn't a pen.
    pub fn pressure(&self) -> Option<f32> {
        let mut asking = self.0.lock().ok()?;
        let Asking {
            events, reading, ..
        } = &mut *asking;
        // The window reads what arrives, also for this
        if let Err(why) = events.dispatch_pending(reading) {
            eprintln!("How hard a pen presses stays unknown: {why}");
        }
        reading.pressure
    }
}

impl Dispatch<ZwpTabletSeatV2, ()> for Reading {
    fn event(
        reading: &mut Self,
        _: &ZwpTabletSeatV2,
        event: zwp_tablet_seat_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        reading.keep(match event {
            zwp_tablet_seat_v2::Event::TabletAdded { id } => Given::Tablet(id),
            zwp_tablet_seat_v2::Event::ToolAdded { id } => Given::Tool(id),
            zwp_tablet_seat_v2::Event::PadAdded { id } => Given::Pad(id),
            _ => return,
        });
    }

    event_created_child!(Self, ZwpTabletSeatV2, [
        zwp_tablet_seat_v2::EVT_TABLET_ADDED_OPCODE => (ZwpTabletV2, ()),
        zwp_tablet_seat_v2::EVT_TOOL_ADDED_OPCODE => (ZwpTabletToolV2, ()),
        zwp_tablet_seat_v2::EVT_PAD_ADDED_OPCODE => (ZwpTabletPadV2, ()),
    ]);
}

impl Reading {
    fn keep(&mut self, given: Given) {
        if self.asked.is_empty() {
            // It was on its way when this stopped asking
            given.give_back();
        } else {
            self.asked.push(given);
        }
    }
}

impl Dispatch<ZwpTabletToolV2, ()> for Reading {
    fn event(
        reading: &mut Self,
        _: &ZwpTabletToolV2,
        event: zwp_tablet_tool_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zwp_tablet_tool_v2::Event;
        match event {
            Event::Pressure { pressure } => reading.pressure = Some(pressure as f32 / HARDEST),
            Event::Up | Event::ProximityOut => reading.pressure = reading.pressure.map(|_| 0.0),
            _ => {}
        }
    }
}

impl Dispatch<ZwpTabletPadV2, ()> for Reading {
    fn event(
        reading: &mut Self,
        _: &ZwpTabletPadV2,
        event: zwp_tablet_pad_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zwp_tablet_pad_v2::Event::Group { pad_group } = event {
            reading.keep(Given::Group(pad_group));
        }
    }

    event_created_child!(Self, ZwpTabletPadV2, [
        zwp_tablet_pad_v2::EVT_GROUP_OPCODE => (ZwpTabletPadGroupV2, ()),
    ]);
}

impl Dispatch<ZwpTabletPadGroupV2, ()> for Reading {
    fn event(
        reading: &mut Self,
        _: &ZwpTabletPadGroupV2,
        event: zwp_tablet_pad_group_v2::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        reading.keep(match event {
            zwp_tablet_pad_group_v2::Event::Ring { ring } => Given::Ring(ring),
            zwp_tablet_pad_group_v2::Event::Strip { strip } => Given::Strip(strip),
            _ => return,
        });
    }

    event_created_child!(Self, ZwpTabletPadGroupV2, [
        zwp_tablet_pad_group_v2::EVT_RING_OPCODE => (ZwpTabletPadRingV2, ()),
        zwp_tablet_pad_group_v2::EVT_STRIP_OPCODE => (ZwpTabletPadStripV2, ()),
    ]);
}

impl Dispatch<WlRegistry, GlobalListContents> for Reading {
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

delegate_noop!(Reading: ignore WlSeat);
delegate_noop!(Reading: ignore ZwpTabletV2);
delegate_noop!(Reading: ignore ZwpTabletPadRingV2);
delegate_noop!(Reading: ignore ZwpTabletPadStripV2);
delegate_noop!(Reading: ZwpTabletManagerV2);
