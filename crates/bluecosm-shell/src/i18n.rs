// SPDX-License-Identifier: GPL-3.0-only
//! `shell` Fluent domain embedded at compile time.

use std::sync::LazyLock;

use i18n_embed::{fluent::FluentLanguageLoader, unic_langid::LanguageIdentifier};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let fallback: LanguageIdentifier = "en".parse().expect("valid langid");
    let loader = FluentLanguageLoader::new("shell", fallback);
    loader.set_use_isolating(false);
    let requested = bluecosm_ui::i18n::requested_languages(|k| std::env::var(k).ok());
    if let Err(err) = i18n_embed::select(&loader, &Localizations, &requested) {
        eprintln!("i18n(shell): failed to select language: {err}");
    }
    loader
});

/// Look up a localized string from the `shell` Fluent domain.
#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {
        bluecosm_ui::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id))
    };
    ($message_id:literal, $($args:expr),* $(,)?) => {
        bluecosm_ui::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args),*))
    };
}

pub fn panel_time_settings() -> String {
    crate::fl!("panel-time-settings")
}

pub fn panel_today() -> String {
    crate::fl!("panel-today")
}

pub fn dock_launcher_home() -> String {
    crate::fl!("dock-launcher-home")
}

pub fn dock_launcher_changed_today() -> String {
    crate::fl!("dock-launcher-changed-today")
}

pub fn dock_launcher_changed_yesterday() -> String {
    crate::fl!("dock-launcher-changed-yesterday")
}

pub fn dock_launcher_modified(folder: &str, when: &str) -> String {
    crate::fl!("dock-launcher-modified", folder = folder, when = when)
}

pub fn lock_enter_password() -> String {
    crate::fl!("lock-enter-password")
}
