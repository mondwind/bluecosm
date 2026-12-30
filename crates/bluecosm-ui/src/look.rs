// SPDX-License-Identifier: GPL-3.0-only
//! Iced color conversions around `bluecosm_core::theme::palette`.

use cosmic_theme::{
    BlurStrength, Theme,
    palette::{Srgb, Srgba},
};
use iced::Color;

use crate::kit::Colors;

pub use bluecosm_core::theme::palette::{Rgba, stock};

pub fn color(color: impl Into<Srgba>) -> Color {
    let color = color.into();
    Color::from_rgba(color.red, color.green, color.blue, color.alpha)
}

pub fn srgb(color: Color) -> Srgb {
    Srgb::new(color.r, color.g, color.b)
}

pub fn rgba(color: Color) -> Rgba {
    Rgba {
        r: color.r,
        g: color.g,
        b: color.b,
        a: color.a,
    }
}

pub fn to_iced(c: Rgba) -> Color {
    Color::from_rgba(c.r, c.g, c.b, c.a)
}

/// Whether two colours look the same. They go through files with fewer digits.
pub fn same(one: Color, other: Color) -> bool {
    one.into_rgba8() == other.into_rgba8()
}

/// The accent colour of a theme, or None while it is COSMIC's own
pub fn accent(theme: &Theme) -> Option<Color> {
    bluecosm_core::theme::palette::accent(theme).map(to_iced)
}

/// `sidebar` is the colour for containers, if the theme sets one.
pub fn of(theme: &Theme, sidebar: Option<Color>) -> Colors {
    bluecosm_core::theme::palette::palette_of(theme, sidebar.map(rgba)).into()
}

/// How strongly a theme blurs what is behind it, from 0 to 13
pub fn strength(blur: BlurStrength) -> u32 {
    blur as u32
}
