//! The look of Bluecosm for the apps made for GNOME: its colours and shapes as a stylesheet, its icons
//! and its font. The stylesheet follows the theme in use. The terminal gets its colours too.
//!
//! COSMIC can do something similar with its own colours. Both would write the same file, so COSMIC's
//! stays off.

use std::{
    env, fs, io,
    os::unix::fs::symlink,
    path::{Path, PathBuf},
    process::Command,
};

mod bars;

use futures::StreamExt as _;
use iced::{Color, Font, color, font::Family};

use crate::{
    config::{self, Setting},
    kit::Colors,
    switch::between,
    themes,
    title_bar::TitleBar,
    watch::{self, Part},
};

/// Whether GNOME's apps look like Bluecosm
const ON: Setting<bool> = Setting::new("io.github.mondwind.Bluecosm", "gnome_apps", true);

/// COSMIC's icons and font, and what takes their place
pub(crate) const ICONS: [&str; 2] = ["Cosmic", "Bluecosm"];
pub(crate) const FONTS: [&str; 2] = ["Open Sans", "Adwaita Sans"];

const NAMES: &str = include_str!("gnome/names.css");
const VALUES: &str = include_str!("gnome/values.css");
const GTK4: &str = include_str!("gnome/gtk4.css");
const GTK3: &str = include_str!("gnome/gtk3.css");
const TERMINAL: &str = include_str!("gnome/terminal.conf");

const FILE: &str = "gtk.css";
/// Where the stylesheet itself is, next to the link that apps read
const OURS: &str = "bluecosm/gtk.css";
/// The name that someone's own stylesheet has in the meantime
const BEFORE: &str = "gtk.css.before-bluecosm";

pub fn is_on() -> bool {
    ON.read()
}

/// Turns the look on or off. It takes a moment.
pub(crate) fn turn(on: bool) -> io::Result<()> {
    ON.write(on)?;
    if on {
        dress()?;
        update()
    } else {
        take_away()
    }
}

/// Keeps the stylesheets like the theme in use, for as long as the session runs.
pub async fn keep() {
    const PARTS: &[Part] = &[Part::Look, Part::TitleBars];
    let mut changes = std::pin::pin!(watch::follow(&PARTS));
    while changes.next().await.is_some() {
        let work = tokio::task::spawn_blocking(|| {
            if !is_on() {
                return Ok(());
            }
            dress_once()?;
            update()
        });
        match work.await {
            Ok(Ok(())) => {}
            Ok(Err(why)) => eprintln!("GNOME's apps don't have the look of Bluecosm: {why}"),
            Err(why) => eprintln!("GNOME's apps can't be looked after: {why}"),
        }
    }
}

/// Takes the look away from GNOME's apps, as if Bluecosm had never been there. Whether it was on stays
/// known, for when Bluecosm's desktop comes back.
pub fn take_away() -> io::Result<()> {
    for folder in ["gtk-4.0", "gtk-3.0"] {
        give_back(&config::user_folder().join(folder))?;
    }
    undress_terminal(&terminal())?;
    let started = started();
    if started.exists() {
        fs::remove_file(started)?;
    }
    if setting(INTERFACE, "gtk-theme").is_some_and(|name| name.starts_with("adw-gtk3")) {
        gsettings(&["reset", INTERFACE, "gtk-theme"])?;
    }
    if setting(WINDOWS, BUTTONS).is_some_and(|now| now == bars::layout(TitleBar::read())) {
        gsettings(&["reset", WINDOWS, BUTTONS])?;
    }
    themes::swap_stock([ICONS[1], ICONS[0]], [FONTS[1], FONTS[0]]).map_err(io::Error::other)
}

/// Gives COSMIC's themes the icons and the font of Bluecosm, unless someone has chosen others.
pub(crate) fn dress() -> io::Result<()> {
    themes::swap_stock(ICONS, FONTS).map_err(io::Error::other)?;
    config::write_whole(started(), "")
}

/// The same, but only once. After that, COSMIC's own icons are a choice like all others.
fn dress_once() -> io::Result<()> {
    if started().exists() {
        return Ok(());
    }
    dress()
}

fn started() -> PathBuf {
    config::state_folder().join("bluecosm/gnome-apps")
}

/// Writes the stylesheets for the themes in use, if they differ from the files.
fn update() -> io::Result<()> {
    themes::stop_cosmic_css()?;
    let dark = config::DARK_MODE.read();
    let looks = [false, true].map(themes::look);
    let bar = TitleBar::read();
    let folder = config::user_folder();
    put(&folder.join("gtk-4.0"), &gtk4(&looks, dark, bar))?;
    put(
        &folder.join("gtk-3.0"),
        &gtk3(&looks[usize::from(dark)], bar),
    )?;
    dress_terminal(&terminal(), &looks)?;

    let mode = if dark { "prefer-dark" } else { "prefer-light" };
    set(INTERFACE, "color-scheme", mode)?;
    set(WINDOWS, BUTTONS, &bars::layout(bar))?;
    let theme = if dark { "adw-gtk3-dark" } else { "adw-gtk3" };
    if Path::new("/usr/share/themes").join(theme).is_dir() {
        set(INTERFACE, "gtk-theme", theme)?;
    }
    open_to_flatpaks()
}

// The stylesheets

/// For apps with GTK 4. Those from before 4.20 can't tell light from dark in a stylesheet, and get the
/// colours of the mode in use.
fn gtk4(looks: &[Colors; 2], dark: bool, bar: TitleBar) -> String {
    let colors = |dark: bool| {
        let look = &looks[usize::from(dark)];
        fill(NAMES, look) + &fill(VALUES, look)
    };
    let mode = |name, dark| {
        format!(
            "@media (prefers-color-scheme: {name}) {{\n{}}}\n",
            colors(dark)
        )
    };
    [
        colors(dark),
        mode("light", false),
        mode("dark", true),
        fill(GTK4, &looks[usize::from(dark)]),
        fill(&bars::gtk4(bar), &looks[usize::from(dark)]),
    ]
    .concat()
}

fn gtk3(look: &Colors, bar: TitleBar) -> String {
    fill(NAMES, look) + &fill(GTK3, look) + &fill(&bars::gtk3(bar), look)
}

/// Puts the values of a look in the place of their names, which are in capitals.
fn fill(sheet: &str, look: &Colors) -> String {
    let is_name = |letter: char| letter.is_ascii_uppercase() || letter == '_';
    let mut whole = String::with_capacity(sheet.len());
    let mut rest = sheet;
    while let Some(start) = rest.find(is_name) {
        let (before, from) = rest.split_at(start);
        let end = from.find(|letter| !is_name(letter)).unwrap_or(from.len());
        let (name, after) = from.split_at(end);
        whole.push_str(before);
        whole.push_str(&value(name, look).unwrap_or_else(|| name.to_owned()));
        rest = after;
    }
    whole + rest
}

fn value(name: &str, look: &Colors) -> Option<String> {
    let size = |size: f32| Some(format!("{size}px"));
    let color = match name {
        "SURFACE" => look.surface,
        "TEXT" => look.text,
        "QUIET" => look.quiet,
        "LINE" => look.line,
        "HOVER" => look.hover,
        "TINT" => look.tint,
        "OFF" => look.off,
        "DOTS" => look.dots,
        "ACCENT" => look.accent,
        "ON_ACCENT" => look.on_accent(),
        "TRACK" => look.track,
        "DANGER" => look.danger,
        "DANGER_FILL" => look.danger_tint,
        "SIDEBAR" => look.sidebar.unwrap_or(look.surface),
        "WINDOW_RADIUS" => return size(look.window_radius),
        "RADIUS" => return size(look.radius),
        "ROUND" => return size(look.round),
        "TERM_BLACK" => between(look.surface, look.text, 0.12),
        "TERM_WHITE" => look.quiet,
        "TERM_GREEN" => ink(look, color!(0x3d7a35), color!(0x8fbf7f)),
        "TERM_YELLOW" => ink(look, color!(0x8a5c00), color!(0xe0b860)),
        "TERM_PURPLE" => ink(look, color!(0x7d4bc0), color!(0xb99af0)),
        "TERM_CYAN" => ink(look, color!(0x1f747a), color!(0x6fc0c0)),
        "FONT" => return Some(family(look.font).to_owned()),
        _ => return None,
    };
    Some(hex(color))
}

/// The one of two colours that can be read on this look
fn ink(look: &Colors, dark: Color, light: Color) -> Color {
    let brightness = |color: Color| color.r + color.g + color.b;
    if brightness(look.surface) > brightness(look.text) {
        dark
    } else {
        light
    }
}

fn hex(color: Color) -> String {
    let [red, green, blue, _] = color.into_rgba8();
    format!("#{red:02x}{green:02x}{blue:02x}")
}

fn family(font: Font) -> &'static str {
    match font.family {
        // It ends up between quotes
        Family::Name(name) if !name.contains(['"', '\\', '\n']) => name,
        _ => FONTS[1],
    }
}

// The files

/// Writes the stylesheet, and links to it from where apps look. A stylesheet of the user's own steps
/// aside the first time. One that comes later wins.
fn put(folder: &Path, sheet: &str) -> io::Result<()> {
    let (link, ours) = (folder.join(FILE), folder.join(OURS));
    let is_new = !ours.exists();
    if fs::read_to_string(&ours).ok().as_deref() != Some(sheet) {
        config::write_whole(ours, sheet)?;
    }
    if is_ours(&link) {
        return Ok(());
    }
    if is_cosmics(&link) {
        fs::remove_file(&link)?;
    } else if link.symlink_metadata().is_ok() {
        let before = folder.join(BEFORE);
        if !is_new || before.symlink_metadata().is_ok() {
            return Ok(());
        }
        fs::rename(&link, before)?;
    }
    symlink(OURS, link)
}

/// Takes the stylesheet away, and brings back the one from before.
fn give_back(folder: &Path) -> io::Result<()> {
    let (link, ours) = (folder.join(FILE), folder.join(OURS));
    if is_ours(&link) {
        fs::remove_file(&link)?;
    }
    if ours.exists() {
        fs::remove_file(&ours)?;
        // Only if nothing else is in it
        let _ = ours.parent().map(fs::remove_dir);
    }
    let before = folder.join(BEFORE);
    if before.symlink_metadata().is_ok() && link.symlink_metadata().is_err() {
        fs::rename(before, link)?;
    }
    Ok(())
}

fn is_ours(link: &Path) -> bool {
    fs::read_link(link).is_ok_and(|to| to == Path::new(OURS))
}

/// Whether it leads to a stylesheet that COSMIC makes. GTK 3 gets the ones in the folder of GTK 4.
fn is_cosmics(link: &Path) -> bool {
    let sheets = ["dark", "light"].map(|mode| format!("gtk-4.0/cosmic/{mode}.css"));
    fs::read_link(link).is_ok_and(|to| sheets.iter().any(|sheet| to.ends_with(sheet)))
}

// The terminal, Blueshell. It has files of its own, in the format of Ghostty.

const SHADES: [&str; 2] = ["Bluecosm Light", "Bluecosm Dark"];
const TERMINAL_SETTINGS: &str = "\
# Bluecosm's look. Your own settings can go here too, and then this file stays as you leave it.
theme = light:Bluecosm Light,dark:Bluecosm Dark
window-padding-x = 12
window-padding-y = 8
";

fn terminal() -> PathBuf {
    let home = PathBuf::from(env::var_os("HOME").unwrap_or_default());
    home.join(".var/app/org.tunaos.blueshell/config/ghostty")
}

/// Offers the colours as themes, and uses them unless the terminal has settings already.
fn dress_terminal(folder: &Path, looks: &[Colors; 2]) -> io::Result<()> {
    for (name, look) in SHADES.iter().zip(looks) {
        let (file, words) = (folder.join("themes").join(name), fill(TERMINAL, look));
        if fs::read_to_string(&file).ok().as_deref() != Some(&words) {
            config::write_whole(file, &words)?;
        }
    }
    let settings = folder.join(TERMINAL_FILE);
    if settings.exists() || folder.join("config").exists() {
        return Ok(());
    }
    config::write_whole(settings, TERMINAL_SETTINGS)
}

const TERMINAL_FILE: &str = "config.ghostty";

/// Takes away what the terminal got, but not settings that someone has changed.
fn undress_terminal(folder: &Path) -> io::Result<()> {
    let settings = folder.join(TERMINAL_FILE);
    let is_ours = fs::read_to_string(&settings).is_ok_and(|words| words == TERMINAL_SETTINGS);
    let themes = SHADES.map(|name| folder.join("themes").join(name));
    for file in themes.into_iter().chain(is_ours.then_some(settings)) {
        if file.exists() {
            fs::remove_file(file)?;
        }
    }
    Ok(())
}

// What else apps look at

const INTERFACE: &str = "org.gnome.desktop.interface";
const WINDOWS: &str = "org.gnome.desktop.wm.preferences";
/// Which buttons windows have, and where
const BUTTONS: &str = "button-layout";

fn setting(schema: &str, name: &str) -> Option<String> {
    let answer = Command::new("gsettings")
        .args(["get", schema, name])
        .output()
        .ok()?;
    let words = String::from_utf8(answer.stdout).ok()?;
    Some(words.trim().trim_matches('\'').to_owned())
}

fn set(schema: &str, name: &str, value: &str) -> io::Result<()> {
    if setting(schema, name).as_deref() == Some(value) {
        return Ok(());
    }
    gsettings(&["set", schema, name, value])
}

fn gsettings(words: &[&str]) -> io::Result<()> {
    run(Command::new("gsettings").args(words))
}

fn run(command: &mut Command) -> io::Result<()> {
    let answer = command.output()?;
    if answer.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&answer.stderr);
    Err(io::Error::other(why.trim().to_owned()))
}

/// Apps from Flathub only see the stylesheets once they may read these folders.
fn open_to_flatpaks() -> io::Result<()> {
    let folders = ["xdg-config/gtk-4.0", "xdg-config/gtk-3.0"];
    let file = config::data_folder().join("flatpak/overrides/global");
    let known = fs::read_to_string(file).unwrap_or_default();
    if folders.iter().all(|folder| known.contains(folder)) {
        return Ok(());
    }
    let folders = folders.map(|folder| format!("--filesystem={folder}:ro"));
    let mut command = Command::new("flatpak");
    match run(command.args(["override", "--user"]).args(folders)) {
        // Without Flatpak there are no such apps
        Err(why) if why.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kit::colors;

    #[test]
    fn fills_in_every_value() {
        let bar = TitleBar::read();
        let sheets = [
            gtk4(&[colors(false), colors(true)], true, bar),
            gtk3(&colors(false), bar),
        ];
        for sheet in sheets {
            let mut words = sheet.split(|letter: char| !letter.is_ascii_uppercase());
            assert_eq!(words.find(|word| word.len() > 1), None);
            assert_eq!(sheet.matches('{').count(), sheet.matches('}').count());
        }
        assert_eq!(
            fill(
                "a { color: ON_ACCENT; border-radius: ROUND; }",
                &colors(false)
            ),
            "a { color: #ffffff; border-radius: 16px; }"
        );
    }

    fn folder(name: &str) -> PathBuf {
        let name = format!("bluecosm-gnome-{name}-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn brings_back_the_stylesheet_from_before() {
        let folder = folder("before");
        let link = folder.join(FILE);
        fs::write(&link, "own").unwrap();
        put(&folder, "one").unwrap();
        put(&folder, "two").unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "two");
        give_back(&folder).unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "own");
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn leaves_the_terminals_own_settings_alone() {
        let folder = folder("terminal");
        let settings = folder.join(TERMINAL_FILE);
        let looks = [colors(false), colors(true)];
        dress_terminal(&folder, &looks).unwrap();
        let theme = fs::read_to_string(folder.join("themes").join(SHADES[1])).unwrap();
        assert!(theme.contains("background = #272624\n"));
        assert_eq!(theme.matches('#').count(), 1 + 21, "every colour is there");
        undress_terminal(&folder).unwrap();
        assert!(!settings.exists());

        fs::write(&settings, "own").unwrap();
        dress_terminal(&folder, &looks).unwrap();
        undress_terminal(&folder).unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), "own");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn leaves_a_later_stylesheet_alone() {
        let folder = folder("later");
        let link = folder.join(FILE);
        put(&folder, "one").unwrap();
        fs::remove_file(&link).unwrap();
        fs::write(&link, "own").unwrap();
        put(&folder, "two").unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "own");
        give_back(&folder).unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "own");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn takes_the_place_of_the_stylesheet_from_cosmic() {
        let folder = folder("cosmic");
        let link = folder.join(FILE);
        symlink("/home/someone/.config/gtk-4.0/cosmic/dark.css", &link).unwrap();
        put(&folder, "one").unwrap();
        assert_eq!(fs::read_to_string(&link).unwrap(), "one");
        give_back(&folder).unwrap();
        assert!(link.symlink_metadata().is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
