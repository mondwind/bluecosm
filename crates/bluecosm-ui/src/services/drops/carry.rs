//! What is dragged out of the panel: the list of files or what was copied, and the picture at the pointer.

use crate::kit::IconExt as _;
use std::{
    collections::HashMap,
    io::Write as _,
    os::fd::{AsFd as _, OwnedFd},
    path::PathBuf,
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
    },
    thread,
    time::Duration,
};

use iced::{Color, widget::image::Handle};
use image::{RgbaImage, imageops::FilterType};
use resvg::{
    tiny_skia::{self, Pixmap},
    usvg,
};
use rustix::fs::{MemfdFlags, OFlags};
use wayland_client::{
    Connection, Dispatch, QueueHandle, delegate_noop,
    protocol::{
        wl_buffer::WlBuffer,
        wl_compositor::WlCompositor,
        wl_data_device::WlDataDevice,
        wl_data_device_manager::{DndAction, WlDataDeviceManager},
        wl_data_source::{self, WlDataSource},
        wl_shm::{self, WlShm},
        wl_shm_pool::WlShmPool,
        wl_surface::WlSurface,
    },
};
use zbus::Proxy;

use super::{AT_ONCE, Event, Listener};
use crate::kit::Icon;
use crate::services::clips::Forms;

/// Apps in a sandbox can't open what is in a list of files. They ask for a key instead, and get the
/// files for it from the portal.
const KEYS: [&str; 2] = [
    "application/vnd.portal.filetransfer",
    "application/vnd.portal.files",
];
/// How long an app has to use its key
const FETCHES: Duration = Duration::from_secs(60);
/// The picture at the pointer. It is drawn twice as large, for sharp displays.
const SIZE: u32 = 60;
const SCALE: u32 = 2;
const RADIUS: f32 = 14.0;
const ICON: f32 = 26.0;

#[derive(Debug, Clone)]
pub(super) struct Press {
    pub serial: u32,
    pub surface: WlSurface,
}

/// What is pressed and dragged now
#[derive(Debug, Clone, Default)]
pub(super) struct Held {
    pub press: Arc<Mutex<Option<Press>>>,
    pub is_carried: Arc<AtomicBool>,
}

/// What shows at the pointer: a picture or a symbol, with the colours behind and of the symbol
pub struct Look {
    pub picture: Option<Handle>,
    pub icon: Icon,
    pub surface: Color,
    pub ink: Color,
}

/// Drags things out of the panel. It can be copied freely.
#[derive(Debug, Clone)]
pub struct Hand {
    pub(super) connection: Connection,
    pub(super) manager: WlDataDeviceManager,
    pub(super) device: WlDataDevice,
    pub(super) compositor: WlCompositor,
    pub(super) memory: WlShm,
    pub(super) queue: QueueHandle<Listener>,
    pub(super) held: Held,
}

/// What an app can ask for once something is dropped on it
pub(super) struct Load {
    forms: Forms,
    files: Vec<PathBuf>,
    icon: Option<WlSurface>,
}

impl Hand {
    pub fn carry_files(&self, files: Vec<PathBuf>, look: &Look) -> bool {
        self.carry(Forms::of_files(&files), files, look)
    }

    pub fn carry_forms(&self, forms: Forms, look: &Look) -> bool {
        self.carry(forms, Vec::new(), look)
    }

    /// Starts to drag, and says whether that worked. The pointer has to be pressed.
    fn carry(&self, forms: Forms, files: Vec<PathBuf>, look: &Look) -> bool {
        let press = self.held.press.lock();
        let press = press.unwrap_or_else(PoisonError::into_inner).take();
        let Some(press) = press else {
            return false;
        };
        let icon = self.compositor.create_surface(&self.queue, ());
        let picture = look.draw().and_then(|drawn| self.buffer(&drawn));
        let mut kinds: Vec<String> = forms.kinds().map(str::to_owned).collect();
        if !files.is_empty() {
            // Those that can use a key take it, wherever it is in the list
            kinds.extend(KEYS.map(str::to_owned));
        }
        let load = Load {
            forms,
            files,
            icon: Some(icon.clone()),
        };
        let source = self.manager.create_data_source(&self.queue, load);
        for kind in kinds {
            source.offer(kind);
        }
        source.set_actions(DndAction::Copy);
        self.held.is_carried.store(true, Ordering::SeqCst);
        self.device
            .start_drag(Some(&source), &press.surface, Some(&icon), press.serial);
        if let Some(picture) = picture {
            // The pointer is in its middle
            let half = -(SIZE as i32) / 2;
            icon.set_buffer_scale(SCALE as i32);
            icon.attach(Some(&picture), half, half);
            icon.damage(0, 0, i32::MAX, i32::MAX);
            icon.commit();
        }
        if let Err(why) = self.connection.flush() {
            eprintln!("Nothing can be dragged: {why}");
        }
        true
    }

    fn buffer(&self, drawn: &[u8]) -> Option<WlBuffer> {
        let side = (SIZE * SCALE) as i32;
        let file = rustix::fs::memfd_create("bluecosm-drag", MemfdFlags::CLOEXEC);
        let file = file.map(std::fs::File::from).and_then(|mut file| {
            let written = file.write_all(drawn);
            written.map(|()| file).map_err(|_| rustix::io::Errno::IO)
        });
        let file = file
            .inspect_err(|why| eprintln!("What is dragged can't be drawn: {why}"))
            .ok()?;
        let length = drawn.len() as i32;
        let pool = self
            .memory
            .create_pool(file.as_fd(), length, &self.queue, ());
        let format = wl_shm::Format::Argb8888;
        let buffer = pool.create_buffer(0, side, side, side * 4, format, &self.queue, ());
        pool.destroy();
        Some(buffer)
    }
}

impl Look {
    /// The pixels, as they are shared with the compositor
    fn draw(&self) -> Option<Vec<u8>> {
        let side = SIZE * SCALE;
        let mut drawn = Pixmap::new(side, side)?;
        let bounds = tiny_skia::Rect::from_xywh(0.0, 0.0, side as f32, side as f32)?;
        let shape = rounded(bounds, RADIUS * SCALE as f32)?;
        let mut paint = tiny_skia::Paint::default();
        let picture = self
            .picture
            .as_ref()
            .and_then(|picture| fill(picture, side));
        if let Some(picture) = &picture {
            paint.shader = tiny_skia::Pattern::new(
                picture.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Nearest,
                1.0,
                tiny_skia::Transform::identity(),
            );
        } else {
            let [red, green, blue, _] = self.surface.into_rgba8();
            paint.set_color_rgba8(red, green, blue, 255);
        }
        let as_is = tiny_skia::Transform::identity();
        drawn.fill_path(&shape, &paint, tiny_skia::FillRule::Winding, as_is, None);
        if picture.is_none() {
            let [red, green, blue, _] = self.ink.into_rgba8();
            let icon = String::from_utf8_lossy(self.icon.bytes());
            let icon = icon.replace("currentColor", &format!("#{red:02x}{green:02x}{blue:02x}"));
            let icon = usvg::Tree::from_str(&icon, &usvg::Options::default()).ok()?;
            let size = ICON * SCALE as f32;
            let scale = size / icon.size().width();
            let place = (side as f32 - size) / 2.0;
            let place = tiny_skia::Transform::from_scale(scale, scale).post_translate(place, place);
            resvg::render(&icon, place, &mut drawn.as_mut());
        }
        let mut pixels = drawn.take();
        // Red, green, blue and alpha become a number with alpha first, whose lowest byte is first
        for pixel in pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
        }
        Some(pixels)
    }
}

/// A picture that fills a square
fn fill(picture: &Handle, side: u32) -> Option<Pixmap> {
    let Handle::Rgba {
        width,
        height,
        pixels,
        ..
    } = picture
    else {
        return None;
    };
    let picture = RgbaImage::from_raw(*width, *height, pixels.to_vec())?;
    let picture = image::DynamicImage::from(picture);
    let picture = picture.resize_to_fill(side, side, FilterType::Triangle);
    let mut filled = Pixmap::new(side, side)?;
    let pixels = filled.pixels_mut().iter_mut();
    for (to, from) in pixels.zip(picture.into_rgba8().pixels()) {
        let [red, green, blue, alpha] = from.0;
        *to = tiny_skia::ColorU8::from_rgba(red, green, blue, alpha).premultiply();
    }
    Some(filled)
}

fn rounded(area: tiny_skia::Rect, radius: f32) -> Option<tiny_skia::Path> {
    // How far the handles of a curve are from its ends to look like a circle
    let bend = radius * (1.0 - 0.5523);
    let (left, top, right, bottom) = (area.left(), area.top(), area.right(), area.bottom());
    let mut path = tiny_skia::PathBuilder::new();
    path.move_to(left + radius, top);
    path.line_to(right - radius, top);
    path.cubic_to(right - bend, top, right, top + bend, right, top + radius);
    path.line_to(right, bottom - radius);
    path.cubic_to(
        right,
        bottom - bend,
        right - bend,
        bottom,
        right - radius,
        bottom,
    );
    path.line_to(left + radius, bottom);
    path.cubic_to(
        left + bend,
        bottom,
        left,
        bottom - bend,
        left,
        bottom - radius,
    );
    path.line_to(left, top + radius);
    path.cubic_to(left, top + bend, left + bend, top, left + radius, top);
    path.close();
    path.finish()
}

impl Dispatch<WlDataSource, Load> for Listener {
    fn event(
        listener: &mut Self,
        source: &WlDataSource,
        event: wl_data_source::Event,
        load: &Load,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type, fd } => {
                if KEYS.contains(&mime_type.as_str()) {
                    let files = load.files.clone();
                    thread::spawn(move || {
                        if let Err(why) = send_key(&files, fd) {
                            eprintln!("The files can't be handed over: {why}");
                        }
                    });
                } else if let Some(bytes) = load.forms.get(&mime_type).cloned() {
                    thread::spawn(move || {
                        // An app may stop when it has seen enough
                        let _ = std::fs::File::from(fd).write_all(&bytes);
                    });
                }
            }
            wl_data_source::Event::Cancelled | wl_data_source::Event::DndFinished => {
                source.destroy();
                if let Some(icon) = &load.icon {
                    icon.destroy();
                }
                listener.held.is_carried.store(false, Ordering::SeqCst);
                let left = listener.left.take();
                let is_over =
                    listener.offer.is_some() || left.is_some_and(|left| left.elapsed() < AT_ONCE);
                // Something else took it if it is finished
                let is_over = is_over && matches!(event, wl_data_source::Event::Cancelled);
                listener.tell(Event::Carried(is_over));
                let _ = listener.connection.flush();
            }
            _ => {}
        }
    }
}

/// Gives files to the portal, and the app the key to them.
fn send_key(files: &[PathBuf], to: OwnedFd) -> Result<(), Box<dyn std::error::Error>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    runtime.block_on(async {
        let bus = zbus::Connection::session().await?;
        let portal = Proxy::new(
            &bus,
            "org.freedesktop.portal.Documents",
            "/org/freedesktop/portal/documents",
            "org.freedesktop.portal.FileTransfer",
        )
        .await?;
        type Options = HashMap<&'static str, zbus::Variant<'static>>;
        let key: String = portal.call("StartTransfer", &(Options::new(),)).await?;
        for file in files {
            let file = rustix::fs::open(
                file,
                OFlags::PATH | OFlags::CLOEXEC,
                rustix::fs::Mode::empty(),
            )?;
            let files = vec![zbus::Fd::from(file.as_fd())];
            let () = portal
                .call("AddFiles", &(&key, files, Options::new()))
                .await?;
        }
        std::fs::File::from(to).write_all(key.as_bytes())?;
        // The key is only good for as long as this connection is there
        tokio::time::sleep(FETCHES).await;
        Ok(())
    })
}

impl Dispatch<WlBuffer, ()> for Listener {
    fn event(
        _: &mut Self,
        buffer: &WlBuffer,
        _: wayland_client::protocol::wl_buffer::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        // The compositor doesn't need it any more
        buffer.destroy();
    }
}

delegate_noop!(Listener: WlCompositor);
delegate_noop!(Listener: WlShmPool);
delegate_noop!(Listener: ignore WlShm);
delegate_noop!(Listener: ignore WlSurface);
