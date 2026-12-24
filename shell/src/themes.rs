//! COSMIC's theme in use, and when it changes.

use std::{fs, time::SystemTime};

use cosmic_config::{Config, CosmicConfigEntry};
use cosmic_theme::{Theme, ThemeBuilder, ThemeMode};

use crate::{
    config::user_folder,
    kit::{Colors, colors},
    look::{self, color},
};

/// When the files of the themes last changed
pub type Changed = [Option<SystemTime>; 5];

pub fn is_dark() -> bool {
    let mode = ThemeMode::config().map(|mode| ThemeMode::get_entry(&mode));
    mode.map_or(true, |mode| mode.unwrap_or_else(|(_, mode)| mode).is_dark)
}

/// The look of the theme for dark or for light mode
pub fn look(dark: bool) -> Colors {
    read(dark).unwrap_or_else(|why| {
        eprintln!("The theme can't be read: {why}");
        colors(dark)
    })
}

fn read(dark: bool) -> Result<Colors, cosmic_config::Error> {
    let (theme, parts): (Config, Config) = if dark {
        (Theme::dark_config()?, ThemeBuilder::dark_config()?)
    } else {
        (Theme::light_config()?, ThemeBuilder::light_config()?)
    };
    let theme = Theme::get_entry(&theme).unwrap_or_else(|(_, theme)| theme);
    let mut parts = ThemeBuilder::get_entry(&parts).unwrap_or_else(|(_, parts)| parts);
    // A theme can come without its parts, and then these are still in the theme itself
    parts.accent = Some(theme.accent.base.color);
    parts.bg_color = Some(theme.bg_color());
    parts.destructive = Some(theme.destructive.base.color);
    parts.success = Some(theme.success.base.color);
    parts.warning = Some(theme.warning.base.color);
    parts.corner_radii = theme.corner_radii;
    parts.spacing = theme.spacing;
    parts.gaps = theme.gaps;
    let sidebar = parts.primary_container_bg.map(color);
    Ok(look::of(&parts.build(), sidebar))
}

/// To know whether to read them again
pub fn changed() -> Changed {
    let ids = [
        ("com.system76.CosmicTheme.Dark", 2),
        ("com.system76.CosmicTheme.Dark.Builder", 2),
        ("com.system76.CosmicTheme.Light", 2),
        ("com.system76.CosmicTheme.Light.Builder", 2),
        ("com.system76.CosmicTheme.Mode", 1),
    ];
    let root = user_folder().join("cosmic");
    ids.map(|(id, version)| {
        let folder = root.join(id).join(format!("v{version}"));
        fs::metadata(folder).ok()?.modified().ok()
    })
}
