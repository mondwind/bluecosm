// SPDX-License-Identifier: GPL-3.0-only

//! Bluecosm's panel shows the volume and the like itself. On every screen with the panel, COSMIC's
//! display for them stays out of sight. Without the panel it is back, so that nothing gets lost.

use std::{env, fs, path::PathBuf};

use serde::Deserialize;
use smithay::{
    backend::renderer::utils::with_renderer_surface_state,
    desktop::{LayerSurface, layer_map_for_output},
    output::Output,
    wayland::shell::wlr_layer::{Anchor, KeyboardInteractivity},
};

const PANEL: &str = "bluecosm-panel";

/// What this has to know of the panel's settings
#[derive(Deserialize)]
#[serde(default)]
struct Panel {
    /// "Show volume and other news in the clock"
    shows_volume: bool,
}

impl Default for Panel {
    fn default() -> Self {
        Self { shows_volume: true }
    }
}

impl Panel {
    fn read() -> Self {
        let folder = env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .filter(|it| it.is_absolute())
            .or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")));
        folder
            .and_then(|it| fs::read_to_string(it.join("bluecosm/panel.ron")).ok())
            .map(|words| Self::parse(&words))
            .unwrap_or_default()
    }

    /// The panel takes its usual settings too if it can't read them
    fn parse(words: &str) -> Self {
        ron::from_str(words).unwrap_or_default()
    }
}

/// Whether the panel shows this on the screen in place of COSMIC
pub fn is_in_panel(surface: &LayerSurface, output: &Output) -> bool {
    let state = surface.cached_state();
    is_pop_up(
        surface.namespace(),
        state.keyboard_interactivity,
        state.anchor,
    ) && has_panel(output)
        // Read once for each time that something shows
        && surface.user_data().get_or_insert_threadsafe(Panel::read).shows_volume
}

fn has_panel(output: &Output) -> bool {
    layer_map_for_output(output).layers().any(|it| {
        it.namespace() == PANEL
            // Before that it has nothing to show yet
            && with_renderer_surface_state(it.wl_surface(), |state| state.buffer().is_some())
                .unwrap_or(false)
    })
}

/// COSMIC's password window and the numbers of the displays have the same name. The first one takes
/// the keyboard, and the others are at the top.
fn is_pop_up(name: &str, keyboard: KeyboardInteractivity, anchor: Anchor) -> bool {
    name == "osd" && keyboard == KeyboardInteractivity::None && anchor == Anchor::BOTTOM
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_the_panel_shows_is_hidden() {
        let none = KeyboardInteractivity::None;
        assert!(is_pop_up("osd", none, Anchor::BOTTOM));
        assert!(!is_pop_up("osd", none, Anchor::TOP));
        assert!(!is_pop_up(
            "osd",
            KeyboardInteractivity::Exclusive,
            Anchor::BOTTOM
        ));
        assert!(!is_pop_up("notifications", none, Anchor::BOTTOM));
    }

    #[test]
    fn follows_the_switch_of_the_panel() {
        let words = "(\n    far_left: [Workspaces, Tiling],\n    shape: Islands,\n    display: \
                     Some(\"DP-1\"),\n    shows_volume: false,\n    hub: (parts: [Clock]),\n)";
        assert!(!Panel::parse(words).shows_volume);
        assert!(Panel::parse("(hides: true)").shows_volume);
        assert!(Panel::parse("nonsense").shows_volume);
    }
}
