//! The big clock and the wallpaper as finished pictures. The clock moves and shrinks as one picture,
//! so no letter has to be drawn again on the way.

use bluecosm_core::hardware::wallpapers::{self, Source};
use bluecosm_ui::pictures::{self, handle};
use iced::{
    Background, Color, Font, Size,
    advanced::graphics::text::{
        cosmic_text::{
            Align, Attrs, Buffer, Color as Ink, Family, Metrics, Shaping, SwashCache, Weight,
        },
        font_system,
    },
    widget::image::Handle,
};
use image::{Rgba, RgbaImage, imageops};

/// The size of the clock with its date, before it moves
pub const CLOCK: Size = Size::new(760.0, 208.0);
const DATE: (f32, f32) = (20.0, 28.0);
const TIME: (f32, f32) = (168.0, 176.0);

/// The clock in several sizes, each half as large as the one before. Small ones keep it smooth when
/// it shrinks.
#[derive(Debug, Clone)]
pub struct Clock {
    sizes: Vec<Handle>,
}

impl Clock {
    pub fn draw(date: &str, time: &str, font: Font, scale: f32) -> Self {
        let width = (CLOCK.width * scale).ceil() as u32;
        let height = (CLOCK.height * scale).ceil() as u32;
        // All of it is white, and only as much of it shows as there is ink
        let mut picture = RgbaImage::from_pixel(width, height, Rgba([255, 255, 255, 0]));
        write(
            &mut picture,
            date,
            font,
            Weight::MEDIUM,
            DATE,
            0.0,
            0.0,
            scale,
        );
        write(
            &mut picture,
            time,
            font,
            Weight::LIGHT,
            TIME,
            -0.045,
            DATE.1,
            scale,
        );
        let mut sizes = Vec::new();
        while picture.height() > 12 {
            let half = (picture.width().div_ceil(2), picture.height().div_ceil(2));
            let small = imageops::thumbnail(&picture, half.0, half.1);
            sizes.push(handle(std::mem::replace(&mut picture, small)));
        }
        Self { sizes }
    }

    pub fn pictures(&self) -> &[Handle] {
        &self.sizes
    }

    /// The one to show at this part of its full size
    pub fn at(&self, size: f32) -> &Handle {
        // Never one that has to grow
        let step = (1.0 / size.clamp(0.01, 1.0)).log2().floor() as usize;
        &self.sizes[step.min(self.sizes.len() - 1)]
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "it says how one line of letters looks"
)]
fn write(
    picture: &mut RgbaImage,
    words: &str,
    font: Font,
    weight: Weight,
    (size, line): (f32, f32),
    spacing: f32,
    top: f32,
    scale: f32,
) {
    let mut fonts = font_system()
        .write()
        .expect("nothing fails while it holds this");
    let fonts = fonts.raw();
    let family = match font.family {
        iced::font::Family::Name(name) => Family::Name(name),
        _ => Family::SansSerif,
    };
    let look = Attrs::new()
        .family(family)
        .weight(weight)
        .letter_spacing(spacing);
    let mut buffer = Buffer::new(fonts, Metrics::new(size * scale, line * scale));
    let width = picture.width() as f32;
    buffer.set_size(fonts, Some(width), None);
    buffer.set_text(fonts, words, &look, Shaping::Advanced, Some(Align::Center));
    buffer.shape_until_scroll(fonts, false);
    let top = (top * scale).round() as i32;
    let mut ink = SwashCache::new();
    buffer.draw(
        fonts,
        &mut ink,
        Ink::rgb(255, 255, 255),
        |x, y, wide, high, color| {
            for y in y + top..y + top + high as i32 {
                for x in x..x + wide as i32 {
                    let (Ok(x), Ok(y)) = (u32::try_from(x), u32::try_from(y)) else {
                        continue;
                    };
                    if x < picture.width() && y < picture.height() {
                        let Rgba([.., cover]) = picture.get_pixel_mut(x, y);
                        // Letters can overlap a little
                        *cover = (*cover).max(color.a());
                    }
                }
            }
        },
    );
}

/// What is behind everything on a display
#[derive(Debug, Clone)]
pub struct Paper {
    pub paint: Paint,
    /// How much darker it has to be for white letters
    pub dim: f32,
}

#[derive(Debug, Clone)]
pub enum Paint {
    Picture(Handle),
    Fill(Background),
}

impl Default for Paper {
    fn default() -> Self {
        Self {
            paint: Paint::Fill(Color::from_rgb8(0x22, 0x36, 0x5c).into()),
            dim: 0.0,
        }
    }
}

impl Paper {
    /// Opens the wallpaper of a display. It takes a moment, and the first time a longer one.
    pub fn open(display: &str, size: Size<u32>, dark: bool) -> Self {
        let Some((source, mode)) = wallpapers::now_on(display, dark) else {
            return Self::default();
        };
        match source {
            Source::Color(paint) => Self {
                paint: Paint::Fill(pictures::background(&paint)),
                dim: 0.12,
            },
            Source::Path(path) => match pictures::whole(&path, size, &mode) {
                Ok(picture) => Self {
                    dim: dim(&picture),
                    paint: Paint::Picture(handle(image::DynamicImage::from(picture).into_rgba8())),
                },
                Err(why) => {
                    eprintln!("{} can't be shown: {why}", path.display());
                    Self::default()
                }
            },
        }
    }
}

/// White letters need something darker behind them. This looks at the middle, where they are.
fn dim(picture: &image::RgbImage) -> f32 {
    let (width, height) = picture.dimensions();
    let (mut all, mut count) = (0.0, 0.0);
    for y in (height / 8..height * 7 / 8).step_by(16) {
        for x in (width / 4..width * 3 / 4).step_by(16) {
            let [red, green, blue] = picture.get_pixel(x, y).0.map(f32::from);
            all += (0.3 * red + 0.59 * green + 0.11 * blue) / 255.0;
            count += 1.0;
        }
    }
    let light = if count > 0.0 { all / count } else { 0.0 };
    ((light - 0.3) * 0.9).clamp(0.0, 0.5)
}

#[cfg(test)]
mod tests {
    use bluecosm_ui::kit;

    use super::*;

    #[test]
    fn the_clock_never_has_to_grow() {
        let clock = Clock::draw("Wednesday", "9:41", kit::FONT, 1.0);
        let width = |size| match clock.at(size) {
            Handle::Rgba { width, .. } => *width as f32 / CLOCK.width,
            _ => 0.0,
        };
        for size in [1.0, 0.9, 0.5, 0.3, 0.08] {
            assert!(width(size) >= size, "{size}");
            assert!(width(size) <= size * 2.0 + 0.01, "{size}");
        }
    }

    #[test]
    fn only_light_pictures_get_darker() {
        let one = |light: u8| image::RgbImage::from_pixel(200, 100, image::Rgb([light; 3]));
        assert_eq!(dim(&one(40)), 0.0);
        assert!(dim(&one(230)) > 0.4);
    }
}
