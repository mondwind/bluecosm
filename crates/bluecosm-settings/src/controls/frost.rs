//! Asks the compositor to blur what is behind a window. Then the window can let some of it through,
//! like frosted glass.

use iced::{Size, window::Window};
use raw_window_handle::{RawDisplayHandle, RawWindowHandle};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy as _, QueueHandle, WEnum,
    backend::{Backend, ObjectId},
    delegate_noop,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_compositor::WlCompositor,
        wl_region::WlRegion,
        wl_registry::{self, WlRegistry},
        wl_surface::WlSurface,
    },
};
use wayland_protocols::ext::background_effect::v1::client::{
    ext_background_effect_manager_v1::{self, Capability, ExtBackgroundEffectManagerV1},
    ext_background_effect_surface_v1::ExtBackgroundEffectSurfaceV1,
};

#[derive(Debug)]
pub struct Frost {
    connection: Connection,
    queue: QueueHandle<Answers>,
    compositor: WlCompositor,
    effect: ExtBackgroundEffectSurfaceV1,
}

/// What the compositor says it can do
#[derive(Default)]
struct Answers {
    blurs: bool,
}

impl Frost {
    /// For a window that stays until the program ends. None if the compositor doesn't blur.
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

        let (globals, mut events): (_, EventQueue<Answers>) =
            registry_queue_init(&connection).ok()?;
        let queue = events.handle();
        let manager: ExtBackgroundEffectManagerV1 = globals.bind(&queue, 1..=1, ()).ok()?;
        let compositor = globals.bind(&queue, 1..=6, ()).ok()?;
        let mut answers = Answers::default();
        events.roundtrip(&mut answers).ok()?;
        if !answers.blurs {
            return None;
        }
        let effect = manager.get_background_effect(&surface, &queue, ());
        // The connection closes before the program ends, and nothing here may outlive it. So none of
        // it gets cleaned up, which the compositor does anyway.
        std::mem::forget(events);
        Some(Box::leak(Box::new(Self {
            connection,
            queue,
            compositor,
            effect,
        })))
    }

    /// Blurs what is behind a window of this size with round corners, from its next frame on.
    pub fn cover(&self, size: Size, radius: f32) {
        let region = self.compositor.create_region(&self.queue, ());
        let (width, height) = (size.width as i32, size.height as i32);
        let radius = radius.round() as i32;
        region.add(0, radius, width, height - 2 * radius);
        for row in 0..radius {
            let inset = inset(row, radius);
            region.add(inset, row, width - 2 * inset, 1);
            region.add(inset, height - 1 - row, width - 2 * inset, 1);
        }
        self.effect.set_blur_region(Some(&region));
        region.destroy();
        self.send();
    }

    pub fn clear(&self) {
        self.effect.set_blur_region(None);
        self.send();
    }

    fn send(&self) {
        if let Err(why) = self.connection.flush() {
            eprintln!("What is behind the window stays as it is: {why}");
        }
    }
}

/// How far a round corner takes away from a row, counted from the edge
fn inset(row: i32, radius: i32) -> i32 {
    let radius = radius as f32;
    let up = radius - row as f32 - 0.5;
    (radius - (radius * radius - up * up).max(0.0).sqrt()).ceil() as i32
}

impl Dispatch<ExtBackgroundEffectManagerV1, ()> for Answers {
    fn event(
        answers: &mut Self,
        _: &ExtBackgroundEffectManagerV1,
        event: ext_background_effect_manager_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_background_effect_manager_v1::Event::Capabilities {
            flags: WEnum::Value(can),
        } = event
        {
            answers.blurs = can.contains(Capability::Blur);
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Answers {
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

delegate_noop!(Answers: ignore WlCompositor);
delegate_noop!(Answers: ignore WlRegion);
delegate_noop!(Answers: ignore ExtBackgroundEffectSurfaceV1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corners_are_round() {
        assert_eq!(inset(0, 14), 11);
        assert_eq!(inset(13, 14), 1);
        assert_eq!(inset(0, 1), 1);
    }
}
