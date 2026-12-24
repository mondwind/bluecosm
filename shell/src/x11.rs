//! Apps that still use X11: how large they are, and what they hear from other apps.

use std::io;

use serde::{Deserialize, Serialize};

use crate::config::{COMPOSITOR, Setting};

/// How X11 apps are scaled. The names are those in COSMIC's file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scaling {
    /// Always sharp, and games may not fill the screen
    #[serde(rename = "true")]
    Apps,
    /// The display's scale does it, which looks soft
    #[serde(rename = "false")]
    Compatible,
    /// By whole numbers
    #[serde(rename = "fractional")]
    Games,
}

/// Which keys X11 apps hear while another app is in use
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Keys {
    None,
    Modifiers,
    Combinations,
    All,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hearing {
    pub keyboard: Keys,
    /// Whether they hear the buttons of the mouse
    pub pointer: bool,
}

pub const SCALING: Setting<Scaling> = Setting::new(COMPOSITOR, "descale_xwayland", Scaling::Games);
pub const HEARING: Setting<Hearing> = Setting::new(
    COMPOSITOR,
    "xwayland_eavesdropping",
    Hearing {
        keyboard: Keys::None,
        pointer: false,
    },
);

/// The displays, and which one games and full screen apps prefer
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Screens {
    pub names: Vec<String>,
    pub preferred: Option<String>,
}

pub async fn screens() -> Screens {
    let list = tokio::process::Command::new("cosmic-randr")
        .args(["list", "--kdl"])
        .output();
    match list.await {
        Ok(list) => read_screens(&String::from_utf8_lossy(&list.stdout)),
        Err(why) => {
            eprintln!("The displays can't be listed: {why}");
            Screens::default()
        }
    }
}

fn read_screens(list: &str) -> Screens {
    let mut screens = Screens::default();
    let mut name = "";
    for line in list.lines().map(str::trim) {
        if let Some(rest) = line.strip_prefix("output ") {
            name = rest.split('"').nth(1).unwrap_or_default();
        } else if let Some(value) = line.strip_prefix("xwayland_primary ") {
            // Displays that are off can't be it, and say nothing about it
            let is_preferred = value.trim_start_matches('#') == "true";
            screens.names.push(name.to_owned());
            if is_preferred {
                screens.preferred = Some(name.to_owned());
            }
        }
    }
    screens
}

pub async fn prefer(screen: Option<String>) -> io::Result<()> {
    let mut command = tokio::process::Command::new("cosmic-randr");
    command.arg("xwayland");
    match screen {
        Some(screen) => command.args(["--primary", &screen]),
        None => command.arg("--no-primary"),
    };
    let status = command.status().await?;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(status.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn speaks_the_language_of_cosmics_files() {
        for (scaling, words) in [
            (Scaling::Apps, "true"),
            (Scaling::Compatible, "false"),
            (Scaling::Games, "fractional"),
        ] {
            assert_eq!(ron::from_str::<Scaling>(words).unwrap(), scaling);
            // It may put a mark in front, which every reader of these files knows
            let written = ron::to_string(&scaling).unwrap();
            assert_eq!(written.trim_start_matches("r#"), words);
            assert_eq!(ron::from_str::<Scaling>(&written).unwrap(), scaling);
        }
        let hearing: Hearing =
            ron::from_str("(\n keyboard: Combinations,\n pointer: true,\n)").unwrap();
        assert!(hearing.pointer && hearing.keyboard == Keys::Combinations);
    }

    #[test]
    fn finds_the_preferred_display() {
        let list = "output \"eDP-1\" enabled=#true {\n  xwayland_primary #false\n}\n\
                    output \"DP-2\" enabled=#true {\n  xwayland_primary #true\n}\n\
                    output \"DP-3\" enabled=#false {\n}\n";
        let screens = read_screens(list);
        assert_eq!(screens.names, ["eDP-1", "DP-2"]);
        assert_eq!(screens.preferred.as_deref(), Some("DP-2"));
    }
}
