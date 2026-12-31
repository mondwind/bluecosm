// SPDX-License-Identifier: GPL-3.0-only
//! `shell` Fluent domain embedded at compile time.

use std::sync::LazyLock;

use bluecosm_core::{
    desktop::{
        hub_config::Tab,
        panel::{Applet, Place},
    },
    locale::weather::Sky,
};
use bluecosm_ui::widgets::hub::Spot;
use i18n_embed::{fluent::FluentLanguageLoader, unic_langid::LanguageIdentifier};
use rust_embed::RustEmbed;

#[derive(RustEmbed)]
#[folder = "i18n/"]
struct Localizations;

pub static LANGUAGE_LOADER: LazyLock<FluentLanguageLoader> = LazyLock::new(|| {
    let fallback: LanguageIdentifier = "en".parse().expect("valid langid");
    let loader = FluentLanguageLoader::new("shell", fallback);
    let requested = bluecosm_ui::i18n::requested_languages(|k| std::env::var(k).ok());
    if let Err(err) = i18n_embed::select(&loader, &Localizations, &requested) {
        eprintln!("i18n(shell): failed to select language: {err}");
    }
    // Must be called after `select` loads the bundles; otherwise it is a no-op.
    loader.set_use_isolating(false);
    loader
});

/// Eagerly initializes the `common` and `shell` loaders before any `view()` call so debug builds
/// never read Fluent files from disk during rendering.
pub fn init() {
    bluecosm_ui::i18n::init();
    let _ = LazyLock::force(&LANGUAGE_LOADER);
}

/// Builds a fresh `shell` loader pinned to `lang` (for locale-independent unit tests).
pub fn loader_for(lang: &str) -> FluentLanguageLoader {
    let fallback: LanguageIdentifier = "en".parse().expect("valid langid");
    let requested: LanguageIdentifier = lang.parse().expect("valid test langid");
    let loader = FluentLanguageLoader::new("shell", fallback);
    i18n_embed::select(&loader, &Localizations, &[requested]).expect("select test locale");
    loader.set_use_isolating(false);
    loader
}

/// Look up a localized string from the `shell` Fluent domain.
#[macro_export]
macro_rules! fl {
    ($message_id:literal) => {
        bluecosm_ui::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id))
    };
    ($message_id:literal, $($args:tt)*) => {
        bluecosm_ui::i18n::maybe_pseudo(i18n_embed_fl::fl!($crate::i18n::LANGUAGE_LOADER, $message_id, $($args)*))
    };
}

pub fn applet_label(applet: Applet) -> String {
    match applet {
        Applet::Workspaces => crate::fl!("panel-applet-workspaces"),
        Applet::Centre => crate::fl!("panel-applet-hub"),
        Applet::QuickMenu => crate::fl!("panel-applet-quick-menu"),
        Applet::Applications => crate::fl!("panel-applet-applications"),
        Applet::Launcher => crate::fl!("panel-applet-launcher"),
        Applet::Overview => crate::fl!("panel-applet-overview"),
        Applet::AppList => crate::fl!("panel-applet-app-list"),
        Applet::Minimized => crate::fl!("panel-applet-minimized"),
        Applet::Tiling => crate::fl!("panel-applet-tiling"),
        Applet::StatusArea => crate::fl!("panel-applet-status-area"),
        Applet::InputSource => crate::fl!("panel-applet-input-source"),
        Applet::ScreenKeyboard => crate::fl!("panel-applet-screen-keyboard"),
        Applet::Accessibility => crate::fl!("panel-applet-accessibility"),
        Applet::DateTime => crate::fl!("panel-applet-date-time"),
        Applet::Notifications => crate::fl!("panel-applet-notifications"),
        Applet::Network => crate::fl!("panel-applet-network"),
        Applet::Bluetooth => crate::fl!("panel-applet-bluetooth"),
        Applet::Sound => crate::fl!("panel-applet-sound"),
        Applet::Battery => crate::fl!("panel-applet-battery"),
        Applet::Power => crate::fl!("panel-applet-power"),
        Applet::WindowName => crate::fl!("panel-applet-window-name"),
        Applet::SystemLoad => crate::fl!("panel-applet-system-load"),
        Applet::Clipboard => crate::fl!("panel-applet-clipboard"),
        Applet::StayAwake => crate::fl!("panel-applet-stay-awake"),
    }
}

pub fn place_label(place: Place) -> String {
    match place {
        Place::FarLeft => crate::fl!("panel-place-far-left"),
        Place::LeftOfCentre => crate::fl!("panel-place-left-of-hub"),
        Place::Middle => crate::fl!("panel-place-middle"),
        Place::RightOfCentre => crate::fl!("panel-place-right-of-hub"),
        Place::FarRight => crate::fl!("panel-place-far-right"),
        Place::WithMenu => crate::fl!("panel-place-with-menu"),
    }
}

pub fn tab_label(tab: Tab) -> String {
    match tab {
        Tab::Music => crate::fl!("panel-hub-tab-music"),
        Tab::Weather => crate::fl!("panel-hub-tab-weather"),
        Tab::Timer => crate::fl!("panel-hub-tab-timer"),
        Tab::Todo => crate::fl!("panel-hub-tab-todo"),
        Tab::Shelf => crate::fl!("panel-hub-tab-shelf"),
        Tab::Bluetooth => crate::fl!("panel-hub-tab-bluetooth"),
        Tab::Calendar => crate::fl!("panel-hub-tab-calendar"),
    }
}

pub fn spot_label(spot: Spot) -> String {
    match spot {
        Spot::Tab(tab) => tab_label(tab),
        Spot::Settings => crate::fl!("panel-hub-settings"),
    }
}

pub fn sky_label(sky: Sky) -> String {
    match sky {
        Sky::Clear => crate::fl!("panel-hub-weather-sky-clear"),
        Sky::Partly => crate::fl!("panel-hub-weather-sky-partly"),
        Sky::Cloudy => crate::fl!("panel-hub-weather-sky-cloudy"),
        Sky::Fog => crate::fl!("panel-hub-weather-sky-fog"),
        Sky::Rain => crate::fl!("panel-hub-weather-sky-rain"),
        Sky::Snow => crate::fl!("panel-hub-weather-sky-snow"),
        Sky::Storm => crate::fl!("panel-hub-weather-sky-storm"),
    }
}
