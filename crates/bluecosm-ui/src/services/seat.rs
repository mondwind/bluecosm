//! The keyboard as the compositor has it: which layout is in use, and whether shortcuts reach a
//! window instead of doing something.

use std::thread;

use cosmic_protocols::keyboard_layout::v1::client::{
    zcosmic_keyboard_layout_manager_v1::ZcosmicKeyboardLayoutManagerV1,
    zcosmic_keyboard_layout_v1::{self, ZcosmicKeyboardLayoutV1},
};
use futures::{Stream, channel::mpsc};
use iced::window::Window;
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy as _, QueueHandle,
    backend::{Backend, ObjectId},
    delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_keyboard::WlKeyboard,
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
        wl_surface::WlSurface,
    },
};
use wayland_protocols::wp::keyboard_shortcuts_inhibit::zv1::client::{
    zwp_keyboard_shortcuts_inhibit_manager_v1::ZwpKeyboardShortcutsInhibitManagerV1,
    zwp_keyboard_shortcuts_inhibitor_v1::ZwpKeyboardShortcutsInhibitorV1,
};

/// Tells the place of the layout in use among those that are set up, now and whenever it changes.
/// It ends at once on a compositor that doesn't tell.
pub fn layout() -> impl Stream<Item = usize> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || {
        if let Err(why) = listen(sender) {
            eprintln!("Which keyboard layout is in use stays unknown: {why}");
        }
    });
    receiver
}

/// Changes to another layout, by its place among those that are set up.
pub fn choose(layout: usize) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events): (_, EventQueue<Listener>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let seat: WlSeat = globals.bind(&queue, 1..=1, ())?;
    let manager: ZcosmicKeyboardLayoutManagerV1 = globals.bind(&queue, 1..=1, ())?;
    let keyboard = seat.get_keyboard(&queue, ());
    let layouts = manager.get_keyboard_layout(&keyboard, &queue, ());
    layouts.set_group(layout.try_into()?);
    // Until the compositor has heard of it
    events.roundtrip(&mut Listener(mpsc::unbounded().0))?;
    Ok(())
}

/// Whoever wants to know the layout
struct Listener(mpsc::UnboundedSender<usize>);

fn listen(sender: mpsc::UnboundedSender<usize>) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events): (_, EventQueue<Listener>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let seat: WlSeat = globals.bind(&queue, 1..=1, ())?;
    let manager: ZcosmicKeyboardLayoutManagerV1 = globals.bind(&queue, 1..=1, ())?;
    let keyboard = seat.get_keyboard(&queue, ());
    manager.get_keyboard_layout(&keyboard, &queue, ());
    let mut listener = Listener(sender);
    while !listener.0.is_closed() {
        events.blocking_dispatch(&mut listener)?;
    }
    Ok(())
}

impl Dispatch<ZcosmicKeyboardLayoutV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &ZcosmicKeyboardLayoutV1,
        event: zcosmic_keyboard_layout_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zcosmic_keyboard_layout_v1::Event::Group { group } = event {
            // If nobody listens any more, this ends anyway
            let _ = listener.0.unbounded_send(group as usize);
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
delegate_noop!(Listener: ignore WlKeyboard);
delegate_noop!(Listener: ignore ZcosmicKeyboardLayoutManagerV1);

/// Lets a window have the keys that otherwise do something, so that it can show them.
#[derive(Debug)]
pub struct Shortcuts {
    connection: Connection,
    queue: QueueHandle<Nobody>,
    manager: ZwpKeyboardShortcutsInhibitManagerV1,
    surface: WlSurface,
    seat: WlSeat,
}

/// While this is there, the window has them.
#[derive(Debug)]
pub struct Held {
    connection: Connection,
    inhibitor: ZwpKeyboardShortcutsInhibitorV1,
}

struct Nobody;

impl Shortcuts {
    /// For a window that stays until the program ends. None if the compositor can't do it.
    pub fn of(window: &dyn Window) -> Option<&'static Self> {
        let display = window.display_handle().ok()?.as_raw();
        let surface = window.window_handle().ok()?.as_raw();
        let (RawDisplayHandle::Wayland(display), RawWindowHandle::Wayland(surface)) =
            (display, surface)
        else {
            return None;
        };
        // SAFETY: the window has just given out both, and it stays for as long as this is in use
        let (connection, surface) = unsafe {
            let backend = Backend::from_foreign_display(display.display.as_ptr().cast());
            let surface =
                ObjectId::from_ptr(WlSurface::interface(), surface.surface.as_ptr().cast());
            (Connection::from_backend(backend), surface.ok()?)
        };
        let surface = WlSurface::from_id(&connection, surface).ok()?;
        let (globals, events): (_, EventQueue<Nobody>) = registry_queue_init(&connection).ok()?;
        let queue = events.handle();
        let manager = globals.bind(&queue, 1..=1, ()).ok()?;
        let seat = globals.bind(&queue, 1..=1, ()).ok()?;
        // The same as for the blur: nothing here may outlive the connection
        std::mem::forget(events);
        Some(Box::leak(Box::new(Self {
            connection,
            queue,
            manager,
            surface,
            seat,
        })))
    }

    pub fn hold(&self) -> Held {
        let inhibitor = self
            .manager
            .inhibit_shortcuts(&self.surface, &self.seat, &self.queue, ());
        send(&self.connection);
        Held {
            connection: self.connection.clone(),
            inhibitor,
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.inhibitor.destroy();
        send(&self.connection);
    }
}

fn send(connection: &Connection) {
    if let Err(why) = connection.flush() {
        eprintln!("Shortcuts stay as they are: {why}");
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Nobody {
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

delegate_noop!(Nobody: ignore WlSeat);
delegate_noop!(Nobody: ignore ZwpKeyboardShortcutsInhibitManagerV1);
delegate_noop!(Nobody: ignore ZwpKeyboardShortcutsInhibitorV1);
