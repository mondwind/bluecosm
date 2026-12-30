// SPDX-License-Identifier: GPL-3.0-only
//! Shared GUI-free system backends for Bluecosm.

pub mod attempt;
pub mod bus;
pub mod config;
pub mod desktop;
pub mod hardware;
pub mod icon;
pub mod locale;
pub mod randr;
pub mod single;
pub mod system;
pub mod theme;
pub mod watch;

/// Linear interpolation helper shared across GUI-free modules.
#[inline]
pub fn mix(from: f32, to: f32, progress: f32) -> f32 {
    from + (to - from) * progress
}
