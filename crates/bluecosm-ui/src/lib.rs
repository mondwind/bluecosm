// SPDX-License-Identifier: GPL-3.0-only
//! Shared iced design kit, widgets, UI services, and `common` i18n domain for Bluecosm.

pub mod apps;
pub mod danger;
pub mod defaults;
pub mod i18n;
pub mod kit;
pub mod look;
pub mod motion;
pub mod pictures;
pub mod services;
pub mod themes;
pub mod title_bar;
mod weights;
pub mod widgets;

pub use bluecosm_core::icon::Icon;
pub use i18n::format_system_error;
