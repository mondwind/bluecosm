//! The menu symbol: two full lines and a short one. Every Bluecosm menu uses it for its options.
//! It answers to the pointer.

use std::time::Instant;

use iced::Color;

use crate::motion::{Motion, mix};

/// Its size, and that of the drawing below
pub const SIZE: f32 = 18.0;
const THICKNESS: f32 = 1.5;

#[derive(Debug, Clone, Copy)]
pub struct Symbol {
    /// 1 while the pointer is on it
    hover: Motion,
    /// 1 while it is held down
    press: Motion,
    pub hovered: bool,
    pub pressed: bool,
}

impl Default for Symbol {
    fn default() -> Self {
        Self {
            hover: Motion::new(0.0, 200),
            press: Motion::new(0.0, 280),
            hovered: false,
            pressed: false,
        }
    }
}

/// The lines: where they start, their tops and their width
const START: f32 = 2.25;
const TOPS: [f32; 3] = [3.75, 8.25, 12.75];
const FULL: f32 = 13.5;
/// The third one, which is as long as the others while it is held down
const SHORT: f32 = 8.25;
/// Where the two dots are that complete the third line
const TAIL: [f32; 2] = [12.0, 14.25];

impl Symbol {
    pub fn hover(&mut self, on: bool, now: Instant) {
        self.hovered = on;
        self.hover.go(f32::from(u8::from(on)), now);
        if !on {
            self.press(false, now);
        }
    }

    pub fn press(&mut self, on: bool, now: Instant) {
        self.pressed = on;
        self.press.go(f32::from(u8::from(on)), now);
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.hover.is_moving(now) || self.press.is_moving(now)
    }

    /// The symbol as it looks at this moment, as SVG
    pub fn draw(&self, now: Instant, lines: Color, dots: Color) -> String {
        let press = self.press.at(now);
        let [top, middle, bottom] = TOPS;
        let mut shapes = bar(START, top, FULL, 1.0, lines) + &bar(START, middle, FULL, 1.0, lines);
        shapes += &bar(START, bottom, mix(SHORT, FULL, press), 1.0, lines);
        for x in TAIL {
            let opacity = self.hover.at(now) * (1.0 - press);
            shapes += &bar(x, bottom, THICKNESS, opacity, dots);
        }
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">{shapes}</svg>"#
        )
    }
}

fn bar(x: f32, y: f32, width: f32, opacity: f32, color: Color) -> String {
    if opacity <= 0.0 {
        return String::new();
    }
    let [red, green, blue, _] = color.into_rgba8();
    format!(
        r##"<rect x="{x}" y="{y}" width="{width}" height="{THICKNESS}" rx="0.75" fill="#{red:02x}{green:02x}{blue:02x}" fill-opacity="{opacity}"/>"##
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn has_three_lines_and_answers_to_the_pointer() {
        let mut symbol = Symbol::default();
        let now = Instant::now();
        let bars = |symbol: &Symbol, now| {
            let drawing = symbol.draw(now, Color::WHITE, Color::BLACK);
            drawing.matches("<rect").count()
        };
        assert_eq!(bars(&symbol, now), 3);
        symbol.hover(true, now);
        let later = now + Duration::from_secs(1);
        assert_eq!(bars(&symbol, later), 5, "the dots complete the third line");
    }
}
