// SPDX-License-Identifier: GPL-3.0-only
//! GUI-free color/palette calculations and COSMIC theme file access shared by `gnome.rs` and `bluecosm-ui`.

use std::{
    fs, io,
    path::PathBuf,
    sync::{LazyLock, Mutex},
    time::SystemTime,
};

use cosmic_config::{Config, ConfigGet as _, ConfigSet as _, CosmicConfigEntry};
pub use cosmic_theme::Density;
use cosmic_theme::{
    AlphaMap, BlurStrength, DARK_THEME_ID, LIGHT_THEME_ID, Roundness, Spacing, Theme, ThemeBuilder,
    ThemeMode,
    palette::{FromColor as _, Oklch, Srgb, Srgba},
};
pub use cosmic_theme_bundle_config::Mode;
use cosmic_theme_bundle_config::Store;
use serde::{Deserialize, Serialize};

use crate::{config::Setting, mix};

pub const DEFAULT_FONT: &str = "Adwaita Sans";
/// Choices for the interface text size multiplier.
pub const TEXT_SCALES: [f32; 4] = [0.85, 1.0, 1.15, 1.3];
pub const TEXT_SCALE: Setting<f32> = Setting::new("io.github.mondwind.Bluecosm", "text_scale", 1.0);

pub fn text_scale() -> f32 {
    TEXT_SCALE.read().clamp(0.75, 1.5)
}

const TOOLKIT: &str = "com.system76.CosmicTk";
pub const DENSITY: Setting<Density> = Setting::new(TOOLKIT, "interface_density", Density::Standard);
/// COSMIC's programs take the height of their title bar from here
pub const TITLE_BAR: Setting<Density> = Setting::new(TOOLKIT, "header_size", Density::Standard);
/// Whether COSMIC gives GNOME's apps its own colours. Bluecosm does that instead, in `gnome`.
const GNOME_APPS: Setting<bool> = Setting::new(TOOLKIT, "apply_theme_global", false);
pub const CORNERS: Setting<Corners> = Setting::new(
    "com.system76.CosmicComp",
    "appearance_settings",
    Corners {
        clip_floating_windows: true,
        clip_tiled_windows: true,
        shadow_tiled_windows: false,
    },
);

/// Minimal sRGB RGBA color with no GUI dependency.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    pub const BLACK: Self = Self::rgb(0.0, 0.0, 0.0);
    pub const WHITE: Self = Self::rgb(1.0, 1.0, 1.0);

    pub const fn rgb(r: f32, g: f32, b: f32) -> Self {
        Self { r, g, b, a: 1.0 }
    }

    pub const fn hex(rgb: u32, a: f32) -> Self {
        let r = ((rgb >> 16) & 0xff) as f32 / 255.0;
        let g = ((rgb >> 8) & 0xff) as f32 / 255.0;
        let b = (rgb & 0xff) as f32 / 255.0;
        Self { r, g, b, a }
    }

    pub fn from_srgba(color: impl Into<Srgba>) -> Self {
        let color = color.into();
        Self {
            r: color.red,
            g: color.green,
            b: color.blue,
            a: color.alpha,
        }
    }

    pub fn to_srgb(self) -> Srgb {
        Srgb::new(self.r, self.g, self.b)
    }

    pub fn into_rgba8(self) -> [u8; 4] {
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        [byte(self.r), byte(self.g), byte(self.b), byte(self.a)]
    }

    pub fn same(self, other: Self) -> bool {
        self.into_rgba8() == other.into_rgba8()
    }

    pub fn between(self, to: Self, progress: f32) -> Self {
        Self {
            r: mix(self.r, to.r, progress),
            g: mix(self.g, to.g, progress),
            b: mix(self.b, to.b, progress),
            a: mix(self.a, to.a, progress),
        }
    }

    pub fn relative_luminance(self) -> f32 {
        let linear = |v: f32| {
            let v = v.clamp(0.0, 1.0);
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    pub fn to_hex(self) -> String {
        let [red, green, blue, _] = self.into_rgba8();
        format!("#{red:02x}{green:02x}{blue:02x}")
    }
}

/// Which desktop surfaces have frosted glass enabled, and the background opacity (`0.0..=1.0`)
/// when frosted glass is active.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frosted {
    pub alpha: f32,
    pub panel: bool,
    pub applets: bool,
    pub system: bool,
    pub windows: bool,
}

impl Default for Frosted {
    fn default() -> Self {
        Self {
            alpha: 1.0,
            panel: false,
            applets: false,
            system: false,
            windows: false,
        }
    }
}

/// Complete Bluecosm palette without `iced` types.
#[derive(Debug, Clone, PartialEq)]
pub struct Palette {
    pub surface: Rgba,
    pub text: Rgba,
    pub quiet: Rgba,
    pub line: Rgba,
    pub hover: Rgba,
    pub tint: Rgba,
    pub off: Rgba,
    pub dots: Rgba,
    pub accent: Rgba,
    pub track: Rgba,
    pub danger: Rgba,
    pub danger_tint: Rgba,
    pub shadow: Rgba,
    pub sidebar: Option<Rgba>,
    pub glass: f32,
    pub frosted: Frosted,
    pub font_name: String,
    pub density: Density,
    pub text_scale: f32,
    pub window_radius: f32,
    pub radius: f32,
    pub round: f32,
    pub side_row: f32,
    pub row: f32,
    pub is_narrow: bool,
}

impl Palette {
    pub fn light() -> Self {
        Self {
            surface: Rgba::hex(0xfbfaf7, 1.0),
            text: Rgba::hex(0x22211f, 1.0),
            quiet: Rgba::hex(0x6c6961, 1.0),
            line: Rgba::hex(0xe5e3de, 1.0),
            hover: Rgba::hex(0xf1f0ec, 1.0),
            tint: Rgba::hex(0xe2e8f2, 1.0),
            off: Rgba::hex(0xeceae5, 1.0),
            dots: Rgba::hex(0x8f8c84, 1.0),
            accent: Rgba::hex(0x2a66cf, 1.0),
            track: Rgba::hex(0xb4c8e9, 1.0),
            danger: Rgba::hex(0xad2f27, 1.0),
            danger_tint: Rgba::hex(0xf3e6e2, 1.0),
            shadow: Rgba::hex(0x000000, 0.16),
            sidebar: None,
            glass: 1.0,
            frosted: Frosted::default(),
            font_name: DEFAULT_FONT.to_owned(),
            density: Density::Standard,
            text_scale: 1.0,
            window_radius: 14.0,
            radius: 8.0,
            round: 16.0,
            side_row: 37.0,
            row: 48.0,
            is_narrow: false,
        }
    }

    pub fn dark() -> Self {
        Self {
            surface: Rgba::hex(0x272624, 1.0),
            text: Rgba::hex(0xf3f1ea, 1.0),
            quiet: Rgba::hex(0xa5a197, 1.0),
            line: Rgba::hex(0x3a3936, 1.0),
            hover: Rgba::hex(0x32312e, 1.0),
            tint: Rgba::hex(0x303949, 1.0),
            off: Rgba::hex(0x3a3936, 1.0),
            dots: Rgba::hex(0x8b887f, 1.0),
            accent: Rgba::hex(0x5b92f0, 1.0),
            track: Rgba::hex(0x394b69, 1.0),
            danger: Rgba::hex(0xf08078, 1.0),
            danger_tint: Rgba::hex(0x473431, 1.0),
            shadow: Rgba::hex(0x000000, 0.4),
            ..Self::light()
        }
    }

    pub fn base(dark: bool) -> Self {
        if dark { Self::dark() } else { Self::light() }
    }

    pub fn on_accent(&self) -> Rgba {
        if self.accent.relative_luminance() > 0.18 {
            Rgba::BLACK.between(self.accent, 0.15)
        } else {
            Rgba::WHITE
        }
    }
}

/// Which windows get round corners and a shadow. The names are those in COSMIC's file.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Corners {
    pub clip_floating_windows: bool,
    pub clip_tiled_windows: bool,
    pub shadow_tiled_windows: bool,
}

impl Default for Corners {
    fn default() -> Self {
        CORNERS.usual()
    }
}

/// How strong the frosted glass is, from 0 to 13, and how much it covers, from 0 to 1
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Glass {
    pub blur: u8,
    pub cover: f32,
}

impl Glass {
    pub const FROSTY: Self = Self {
        blur: 6,
        cover: 0.5,
    };
    pub const GLASSY: Self = Self {
        blur: 5,
        cover: 3.0 / 14.0,
    };
    pub const MOST_BLUR: u8 = BlurStrength::ExtremelyHigh2 as u8;

    pub fn of(parts: &ThemeBuilder) -> Self {
        Self {
            blur: parts.frosted as u8,
            cover: parts.alpha_map.guess_offset(),
        }
    }

    pub fn is_like(self, other: Self) -> bool {
        self.blur == other.blur && (self.cover - other.cover).abs() < 0.005
    }

    pub fn put_in(self, parts: &mut ThemeBuilder) {
        let map = AlphaMap::default();
        let room = if self.cover < 0.5 {
            map.extremely_high_2
        } else {
            1.0 - map.extremely_low
        };
        parts.alpha_map = map.offset((self.cover - 0.5) / 0.5 * room);
        parts.frosted = BlurStrength::try_from(self.blur).unwrap_or_default();
    }
}

/// COSMIC's themes as they come, the dark one first
static STOCK: LazyLock<[Theme; 2]> = LazyLock::new(|| {
    [DARK_THEME_ID, LIGHT_THEME_ID].map(|id| {
        let theme = Config::system(id, Theme::VERSION)
            .ok()
            .map(|config| Theme::get_entry(&config).unwrap_or_else(|(_, theme)| theme));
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

pub fn accent(theme: &Theme) -> Option<Rgba> {
    let accent = Rgba::from_srgba(theme.accent.base);
    let own = Rgba::from_srgba(stock(theme.is_dark).accent.base);
    (!accent.same(own)).then_some(accent)
}

pub fn palette_of(theme: &Theme, sidebar: Option<Rgba>) -> Palette {
    let dark = theme.is_dark;
    let stock = stock(dark);
    let mut palette = Palette::base(dark);

    let surface = Rgba::from_srgba(theme.bg_color());
    let new_surface = !surface.same(Rgba::from_srgba(stock.bg_color()));
    if new_surface {
        palette.surface = surface;
    }
    if new_surface || theme.text_tint.is_some() {
        palette.text = Rgba::from_srgba(theme.on_bg_color());
        let ink = |share| palette.surface.between(palette.text, share);
        let shares = if dark {
            [0.62, 0.095, 0.055, 0.095, 0.49]
        } else {
            [0.66, 0.1, 0.045, 0.07, 0.5]
        };
        [
            palette.quiet,
            palette.line,
            palette.hover,
            palette.off,
            palette.dots,
        ] = shares.map(ink);
        palette.danger_tint = palette
            .surface
            .between(palette.danger, if dark { 0.16 } else { 0.1 });
    }
    if let Some(tint) = theme.control_tint {
        [palette.hover, palette.off] = [palette.hover, palette.off].map(|c| tinted(c, tint));
    }

    if let Some(accent) = accent(theme) {
        palette.accent = theme.accent_text.map_or(accent, Rgba::from_srgba);
    }
    palette.tint = palette
        .surface
        .between(palette.accent, if dark { 0.17 } else { 0.12 });
    palette.track = palette.surface.between(palette.accent, 0.34);
    palette.sidebar = sidebar;

    [palette.window_radius, palette.radius, palette.round] =
        match Roundness::from(theme.corner_radii) {
            Roundness::Round => [14.0, 8.0, 16.0],
            Roundness::SlightlyRound => [8.0, 5.0, 8.0],
            Roundness::Square => [2.0, 2.0, 2.0],
        };
    let scale = text_scale();
    palette.text_scale = scale;
    let grow = scale.max(1.0);
    let density = Density::from(theme.spacing);
    palette.density = density;
    [palette.side_row, palette.row] = match density {
        Density::Compact => [28.0 * grow, 38.0 * grow],
        Density::Standard => [37.0 * grow, 48.0 * grow],
        Density::Spacious => [46.0 * grow, 56.0 * grow],
    };
    if theme.font.family != stock.font.family {
        palette.font_name = theme.font.family.clone();
    }
    let alpha = theme.alpha_map.blurred_alpha(theme.frosted).clamp(0.0, 1.0);
    palette.frosted = Frosted {
        alpha,
        panel: theme.frosted_panel,
        applets: theme.frosted_applets,
        system: theme.frosted_system_interface,
        windows: theme.frosted_windows,
    };
    if theme.frosted_windows {
        palette.glass = alpha;
    }
    palette
}

fn tinted(from: Rgba, tint: Srgb) -> Rgba {
    let mut mixed = Oklch::from_color(from.to_srgb());
    let tint = Oklch::from_color(tint);
    mixed.hue = tint.hue;
    mixed.chroma = tint.chroma.min(0.05);
    Rgba::from_srgba(Srgb::from_color(mixed))
}

/// The theme that dark or light mode uses
#[derive(Debug, Clone, PartialEq)]
pub struct ThemeInUse {
    pub name: String,
    pub parts: ThemeBuilder,
}

impl ThemeInUse {
    pub fn read(mode: Mode) -> Result<Self, cosmic_config::Error> {
        let (theme, parts) = files(mode)?;
        let theme = Theme::get_entry(&theme).unwrap_or_else(|(_, theme)| theme);
        let mut parts = ThemeBuilder::get_entry(&parts).unwrap_or_else(|(_, parts)| parts);
        parts.accent = Some(theme.accent.base.color);
        parts.bg_color = Some(theme.bg_color());
        parts.destructive = Some(theme.destructive.base.color);
        parts.success = Some(theme.success.base.color);
        parts.warning = Some(theme.warning.base.color);
        parts.corner_radii = theme.corner_radii;
        parts.spacing = theme.spacing;
        parts.gaps = theme.gaps;
        Ok(Self {
            name: theme.name,
            parts,
        })
    }

    pub fn palette(&self) -> Palette {
        let sidebar = self.parts.primary_container_bg.map(Rgba::from_srgba);
        palette_of(&self.parts.clone().build(), sidebar)
    }
}

pub fn palette(dark: bool) -> Palette {
    ThemeInUse::read(Mode::from_is_dark(dark))
        .map_or_else(|_| Palette::base(dark), |theme| theme.palette())
}

pub fn mode() -> Result<ThemeMode, cosmic_config::Error> {
    Ok(ThemeMode::get_entry(&ThemeMode::config()?).unwrap_or_else(|(_, mode)| mode))
}

pub fn files(mode: Mode) -> Result<(Config, Config), cosmic_config::Error> {
    Ok(match mode {
        Mode::Dark => (Theme::dark_config()?, ThemeBuilder::dark_config()?),
        Mode::Light => (Theme::light_config()?, ThemeBuilder::light_config()?),
    })
}

pub fn folders() -> Vec<PathBuf> {
    let ids = [
        ("com.system76.CosmicTheme.Dark", 2),
        ("com.system76.CosmicTheme.Dark.Builder", 2),
        ("com.system76.CosmicTheme.Light", 2),
        ("com.system76.CosmicTheme.Light.Builder", 2),
        ("com.system76.CosmicTheme.Mode", 1),
    ];
    let root = crate::config::user_folder().join("cosmic");
    let mut folders: Vec<PathBuf> = ids
        .map(|(id, version)| root.join(id).join(format!("v{version}")))
        .into();
    folders.push(TEXT_SCALE.folder());
    folders
}

pub fn changed() -> Vec<Option<SystemTime>> {
    folders()
        .into_iter()
        .map(|folder| fs::metadata(folder).ok()?.modified().ok())
        .collect()
}

/// Stops COSMIC from writing a stylesheet for GNOME's apps, since Bluecosm's goes to the same place.
/// Returns `Ok(true)` if it turned COSMIC's export off, or `Ok(false)` if it was already off.
pub fn stop_cosmic_css() -> io::Result<bool> {
    if GNOME_APPS.read() {
        GNOME_APPS.write(false)?;
        return Ok(true);
    }
    Ok(false)
}

/// Restores COSMIC's stylesheet export for GNOME's apps.
pub fn restore_cosmic_css() -> io::Result<()> {
    GNOME_APPS.write(true)
}

/// Changes the icons and the font of both themes from the first name to the second. Others stay.
pub fn swap_stock(icons: [&str; 2], fonts: [&str; 2]) -> Result<(), String> {
    for mode in Mode::ALL {
        let mut parts = ThemeInUse::read(mode).map_err(|why| why.to_string())?.parts;
        if parts.icon_theme == icons[0] {
            parts.icon_theme = icons[1].to_owned();
        }
        if parts.font.family == fonts[0] {
            parts.font.family = fonts[1].to_owned();
        }
        write_theme(mode, &parts).map_err(|why| why.to_string())?;
    }
    Ok(())
}

pub fn write_theme(mode: Mode, parts: &ThemeBuilder) -> Result<bool, cosmic_config::Error> {
    let (theme_file, parts_file) = files(mode)?;
    macro_rules! write_fields {
        ($old:ident, $file:ident, $new:ident, $($set:ident = $name:ident),* $(,)?) => {
            [$($old.$set(&$file, $new.$name.clone())?),*]
        };
    }
    let mut old = ThemeInUse::read(mode)?.parts;
    let changed = write_fields!(
        old,
        parts_file,
        parts,
        set_spacing = spacing,
        set_corner_radii = corner_radii,
        set_neutral_tint = neutral_tint,
        set_bg_color = bg_color,
        set_primary_container_bg = primary_container_bg,
        set_text_tint = text_tint,
        set_accent = accent,
        set_success = success,
        set_warning = warning,
        set_destructive = destructive,
        set_frosted = frosted,
        set_gaps = gaps,
        set_active_hint = active_hint,
        set_window_hint = window_hint,
        set_frosted_windows = frosted_windows,
        set_frosted_system_interface = frosted_system_interface,
        set_frosted_panel = frosted_panel,
        set_frosted_applets = frosted_applets,
        set_alpha_map = alpha_map,
        set_icon_theme = icon_theme,
        set_cursor_theme = cursor_theme,
        set_font = font,
        set_mono_font = mono_font,
    );
    if !changed.contains(&true) {
        return Ok(false);
    }

    let mut old = Theme::get_entry(&theme_file).unwrap_or_else(|(_, theme)| theme);
    let new = parts.clone().build();
    write_fields!(
        old,
        theme_file,
        new,
        set_button = button,
        set_accent = accent,
        set_success = success,
        set_destructive = destructive,
        set_warning = warning,
        set_accent_button = accent_button,
        set_success_button = success_button,
        set_destructive_button = destructive_button,
        set_warning_button = warning_button,
        set_icon_button = icon_button,
        set_link_button = link_button,
        set_list_button = list_button,
        set_text_button = text_button,
        set_palette = palette,
        set_spacing = spacing,
        set_corner_radii = corner_radii,
        set_gaps = gaps,
        set_active_hint = active_hint,
        set_window_hint = window_hint,
        set_frosted = frosted,
        set_frosted_windows = frosted_windows,
        set_frosted_system_interface = frosted_system_interface,
        set_frosted_panel = frosted_panel,
        set_frosted_applets = frosted_applets,
        set_alpha_map = alpha_map,
        set_shade = shade,
        set_accent_text = accent_text,
        set_control_tint = control_tint,
        set_text_tint = text_tint,
        set_icon_theme = icon_theme,
        set_cursor_theme = cursor_theme,
        set_font = font,
        set_mono_font = mono_font,
    );
    old.set_background(&theme_file, new.background(false).clone())?;
    old.set_primary(&theme_file, new.primary(false).clone())?;
    old.set_secondary(&theme_file, new.secondary(false).clone())?;
    old.set_transparent_background(&theme_file, new.background(true).clone())?;
    old.set_transparent_primary(&theme_file, new.primary(true).clone())?;
    old.set_transparent_secondary(&theme_file, new.secondary(true).clone())?;
    Ok(true)
}

pub fn space_panels(density: Density) {
    let spacing = u32::from(Spacing::from(density).space_none);
    for name in ["Panel", "Dock"] {
        let Ok(config) = Config::new(&format!("com.system76.CosmicPanel.{name}"), 1) else {
            continue;
        };
        if config.get::<String>("name").is_err() {
            continue;
        }
        if let Err(why) = config.set("spacing", spacing) {
            eprintln!("The spacing of the {name} didn't change: {why}");
        }
    }
}

pub fn store() -> Result<Store, String> {
    Store::new().map_err(|why| why.to_string())
}

pub fn say<T>(result: Result<T, cosmic_theme_bundle_config::Error>) -> Result<T, String> {
    result.map_err(|why| why.to_string())
}

pub fn reset_all(mode: Mode) -> Result<(), String> {
    let store = store()?;
    let name = ThemeInUse::read(mode).map_err(|why| why.to_string())?.name;
    let known = |bundles: Vec<cosmic_theme_bundle_config::Bundle>| {
        let mut bundles = bundles.into_iter();
        bundles.find(|bundle| bundle.mode == mode && bundle.name == name)
    };
    let own = known(say(store.bundles())?).filter(|bundle| !knows_start(&bundle.slug));
    if own.is_some() && known(say(store.system_bundles())?).is_none() {
        let start = if mode.is_dark() {
            ThemeBuilder::dark()
        } else {
            ThemeBuilder::light()
        };
        write_theme(mode, &start).map_err(|why| why.to_string())?;
        return say(store.sync_active(mode)).map(drop);
    }
    match store.reset_live(mode) {
        Ok(true) => Ok(()),
        _ => say(store.reset_live_to_installed(mode)),
    }
}

fn knows_start(id: &str) -> bool {
    let id = format!("{}.{id}.Builder", cosmic_theme_bundle_config::NAME);
    let file = Config::new(&id, ThemeBuilder::VERSION);
    file.is_ok_and(|file| file.get::<ThemeBuilder>("base").is_ok())
}

/// Everything about how the desktop looks (GUI-free).
#[derive(Debug, Clone, PartialEq)]
pub struct Looks {
    pub dark: bool,
    pub automatic: bool,
    pub dark_theme: ThemeInUse,
    pub light_theme: ThemeInUse,
    pub density: Density,
    pub text_scale: f32,
    pub gnome_apps: bool,
    pub corners: Corners,
}

impl Looks {
    pub fn read() -> Result<Self, cosmic_config::Error> {
        let mode = mode()?;
        Ok(Self {
            dark: mode.is_dark,
            automatic: mode.auto_switch,
            dark_theme: ThemeInUse::read(Mode::Dark)?,
            light_theme: ThemeInUse::read(Mode::Light)?,
            density: DENSITY.read(),
            text_scale: text_scale(),
            gnome_apps: super::gnome::is_on(),
            corners: CORNERS.read(),
        })
    }

    pub fn theme(&self, mode: Mode) -> &ThemeInUse {
        match mode {
            Mode::Dark => &self.dark_theme,
            Mode::Light => &self.light_theme,
        }
    }

    pub fn theme_mut(&mut self, mode: Mode) -> &mut ThemeInUse {
        match mode {
            Mode::Dark => &mut self.dark_theme,
            Mode::Light => &mut self.light_theme,
        }
    }

    pub fn both(&mut self, change: impl Fn(&mut ThemeBuilder)) {
        change(&mut self.dark_theme.parts);
        change(&mut self.light_theme.parts);
    }

    pub fn save(&self) -> Result<(), String> {
        static BUSY: Mutex<()> = Mutex::new(());
        let _turn = BUSY.lock();
        self.write().map_err(|why| why.to_string())
    }

    fn write(&self) -> Result<(), Box<dyn std::error::Error>> {
        let (config, mut mode) = (ThemeMode::config()?, mode()?);
        mode.set_is_dark(&config, self.dark)?;
        mode.set_auto_switch(&config, self.automatic)?;

        let store = Store::new()?;
        for mode in Mode::ALL {
            if write_theme(mode, &self.theme(mode).parts)? {
                store.sync_active(mode)?;
            }
        }
        if DENSITY.read() != self.density {
            DENSITY.write(self.density)?;
            TITLE_BAR.write(self.density)?;
            space_panels(self.density);
        }
        if (text_scale() - self.text_scale).abs() > 0.001 {
            TEXT_SCALE.write(self.text_scale)?;
        }
        if super::gnome::is_on() != self.gnome_apps {
            super::gnome::turn(self.gnome_apps)?;
        }
        if CORNERS.read() != self.corners {
            CORNERS.write(self.corners)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spacious_and_comfortable_densities_scale_cleanly() {
        let with_density = |density: Density| {
            let mut theme = Theme::dark_default();
            theme.spacing = density.into();
            palette_of(&theme, None)
        };
        let compact = with_density(Density::Compact);
        let comfortable = with_density(Density::Standard);
        let spacious = with_density(Density::Spacious);
        assert!(compact.side_row < comfortable.side_row);
        assert!(comfortable.side_row < spacious.side_row);
        assert!(spacious.side_row >= 46.0);
        assert!(compact.row < comfortable.row);
        assert!(comfortable.row < spacious.row);
    }

    #[test]
    fn palette_propagates_all_frosted_surface_flags() {
        let mut builder = ThemeBuilder::dark();
        builder.frosted_panel = true;
        builder.frosted_applets = true;
        builder.frosted_system_interface = false;
        builder.frosted_windows = false;
        Glass::GLASSY.put_in(&mut builder);

        let theme = builder.build();
        let palette = palette_of(&theme, None);

        assert_eq!(palette.glass, 1.0, "windows glass is off");
        assert!(palette.frosted.panel);
        assert!(palette.frosted.applets);
        assert!(!palette.frosted.system);
        assert!(!palette.frosted.windows);
        assert!(palette.frosted.alpha > 0.3 && palette.frosted.alpha < 0.6);
    }
}
