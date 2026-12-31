// SPDX-License-Identifier: GPL-3.0-only
//! `settings` Fluent domain embedded at compile time.

use std::sync::LazyLock;

use i18n_embed::{fluent::FluentLanguageLoader, unic_langid::LanguageIdentifier};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let fallback: LanguageIdentifier = "en".parse().expect("valid langid");
    let loader = FluentLanguageLoader::new("settings", fallback);
    let requested = bluecosm_ui::i18n::requested_languages(|k| std::env::var(k).ok());
    if let Err(err) = i18n_embed::select(&loader, &Localizations, &requested) {
        eprintln!("i18n(settings): failed to select language: {err}");
    }
    // Must be called after `select` loads the bundles; otherwise it is a no-op.
    loader.set_use_isolating(false);
    loader
});

/// Eagerly initializes the `common` and `settings` loaders before any `view()` call so debug
/// builds never read Fluent files from disk during rendering.
pub fn init() {
    bluecosm_ui::i18n::init();
    let _ = LazyLock::force(&LANGUAGE_LOADER);
}

/// Look up a localized string from the `settings` Fluent domain.
#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {
        bluecosm_ui::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id))
    };
    ($message_id:literal, $($args:tt)*) => {
        bluecosm_ui::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args)*))
    };
}
