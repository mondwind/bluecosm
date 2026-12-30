//! Pictures for wallpapers, small enough to show many of them. Making a small one from a big one
//! takes a moment, so each is kept for the next time.

use std::{
    fs::{self, File},
    hash::{DefaultHasher, Hash as _, Hasher as _},
    io::{self, BufWriter},
    path::{Path, PathBuf},
    sync::Once,
};

use cosmic_bg_config::{Color as Paint, Gradient, ScalingMode};
use iced::{Color, Degrees, Size, gradient::Linear, widget::image::Handle};
use image::{
    DynamicImage, ImageBuffer, ImageDecoder as _, ImageReader, Rgb, RgbImage, Rgba, RgbaImage,
};

use crate::widgets::dots::hue;

/// The kinds of pictures that can be shown
pub const KINDS: [&str; 5] = ["jpg", "jpeg", "png", "webp", "jxl"];
/// A small picture covers a tile in a grid, a large one a preview of a display, both on a sharp
/// screen.
const SMALL: Size<u32> = Size::new(336, 176);
const LARGE: Size<u32> = Size::new(800, 480);
/// How deep to look for pictures in a folder, and how many there can be. COSMIC does the same.
const DEEPEST: u32 = 3;
const MOST: usize = 500;

#[derive(Debug, Clone)]
pub struct Picture {
    pub small: Handle,
    /// The hue in degrees that stands out in it, if one does
    pub hue: Option<f32>,
}

/// All pictures in a folder and the folders in it, by name
pub fn find(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    look_in(folder, 1, &mut found);
    found.sort();
    found.truncate(MOST);
    found
}

fn look_in(folder: &Path, depth: u32, found: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for path in entries.flatten().map(|entry| entry.path()) {
        if path.is_dir() {
            if depth < DEEPEST {
                look_in(&path, depth + 1, found);
            }
        } else if is_picture(&path) {
            found.push(path);
        }
    }
}

pub fn is_picture(path: &Path) -> bool {
    let kind = path.extension().and_then(|kind| kind.to_str());
    kind.is_some_and(|kind| KINDS.iter().any(|known| kind.eq_ignore_ascii_case(known)))
}

/// Opens a picture as a small one. None if it can't be read.
pub fn small(path: &Path) -> Option<Picture> {
    let large = open(path)
        .inspect_err(|why| eprintln!("{} can't be shown: {why}", path.display()))
        .ok()?;
    let small = shrink(large, SMALL);
    Some(Picture {
        hue: main_hue(&small),
        small: handle(DynamicImage::from(small).into_rgba8()),
    })
}

/// Opens a picture as a large one.
pub fn large(path: &Path) -> Option<Handle> {
    let large = open(path).ok()?;
    Some(handle(DynamicImage::from(large).into_rgba8()))
}

/// A picture as it is on a display of this size, with every point of it
pub fn whole(path: &Path, size: Size<u32>, mode: &ScalingMode) -> image::ImageResult<RgbImage> {
    let kept = keep_as(path)?;
    let name = kept.file_stem().unwrap_or_default().to_string_lossy();
    let way = match mode {
        ScalingMode::Zoom => "zoom".to_owned(),
        ScalingMode::Stretch => "stretch".to_owned(),
        ScalingMode::Fit(color) => format!("fit-{:?}", color.map(f32::to_bits)),
    };
    let kept = kept.with_file_name(format!("{name}-{}x{}-{way}.jpg", size.width, size.height));
    if let Ok(picture) = image::open(&kept) {
        return Ok(picture.into_rgb8());
    }
    let picture = fill(&decode(path)?, size, mode);
    if let Err(why) = keep(&picture, &kept) {
        eprintln!("{} can't be kept: {why}", kept.display());
    }
    Ok(picture)
}

fn fill(picture: &RgbImage, size: Size<u32>, mode: &ScalingMode) -> RgbImage {
    use image::imageops::{FilterType::CatmullRom, crop_imm, overlay, resize};
    let Size { width, height } = size;
    let across = width as f32 / picture.width() as f32;
    let down = height as f32 / picture.height() as f32;
    let scaled = |scale: f32| {
        let part = |length: u32| ((length as f32 * scale).round() as u32).max(1);
        [part(picture.width()), part(picture.height())]
    };
    match mode {
        ScalingMode::Stretch => resize(picture, width, height, CatmullRom),
        ScalingMode::Zoom => {
            let [wide, high] = scaled(across.max(down));
            let (wide, high) = (wide.max(width), high.max(height));
            let picture = resize(picture, wide, high, CatmullRom);
            let (left, top) = ((wide - width) / 2, (high - height) / 2);
            crop_imm(&picture, left, top, width, height).to_image()
        }
        ScalingMode::Fit(color) => {
            let [wide, high] = scaled(across.min(down));
            let around = color.map(|part| (part * 255.0).round() as u8);
            let mut all = RgbImage::from_pixel(width, height, Rgb(around));
            let picture = resize(picture, wide.min(width), high.min(height), CatmullRom);
            let left = (width - picture.width()) / 2;
            let top = (height - picture.height()) / 2;
            overlay(&mut all, &picture, left.into(), top.into());
            all
        }
    }
}

/// The right part of a display that is this big, up to a slanted edge. It goes on top of a whole
/// picture. `fits` shows all of the picture, with black around it.
pub fn dark_half(paint: Half<'_>, size: (u32, u32), fits: bool) -> Handle {
    handle(half(paint, size, fits))
}

pub fn handle(picture: RgbaImage) -> Handle {
    Handle::from_rgba(picture.width(), picture.height(), picture.into_raw())
}

/// The middle of a picture as a square that is at most this big
pub(crate) fn square(path: &Path, most: u32) -> image::ImageResult<RgbImage> {
    let mut picture = decode(path)?;
    let (width, height) = picture.dimensions();
    let side = width.min(height);
    let (left, top) = ((width - side) / 2, (height - side) / 2);
    let square = image::imageops::crop(&mut picture, left, top, side, side).to_image();
    Ok(shrink(square, Size::new(most, most)))
}

/// The large picture that was kept, or a new one
fn open(path: &Path) -> image::ImageResult<RgbImage> {
    let kept = keep_as(path)?;
    if let Ok(picture) = image::open(&kept) {
        return Ok(picture.into_rgb8());
    }
    let large = shrink(decode(path)?, LARGE);
    if let Err(why) = keep(&large, &kept) {
        eprintln!("{} can't be kept: {why}", kept.display());
    }
    Ok(large)
}

/// Reads a picture of any size, the right way up.
fn decode(path: &Path) -> image::ImageResult<RgbImage> {
    static JXL: Once = Once::new();
    JXL.call_once(|| {
        jxl_image_rs_integration::register_image_decoding_hook();
    });
    let mut decoder = ImageReader::open(path)?
        .with_guessed_format()?
        .into_decoder()?;
    let orientation = decoder.orientation()?;
    let mut picture = DynamicImage::from_decoder(decoder)?;
    picture.apply_orientation(orientation);
    if !picture.color().has_alpha() {
        return Ok(picture.into_rgb8());
    }
    // Whatever is see-through is black on the desktop
    let picture = picture.into_rgba8();
    Ok(RgbImage::from_fn(
        picture.width(),
        picture.height(),
        |x, y| {
            let Rgba([red, green, blue, alpha]) = *picture.get_pixel(x, y);
            Rgb([red, green, blue].map(|part| (u16::from(part) * u16::from(alpha) / 255) as u8))
        },
    ))
}

/// Makes a picture just big enough to cover this area.
pub(crate) fn shrink(picture: RgbImage, area: Size<u32>) -> RgbImage {
    let (width, height) = picture.dimensions();
    let scale = (area.width as f32 / width as f32).max(area.height as f32 / height as f32);
    if scale >= 1.0 {
        return picture;
    }
    let part = |length: u32| ((length as f32 * scale).round() as u32).max(1);
    image::imageops::thumbnail(&picture, part(width), part(height))
}

fn keep_as(path: &Path) -> io::Result<PathBuf> {
    let about = fs::metadata(path)?;
    let mut name = DefaultHasher::new();
    path.hash(&mut name);
    // Files that come with the system all have the same date, so the size helps to tell a new one
    about.len().hash(&mut name);
    about.modified()?.hash(&mut name);
    let folder = bluecosm_core::config::cache_folder().join("bluecosm/wallpapers");
    Ok(folder.join(format!("{:016x}.jpg", name.finish())))
}

fn keep(picture: &RgbImage, file: &Path) -> image::ImageResult<()> {
    if let Some(folder) = file.parent() {
        fs::create_dir_all(folder)?;
    }
    // Under another name until it is whole
    let new = file.with_extension(format!("{:?}.new", std::thread::current().id()));
    let writer = BufWriter::new(File::create(&new)?);
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(writer, 90);
    picture.write_with_encoder(encoder)?;
    Ok(fs::rename(new, file)?)
}

/// The hue that most of the strong colours in a picture have
fn main_hue(picture: &RgbImage) -> Option<f32> {
    const PARTS: usize = 24;
    /// How colourful a picture is at least, on average. A black and white one has no hue.
    const FAINTEST: f32 = 0.07;
    let mut hues = [0.0; PARTS];
    let mut all = 0.0;
    for Rgb(parts) in picture.pixels() {
        let strength = f32::from(parts.iter().max()? - parts.iter().min()?) / 255.0;
        let [red, green, blue] = *parts;
        if let Some(hue) = hue(Color::from_rgb8(red, green, blue)) {
            let part = (hue / 360.0 * PARTS as f32) as usize % PARTS;
            // Strong colours stand out more than many faint ones
            hues[part] += strength * strength;
        }
        all += strength;
    }
    if all / ((picture.width() * picture.height()) as f32) < FAINTEST {
        return None;
    }
    // Hues next to each other count together
    let near = |part: usize| [part + PARTS - 1, part, part + 1].map(|part| hues[part % PARTS]);
    let best = (0..PARTS).max_by(|a, b| {
        let [a, b] = [a, b].map(|part| near(*part).iter().sum::<f32>());
        a.total_cmp(&b)
    })?;
    let [before, here, after] = near(best);
    let lean = (after - before) / (before + here + after);
    let hue = (best as f32 + 0.5 + lean) * 360.0 / PARTS as f32;
    Some(hue.rem_euclid(360.0))
}

/// A wallpaper that is only a colour
pub fn background(paint: &Paint) -> iced::Background {
    match paint {
        Paint::Single(color) => solid(*color).into(),
        Paint::Gradient(Gradient { colors, radius }) => {
            let last = (colors.len().max(2) - 1) as f32;
            let stops = colors.iter().enumerate();
            let gradient = stops.fold(Linear::new(Degrees(*radius)), |line, (index, color)| {
                line.add_stop(index as f32 / last, solid(*color))
            });
            iced::Gradient::from(gradient).into()
        }
    }
}

fn solid([red, green, blue]: [f32; 3]) -> Color {
    Color::from_rgb(red, green, blue)
}

/// What the dark half of a display shows
pub enum Half<'a> {
    Picture(Pixels<'a>),
    Paint(&'a Paint),
}

/// A picture that is in use elsewhere
pub type Pixels<'a> = ImageBuffer<Rgba<u8>, &'a [u8]>;

impl<'a> Half<'a> {
    pub fn of(picture: &'a Handle) -> Option<Self> {
        let Handle::Rgba {
            width,
            height,
            pixels,
            ..
        } = picture
        else {
            return None;
        };
        ImageBuffer::from_raw(*width, *height, &**pixels).map(Self::Picture)
    }
}

fn half(half: Half<'_>, (width, height): (u32, u32), fits: bool) -> RgbaImage {
    let color_at: Box<dyn Fn(u32, u32) -> [u8; 3]> = match half {
        Half::Picture(picture) => {
            let sides = [
                width as f32 / picture.width() as f32,
                height as f32 / picture.height() as f32,
            ];
            let scale = if fits {
                sides[0].min(sides[1])
            } else {
                sides[0].max(sides[1])
            };
            let part = |length: u32| ((length as f32 * scale).round() as u32).max(1);
            let (wide, high) = (part(picture.width()), part(picture.height()));
            let filter = image::imageops::FilterType::Triangle;
            let picture = image::imageops::resize(&picture, wide, high, filter);
            let left = (i64::from(wide) - i64::from(width)) / 2;
            let top = (i64::from(high) - i64::from(height)) / 2;
            Box::new(move |x, y| {
                let at = |start: i64, place: u32| u32::try_from(start + i64::from(place)).ok();
                let pixel = at(left, x)
                    .zip(at(top, y))
                    .and_then(|(x, y)| picture.get_pixel_checked(x, y));
                pixel.map_or([0; 3], |Rgba([red, green, blue, _])| [*red, *green, *blue])
            })
        }
        Half::Paint(paint) => {
            let (colors, turn) = match paint {
                Paint::Single(color) => (vec![*color], 0.0),
                Paint::Gradient(gradient) => (gradient.colors.to_vec(), gradient.radius),
            };
            let (sin, cos) = turn.to_radians().sin_cos();
            let across = move |x: f32, y: f32| x * sin - y * cos;
            let (wide, high) = (width as f32, height as f32);
            let reach = (wide * sin).abs().max((high * cos).abs()).max(1.0);
            Box::new(move |x, y| {
                let place = across(x as f32 - wide / 2.0, y as f32 - high / 2.0) / reach + 0.5;
                let place = place.clamp(0.0, 1.0) * (colors.len() - 1) as f32;
                let next = (place.ceil() as usize).min(colors.len() - 1);
                let [from, to] = [colors[place as usize], colors[next]];
                std::array::from_fn(|part| {
                    let part = crate::motion::mix(from[part], to[part], place.fract());
                    (part * 255.0).round() as u8
                })
            })
        }
    };
    RgbaImage::from_fn(width, height, |x, y| {
        let edge = width as f32 * (0.62 - 0.24 * y as f32 / height as f32);
        let covered = (x as f32 + 1.0 - edge).clamp(0.0, 1.0);
        if covered == 0.0 {
            return Rgba([0; 4]);
        }
        let [red, green, blue] = color_at(x, y);
        Rgba([red, green, blue, (covered * 255.0) as u8])
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_colour_that_stands_out() {
        let sky = Rgb([40, 110, 210]);
        let sand = Rgb([150, 140, 130]);
        let picture = RgbImage::from_fn(40, 40, |_, y| if y < 15 { sky } else { sand });
        let hue = main_hue(&picture).unwrap();
        assert!((200.0..230.0).contains(&hue), "{hue}");
        assert_eq!(
            main_hue(&RgbImage::from_pixel(9, 9, Rgb([90, 92, 91]))),
            None
        );
    }

    #[test]
    fn makes_pictures_that_still_cover() {
        let wide = shrink(RgbImage::new(4000, 1000), Size::new(336, 176));
        assert_eq!(wide.dimensions(), (704, 176));
        let little = shrink(RgbImage::new(100, 100), Size::new(336, 176));
        assert_eq!(little.dimensions(), (100, 100));
    }

    #[test]
    fn covers_only_the_dark_half() {
        let white = handle(RgbaImage::from_pixel(100, 100, Rgba([255; 4])));
        let covering = half(Half::of(&white).unwrap(), (200, 100), false);
        assert_eq!(covering.get_pixel(20, 50).0[3], 0);
        assert_eq!(covering.get_pixel(190, 50).0, [255; 4]);
        // Black next to a picture that isn't as wide as the display
        let fitting = half(Half::of(&white).unwrap(), (200, 100), true);
        assert_eq!(fitting.get_pixel(190, 50).0, [0, 0, 0, 255]);
        let red = Paint::Single([1.0, 0.0, 0.0]);
        let painted = half(Half::Paint(&red), (200, 100), false);
        assert_eq!(painted.get_pixel(190, 50).0, [255, 0, 0, 255]);
    }

    #[test]
    fn knows_pictures_by_their_name() {
        assert!(is_picture(Path::new("/a/sky.JPG")));
        assert!(!is_picture(Path::new("/a/f45.xml")));
    }
}
