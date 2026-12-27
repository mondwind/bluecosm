//! The shelf: files to have at hand, and what was copied lately.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use bluecosm_shell::{
    clips::Clip,
    drops, files,
    kept::Kept,
    kit::{Colors, Icon},
    pictures::{self, Picture},
};
use iced::{
    Alignment, Element, Length, Task, Theme, border,
    widget::{button, column, container, image, mouse_area, row, space, stack, text},
};
use jiff::Timestamp;

use super::{BODY, Message, SMALL, Tab, strong, word_button};
use crate::{Bar, pointing};

/// How wide the files are, all together
const FILES: f32 = 264.0;
const TILE: f32 = 80.0;
const SPACING: f32 = 12.0;
const HEAD: f32 = 28.0;
const ROW: f32 = 32.0;
/// How long it says that something was copied
const SAYS: Duration = Duration::from_millis(1600);
const BUTTON: (f32, f32) = (24.0, 8.0);
/// How far from its middle files can be held to open the hub
const REACH: f32 = 120.0;

pub struct Shelf {
    pub kept: Kept,
    /// None for a file that has no picture
    small: HashMap<PathBuf, Option<Picture>>,
    /// Whether files are held over the hub
    holds: bool,
    /// The clip or file that the pointer is on
    clip: Option<usize>,
    file: Option<PathBuf>,
    says_copied: bool,
}

impl Shelf {
    pub fn new() -> Self {
        Self {
            kept: Kept::read(),
            small: HashMap::new(),
            holds: false,
            clip: None,
            file: None,
            says_copied: false,
        }
    }

    pub fn closed(&mut self) {
        self.kept.forget();
        // The pictures would only take room
        self.small.clear();
        self.holds = false;
        self.clip = None;
        self.file = None;
        self.says_copied = false;
    }
}

#[derive(Debug, Clone)]
pub enum Do {
    Drag(drops::Event),
    /// Asks for files to put on it
    Choose,
    Add(Vec<PathBuf>),
    Open(PathBuf),
    TakeOff(PathBuf),
    ClearFiles,
    Look(PathBuf, Look),
    PointFile(Option<PathBuf>),
    PointClip(Option<usize>),
    Copy(usize),
    Copied,
    ClearClips,
}

/// What a file looks like
#[derive(Debug, Clone)]
pub enum Look {
    Gone,
    Plain,
    Picture(Picture),
}

fn look(path: &Path) -> Look {
    if !path.exists() {
        return Look::Gone;
    }
    let picture = pictures::is_picture(path).then(|| pictures::small(path));
    picture.flatten().map_or(Look::Plain, Look::Picture)
}

impl Bar {
    pub fn is_shelf_open(&self) -> bool {
        self.hub.at.is_some() && self.hub.tab == Tab::Shelf
    }

    pub fn update_shelf(&mut self, wish: Do) -> Task<crate::Message> {
        let shelf = &mut self.hub.shelf;
        match wish {
            Do::Drag(event) => return self.drag_files(event),
            Do::Choose => {
                self.close();
                return Task::perform(
                    files::open_several("Put on the shelf", ("All files", &["*"])),
                    |files| {
                        crate::Message::Hub(Message::Shelf(Do::Add(files.unwrap_or_else(|why| {
                            eprintln!("Files can't be chosen: {why}");
                            Vec::new()
                        }))))
                    },
                );
            }
            Do::Add(files) => {
                if !files.is_empty() {
                    shelf.kept.add(files, Timestamp::now());
                    self.write_shelf();
                }
            }
            Do::Open(file) => {
                let open = tokio::process::Command::new("xdg-open").arg(&file).spawn();
                match open {
                    Ok(mut open) => {
                        tokio::spawn(async move { open.wait().await });
                    }
                    Err(why) => eprintln!("{} can't be opened: {why}", file.display()),
                }
                self.close();
            }
            Do::TakeOff(file) => {
                shelf.kept.take_off(&file);
                shelf.file = None;
                self.write_shelf();
            }
            Do::ClearFiles => {
                shelf.kept.clear_or_undo();
                self.write_shelf();
            }
            Do::Look(file, look) => match look {
                Look::Gone => {
                    shelf.kept.lose(&file);
                    self.write_shelf();
                }
                Look::Plain => drop(shelf.small.insert(file, None)),
                Look::Picture(picture) => drop(shelf.small.insert(file, Some(picture))),
            },
            Do::PointFile(file) => shelf.file = file,
            Do::PointClip(index) => shelf.clip = index,
            Do::Copy(index) => {
                shelf.says_copied = true;
                shelf.clip = None;
                self.copy_clip(index);
                return Task::perform(tokio::time::sleep(SAYS), |()| {
                    crate::Message::Hub(Message::Shelf(Do::Copied))
                });
            }
            Do::Copied => shelf.says_copied = false,
            Do::ClearClips => self.clear_or_undo_clips(),
        }
        Task::none()
    }

    fn write_shelf(&self) {
        if let Err(why) = self.hub.shelf.kept.write() {
            eprintln!("The shelf can't be kept: {why}");
        }
    }

    /// Loses what was on the shelf for long enough.
    pub fn tidy_shelf(&mut self) {
        let (keep, now) = (self.panel.hub.keep, Timestamp::now());
        if self.hub.shelf.kept.tidy(keep, now) {
            self.write_shelf();
        }
        if self.panel.hub.has(Tab::Shelf)
            && let Some(oldest) = keep.oldest(now)
        {
            self.copied.clips.tidy(oldest);
        }
    }

    /// Finds out what the files look like that nobody has looked at yet.
    pub fn look_at_files(&mut self) -> Task<crate::Message> {
        if !self.is_shelf_open() {
            return Task::none();
        }
        let Shelf { kept, small, .. } = &mut self.hub.shelf;
        let new = kept.all().filter(|file| !small.contains_key(*file));
        let new: Vec<_> = new.cloned().collect();
        let tasks = new.into_iter().map(|file| {
            small.insert(file.clone(), None);
            let path = file.clone();
            let look = tokio::task::spawn_blocking(move || look(&path));
            Task::perform(look, move |look| {
                let look = look.unwrap_or(Look::Plain);
                crate::Message::Hub(Message::Shelf(Do::Look(file.clone(), look)))
            })
        });
        Task::batch(tasks)
    }

    /// The pointer belongs to the other window meanwhile, so the hub opens and closes by itself.
    fn drag_files(&mut self, event: drops::Event) -> Task<crate::Message> {
        let was_held = self.hub.shelf.holds;
        match event {
            drops::Event::Over(x) => {
                // Nobody tells which display they are over. They come from the window in use, so it is
                // most likely the one with that window.
                let window = self.hub.at.or_else(|| self.window_in_use());
                let screen = |screen: &&crate::Screen| Some(screen.window) == window;
                let Some(screen) = self.screens.iter().find(screen) else {
                    return Task::none();
                };
                let is_open = self.hub.at == window;
                let half = if is_open {
                    self.panel.hub.width() / 2.0
                } else {
                    REACH
                };
                let from_middle = (x - screen.size.width / 2.0).abs();
                let holds = from_middle < half * self.panel.size.scale();
                if holds && !is_open && !self.arranges {
                    self.open_hub(screen.window, Some(Tab::Shelf));
                } else if holds && !was_held {
                    self.turn_to(Tab::Shelf);
                }
                self.hub.shelf.holds = holds;
                if holds && !was_held {
                    // It doesn't close while they are held there
                    self.pointing.stay();
                }
                if was_held && !holds {
                    return self.pointing.leave_soon();
                }
                self.draws = holds != was_held;
            }
            drops::Event::Away => {
                self.hub.shelf.holds = false;
                self.draws = was_held;
                if was_held {
                    return self.pointing.leave_soon();
                }
            }
            drops::Event::Dropped(files) => {
                self.hub.shelf.holds = false;
                self.draws = true;
                if was_held {
                    return self.update_shelf(Do::Add(files));
                }
            }
        }
        Task::none()
    }

    pub fn shelf(&self, kit: Colors) -> Element<'_, Message> {
        let files = self.files(kit).map(Message::Shelf);
        let clips = self.clips(kit).map(Message::Shelf);
        row![
            container(files).width(FILES),
            container(clips).width(Length::Fill)
        ]
        .spacing(36)
        .into()
    }

    fn files(&self, kit: Colors) -> Element<'_, Do> {
        let shelf = &self.hub.shelf;
        let clear = clear(shelf.kept.can_undo(), shelf.kept.is_empty());
        let head = head(kit, "Files", clear.map(|words| (words, Do::ClearFiles)));
        let tiles = shelf.kept.all().map(|file| self.file(kit, file));
        let tiles = tiles.chain([self.drop_here(kit)]);
        let tiles = row(tiles).spacing(SPACING).wrap().vertical_spacing(8);
        column![head, kit.scroll(tiles)].spacing(8).into()
    }

    fn file(&self, kit: Colors, file: &Path) -> Element<'_, Do> {
        let shelf = &self.hub.shelf;
        let picture = shelf.small.get(file).and_then(Option::as_ref);
        let look: Element<'_, Do> = match picture {
            Some(picture) => image(picture.small.clone())
                .width(TILE)
                .height(TILE)
                .content_fit(iced::ContentFit::Cover)
                .border_radius(14)
                .into(),
            None => container(kit.sized(Icon::Document, kit.quiet_color(), 26.0))
                .center(TILE)
                .into(),
        };
        let look = tile(kit, look, Do::Open(file.to_owned()));
        let is_pointed = shelf.file.as_deref() == Some(file);
        let off = is_pointed.then(|| {
            let cross = kit.sized(Icon::Close, kit.text(), 12.0);
            let off = button(container(cross).center(Length::Fill))
                .on_press(Do::TakeOff(file.to_owned()))
                .padding(0)
                .width(22)
                .height(22)
                .style(move |_: &Theme, _| button::Style {
                    background: Some(kit.surface_color().into()),
                    border: border::rounded(11),
                    ..button::Style::default()
                });
            container(off).align_right(TILE).padding(4)
        });
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let all = column![stack![look].push(off), under(kit, &name, kit.text())].spacing(8);
        mouse_area(all)
            .on_enter(Do::PointFile(Some(file.to_owned())))
            .on_exit(Do::PointFile(None))
            .into()
    }

    fn drop_here(&self, kit: Colors) -> Element<'_, Do> {
        let holds = self.hub.shelf.holds;
        let ink = if holds {
            kit.accent_color()
        } else {
            kit.quiet_color()
        };
        let line = if holds { ink } else { kit.line_color() };
        let plus = container(kit.sized(Icon::Plus, ink, 20.0)).center(TILE);
        let plus = button(plus)
            .on_press(Do::Choose)
            .padding(0)
            .style(move |_: &Theme, status| button::Style {
                background: (holds || status != button::Status::Active)
                    .then(|| kit.hover_color().into()),
                border: border::rounded(14).color(line).width(1),
                ..button::Style::default()
            });
        column![plus, under(kit, "Drop here", ink)]
            .spacing(8)
            .into()
    }

    fn clips(&self, kit: Colors) -> Element<'_, Do> {
        let clips = &self.copied.clips;
        let clear = clear(clips.cleared() > 0, clips.is_empty());
        let head = head(kit, "Clipboard", clear.map(|words| (words, Do::ClearClips)));
        if clips.is_empty() {
            let words = kit.words("Nothing copied", BODY, kit.quiet_color());
            return column![head, container(words).center_y(ROW)]
                .spacing(4)
                .into();
        }
        // What is beside the words: the files, the symbol, the age and the room between them
        let room = self.panel.hub.width() - FILES - 202.0;
        let now = Timestamp::now();
        let rows = clips.all().enumerate().map(|(index, (clip, is_current))| {
            let is_pointed = self.hub.shelf.clip == Some(index);
            let (say, ink) = if is_current && self.hub.shelf.says_copied {
                ("Copied".to_owned(), kit.accent_color())
            } else if is_pointed {
                ("Copy".to_owned(), kit.text())
            } else {
                (age(clip.at, now), kit.quiet_color())
            };
            clip_row(kit, clip, (index, room), (say, ink))
        });
        column![head, kit.scroll(column(rows))].spacing(4).into()
    }
}

fn clear(can_undo: bool, is_empty: bool) -> Option<&'static str> {
    if can_undo {
        Some("Put back")
    } else {
        (!is_empty).then_some("Clear")
    }
}

/// "5 min", "3 h" or "2 d"
fn age(at: Timestamp, now: Timestamp) -> String {
    let minutes = at.duration_until(now).as_secs() / 60;
    match minutes {
        ..1 => "Now".to_owned(),
        1..60 => format!("{minutes} min"),
        60..1440 => format!("{} h", minutes / 60),
        _ => format!("{} d", minutes / 1440),
    }
}

fn head<'a>(kit: Colors, name: &'static str, clear: Option<(&'static str, Do)>) -> Element<'a, Do> {
    // The button only knows the messages of the hub
    let clear = clear.map(|(words, wish)| {
        let clear: Element<'_, Message> =
            word_button(kit, words, false, BUTTON, Message::Shelf(wish.clone()));
        clear.map(move |_| wish.clone())
    });
    let name: Element<'_, Message> = strong(kit, name.to_owned(), SMALL);
    row![name.map(|_| Do::Copied), space().width(Length::Fill)]
        .push(clear)
        .height(HEAD)
        .align_y(Alignment::Center)
        .into()
}

fn tile<'a>(kit: Colors, look: Element<'a, Do>, press: Do) -> Element<'a, Do> {
    button(look)
        .on_press(press)
        .padding(0)
        .style(move |_: &Theme, _| button::Style {
            background: Some(kit.hover_color().into()),
            border: border::rounded(14),
            ..button::Style::default()
        })
        .into()
}

/// The name under a tile
fn under<'a>(kit: Colors, name: &str, ink: iced::Color) -> Element<'a, Do> {
    let name = kit.fit_in(name, SMALL, TILE, kit.font());
    container(kit.words(name, SMALL, ink)).center_x(TILE).into()
}

fn clip_row<'a>(
    kit: Colors,
    clip: &Clip,
    (index, room): (usize, f32),
    (say, ink): (String, iced::Color),
) -> Element<'a, Do> {
    let is_link = ["https://", "http://"]
        .iter()
        .any(|start| clip.words.starts_with(start));
    let (icon, words) = match &clip.picture {
        Some(_) => (Icon::Picture, "Picture"),
        None if is_link => (
            Icon::Link,
            clip.words.split_once("//").unwrap_or_default().1,
        ),
        None => (Icon::Document, &*clip.words),
    };
    let words = kit.fit_in(words, BODY, room, kit.font());
    let content = row![
        kit.sized(icon, kit.quiet_color(), 16.0),
        container(kit.words(words, BODY, kit.text())).width(Length::Fill),
        text(say).size(SMALL).font(kit.font()).color(ink)
    ];
    let content = content.spacing(12).align_y(Alignment::Center);
    let press = button(container(content).center_y(Length::Fill))
        .on_press(Do::Copy(index))
        .padding([0, 8])
        .width(Length::Fill)
        .height(ROW)
        .style(move |_: &Theme, status| button::Style {
            background: (status != button::Status::Active).then(|| kit.hover_color().into()),
            border: border::rounded(12),
            ..button::Style::default()
        });
    mouse_area(press)
        .on_enter(Do::PointClip(Some(index)))
        .on_exit(Do::PointClip(None))
        .into()
}

impl pointing::Pointing {
    /// Nothing that it waits for happens.
    pub fn stay(&mut self) {
        self.waits_no_more();
    }

    pub fn leave_soon(&mut self) -> Task<crate::Message> {
        if self.open.is_none() || self.is_held {
            return Task::none();
        }
        self.wait(pointing::CLOSES, pointing::Message::Close)
    }
}
