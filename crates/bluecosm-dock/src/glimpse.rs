//! Small pictures of windows, as they are right now. The compositor makes them, also of windows that
//! are behind others.

use std::{
    fs::File,
    io::{Read as _, Seek as _, SeekFrom},
    os::fd::AsFd as _,
    time::{Duration, Instant},
};

use iced::widget::image::Handle;
use image::{RgbaImage, imageops::FilterType};
use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    fs::{MemfdFlags, ftruncate, memfd_create},
};
use wayland_client::{
    Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop, event_created_child,
    globals::{GlobalListContents, registry_queue_init},
    protocol::{
        wl_buffer::WlBuffer,
        wl_registry::{self, WlRegistry},
        wl_shm::{Format, WlShm},
        wl_shm_pool::WlShmPool,
    },
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    image_capture_source::v1::client::{
        ext_foreign_toplevel_image_capture_source_manager_v1::ExtForeignToplevelImageCaptureSourceManagerV1,
        ext_image_capture_source_v1::ExtImageCaptureSourceV1,
    },
    image_copy_capture::v1::client::{
        ext_image_copy_capture_frame_v1::{self, ExtImageCopyCaptureFrameV1},
        ext_image_copy_capture_manager_v1::{ExtImageCopyCaptureManagerV1, Options},
        ext_image_copy_capture_session_v1::{self, ExtImageCopyCaptureSessionV1},
    },
};

/// How long all of it may take. A window that draws nothing never gets a picture.
const LONGEST: Duration = Duration::from_millis(1500);

/// Pictures of these windows, by their `desk::Window::identifier`, that cover `size` at least. It
/// takes a moment. Windows without one are left out.
pub fn take(windows: &[String], size: (u32, u32)) -> Vec<(String, Handle)> {
    let mut found = Vec::new();
    if let Err(why) = try_to_take(windows, size, &mut found) {
        eprintln!("Not all windows have a picture: {why}");
    }
    found
}

fn try_to_take(
    windows: &[String],
    size: (u32, u32),
    found: &mut Vec<(String, Handle)>,
) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events): (_, EventQueue<Taking>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let shm: WlShm = globals.bind(&queue, 1..=1, ())?;
    let sources: ExtForeignToplevelImageCaptureSourceManagerV1 = globals.bind(&queue, 1..=1, ())?;
    let manager: ExtImageCopyCaptureManagerV1 = globals.bind(&queue, 1..=1, ())?;
    let _: ExtForeignToplevelListV1 = globals.bind(&queue, 1..=1, ())?;
    let mut taking = Taking::default();
    // The windows, and then their names
    events.roundtrip(&mut taking)?;
    events.roundtrip(&mut taking)?;
    let end = Instant::now() + LONGEST;
    for (handle, name) in std::mem::take(&mut taking.windows) {
        if !windows.contains(&name) {
            continue;
        }
        let source = sources.create_source(&handle, &queue, ());
        let session = manager.create_session(&source, Options::empty(), &queue, ());
        taking.shot = Shot::default();
        wait(&connection, &mut events, &mut taking, end, |shot| {
            shot.is_known || shot.has_failed
        })?;
        if let (Some(area), Some(format), false) =
            (taking.shot.size, taking.shot.format, taking.shot.has_failed)
        {
            let picture = shoot(
                (&connection, &mut events, &mut taking),
                (&shm, &session),
                (area, format),
                end,
            )?;
            found.extend(picture.map(|picture| (name, small(&picture, size))));
        }
        session.destroy();
        source.destroy();
    }
    Ok(())
}

fn shoot(
    (connection, events, taking): (&Connection, &mut EventQueue<Taking>, &mut Taking),
    (shm, session): (&WlShm, &ExtImageCopyCaptureSessionV1),
    ((width, height), format): ((u32, u32), Format),
    end: Instant,
) -> Result<Option<RgbaImage>, Box<dyn std::error::Error>> {
    let queue = events.handle();
    let length = width as usize * height as usize * 4;
    let mut memory = File::from(memfd_create("bluecosm-glimpse", MemfdFlags::CLOEXEC)?);
    ftruncate(&memory, length as u64)?;
    let pool = shm.create_pool(memory.as_fd(), length.try_into()?, &queue, ());
    let (wide, high) = (width.try_into()?, height.try_into()?);
    let buffer = pool.create_buffer(0, wide, high, wide * 4, format, &queue, ());
    let frame = session.create_frame(&queue, ());
    frame.attach_buffer(&buffer);
    frame.damage_buffer(0, 0, wide, high);
    frame.capture();
    wait(connection, events, taking, end, |shot| {
        shot.is_ready || shot.has_failed
    })?;
    let picture = if taking.shot.is_ready {
        let mut bytes = vec![0; length];
        memory.seek(SeekFrom::Start(0))?;
        memory.read_exact(&mut bytes)?;
        let is_opaque = matches!(format, Format::Xrgb8888 | Format::Xbgr8888);
        let is_blue_first = matches!(format, Format::Xrgb8888 | Format::Argb8888);
        for pixel in bytes.as_chunks_mut::<4>().0 {
            if is_blue_first {
                pixel.swap(0, 2);
            }
            if is_opaque {
                pixel[3] = 255;
            }
        }
        RgbaImage::from_raw(width, height, bytes)
    } else {
        None
    };
    frame.destroy();
    buffer.destroy();
    pool.destroy();
    Ok(picture)
}

/// Waits for news from the compositor until this is so, but not for ever.
fn wait(
    connection: &Connection,
    events: &mut EventQueue<Taking>,
    taking: &mut Taking,
    end: Instant,
    is_so: impl Fn(&Shot) -> bool,
) -> Result<(), Box<dyn std::error::Error>> {
    loop {
        events.dispatch_pending(taking)?;
        if is_so(&taking.shot) {
            return Ok(());
        }
        connection.flush()?;
        let Some(guard) = events.prepare_read() else {
            continue;
        };
        let left = end.saturating_duration_since(Instant::now());
        let left = Timespec::try_from(left)?;
        let count = {
            let connection = guard.connection_fd();
            poll(&mut [PollFd::new(&connection, PollFlags::IN)], Some(&left))?
        };
        if count == 0 {
            return Err("it took too long".into());
        }
        guard.read()?;
    }
}

/// The picture, just large enough to cover this
fn small(picture: &RgbaImage, (width, height): (u32, u32)) -> Handle {
    let share = |has: u32, wants: u32| wants as f32 / has.max(1) as f32;
    let share = share(picture.width(), width).max(share(picture.height(), height));
    if share >= 1.0 {
        return Handle::from_rgba(
            picture.width(),
            picture.height(),
            picture.clone().into_raw(),
        );
    }
    let side = |has: u32| ((has as f32 * share).round() as u32).max(1);
    let (width, height) = (side(picture.width()), side(picture.height()));
    let small = image::imageops::resize(picture, width, height, FilterType::Triangle);
    Handle::from_rgba(width, height, small.into_raw())
}

#[derive(Debug, Default)]
struct Taking {
    windows: Vec<(ExtForeignToplevelHandleV1, String)>,
    shot: Shot,
}

/// What is known about the picture that it waits for
#[derive(Debug, Default)]
struct Shot {
    size: Option<(u32, u32)>,
    format: Option<Format>,
    is_known: bool,
    is_ready: bool,
    has_failed: bool,
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            taking.windows.push((toplevel, String::new()));
        }
    }

    event_created_child!(Taking, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_handle_v1::Event::Identifier { identifier } = event {
            let mut windows = taking.windows.iter_mut();
            if let Some((_, name)) = windows.find(|(known, _)| known == handle) {
                *name = identifier;
            }
        }
    }
}

impl Dispatch<ExtImageCopyCaptureSessionV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &ExtImageCopyCaptureSessionV1,
        event: ext_image_copy_capture_session_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_image_copy_capture_session_v1::Event;
        let shot = &mut taking.shot;
        match event {
            Event::BufferSize { width, height } => shot.size = Some((width, height)),
            Event::ShmFormat {
                format: WEnum::Value(format),
            } => {
                let known = [
                    Format::Argb8888,
                    Format::Xrgb8888,
                    Format::Abgr8888,
                    Format::Xbgr8888,
                ];
                if known.contains(&format) && shot.format.is_none() {
                    shot.format = Some(format);
                }
            }
            Event::Done => shot.is_known = true,
            Event::Stopped => shot.has_failed = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtImageCopyCaptureFrameV1, ()> for Taking {
    fn event(
        taking: &mut Self,
        _: &ExtImageCopyCaptureFrameV1,
        event: ext_image_copy_capture_frame_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ext_image_copy_capture_frame_v1::Event::Ready => taking.shot.is_ready = true,
            ext_image_copy_capture_frame_v1::Event::Failed { .. } => taking.shot.has_failed = true,
            _ => {}
        }
    }
}

impl Dispatch<WlRegistry, GlobalListContents> for Taking {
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

delegate_noop!(Taking: ignore WlShm);
delegate_noop!(Taking: ignore WlBuffer);
delegate_noop!(Taking: WlShmPool);
delegate_noop!(Taking: ExtImageCaptureSourceV1);
delegate_noop!(Taking: ExtForeignToplevelImageCaptureSourceManagerV1);
delegate_noop!(Taking: ExtImageCopyCaptureManagerV1);
