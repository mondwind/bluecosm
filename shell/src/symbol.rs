//! The menu symbol: two full lines and a short one. Every Bluecosm menu uses it for its options.
//! It answers to the pointer, and turns into a tick to finish editing.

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
    /// 1 when it is a tick
    tick: Motion,
    pub hovered: bool,
    pub pressed: bool,
}

impl Default for Symbol {
    fn default() -> Self {
        Self {
            hover: Motion::new(0.0, 200),
            press: Motion::new(0.0, 280),
            tick: Motion::new(0.0, 280),
            hovered: false,
            pressed: false,
        }
    }
}

/// A line: its left end, its top, its width and its turn in degrees
type Bar = [f32; 4];

const REST: [Bar; 3] = [
    [2.25, 3.75, 13.5, 0.0],
    [2.25, 8.25, 13.5, 0.0],
    [2.25, 12.75, 8.25, 0.0],
];
const TICK: [Bar; 3] = [
    [9.0, 8.25, 0.0, 0.0],
    [2.3, 10.35, 6.2, 45.0],
    [4.9, 8.45, 11.6, -45.0],
];
/// The third line while it is held down
const FULL: f32 = 13.5;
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

    pub fn edit(&mut self, on: bool, now: Instant) {
        self.tick.go(f32::from(u8::from(on)), now);
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        [self.hover, self.press, self.tick]
            .into_iter()
            .any(|motion| motion.is_moving(now))
    }

    /// The symbol as it looks at this moment, as SVG
    pub fn draw(&self, now: Instant, lines: Color, dots: Color, resting: bool) -> String {
        let tick = self.tick.at(now);
        let press = self.press.at(now);
        let mut shapes = String::new();
        for (index, (rest, tick_bar)) in REST.into_iter().zip(TICK).enumerate() {
            let mut rest = rest;
            if index == 2 {
                rest[2] = mix(rest[2], FULL, press);
            }
            let [x, y, width, turn]: Bar =
                std::array::from_fn(|part| mix(rest[part], tick_bar[part], tick));
            let opacity = if index == 0 { 1.0 - tick } else { 1.0 };
            shapes += &bar(x, y, width, turn, opacity, lines);
        }
        if resting {
            let opacity = self.hover.at(now) * (1.0 - press);
            for x in TAIL {
                shapes += &bar(x, REST[2][1], THICKNESS, 0.0, opacity, dots);
            }
        }
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="{SIZE}" height="{SIZE}" viewBox="0 0 {SIZE} {SIZE}">{shapes}</svg>"#
        )
    }
}

fn bar(x: f32, y: f32, width: f32, turn: f32, opacity: f32, color: Color) -> String {
    if opacity <= 0.0 || width <= 0.0 {
        return String::new();
    }
    let middle = (x + width / 2.0, y + THICKNESS / 2.0);
    let [red, green, blue, _] = color.into_rgba8();
    format!(
        r##"<rect x="{x}" y="{y}" width="{width}" height="{THICKNESS}" rx="0.75" fill="#{red:02x}{green:02x}{blue:02x}" fill-opacity="{opacity}" transform="rotate({turn} {} {})"/>"##,
        middle.0, middle.1
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn has_three_lines_and_turns_into_a_tick() {
        let mut symbol = Symbol::default();
        let now = Instant::now();
        let bars = |symbol: &Symbol, now| {
            let drawing = symbol.draw(now, Color::WHITE, Color::BLACK, true);
            drawing.matches("<rect").count()
        };
        assert_eq!(bars(&symbol, now), 3);
        symbol.hover(true, now);
        let later = now + Duration::from_secs(1);
        assert_eq!(bars(&symbol, later), 5, "the dots complete the third line");
        symbol.hover(false, later);
        symbol.edit(true, later);
        assert_eq!(bars(&symbol, later + Duration::from_secs(1)), 2);
    }
}
