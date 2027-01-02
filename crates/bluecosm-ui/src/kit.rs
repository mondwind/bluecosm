//! The design kit: every colour, size and control that Bluecosm's own screens use.
//!
//! One surface, thin separators instead of boxes, and colour only for what is on. The sizes
//! come from version 4 of the design.

use std::{
    cell::RefCell,
    collections::BTreeSet,
    sync::{Mutex, Once},
    time::{Duration, Instant},
};

use iced::{
    Alignment, Background, Border, Color, Element, Font, Length, Shadow, Size, Theme, Vector,
    advanced::text::{self as advanced_text, Paragraph as _},
    border, color,
    widget::{
        button, column, container, mouse_area, row, scrollable, space, stack, svg, text, tooltip,
    },
};

pub use bluecosm_core::icon::Icon;
pub use bluecosm_core::theme::palette::{Density, Frosted};

/// Which kind of surface asks for frosted glass, matching Appearance → Frosted glass toggles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlassTarget {
    Panel,
    Applets,
    System,
    Windows,
}

use crate::motion::{Back, Slide};
use crate::weights;
use crate::widgets::{
    dots::{Dots, Mark},
    live::Link,
    switch::between,
    symbol::{self, Symbol},
};

/// Extension trait attaching SVG asset loading to [`bluecosm_core::icon::Icon`].
pub trait IconExt: Copy {
    fn picture(self) -> svg::Handle;
    fn bytes(self) -> &'static [u8];
    fn turned(self, degrees: f32) -> svg::Handle;
}

/// Fedora's interface font, a version of Inter
const FONT_NAME: &str = "Adwaita Sans";
pub const FONT: Font = Font::with_name(FONT_NAME);

const BODY: f32 = 13.0;
const SMALL: f32 = 12.0;
const TINY: f32 = 11.5;
const ICON: f32 = 18.0;
/// From the edge of the surface to its lines and icons
const INSET: f32 = 16.0;

/// Between two tiles, and the corners of what opens under them
const TILE_GAP: f32 = 6.0;
const TILE_ROUND: f32 = 12.0;
/// The amount at the end of a line
const AMOUNT: f32 = 48.0;

/// Rows of a list, and the column in them for the check mark
const ROW: f32 = 34.0;
pub(crate) const CHECK: f32 = 16.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub(crate) surface: Color,
    pub(crate) text: Color,
    pub(crate) quiet: Color,
    pub(crate) line: Color,
    pub(crate) hover: Color,
    /// Behind the icon of a setting that is on
    pub(crate) tint: Color,
    /// Behind the minus that takes a setting away
    pub(crate) off: Color,
    pub(crate) dots: Color,
    pub(crate) accent: Color,
    /// Behind the knob of a switch that is on
    pub(crate) track: Color,
    /// For what takes something away, and behind it
    pub(crate) danger: Color,
    pub(crate) danger_tint: Color,
    pub(crate) shadow: Color,
    /// Behind the sidebar, if it has a colour of its own
    pub(crate) sidebar: Option<Color>,
    /// How much of what is behind a window shows. 1 is nothing.
    pub(crate) glass: f32,
    /// Per-surface frosted glass toggles and shared glass alpha from the active theme.
    pub(crate) frosted: Frosted,
    pub(crate) font: Font,
    /// Interface spacing density (Compact, Standard, Spacious)
    pub(crate) density: Density,
    /// Interface font size multiplier (1.0 is default)
    pub(crate) text_scale: f32,
    /// The corners of windows, of rows and fields, and of buttons that are round
    pub(crate) window_radius: f32,
    pub(crate) radius: f32,
    pub(crate) round: f32,
    /// The height of rows, in the sidebar and on pages
    pub(crate) side_row: f32,
    pub(crate) row: f32,
    /// Whether there is so little room that lines go under their names
    pub(crate) is_narrow: bool,
    /// Whether active search highlights matching setting rows during `view()`
    pub(crate) highlight: bool,
}

const LIGHT: Colors = Colors {
    surface: color!(0xfbfaf7),
    text: color!(0x22211f),
    quiet: color!(0x6c6961),
    line: color!(0xe5e3de),
    hover: color!(0xf1f0ec),
    tint: color!(0xe2e8f2),
    off: color!(0xeceae5),
    dots: color!(0x8f8c84),
    accent: color!(0x2a66cf),
    track: color!(0xb4c8e9),
    danger: color!(0xad2f27),
    danger_tint: color!(0xf3e6e2),
    shadow: color!(0x000000, 0.16),
    sidebar: None,
    glass: 1.0,
    frosted: Frosted {
        alpha: 1.0,
        panel: false,
        applets: false,
        system: false,
        windows: false,
    },
    font: FONT,
    density: Density::Standard,
    text_scale: 1.0,
    window_radius: 14.0,
    radius: 8.0,
    round: 16.0,
    side_row: 37.0,
    row: 48.0,
    is_narrow: false,
    highlight: false,
};

const DARK: Colors = Colors {
    surface: color!(0x272624),
    text: color!(0xf3f1ea),
    quiet: color!(0xa5a197),
    line: color!(0x3a3936),
    hover: color!(0x32312e),
    tint: color!(0x303949),
    off: color!(0x3a3936),
    dots: color!(0x8b887f),
    accent: color!(0x5b92f0),
    track: color!(0x394b69),
    danger: color!(0xf08078),
    danger_tint: color!(0x473431),
    shadow: color!(0x000000, 0.4),
    ..LIGHT
};

/// A font by its name. Each name stays in memory, since fonts are named for good.
pub(crate) fn font(name: &str) -> Font {
    static NAMES: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut names = NAMES.lock().expect("nothing fails while it holds this");
    let name = names.get(name).copied().unwrap_or_else(|| {
        let name: &'static str = name.to_owned().leak();
        weights::fill(name);
        names.insert(name);
        name
    });
    Font::with_name(name)
}

/// The colour that covers a surface this much and looks like another one there. The renderer mixes
/// light, not the numbers of colours, so this does too.
fn see_through(color: Color, surface: Color, cover: f32) -> Color {
    let (color, surface) = (color.into_linear(), surface.into_linear());
    let part = |at: usize| (surface[at] + (color[at] - surface[at]) / cover).clamp(0.0, 1.0);
    Color::from_linear_rgba(part(0), part(1), part(2), cover)
}

/// Porter-Duff source-over composite of `top` over `bottom` in linear light.
pub fn over(top: Color, bottom: Color) -> Color {
    let a_t = top.a.clamp(0.0, 1.0);
    let a_b = bottom.a.clamp(0.0, 1.0);
    let out_a = a_t + a_b * (1.0 - a_t);
    if out_a <= 0.0 {
        return Color::TRANSPARENT;
    }
    let t = top.into_linear();
    let b = bottom.into_linear();
    let part = |at: usize| ((t[at] * a_t + b[at] * a_b * (1.0 - a_t)) / out_a).clamp(0.0, 1.0);
    Color::from_linear_rgba(part(0), part(1), part(2), out_a)
}

/// Bluecosm's own look
pub fn colors(dark: bool) -> Colors {
    static WEIGHTS: Once = Once::new();
    WEIGHTS.call_once(|| weights::fill(FONT_NAME));
    if dark { DARK } else { LIGHT }
}

macro_rules! icons {
    ($($name:ident = $file:literal),* $(,)?) => {
        impl IconExt for Icon {
            /// For what draws pictures itself
            fn picture(self) -> svg::Handle {
                svg::Handle::from_memory(self.bytes())
            }

            fn bytes(self) -> &'static [u8] {
                match self {
                    $(Self::$name => include_bytes!(concat!("../icons/", $file, ".svg"))),*
                }
            }

            /// The icon, turned by this many degrees. It is turned inside its drawing, since iced's renderer for
            /// computers without a graphics card shrinks a picture that is turned, until it is gone.
            fn turned(self, degrees: f32) -> svg::Handle {
                let drawing = std::str::from_utf8(self.bytes()).ok();
                let turned = drawing.filter(|_| degrees != 0.0).and_then(|drawing| {
                    let start = drawing.find("<svg")?;
                    let start = start + drawing[start..].find('>')? + 1;
                    let end = drawing.rfind("</svg>")?;
                    let (head, shapes) = (&drawing[..start], &drawing[start..end]);
                    Some(format!(
                        r#"{head}<g transform="rotate({degrees:.1} 12 12)">{shapes}</g></svg>"#
                    ))
                });
                match turned {
                    Some(turned) => svg::Handle::from_memory(turned.into_bytes()),
                    None => svg::Handle::from_memory(self.bytes()),
                }
            }
        }
    };
}

icons! {
    Accessibility = "accessibility",
    Activity = "activity",
    Airplane = "plane",
    AirplaneOff = "plane-off",
    AppList = "panels-top-left",
    Apps = "layout-grid",
    Back = "arrow-left",
    Battery = "battery-medium",
    BatteryCharging = "battery-charging",
    BatteryFull = "battery-full",
    BatteryLow = "battery-low",
    Bell = "bell",
    Bin = "trash-2",
    Bluetooth = "bluetooth",
    BluetoothConnected = "bluetooth-connected",
    BluetoothOff = "bluetooth-off",
    Brightness = "sun",
    Calendar = "calendar",
    CapsLock = "arrow-big-up",
    Car = "car",
    Check = "check",
    ChevronDown = "chevron-down",
    ChevronLeft = "chevron-left",
    ChevronRight = "chevron-right",
    Clipboard = "clipboard",
    Clock = "clock",
    Close = "x",
    Cloud = "cloud",
    CloudFog = "cloud-fog",
    CloudLightning = "cloud-lightning",
    CloudMoon = "cloud-moon",
    CloudRain = "cloud-rain",
    CloudSnow = "cloud-snow",
    CloudSun = "cloud-sun",
    Code = "qr-code",
    Coffee = "coffee",
    Copy = "copy",
    Dark = "moon",
    Desktop = "layout-dashboard",
    Display = "monitor",
    DoNotDisturb = "bell-off",
    Document = "file-text",
    Elsewhere = "external-link",
    Enter = "corner-down-left",
    Ethernet = "ethernet-port",
    Eye = "eye",
    EyeOff = "eye-off",
    File = "file",
    Folder = "folder",
    Forward = "arrow-right",
    Gamepad = "gamepad-2",
    Globe = "globe",
    Headphones = "headphones",
    House = "house",
    Info = "info",
    Keyboard = "keyboard",
    KeyboardLight = "keyboard-light",
    KeyboardLightOff = "keyboard-light-off",
    Languages = "languages",
    Laptop = "laptop",
    Layers = "layers",
    Leaf = "leaf",
    Link = "link",
    Lock = "lock",
    LogOut = "log-out",
    Maximize = "maximize-2",
    Minimize = "minimize-2",
    Minus = "minus",
    Memory = "memory-stick",
    Microphone = "mic",
    MicrophoneOff = "mic-off",
    Mouse = "mouse",
    Music = "music",
    Muted = "volume-x",
    Next = "skip-forward",
    Palette = "palette",
    Panel = "panel-top",
    Pause = "pause",
    Pencil = "pencil",
    Phone = "smartphone",
    Picture = "image",
    Pin = "pin",
    PinOff = "pin-off",
    Play = "play",
    Plug = "plug",
    Plus = "plus",
    Pointer = "mouse-pointer-2",
    Power = "power",
    PowerMode = "gauge",
    Previous = "skip-back",
    Printer = "printer",
    Processor = "cpu",
    Restart = "rotate-ccw",
    Scale = "scale",
    Screenshot = "camera",
    Search = "search",
    Settings = "settings",
    Shield = "shield",
    ShieldOn = "shield-check",
    Sliders = "sliders-horizontal",
    Speaker = "speaker",
    Tablet = "tablet",
    Tasks = "square-check",
    Tiled = "columns-2",
    Timer = "timer",
    Touchpad = "touchpad",
    Tray = "inbox",
    Undo = "undo-2",
    Unplugged = "unplug",
    Updates = "refresh-cw",
    User = "user",
    Volume = "volume-2",
    VolumeLow = "volume-1",
    Wifi = "wifi",
    WifiNone = "wifi-none",
    WifiOff = "wifi-off",
    Window = "app-window",
    Zap = "zap",
}

impl From<bluecosm_core::theme::palette::Palette> for Colors {
    fn from(p: bluecosm_core::theme::palette::Palette) -> Self {
        let c = |r: bluecosm_core::theme::palette::Rgba| Color::from_rgba(r.r, r.g, r.b, r.a);
        Self {
            surface: c(p.surface),
            text: c(p.text),
            quiet: c(p.quiet),
            line: c(p.line),
            hover: c(p.hover),
            tint: c(p.tint),
            off: c(p.off),
            dots: c(p.dots),
            accent: c(p.accent),
            track: c(p.track),
            danger: c(p.danger),
            danger_tint: c(p.danger_tint),
            shadow: c(p.shadow),
            sidebar: p.sidebar.map(c),
            glass: p.glass,
            frosted: p.frosted,
            font: if p.font_name == FONT_NAME {
                weights::fill(FONT_NAME);
                FONT
            } else {
                font(&p.font_name)
            },
            density: p.density,
            text_scale: p.text_scale,
            window_radius: p.window_radius,
            radius: p.radius,
            round: p.round,
            side_row: p.side_row,
            row: p.row,
            is_narrow: p.is_narrow,
            highlight: false,
        }
    }
}

struct ActiveHighlight {
    target: Option<String>,
    tokens: Vec<String>,
}

thread_local! {
    static SEARCH_HIGHLIGHT: RefCell<Option<ActiveHighlight>> = const { RefCell::new(None) };
}

struct HighlightGuard(Option<ActiveHighlight>);

impl Drop for HighlightGuard {
    fn drop(&mut self) {
        let prev = self.0.take();
        SEARCH_HIGHLIGHT.with(|slot| {
            *slot.borrow_mut() = prev;
        });
    }
}

/// Runs `f` with an active search highlight target/query so matching rows inside settings pages
/// receive a visual highlight and auto-scroll marker.
pub fn with_search_highlight<R>(
    target: Option<&str>,
    query: Option<&str>,
    f: impl FnOnce() -> R,
) -> R {
    use bluecosm_core::desktop::finder::plain;
    let target = target.map(str::trim).filter(|s| !s.is_empty()).map(plain);
    let tokens: Vec<String> = query
        .map(|q| {
            plain(q.trim())
                .split_whitespace()
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let active =
        (target.is_some() || !tokens.is_empty()).then_some(ActiveHighlight { target, tokens });
    let prev = SEARCH_HIGHLIGHT.with(|slot| std::mem::replace(&mut *slot.borrow_mut(), active));
    let _guard = HighlightGuard(prev);
    f()
}

impl Colors {
    /// The colours on their way to those of another look. Everything else is as in that one.
    pub fn toward(self, other: Self, progress: f32) -> Self {
        let mix = |from, to| between(from, to, progress);
        Self {
            surface: mix(self.surface, other.surface),
            text: mix(self.text, other.text),
            quiet: mix(self.quiet, other.quiet),
            line: mix(self.line, other.line),
            hover: mix(self.hover, other.hover),
            tint: mix(self.tint, other.tint),
            off: mix(self.off, other.off),
            dots: mix(self.dots, other.dots),
            accent: mix(self.accent, other.accent),
            track: mix(self.track, other.track),
            danger: mix(self.danger, other.danger),
            danger_tint: mix(self.danger_tint, other.danger_tint),
            ..other
        }
    }

    /// Scales a base font size by the configured interface text scale.
    pub fn text_size(self, base: f32) -> f32 {
        (base * self.text_scale * 2.0).round() / 2.0
    }

    /// Applies a different interface text scale (for live previewing).
    pub fn with_text_scale(self, text_scale: f32) -> Self {
        let old_grow = self.text_scale.max(1.0);
        let new_grow = text_scale.max(1.0);
        let ratio = new_grow / old_grow;
        Self {
            text_scale,
            side_row: self.side_row * ratio,
            row: self.row * ratio,
            ..self
        }
    }

    /// Enables or disables search-result row highlighting for this view pass.
    pub fn highlighting(self, highlight: bool) -> Self {
        Self { highlight, ..self }
    }

    /// Whether `label` matches the active search highlight for this view pass.
    pub(crate) fn is_highlighted(self, label: &str) -> bool {
        if !self.highlight || label.trim().is_empty() {
            return false;
        }
        SEARCH_HIGHLIGHT.with(|slot| {
            let borrow = slot.borrow();
            let Some(active) = borrow.as_ref() else {
                return false;
            };
            let folded = bluecosm_core::desktop::finder::plain(label);
            if let Some(target) = &active.target {
                folded == *target || folded.contains(target.as_str())
            } else {
                !active.tokens.is_empty()
                    && active
                        .tokens
                        .iter()
                        .all(|token| folded.contains(token.as_str()))
            }
        })
    }

    /// The same for a page that has very little room
    pub fn narrow(self, is_narrow: bool) -> Self {
        Self { is_narrow, ..self }
    }

    /// Whether there is only room for short names
    pub fn narrow_words(self) -> bool {
        self.is_narrow
    }

    /// Whether what is behind a window shows through. It needs to be blurred then.
    pub fn is_glass(self) -> bool {
        self.glass < 1.0
    }

    /// Background opacity (`0.0..=1.0`) currently active on this palette.
    pub fn glass(self) -> f32 {
        self.glass
    }

    /// Raw per-surface frosted glass toggles and shared glass alpha from the theme.
    pub fn frosted(self) -> Frosted {
        self.frosted
    }

    /// The background colour scaled by the active glass opacity.
    pub fn glass_surface(self) -> Color {
        self.surface.scale_alpha(self.glass)
    }

    /// Background opacity (`0.0..=1.0`) when frosted glass is applied to `target`, or `1.0` if off.
    pub fn glass_for(self, target: GlassTarget) -> f32 {
        let enabled = match target {
            GlassTarget::Panel => self.frosted.panel,
            GlassTarget::Applets => self.frosted.applets,
            GlassTarget::System => self.frosted.system,
            GlassTarget::Windows => self.frosted.windows,
        };
        if enabled {
            self.frosted.alpha.clamp(0.0, 1.0)
        } else {
            1.0
        }
    }

    /// Applies the theme's frosted glass opacity and translucent control palette for `target`.
    pub fn for_glass(self, target: GlassTarget) -> Self {
        let glass = self.glass_for(target);
        if glass < 1.0 {
            Self { glass, ..self }.on_glass()
        } else {
            self.opaque()
        }
    }

    /// Computes `(cover, blurs)` for a panel or dock combining its user `opacity` (`0.0..=1.0`)
    /// with the theme's `frosted_panel` setting.
    ///
    /// When `frosted_panel` is on, `cover = opacity * glass_alpha` and blur is enabled whenever
    /// `opacity > 0.0` and `cover < 1.0` so 0% panel opacity hides the bar completely without
    /// leaving a floating blur box, while 0% glass opacity with >0% panel opacity gives clear blur.
    pub fn panel_glass(self, opacity: f32) -> (f32, bool) {
        let opacity = opacity.clamp(0.0, 1.0);
        if self.frosted.panel {
            let cover = (opacity * self.frosted.alpha.clamp(0.0, 1.0)).clamp(0.0, 1.0);
            let blurs = opacity > 0.0 && cover < 1.0;
            (cover, blurs)
        } else {
            (opacity, false)
        }
    }

    /// Applies translucent controls when a panel or dock background is semi-transparent
    /// (from frosted glass or from its own opacity slider).
    pub fn for_panel(self, opacity: f32) -> Self {
        let (cover, _) = self.panel_glass(opacity);
        if cover < 1.0 {
            Self {
                glass: cover,
                ..self
            }
            .on_glass()
        } else {
            self.opaque()
        }
    }

    /// Composites the border colour over `background` so iced's quad shader (which replaces the
    /// fill with `border.color` along the 1 px edge) never drops a frosted glass border's alpha
    /// below the fill alpha.
    pub fn border_over(self, background: Color) -> Color {
        over(self.line, background)
    }

    /// The same on glass: what lies on it lets some of it through as well, so that it stays lighter
    /// or darker than whatever shows behind it.
    pub fn on_glass(self) -> Self {
        if !self.is_glass() || self.line.a < 1.0 {
            return self;
        }
        let over = |color, cover| see_through(color, self.surface, cover);
        Self {
            line: over(self.line, 0.12),
            hover: over(self.hover, 0.12),
            off: over(self.off, 0.12),
            tint: over(self.tint, 0.3),
            track: over(self.track, 0.5),
            danger_tint: over(self.danger_tint, 0.3),
            ..self
        }
    }

    /// The same without glass, where nothing can be blurred
    pub fn opaque(self) -> Self {
        Self { glass: 1.0, ..self }
    }

    pub fn window_radius(self) -> f32 {
        self.window_radius
    }

    /// Behind everything, for a picture of it
    pub fn surface_color(self) -> Color {
        self.surface
    }

    /// Under what floats above everything else
    pub fn shadow_color(self) -> Color {
        self.shadow
    }

    pub fn line_color(self) -> Color {
        self.line
    }

    pub fn tint_color(self) -> Color {
        self.tint
    }

    pub fn font(self) -> Font {
        self.font
    }

    pub fn hover_color(self) -> Color {
        self.hover
    }

    pub fn accent_color(self) -> Color {
        self.accent
    }

    /// Behind the sidebar, unless that is like the rest
    pub fn sidebar_color(self) -> Option<Color> {
        self.sidebar
    }

    /// Behind buttons and fields
    pub fn control_color(self) -> Color {
        self.off
    }

    pub fn text(self) -> Color {
        self.text
    }

    pub fn density(self) -> Density {
        self.density
    }

    pub fn danger_tint_color(self) -> Color {
        self.danger_tint
    }

    /// Subtle recessed well behind inactive capsule icons and expandable inline drawers.
    pub fn well_color(self) -> Color {
        let is_dark = self.surface.relative_luminance() < 0.2;
        if self.is_glass() {
            if is_dark {
                Color::BLACK.scale_alpha(0.28)
            } else {
                self.text.scale_alpha(0.055)
            }
        } else if is_dark {
            between(self.surface, Color::BLACK, 0.20)
        } else {
            between(self.surface, self.text, 0.055)
        }
    }

    /// High-contrast inverted surface & ink pair for active neutral toggles and icons.
    pub fn inverted(self) -> (Color, Color) {
        (self.text, self.opaque().surface)
    }

    pub fn icon<'a, M: 'a>(self, icon: Icon) -> Element<'a, M> {
        self.tinted(icon, self.text)
    }

    pub(crate) fn tinted<'a, M: 'a>(self, icon: Icon, tint: Color) -> Element<'a, M> {
        self.sized(icon, tint, ICON)
    }

    pub fn sized<'a, M: 'a>(self, icon: Icon, tint: Color, size: f32) -> Element<'a, M> {
        svg(svg::Handle::from_memory(icon.bytes()))
            .width(size)
            .height(size)
            // The colour of a picture has no transparency of its own
            .opacity(tint.a)
            .style(move |_: &Theme, _| svg::Style {
                color: Some(Color { a: 1.0, ..tint }),
            })
            .into()
    }

    pub fn words<'a, M: 'a>(
        self,
        words: impl text::IntoFragment<'a>,
        size: f32,
        tint: Color,
    ) -> Element<'a, M> {
        text(words)
            .size(self.text_size(size))
            .font(self.font)
            .color(tint)
            .wrapping(text::Wrapping::None)
            .into()
    }

    pub fn separator<'a, M: 'a>(self) -> Element<'a, M> {
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(self.line));
        container(line).padding([6.0, INSET]).into()
    }

    /// The surface that everything else sits on
    pub fn surface<'a, M: 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        radius: f32,
    ) -> container::Container<'a, M> {
        let background = self.glass_surface();
        let border_color = self.border_over(background);
        container(content)
            .clip(true)
            .style(move |_: &Theme| container::Style {
                background: Some(background.into()),
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: radius.into(),
                },
                shadow: self.menu_shadow(),
                ..container::Style::default()
            })
    }

    /// The shadow of a menu
    fn menu_shadow(self) -> Shadow {
        Shadow {
            color: self.shadow,
            offset: Vector::new(0.0, 12.0),
            blur_radius: 32.0,
        }
    }

    /// Lets content that is taller than the screen scroll. There is no bar for it.
    pub fn scroll<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let bar = scrollable::Scrollbar::hidden();
        scrollable(content)
            .direction(scrollable::Direction::Vertical(bar))
            .into()
    }

    /// The same for a list that has all the room below it, so that its entries can move there
    pub fn scroll_all<'a, M: 'a>(self, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
        let bar = scrollable::Scrollbar::hidden();
        scrollable(content)
            .direction(scrollable::Direction::Vertical(bar))
            .height(Length::Fill)
            .into()
    }

    pub fn press<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        message: M,
    ) -> button::Button<'a, M> {
        button(content)
            .on_press(message)
            .style(move |_: &Theme, status| button::Style {
                background: match status {
                    button::Status::Hovered => Some(Background::Color(self.hover)),
                    button::Status::Pressed => Some(Background::Color(self.line)),
                    _ => None,
                },
                border: border::rounded(self.radius),
                text_color: self.text,
                ..button::Style::default()
            })
    }

    /// A button in the top row
    pub fn icon_button<'a, M: Clone + 'a>(self, icon: Icon, message: M) -> Element<'a, M> {
        self.icon_press(icon, 9.0, message)
    }

    /// An icon to click, with this much room around it
    fn icon_press<'a, M: Clone + 'a>(self, icon: Icon, room: f32, message: M) -> Element<'a, M> {
        let link = Link::default();
        let icon = self.glyph(icon, (self.text, self.text), ICON, &link);
        let button = self.plain_button(icon, message).padding(room);
        self.live(button, self.radius, None, link)
    }

    /// A button with nothing behind it, for `live`
    pub(crate) fn plain_button<'a, M: Clone + 'a>(
        self,
        content: impl Into<Element<'a, M>>,
        message: M,
    ) -> button::Button<'a, M> {
        button(content)
            .on_press(message)
            .style(move |_: &Theme, _| button::Style {
                text_color: self.text,
                ..button::Style::default()
            })
    }

    /// Says what a button without words is for, once the pointer rests on it.
    pub fn named<'a, M: 'a>(
        self,
        button: impl Into<Element<'a, M>>,
        name: impl text::IntoFragment<'a>,
        side: tooltip::Position,
    ) -> Element<'a, M> {
        let words = container(self.words(name, SMALL, self.text)).padding([5, 9]);
        let background = self.opaque().surface;
        let border_color = self.border_over(background);
        let words = words.style(move |_: &Theme| container::Style {
            background: Some(background.into()),
            border: Border {
                color: border_color,
                width: 1.0,
                radius: 8.0.into(),
            },
            ..container::Style::default()
        });
        tooltip(button, words, side)
            .gap(6)
            .delay(Duration::from_millis(500))
            .into()
    }

    /// The menu symbol. `open` says whether its list shows, `editing` whether it is a tick.
    pub fn symbol<'a, M: Clone + 'a>(
        self,
        symbol: &Symbol,
        now: Instant,
        (open, editing): (bool, bool),
        on: SymbolEvents<M>,
    ) -> Element<'a, M> {
        let active = open || editing;
        let lines = if active { self.accent } else { self.text };
        let drawing = symbol.draw(now, lines, self.dots, !active);
        let background = if symbol.pressed {
            Some(self.off)
        } else if symbol.hovered || active {
            Some(self.hover)
        } else {
            None
        };
        let drawing = svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(symbol::SIZE)
            .height(symbol::SIZE);
        let button = container(drawing)
            .center(36)
            .style(move |_: &Theme| container::Style {
                background: background.map(Background::Color),
                border: border::rounded(self.radius),
                ..container::Style::default()
            });
        mouse_area(button)
            .on_enter(on.enter)
            .on_exit(on.exit)
            .on_press(on.press)
            .on_release(on.release)
            .interaction(iced::mouse::Interaction::Pointer)
            .into()
    }

    /// The short list that opens from the menu symbol
    pub fn popover<'a, M: Clone + 'a, S: text::IntoFragment<'a>>(
        self,
        rows: impl IntoIterator<Item = (Icon, S, M)>,
        progress: f32,
    ) -> Element<'a, M> {
        let rows = rows.into_iter().map(|(icon, words, message)| {
            let link = Link::default();
            let content = row![
                self.glyph(icon, (self.quiet, self.text), 16.0, &link),
                self.words(words, BODY, self.text)
            ]
            .spacing(10)
            .align_y(Alignment::Center);
            let button = self
                .plain_button(container(content).center_y(Length::Fill), message)
                .padding([0, 10])
                .width(Length::Fill)
                .height(36);
            self.live(button, self.radius, None, link)
        });
        let background = self.glass_surface();
        let back = Back {
            color: background,
            line: self.border_over(background),
            shadow: self.menu_shadow(),
            radius: 12.0,
            gap: 0.0,
            spreads: true,
        };
        let rows = container(column(rows)).padding(4).width(220);
        Slide::new(rows, progress, background).back(back).into()
    }

    pub(crate) fn mark<'a, M: 'a>(
        self,
        on: bool,
        width: impl Into<Length>,
        height: f32,
    ) -> Element<'a, M> {
        Mark {
            width: width.into(),
            height,
            on,
            bar: self.accent,
            dots: self.dots,
        }
        .into()
    }

    /// A quiet arrow, turned by this angle
    pub(crate) fn arrow<'a, M: 'a>(self, icon: Icon, size: f32, turn: f32) -> Element<'a, M> {
        svg(icon.turned(turn.to_degrees()))
            .width(size)
            .height(size)
            .style(move |_: &Theme, _| svg::Style {
                color: Some(self.quiet),
            })
            .into()
    }

    /// Tiles in rows of two. A list goes right under the row of its tile.
    pub fn halves<'a, M: 'a>(
        self,
        tiles: Vec<(Element<'a, M>, Option<Element<'a, M>>)>,
    ) -> Element<'a, M> {
        let mut rows = column![];
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let (left, left_list) = tiles.next().unwrap_or_else(|| (space().into(), None));
            let (right, right_list) = tiles.next().unwrap_or_else(|| (space().into(), None));
            let both = [left, right].map(|tile| container(tile).width(Length::Fill).into());
            rows = rows
                .push(row(both).spacing(TILE_GAP))
                // Both, while one takes the place of the other
                .push(left_list)
                .push(right_list)
                .push(space().height(TILE_GAP));
        }
        rows.into()
    }

    /// Rows, and a link to all the settings. With progress they slide open on a surface of their own,
    /// and the rows need the colours of `inset`.
    pub fn list<'a, M: Clone + 'a>(
        self,
        rows: Vec<Element<'a, M>>,
        settings: impl text::IntoFragment<'a>,
        open_settings: M,
        progress: Option<f32>,
    ) -> Element<'a, M> {
        let kit = if progress.is_some() {
            self.inset()
        } else {
            self
        };
        let line = container(space().width(Length::Fill).height(1))
            .style(move |_: &Theme| container::Style::default().background(kit.line));
        // Everything lines up with the names in the rows
        let names = 8.0 + CHECK + 10.0;
        let link = kit
            .press(
                container(self.words(settings, BODY, self.quiet)).center_y(Length::Fill),
                open_settings,
            )
            .padding(iced::padding::left(names).right(8))
            .width(Length::Fill)
            .height(ROW);
        let rows = column(rows)
            .push(container(line).padding(iced::padding::all(4).right(8).left(names)))
            .push(link);
        let Some(progress) = progress else {
            return container(rows).padding([0, 8]).into();
        };
        let back = Back {
            color: kit.surface,
            line: Color::TRANSPARENT,
            shadow: Shadow::default(),
            radius: TILE_ROUND,
            gap: TILE_GAP,
            spreads: false,
        };
        let own = container(rows).padding(4);
        Slide::new(own, progress, self.glass_surface())
            .back(back)
            .into()
    }

    /// The colours for a surface that lies on this one (such as an inline expandable drawer)
    pub fn inset(self) -> Self {
        Self {
            surface: self.well_color(),
            hover: self.hover,
            line: self.line,
            ..self
        }
    }

    /// A row in a list, with a check mark if it is in use, and what a click does if that isn't
    /// clear from the name
    pub fn choice<'a, M: Clone + 'a>(
        self,
        name: &str,
        chosen: bool,
        end: End,
        message: M,
    ) -> Element<'a, M> {
        let mark = if chosen {
            self.sized(Icon::Check, self.accent, CHECK)
        } else {
            space().width(CHECK).into()
        };
        let end = match end {
            End::Empty => None,
            End::Action(words) => Some(self.words(words, SMALL, self.quiet)),
            End::Locked => Some(self.sized(Icon::Lock, self.quiet, 14.0)),
        };
        let content = row![
            mark,
            self.words(self.fit(name, BODY, 210.0), BODY, self.text),
            space().width(Length::Fill)
        ]
        .push(end)
        .spacing(10)
        .align_y(Alignment::Center);
        let button = self
            .plain_button(container(content).center_y(Length::Fill), message)
            .padding([0, 8])
            .width(Length::Fill)
            .height(ROW);
        self.live(button, self.radius, None, Link::default())
    }

    /// A VPN that is on, and how far its row has slid open
    pub fn vpn<'a, M: Clone + 'a>(self, name: &str, off: M, shown: f32) -> Element<'a, M> {
        let short = self.fit(name, BODY, 150.0);
        let words = crate::fl!("common-quick-vpn-on", name = short.as_str());
        let disconnect_label = crate::fl!("common-disconnect");
        let disconnect: Element<'a, M> = if self.has_red_accent() {
            self.danger_button(disconnect_label, off)
        } else {
            let disconnect = text(disconnect_label)
                .size(self.text_size(SMALL))
                .font(self.font);
            button(container(disconnect).center_y(28))
                .on_press(off)
                .padding(0)
                .style(move |_: &Theme, status| button::Style {
                    text_color: if status == button::Status::Active {
                        self.quiet
                    } else {
                        self.danger
                    },
                    ..button::Style::default()
                })
                .into()
        };
        let content = row![
            self.tinted(Icon::ShieldOn, self.accent),
            self.words(words, BODY, self.text),
            space().width(Length::Fill),
            disconnect
        ]
        .spacing(12)
        .align_y(Alignment::Center);
        let content = container(content).center_y(36).padding([0.0, INSET]);
        Slide::new(content, shown, self.glass_surface()).into()
    }

    /// A row with words and nothing to click
    pub fn note<'a, M: 'a>(self, words: impl text::IntoFragment<'a>) -> Element<'a, M> {
        container(self.words(words, BODY, self.quiet))
            .center_y(ROW)
            .padding(iced::padding::left(8.0 + CHECK + 10.0))
            .into()
    }

    /// One of a few choices on a line: its own piece of the line, with its name under it
    pub fn step<'a, M: Clone + 'a>(
        self,
        name: impl text::IntoFragment<'a>,
        chosen: bool,
        message: M,
    ) -> Element<'a, M> {
        let tint = if chosen { self.text } else { self.quiet };
        let content = column![
            self.mark(chosen, Length::Fill, 5.0),
            self.words(name, 11.0, tint)
        ]
        .spacing(5);
        // Its own pieces show what is chosen, so there is no background under the pointer
        button(content)
            .on_press(message)
            .padding([4, 0])
            .width(Length::Fill)
            .style(|_: &Theme, _| button::Style::default())
            .into()
    }

    /// Settings that are not in the grid, to put back
    pub fn tray<'a, M: Clone + 'a, S: AsRef<str>>(
        self,
        spare: impl Iterator<Item = (Icon, S, M)>,
    ) -> Element<'a, M> {
        self.spare(crate::fl!("common-quick-spare-title"), spare)
    }

    /// The same under another title
    pub fn spare<'a, M: Clone + 'a, S: AsRef<str>>(
        self,
        title: impl text::IntoFragment<'a>,
        spare: impl Iterator<Item = (Icon, S, M)>,
    ) -> Element<'a, M> {
        let chips = spare.map(|(icon, name, add)| {
            let words = format!("+ {}", name.as_ref());
            let width = (10.0 + 15.0 + 7.0 + self.width(&words, SMALL) + 12.0).ceil();
            let content = row![
                self.sized(icon, self.quiet, 15.0),
                self.words(words, SMALL, self.text)
            ]
            .spacing(7)
            .align_y(Alignment::Center);
            let chip = button(container(content).center_y(Length::Fill))
                .on_press(add)
                .padding(iced::padding::left(10))
                .width(width)
                .height(32)
                .style(move |_: &Theme, status| button::Style {
                    background: (status != button::Status::Active).then(|| self.hover.into()),
                    border: border::rounded(self.round),
                    ..button::Style::default()
                });
            stack![chip, self.dashes(width, 32.0)].into()
        });
        let chips = row(chips.collect::<Vec<_>>()).spacing(8);
        let title = self.words(title, TINY, self.quiet);
        container(column![title, chips.wrap()].spacing(8))
            .padding([2.0, INSET])
            .into()
    }

    /// A dashed pill, for something that isn't there yet
    pub(crate) fn dashes<'a, M: 'a>(self, width: f32, height: f32) -> Element<'a, M> {
        let (inner_width, inner_height) = (width - 1.0, height - 1.0);
        let radius = inner_height / 2.0;
        let drawing = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {height}"><rect x="0.5" y="0.5" width="{inner_width}" height="{inner_height}" rx="{radius}" fill="none" stroke="black" stroke-dasharray="3 3"/></svg>"#
        );
        svg(svg::Handle::from_memory(drawing.into_bytes()))
            .width(width)
            .height(height)
            .style(move |_: &Theme, _| svg::Style {
                color: Some(self.dots),
            })
            .into()
    }

    pub fn slider<'a, M: 'a>(
        self,
        value: u32,
        max: u32,
        active: bool,
        on_change: impl Fn(u32) -> M + 'a,
    ) -> Element<'a, M> {
        let bar = if active { self.accent } else { self.dots };
        Dots::new(value, max, bar, self.dots, self.text, on_change).into()
    }

    /// A line for something with an amount or a few choices, behind its icon. A click on the
    /// icon can do something. At its end is how much it is, and a click on that can open a list.
    pub fn line<'a, M: Clone + 'a>(
        self,
        icon: Icon,
        on_icon: Option<M>,
        line: Element<'a, M>,
        amount: Option<(u32, Option<M>)>,
    ) -> Element<'a, M> {
        let start: Element<'a, M> = match on_icon {
            Some(message) => self.icon_press(icon, 7.0, message),
            None => container(self.icon(icon)).padding(7).into(),
        };
        let has_amount = amount.is_some();
        let end: Element<'a, M> = match amount {
            Some((amount, open)) => {
                let words = self.words(amount.to_string(), SMALL, self.quiet);
                let words = container(words).center(Length::Fill);
                match open {
                    Some(open) => self
                        .press(words, open)
                        .padding(0)
                        .width(AMOUNT - 12.0)
                        .height(28)
                        .into(),
                    None => container(words).width(AMOUNT - 12.0).height(28).into(),
                }
            }
            None => space().width(24).into(),
        };
        let line = container(line)
            .width(Length::Fill)
            .padding(iced::padding::right(12));
        // The icon has room around it for a click, which reaches into the inset and the gap
        row![start, space().width(5), line, end]
            .padding(iced::padding::left(INSET - 7.0).right(if has_amount { 6.0 } else { INSET }))
            .align_y(Alignment::Center)
            .into()
    }
}

/// What the menu symbol reports
pub struct SymbolEvents<M> {
    pub enter: M,
    pub exit: M,
    pub press: M,
    pub release: M,
}

/// What is at the end of a row in a list
pub enum End {
    Empty,
    Action(String),
    Locked,
}

impl Colors {
    /// How wide the words are on screen
    pub fn width(self, words: &str, size: f32) -> f32 {
        self.width_in(words, size, self.font)
    }

    pub fn width_in(self, words: &str, size: f32, font: Font) -> f32 {
        type Paragraph = <iced::Renderer as advanced_text::Renderer>::Paragraph;
        Paragraph::with_text(advanced_text::Text {
            content: words,
            bounds: Size::INFINITE,
            size: self.text_size(size).into(),
            line_height: advanced_text::LineHeight::default(),
            font,
            align_x: advanced_text::Alignment::Default,
            align_y: iced::alignment::Vertical::Top,
            shaping: advanced_text::Shaping::Advanced,
            wrapping: advanced_text::Wrapping::None,
        })
        .min_width()
    }

    /// The same for words in this font
    pub fn fit_in(self, words: &str, size: f32, room: f32, font: Font) -> String {
        Self { font, ..self }.fit(words, size, room)
    }

    /// Shortens words that take more than this many lines, each as high as this.
    pub fn fit_lines(self, words: &str, (size, line): (f32, f32), room: f32, lines: u32) -> String {
        type Paragraph = <iced::Renderer as advanced_text::Renderer>::Paragraph;
        let fits = |words: &str| {
            let paragraph = Paragraph::with_text(advanced_text::Text {
                content: words,
                bounds: Size::new(room, f32::INFINITY),
                size: size.into(),
                line_height: advanced_text::LineHeight::Absolute(line.into()),
                font: self.font,
                align_x: advanced_text::Alignment::Default,
                align_y: iced::alignment::Vertical::Top,
                shaping: advanced_text::Shaping::Advanced,
                wrapping: advanced_text::Wrapping::WordOrGlyph,
            });
            paragraph.min_height() < line * (lines as f32 + 0.5)
        };
        if fits(words) {
            return words.to_owned();
        }
        let ends: Vec<_> = words.char_indices().map(|(index, _)| index).collect();
        let short = |end: usize| format!("{}…", words[..end].trim_end());
        let count = ends.partition_point(|end| fits(&short(*end)));
        short(ends[count.saturating_sub(1)])
    }

    /// Shortens words that are wider than there is room for.
    pub(crate) fn fit(self, words: &str, size: f32, room: f32) -> String {
        let mut words = words.to_owned();
        if self.width(&words, size) <= room {
            return words;
        }
        while words.pop().is_some() {
            let short = format!("{}…", words.trim_end());
            if self.width(&short, size) <= room {
                return short;
            }
        }
        words
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: f32 = 96.0;

    #[test]
    fn turns_an_icon_inside_its_drawing() {
        let words = |handle: svg::Handle| match handle.data() {
            iced::advanced::svg::Data::Bytes(bytes) => String::from_utf8(bytes.to_vec()).unwrap(),
            iced::advanced::svg::Data::Path(_) => String::new(),
        };
        let turned = words(Icon::Settings.turned(60.0));
        assert_eq!(turned.matches("<svg").count(), 1);
        assert!(turned.contains(r#"<g transform="rotate(60.0 12 12)">"#));
        assert!(turned.trim_end().ends_with("</g></svg>"));
        assert!(!words(Icon::Settings.turned(0.0)).contains("rotate"));
    }

    #[test]
    fn shortens_what_takes_too_many_lines() {
        let fit = |words| DARK.fit_lines(words, (12.0, 15.0), 77.0, 2);
        assert_eq!(fit("Receipts.ods"), "Receipts.ods");
        let long = fit("The minutes of the meeting about the harbour in autumn.pdf");
        assert!(long.starts_with("The minutes") && long.ends_with('…'));
    }

    #[test]
    fn shortens_only_what_is_too_long() {
        assert_eq!(DARK.fit("Fjord", TINY, ROOM), "Fjord");
        let long = DARK.fit("Modern Mobile Mouse in the kitchen", TINY, ROOM);
        assert!(long.starts_with("Modern") && long.ends_with('…'));
        assert!(DARK.width(&long, TINY) <= ROOM);
    }

    #[test]
    fn search_highlight_matches_target_and_query_tokens() {
        let kit = DARK.highlighting(true);
        assert!(!DARK.is_highlighted("Mouse speed"));
        with_search_highlight(Some("Mouse speed"), Some("mouse"), || {
            assert!(kit.is_highlighted("Mouse speed"));
            assert!(!kit.is_highlighted("Mouse acceleration"));
        });
        with_search_highlight(None, Some("dark theme"), || {
            assert!(kit.is_highlighted("Dark theme"));
            assert!(!kit.is_highlighted("Light theme"));
        });
        assert!(!kit.is_highlighted("Mouse speed"));
    }

    #[test]
    fn panel_glass_combines_frosted_and_opacity_cleanly() {
        let mut kit = DARK;
        kit.frosted = Frosted {
            alpha: 0.6,
            panel: false,
            applets: true,
            system: true,
            windows: false,
        };
        // Frosted panel off: opacity works without blur
        assert_eq!(kit.panel_glass(1.0), (1.0, false));
        assert_eq!(kit.panel_glass(0.7), (0.7, false));
        assert_eq!(kit.panel_glass(0.0), (0.0, false));

        // Frosted panel on: multiplies opacity * alpha, never blurs at 0% panel opacity
        kit.frosted.panel = true;
        let (cover, blur) = kit.panel_glass(1.0);
        assert!((cover - 0.6).abs() < 1e-5 && blur);
        let (cover, blur) = kit.panel_glass(0.5);
        assert!((cover - 0.3).abs() < 1e-5 && blur);
        assert_eq!(kit.panel_glass(0.0), (0.0, false));

        // Clear glass (0% glass opacity) with visible panel still blurs
        kit.frosted.alpha = 0.0;
        assert_eq!(kit.panel_glass(1.0), (0.0, true));
        assert_eq!(kit.panel_glass(0.0), (0.0, false));

        // Per-target glass respects individual toggles
        kit.frosted.alpha = 0.5;
        assert!((kit.glass_for(GlassTarget::Applets) - 0.5).abs() < 1e-5);
        assert!((kit.glass_for(GlassTarget::System) - 0.5).abs() < 1e-5);
        assert_eq!(kit.glass_for(GlassTarget::Windows), 1.0);
    }

    #[test]
    fn on_glass_is_idempotent_and_border_over_preserves_alpha() {
        let mut kit = DARK;
        kit.frosted = Frosted {
            alpha: 0.7,
            panel: true,
            applets: true,
            system: true,
            windows: true,
        };
        let glass = kit.for_glass(GlassTarget::Applets);
        assert_eq!(glass.on_glass(), glass);
        assert!(glass.line.a < 0.2);

        let bg = glass.glass_surface();
        let border = glass.border_over(bg);
        assert!(
            border.a >= bg.a,
            "border alpha ({}) must not drop below glass fill alpha ({})",
            border.a,
            bg.a
        );
        assert_eq!(
            over(Color::TRANSPARENT, Color::TRANSPARENT),
            Color::TRANSPARENT
        );
    }
}
