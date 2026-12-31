//! Buttons that take something away. They are red, and an accent colour may be red too. Then they are
//! filled and have a symbol, so that nobody takes them for any other button.

use iced::{
    Alignment, Background, Color, Element, Length, Theme, border,
    widget::{button, container, row},
};

use crate::kit::{Colors, Icon};
use crate::widgets::switch::between;

const HEIGHT: f32 = 28.0;
/// How far apart two colours are on the wheel, in degrees, to be told from each other
const APART: f32 = 28.0;
/// Below this, a colour is grey to the eye
const GREY: f32 = 0.12;

/// Where a colour is on the wheel, in degrees. None for greys.
fn hue(color: Color) -> Option<f32> {
    let Color { r, g, b, .. } = color;
    let most = r.max(g).max(b);
    let range = most - r.min(g).min(b);
    if range < GREY {
        return None;
    }
    let sixth = if most == r {
        ((g - b) / range).rem_euclid(6.0)
    } else if most == g {
        (b - r) / range + 2.0
    } else {
        (r - g) / range + 4.0
    };
    Some(sixth * 60.0)
}

fn are_alike(one: Color, other: Color) -> bool {
    hue(one).zip(hue(other)).is_some_and(|(one, other)| {
        let apart = (one - other).abs();
        apart.min(360.0 - apart) < APART
    })
}

impl Colors {
    /// Whether the accent colour is so close to red that red alone says nothing
    pub(crate) fn has_red_accent(self) -> bool {
        are_alike(self.accent, self.danger)
    }

    /// The colours of a button that takes something away: its words, and what they are on if it is
    /// filled
    pub(crate) fn danger_paint(self) -> (Color, Option<Color>) {
        if self.has_red_accent() {
            (self.ink_on(self.danger), Some(self.danger))
        } else {
            (self.danger, None)
        }
    }

    /// Its words, with a symbol if red isn't enough
    pub(crate) fn danger_words<'a, M: 'a>(
        self,
        words: impl iced::widget::text::IntoFragment<'a>,
        size: f32,
        ink: Color,
    ) -> Element<'a, M> {
        let words = words.into_fragment();
        let icon = if words == crate::fl!("common-disconnect") || words == "Disconnect" {
            Icon::Unplugged
        } else {
            Icon::Bin
        };
        let icon = self.has_red_accent().then(|| self.sized(icon, ink, 13.0));
        row![]
            .push(icon)
            .push(self.words(words, size, ink))
            .spacing(6)
            .align_y(Alignment::Center)
            .into()
    }

    /// The quiet way to something that takes away
    pub(crate) fn danger_button<'a, M: Clone + 'a>(
        self,
        words: impl iced::widget::text::IntoFragment<'a>,
        message: M,
    ) -> Element<'a, M> {
        const WORDS: f32 = 12.5;
        const INSET: f32 = 10.0;
        let (ink, fill) = self.danger_paint();
        button(container(self.danger_words(words, WORDS, ink)).center_y(Length::Fill))
            .on_press(message)
            .padding([0.0, INSET])
            .height(HEIGHT)
            .style(move |_: &Theme, status| button::Style {
                background: match (status, fill) {
                    (button::Status::Active, fill) => fill.map(Background::Color),
                    (_, Some(fill)) => Some(between(fill, self.text, 0.12).into()),
                    (_, None) => Some(self.hover.into()),
                },
                border: border::rounded(HEIGHT / 2.0),
                ..button::Style::default()
            })
            .into()
    }
}

#[cfg(test)]
mod tests {
    use iced::color;

    use super::*;

    #[test]
    fn red_accents_are_told_apart() {
        let danger = color!(0xad2f27);
        assert!(are_alike(danger, color!(0xe05a4a)), "red");
        assert!(
            are_alike(danger, color!(0xd4405f)),
            "pink, on the other side"
        );
        assert!(!are_alike(danger, color!(0x2f6bd8)), "blue");
        assert!(!are_alike(danger, color!(0xe0b040)), "yellow");
        assert!(!are_alike(danger, color!(0x8a8684)), "grey");
    }
}
