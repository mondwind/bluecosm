//! How bright the screen and the light of the keyboard are, as soon as that changes. `system` tells too,
//! but gathers changes first, which would be late for somebody who holds down a key.

use futures::{
    Stream, StreamExt, future,
    stream::{self, BoxStream},
};

use crate::bus;
use crate::hardware::system;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Level {
    /// In percent
    Screen(u32),
    /// The step, and how many there are
    Keyboard(u32, u32),
}

/// Both as they are, and whenever they change. A computer without one of them never tells about it.
pub fn follow() -> impl Stream<Item = Level> {
    let screen = stream::once(screen()).filter_map(async |all| all.ok());
    let keyboard = stream::once(keyboard()).filter_map(async |all| all.ok());
    stream::select(screen.flatten(), keyboard.flatten())
}

async fn screen() -> zbus::Result<BoxStream<'static, Level>> {
    let daemon = system::daemon(&bus::session().await?).await?;
    let max: i32 = daemon.get_property("MaxDisplayBrightness").await?;
    let changes = daemon.receive_property_changed::<i32>("DisplayBrightness");
    let levels = changes.await.filter_map(move |change| async move {
        let now = change.get().await.ok()?;
        Some(Level::Screen(system::to_percent(now, max)?))
    });
    Ok(levels.boxed())
}

async fn keyboard() -> zbus::Result<BoxStream<'static, Level>> {
    let light = system::keyboard_light(&bus::system().await?).await?;
    let max: i32 = light.call("GetMaxBrightness", &()).await?;
    let now: i32 = light.call("GetBrightness", &()).await?;
    let level = move |now: i32| Level::Keyboard(now.clamp(0, max) as u32, max.max(0) as u32);
    let changes = light.receive_signal("BrightnessChanged").await?;
    let changes = changes.filter_map(move |change| {
        let now = change.body().deserialize::<i32>().ok();
        future::ready(now.map(level))
    });
    Ok(stream::iter([level(now)]).chain(changes).boxed())
}
