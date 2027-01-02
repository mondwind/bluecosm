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
use serde::{Deserialize, Serialize};

use crate::{
    config::{self, Setting},
    desktop::title_bar::TitleBar,
    theme::palette::{DEFAULT_FONT, Palette, Rgba},
    watch::{self, Part},
};

/// Whether GNOME's apps look like Bluecosm
const ON: Setting<bool> = Setting::new("io.github.mondwind.Bluecosm", "gnome_apps", true);

/// COSMIC's icons and font, and what takes their place
pub const ICONS: [&str; 2] = ["Cosmic", "Bluecosm"];
pub const FONTS: [&str; 2] = ["Open Sans", "Adwaita Sans"];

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

/// The folder and setting file controlling `gnome_apps`, for `watch::Part::GnomeApps`.
pub(crate) fn place() -> (PathBuf, Option<&'static str>) {
    (ON.folder(), Some("gnome_apps"))
}

fn should_take_away(previously_on: Option<bool>, has_marker: bool, has_state: bool) -> bool {
    previously_on == Some(true) || has_marker || has_state
}

/// Turns the look on or off. It takes a moment.
pub fn turn(on: bool) -> io::Result<()> {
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
    const PARTS: &[Part] = &[Part::Look, Part::TitleBars, Part::GnomeApps];
    let mut changes = std::pin::pin!(watch::follow(&PARTS));
    let mut was_on = None;
    while changes.next().await.is_some() {
        let prev = was_on;
        let work = tokio::task::spawn_blocking(move || {
            let on = is_on();
            let result = if on {
                dress_once().and_then(|()| update())
            } else if should_take_away(prev, started().exists(), state_file().exists()) {
                take_away()
            } else {
                Ok(())
            };
            (on, result)
        });
        match work.await {
            Ok((on, Ok(()))) => was_on = Some(on),
            Ok((on, Err(why))) => {
                was_on = Some(on);
                eprintln!("GNOME's apps don't have the look of Bluecosm: {why}");
            }
            Err(why) => eprintln!("GNOME's apps can't be looked after: {why}"),
        }
    }
}

/// Values last written by Bluecosm so `take_away()` only reverts what Bluecosm changed.
#[derive(Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Applied {
    button_layout: Option<String>,
    color_scheme: Option<String>,
    #[serde(default)]
    text_scaling_factor: Option<String>,
    stopped_cosmic_css: bool,
}

fn state_file() -> PathBuf {
    config::state_folder().join("bluecosm/gnome-state.ron")
}

fn read_applied(path: &Path) -> Applied {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| ron::from_str(&text).ok())
        .unwrap_or_default()
}

fn write_applied(path: &Path, applied: &Applied) -> io::Result<()> {
    let text = ron::ser::to_string_pretty(applied, ron::ser::PrettyConfig::default())
        .map_err(io::Error::other)?;
    config::write_whole(path.to_path_buf(), &text)
}

fn run_step<E: std::fmt::Display>(errors: &mut Vec<String>, result: Result<(), E>) {
    if let Err(why) = result {
        errors.push(why.to_string());
    }
}

fn should_reset_color_scheme(current: Option<&str>, applied: &Applied) -> bool {
    let Some(current) = current else {
        return false;
    };
    match applied.color_scheme.as_deref() {
        Some(expected) => current == expected,
        None => matches!(current, "prefer-dark" | "prefer-light"),
    }
}

fn should_reset_button_layout(current: Option<&str>, applied: &Applied, fallback: &str) -> bool {
    let expected = applied.button_layout.as_deref().unwrap_or(fallback);
    current == Some(expected)
}

fn should_reset_text_scaling(current: Option<&str>, applied: &Applied) -> bool {
    let (Some(current), Some(expected)) = (current, applied.text_scaling_factor.as_deref()) else {
        return false;
    };
    match (
        current.trim().parse::<f32>(),
        expected.trim().parse::<f32>(),
    ) {
        (Ok(cur), Ok(exp)) => (cur - exp).abs() < 0.005,
        _ => current.trim() == expected.trim(),
    }
}

/// Takes the look away from GNOME's apps, as if Bluecosm had never been there. Whether it was on stays
/// known, for when Bluecosm's desktop comes back. Collects every error instead of stopping at the first.
pub fn take_away() -> io::Result<()> {
    let mut errors = Vec::new();
    for folder in ["gtk-4.0", "gtk-3.0"] {
        run_step(&mut errors, give_back(&config::user_folder().join(folder)));
    }
    run_step(&mut errors, undress_terminal(&terminal()));
    let state_path = state_file();
    let applied = read_applied(&state_path);
    for path in [started(), state_path] {
        if path.exists() {
            run_step(&mut errors, fs::remove_file(path));
        }
    }
    if setting(INTERFACE, "gtk-theme").is_some_and(|name| name.starts_with("adw-gtk3")) {
        run_step(&mut errors, gsettings(&["reset", INTERFACE, "gtk-theme"]));
    }
    if should_reset_color_scheme(setting(INTERFACE, "color-scheme").as_deref(), &applied) {
        run_step(
            &mut errors,
            gsettings(&["reset", INTERFACE, "color-scheme"]),
        );
    }
    let fallback_layout = bars::layout(TitleBar::read());
    if should_reset_button_layout(
        setting(WINDOWS, BUTTONS).as_deref(),
        &applied,
        &fallback_layout,
    ) {
        run_step(&mut errors, gsettings(&["reset", WINDOWS, BUTTONS]));
    }
    if should_reset_text_scaling(
        setting(INTERFACE, "text-scaling-factor").as_deref(),
        &applied,
    ) {
        run_step(
            &mut errors,
            gsettings(&["reset", INTERFACE, "text-scaling-factor"]),
        );
    }
    if applied.stopped_cosmic_css {
        run_step(&mut errors, crate::theme::palette::restore_cosmic_css());
    }
    run_step(
        &mut errors,
        crate::theme::palette::swap_stock([ICONS[1], ICONS[0]], [FONTS[1], FONTS[0]]),
    );
    if errors.is_empty() {
        Ok(())
    } else {
        Err(io::Error::other(errors.join("; ")))
    }
}

/// Gives COSMIC's themes the icons and the font of Bluecosm, unless someone has chosen others.
pub fn dress() -> io::Result<()> {
    crate::theme::palette::swap_stock(ICONS, FONTS).map_err(io::Error::other)?;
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
    let state_path = state_file();
    let before = read_applied(&state_path);
    let mut applied = Applied {
        button_layout: before.button_layout.clone(),
        color_scheme: before.color_scheme.clone(),
        text_scaling_factor: before.text_scaling_factor.clone(),
        stopped_cosmic_css: before.stopped_cosmic_css,
    };
    if crate::theme::palette::stop_cosmic_css()? {
        applied.stopped_cosmic_css = true;
    }
    let dark = config::DARK_MODE.read();
    let looks = [false, true].map(crate::theme::palette::palette);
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
    applied.color_scheme = Some(mode.to_owned());
    let layout = bars::layout(bar);
    set(WINDOWS, BUTTONS, &layout)?;
    applied.button_layout = Some(layout);
    let scale = crate::theme::palette::text_scale();
    if (scale - 1.0).abs() > 0.001 || applied.text_scaling_factor.is_some() {
        let value = format!("{scale:.2}");
        set(INTERFACE, "text-scaling-factor", &value)?;
        applied.text_scaling_factor = Some(value);
    }
    let theme = if dark { "adw-gtk3-dark" } else { "adw-gtk3" };
    if Path::new("/usr/share/themes").join(theme).is_dir() {
        set(INTERFACE, "gtk-theme", theme)?;
    }
    if applied != before {
        write_applied(&state_path, &applied)?;
    }
    open_to_flatpaks()
}

// The stylesheets

/// For apps with GTK 4. Those from before 4.20 can't tell light from dark in a stylesheet, and get the
/// colours of the mode in use.
fn gtk4(looks: &[Palette; 2], dark: bool, bar: TitleBar) -> String {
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

fn gtk3(look: &Palette, bar: TitleBar) -> String {
    fill(NAMES, look) + &fill(GTK3, look) + &fill(&bars::gtk3(bar), look)
}

/// Puts the values of a look in the place of their names, which are in capitals.
fn fill(sheet: &str, look: &Palette) -> String {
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

fn value(name: &str, look: &Palette) -> Option<String> {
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
        "TERM_BLACK" => look.surface.between(look.text, 0.12),
        "TERM_WHITE" => look.quiet,
        "TERM_GREEN" => ink(look, Rgba::hex(0x3d7a35, 1.0), Rgba::hex(0x8fbf7f, 1.0)),
        "TERM_YELLOW" => ink(look, Rgba::hex(0x8a5c00, 1.0), Rgba::hex(0xe0b860, 1.0)),
        "TERM_PURPLE" => ink(look, Rgba::hex(0x7d4bc0, 1.0), Rgba::hex(0xb99af0, 1.0)),
        "TERM_CYAN" => ink(look, Rgba::hex(0x1f747a, 1.0), Rgba::hex(0x6fc0c0, 1.0)),
        "FONT" => return Some(family(&look.font_name).to_owned()),
        _ => return None,
    };
    Some(color.to_hex())
}

/// The one of two colours that can be read on this look
fn ink(look: &Palette, dark: Rgba, light: Rgba) -> Rgba {
    let brightness = |color: Rgba| color.r + color.g + color.b;
    if brightness(look.surface) > brightness(look.text) {
        dark
    } else {
        light
    }
}

fn family(name: &str) -> &str {
    // It ends up between quotes
    if !name.is_empty() && !name.contains(['"', '\\', '\n']) {
        name
    } else {
        DEFAULT_FONT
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
fn dress_terminal(folder: &Path, looks: &[Palette; 2]) -> io::Result<()> {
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
    use crate::theme::palette::Palette;

    #[test]
    fn fills_in_every_value() {
        let bar = TitleBar::read();
        let sheets = [
            gtk4(&[Palette::light(), Palette::dark()], true, bar),
            gtk3(&Palette::light(), bar),
        ];
        for sheet in sheets {
            let mut words = sheet.split(|letter: char| !letter.is_ascii_uppercase());
            assert_eq!(words.find(|word| word.len() > 1), None);
            assert_eq!(sheet.matches('{').count(), sheet.matches('}').count());
        }
        assert_eq!(
            fill(
                "a { color: ON_ACCENT; border-radius: ROUND; }",
                &Palette::light()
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
        let looks = [Palette::light(), Palette::dark()];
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

    #[test]
    fn remembers_applied_gnome_state_and_collects_errors() {
        let dir = folder("state");
        let path = dir.join("gnome-state.ron");
        let applied = Applied {
            button_layout: Some("close:".to_owned()),
            color_scheme: Some("prefer-dark".to_owned()),
            text_scaling_factor: Some("1.15".to_owned()),
            stopped_cosmic_css: true,
        };
        write_applied(&path, &applied).unwrap();
        let read = read_applied(&path);
        assert_eq!(read, applied);
        assert!(should_reset_button_layout(
            Some("close:"),
            &read,
            ":minimize,maximize,close"
        ));
        assert!(!should_reset_button_layout(
            Some(":minimize,maximize,close"),
            &read,
            ":minimize,maximize,close"
        ));
        assert!(should_reset_color_scheme(Some("prefer-dark"), &read));
        assert!(!should_reset_color_scheme(Some("default"), &read));
        assert!(should_reset_color_scheme(
            Some("prefer-light"),
            &Applied::default()
        ));
        assert!(should_reset_text_scaling(Some("1.15"), &read));
        assert!(should_reset_text_scaling(Some("1.150000"), &read));
        assert!(!should_reset_text_scaling(Some("1.5"), &read));
        assert!(!should_reset_text_scaling(
            Some("1.15"),
            &Applied::default()
        ));

        let mut errors = Vec::new();
        run_step(&mut errors, Err::<(), _>("first"));
        run_step(&mut errors, Ok::<(), &str>(()));
        run_step(&mut errors, Err::<(), _>("second"));
        assert_eq!(errors, vec!["first", "second"]);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn watches_gnome_apps_toggle_and_guards_take_away() {
        assert_eq!(place().1, Some("gnome_apps"));
        assert!(!should_take_away(None, false, false));
        assert!(!should_take_away(Some(false), false, false));
        assert!(should_take_away(Some(true), false, false));
        assert!(should_take_away(Some(false), true, false));
        assert!(should_take_away(None, false, true));
    }
}
