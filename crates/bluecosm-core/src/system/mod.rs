// SPDX-License-Identifier: GPL-3.0-only
//! System management backends (updates, optional apps, cleanup, Flatpak, machine info, auto-login).

pub mod auto_login;
pub mod extras;
pub mod flatpak;
pub mod leftovers;
pub mod machine;
pub mod updates;
