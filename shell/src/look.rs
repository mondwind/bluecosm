//! How Bluecosm's screens look under the theme in use. A theme that keeps COSMIC's own colours gets
//! Bluecosm's instead, and what someone has changed about it shows here like everywhere else.

use std::sync::LazyLock;

use cosmic_config::{Config, CosmicConfigEntry};
use cosmic_theme::{
    BlurStrength, DARK_THEME_ID, Density, LIGHT_THEME_ID, Roundness, Theme,
    palette::{FromColor as _, Oklch, Srgb, Srgba},
};
use iced::Color;

use crate::{
    kit::{Colors, colors, font},
    switch::between,
};

/// COSMIC's themes as they come, the dark one first
static STOCK: LazyLock<[Theme; 2]> = LazyLock::new(|| {
    [DARK_THEME_ID, LIGHT_THEME_ID].map(|id| {
        let theme = Config::system(id, Theme::VERSION).ok().map(|config| {
            // Newer settings aren't in the files yet, and have their defaults here
            Theme::get_entry(&config).unwrap_or_else(|(_, theme)| theme)
        });
        match theme {
            Some(theme) if theme.is_dark == (id == DARK_THEME_ID) => theme,
            _ if id == DARK_THEME_ID => Theme::dark_default(),
            _ => Theme::light_default(),
        }
    })
});

pub fn stock(dark: bool) -> &'static Theme {
    &STOCK[usize::from(!dark)]
}

pub fn color(color: impl Into<Srgba>) -> Color {
    let color = color.into();
    Color::from_rgba(color.red, color.green, color.blue, color.alpha)
}

pub fn srgb(color: Color) -> Srgb {
    Srgb::new(color.r, color.g, color.b)
}

/// Whether two colours look the same. They go through files with fewer digits.
pub fn same(one: Color, other: Color) -> bool {
    one.into_rgba8() == other.into_rgba8()
}

/// The accent colour of a theme, or None while it is COSMIC's own
pub fn accent(theme: &Theme) -> Option<Color> {
    let accent = color(theme.accent.base);
    let own = color(stock(theme.is_dark).accent.base);
    (!same(accent, own)).then_some(accent)
}

/// `sidebar` is the colour for containers, if the theme sets one.
pub fn of(theme: &Theme, sidebar: Option<Color>) -> Colors {
    let dark = theme.is_dark;
    let stock = stock(dark);
    let mut kit = colors(dark);

    let surface = color(theme.bg_color());
    let new_surface = !same(surface, color(stock.bg_color()));
    if new_surface {
        kit.surface = surface;
    }
    if new_surface || theme.text_tint.is_some() {
        kit.text = color(theme.on_bg_color());
        // As far from the surface as they are in Bluecosm's own colours
        let ink = |share| between(kit.surface, kit.text, share);
        let shares = if dark {
            [0.62, 0.095, 0.055, 0.095, 0.49]
        } else {
            [0.66, 0.1, 0.045, 0.07, 0.5]
        };
        [kit.quiet, kit.line, kit.hover, kit.off, kit.dots] = shares.map(ink);
        kit.danger_tint = between(kit.surface, kit.danger, if dark { 0.16 } else { 0.1 });
    }
    if let Some(tint) = theme.control_tint {
        [kit.hover, kit.off] = [kit.hover, kit.off].map(|color| tinted(color, tint));
    }

    if let Some(accent) = accent(theme) {
        kit.accent = theme.accent_text.map_or(accent, color);
    }
    kit.tint = between(kit.surface, kit.accent, if dark { 0.17 } else { 0.12 });
    kit.track = between(kit.surface, kit.accent, 0.34);
    kit.sidebar = sidebar;

    [kit.window_radius, kit.radius, kit.round] = match Roundness::from(theme.corner_radii) {
        Roundness::Round => [14.0, 8.0, 16.0],
        Roundness::SlightlyRound => [8.0, 5.0, 8.0],
        Roundness::Square => [2.0, 2.0, 2.0],
    };
    [kit.side_row, kit.row] = match Density::from(theme.spacing) {
        Density::Compact => [28.0, 38.0],
        Density::Standard => [31.0, 44.0],
        Density::Spacious => [35.0, 52.0],
    };
    if theme.font.family != stock.font.family {
        kit.font = font(&theme.font.family);
    }
    if theme.frosted_windows {
        kit.glass = theme.alpha_map.blurred_alpha(theme.frosted);
    }
    kit
}

/// The colour with the hue of another, as COSMIC does it for its controls
fn tinted(from: Color, tint: Srgb) -> Color {
    let mut mixed = Oklch::from_color(srgb(from));
    let tint = Oklch::from_color(tint);
    mixed.hue = tint.hue;
    mixed.chroma = tint.chroma.min(0.05);
    color(Srgb::from_color(mixed))
}

/// How strongly a theme blurs what is behind it, from 0 to 13
pub fn strength(blur: BlurStrength) -> u32 {
    blur as u32
}
