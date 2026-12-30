// SPDX-License-Identifier: GPL-3.0-only
//! Pure configuration types for Bluecosm window title bars (shared with `gnome.rs` and `bluecosm-ui`).

use serde::{Deserialize, Serialize};

use crate::config::{MAXIMIZE_BUTTON, MINIMIZE_BUTTON, Setting};

const PROGRAM: &str = "io.github.mondwind.Bluecosm.TitleBars";
pub const STYLE: Setting<Style> = Setting::new(PROGRAM, "style", Style::Plain);
pub const SIDE: Setting<Side> = Setting::new(PROGRAM, "side", Side::Right);
pub const TITLE: Setting<Title> = Setting::new(PROGRAM, "title", Title::Center);
pub const ICON: Setting<bool> = Setting::new(PROGRAM, "icon", false);
pub const TINT: Setting<bool> = Setting::new(PROGRAM, "tint", false);
/// In pixels
pub const HEIGHT: Setting<u32> = Setting::new(PROGRAM, "height", 36);
pub const LOWEST: u32 = 28;
pub const HIGHEST: u32 = 48;

/// How the buttons look. The names are those in the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Style {
    Plain,
    Round,
    /// Lines that turn into symbols when the pointer is near
    Lines,
    Leaf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Title {
    Side,
    Center,
    Hidden,
}

/// Everything that is set about title bars
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TitleBar {
    pub style: Style,
    pub side: Side,
    pub title: Title,
    pub icon: bool,
    pub tint: bool,
    pub height: u32,
    pub minimize: bool,
    pub maximize: bool,
}

impl TitleBar {
    pub fn read() -> Self {
        Self {
            style: STYLE.read(),
            side: SIDE.read(),
            title: TITLE.read(),
            icon: ICON.read(),
            tint: TINT.read(),
            height: HEIGHT.read().clamp(LOWEST, HIGHEST),
            minimize: MINIMIZE_BUTTON.read(),
            maximize: MAXIMIZE_BUTTON.read(),
        }
    }

    /// The buttons from left to right. Close is always at the edge.
    pub fn buttons(self) -> Vec<Button> {
        let mut buttons = vec![Button::Close];
        if self.maximize {
            buttons.insert(0, Button::Maximize);
        }
        if self.minimize {
            buttons.insert(0, Button::Minimize);
        }
        if self.side == Side::Left {
            buttons.rotate_right(1);
        }
        buttons
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Button {
    Minimize,
    Maximize,
    Restore,
    Close,
}
