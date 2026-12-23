//! Apps that are installed, and their icons.

use std::path::Path;

use freedesktop_desktop_entry::{desktop_entries, find_app_by_id, unicase::Ascii};
use iced::widget::{image, svg};

use crate::config::icon_theme;

/// The icon of an app
#[derive(Debug, Clone)]
pub enum Picture {
    Svg(svg::Handle),
    Image(image::Handle),
}

/// The icon for an app that goes by one of these names. It takes a moment, because it may look
/// through all apps.
pub fn icon(names: &[String]) -> Option<Picture> {
    let entries = desktop_entries(&[]);
    let known = names
        .iter()
        .filter_map(|name| find_app_by_id(&entries, Ascii::new(name))?.icon());
    known.chain(names.iter().map(String::as_str)).find_map(find)
}

fn find(icon: &str) -> Option<Picture> {
    if icon.starts_with('/') {
        return open(Path::new(icon));
    }
    let look = |theme: &str| {
        freedesktop_icons::lookup(icon)
            .with_size(48)
            .with_theme(theme)
            .find()
    };
    open(&look(&icon_theme()).or_else(|| look("hicolor"))?)
}

fn open(file: &Path) -> Option<Picture> {
    if file.extension().is_some_and(|kind| kind == "svg") {
        return Some(Picture::Svg(svg::Handle::from_path(file)));
    }
    let picture = ::image::open(file)
        .inspect_err(|why| eprintln!("{} can't be shown: {why}", file.display()))
        .ok()?;
    let picture = picture.into_rgba8();
    let handle = image::Handle::from_rgba(picture.width(), picture.height(), picture.into_raw());
    Some(Picture::Image(handle))
}
