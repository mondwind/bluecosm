// SPDX-License-Identifier: GPL-3.0-only
//! Unified `cosmic-randr list --kdl` parser shared by displays, wallpapers, and X11 settings.

use std::io;

pub const TOOL: &str = "cosmic-randr";

/// One connected display output parsed from `cosmic-randr list --kdl`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Output {
    /// Connector name (e.g. `"eDP-1"`, `"DP-2"`).
    pub id: String,
    pub enabled: bool,
    /// Model string from the `description` KDL line, if non-empty.
    pub model: Option<String>,
    /// Physical size in millimetres, if reported.
    pub physical: (u32, u32),
    pub position: (i32, i32),
    /// Scale in percent (e.g. 100 for `1.0`).
    pub scale: u32,
    pub transform: Transform,
    /// Connector name being mirrored, if any.
    pub mirroring: Option<String>,
    pub modes: Vec<Mode>,
    pub current_mode: Option<Mode>,
    pub adaptive: Adaptive,
    pub adapts: Adapts,
    /// Whether this output reports `xwayland_primary #true` / `#false`.
    pub xwayland_primary: Option<bool>,
}

impl Output {
    pub fn is_built_in(&self) -> bool {
        const BUILT_IN: [&str; 3] = ["eDP-", "LVDS-", "DSI-"];
        BUILT_IN.iter().any(|prefix| self.id.starts_with(prefix))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Mode {
    pub size: (u32, u32),
    /// Refresh rate in millihertz (thousandths of a hertz).
    pub rate: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Transform {
    #[default]
    Normal,
    Quarter,
    Half,
    ThreeQuarters,
    Flipped {
        is_upright: bool,
    },
}

impl Transform {
    pub fn parse(word: &str) -> Self {
        match word {
            "rotate90" => Self::Quarter,
            "rotate180" => Self::Half,
            "rotate270" => Self::ThreeQuarters,
            "flipped" | "flipped180" => Self::Flipped { is_upright: false },
            "flipped90" | "flipped270" => Self::Flipped { is_upright: true },
            _ => Self::Normal,
        }
    }

    pub const fn as_arg(self) -> Option<&'static str> {
        match self {
            Self::Normal => Some("normal"),
            Self::Quarter => Some("rotate90"),
            Self::Half => Some("rotate180"),
            Self::ThreeQuarters => Some("rotate270"),
            Self::Flipped { .. } => None,
        }
    }

    pub const fn is_upright(self) -> bool {
        matches!(
            self,
            Self::Quarter | Self::ThreeQuarters | Self::Flipped { is_upright: true }
        )
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Adaptive {
    Always,
    Automatic,
    #[default]
    Off,
}

impl Adaptive {
    pub const fn as_arg(self) -> &'static str {
        match self {
            Self::Always => "true",
            Self::Automatic => "automatic",
            Self::Off => "false",
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Adapts {
    #[default]
    Never,
    Always,
    Freely,
}

/// Runs `cosmic-randr list --kdl` and parses all outputs.
pub async fn list() -> io::Result<Vec<Output>> {
    let output = tokio::process::Command::new(TOOL)
        .args(["list", "--kdl"])
        .output()
        .await?;
    if output.status.success() {
        Ok(parse(&String::from_utf8_lossy(&output.stdout)))
    } else {
        let why = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        Err(io::Error::other(why))
    }
}

/// Parses `cosmic-randr list --kdl` output into structured [`Output`] records.
pub fn parse(list: &str) -> Vec<Output> {
    let mut outputs: Vec<Output> = Vec::new();
    let is_true = |words: &str| words.trim_start_matches('#').starts_with("true");

    for line in list.lines().map(str::trim) {
        let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
        let first_quoted = || quoted(rest).next().unwrap_or_default();

        if word == "output" {
            outputs.push(Output {
                id: first_quoted().to_owned(),
                enabled: rest.split("enabled=").nth(1).is_some_and(is_true),
                scale: 100,
                ..Output::default()
            });
            continue;
        }
        let Some(output) = outputs.last_mut() else {
            continue;
        };

        let mut numbers = rest.split(' ').filter_map(|part| part.parse::<i32>().ok());
        let mut pair = || Some((numbers.next()?, numbers.next()?));

        match word {
            "description" => {
                let model = rest
                    .split_once("model=")
                    .and_then(|(_, after)| quoted(after).next())
                    .map(str::trim)
                    .filter(|model| !model.is_empty());
                output.model = model.map(str::to_owned);
            }
            "physical" => {
                let (width, height) = pair().unwrap_or_default();
                output.physical = (width.max(0) as u32, height.max(0) as u32);
            }
            "position" => {
                output.position = pair().unwrap_or_default();
            }
            "scale" => {
                let scale = rest.parse::<f32>().unwrap_or(1.0);
                output.scale = (scale * 100.0).round() as u32;
            }
            "transform" => {
                output.transform = Transform::parse(first_quoted());
            }
            "mirroring" => {
                output.mirroring = Some(first_quoted().to_owned());
            }
            "adaptive_sync_support" => {
                output.adapts = match first_quoted() {
                    "requires_modeset" => Adapts::Always,
                    _ if is_true(rest) => Adapts::Freely,
                    _ => Adapts::Never,
                };
            }
            "adaptive_sync" => {
                output.adaptive = match first_quoted() {
                    "automatic" => Adaptive::Automatic,
                    _ if is_true(rest) => Adaptive::Always,
                    _ => Adaptive::Off,
                };
            }
            "xwayland_primary" => {
                output.xwayland_primary = Some(is_true(rest));
            }
            "mode" => {
                let mut u_nums = rest.split(' ').filter_map(|part| part.parse::<u32>().ok());
                if let (Some(width), Some(height), Some(rate)) =
                    (u_nums.next(), u_nums.next(), u_nums.next())
                {
                    let mode = Mode {
                        size: (width, height),
                        rate,
                    };
                    output.modes.push(mode);
                    if rest.split("current=").nth(1).is_some_and(is_true) {
                        output.current_mode = Some(mode);
                    }
                }
            }
            _ => {}
        }
    }
    outputs
}

/// Yields the contents of double-quoted substrings in `text`.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    text.split('"').skip(1).step_by(2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_output_fields() {
        let kdl = r#"
output "DP-2" enabled=#true {
  description make="Dell" model="U2723QE"
  physical 597 336
  position 1920 0
  scale 1.5
  transform "rotate90"
  adaptive_sync_support "requires_modeset"
  adaptive_sync "automatic"
  xwayland_primary #true
  modes {
    mode 3840 2160 60000 current=#true preferred=#true
    mode 2560 1440 59951
  }
}
output "eDP-1" enabled=true {
  physical 294 165
  position 0 0
  scale 1.25
  transform "normal"
  adaptive_sync_support true
  adaptive_sync false
  xwayland_primary #false
  modes {
    mode 1920 1080 120000 current=true
  }
}
output "HDMI-A-1" enabled=#false {
  mirroring "eDP-1"
}
"#;
        let outputs = parse(kdl);
        assert_eq!(outputs.len(), 3);

        let dp = &outputs[0];
        assert_eq!(dp.id, "DP-2");
        assert!(dp.enabled);
        assert!(!dp.is_built_in());
        assert_eq!(dp.model.as_deref(), Some("U2723QE"));
        assert_eq!(dp.physical, (597, 336));
        assert_eq!(dp.position, (1920, 0));
        assert_eq!(dp.scale, 150);
        assert_eq!(dp.transform, Transform::Quarter);
        assert!(dp.transform.is_upright());
        assert_eq!(dp.adapts, Adapts::Always);
        assert_eq!(dp.adaptive, Adaptive::Automatic);
        assert_eq!(dp.xwayland_primary, Some(true));
        assert_eq!(dp.modes.len(), 2);
        assert_eq!(
            dp.current_mode,
            Some(Mode {
                size: (3840, 2160),
                rate: 60000,
            })
        );

        let edp = &outputs[1];
        assert_eq!(edp.id, "eDP-1");
        assert!(edp.enabled);
        assert!(edp.is_built_in());
        assert_eq!(edp.model, None);
        assert_eq!(edp.scale, 125);
        assert_eq!(edp.transform, Transform::Normal);
        assert_eq!(edp.adapts, Adapts::Freely);
        assert_eq!(edp.adaptive, Adaptive::Off);
        assert_eq!(edp.xwayland_primary, Some(false));
        assert_eq!(
            edp.current_mode,
            Some(Mode {
                size: (1920, 1080),
                rate: 120000,
            })
        );

        let hdmi = &outputs[2];
        assert_eq!(hdmi.id, "HDMI-A-1");
        assert!(!hdmi.enabled);
        assert_eq!(hdmi.mirroring.as_deref(), Some("eDP-1"));
        assert_eq!(hdmi.xwayland_primary, None);
    }
}
