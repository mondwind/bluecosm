//! The shelf: files to have at hand, and what was copied lately.

use bluecosm_ui::widgets::hub::SetupExt as _;
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

use crate::widgets::flow::{self, Flow};
use bluecosm_core::desktop::files;
use bluecosm_core::desktop::kept::Kept;
use bluecosm_shell::fl;
use bluecosm_ui::apps;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, mix};
use bluecosm_ui::pictures::{self, Picture};
use bluecosm_ui::services::clips::Clip;
use bluecosm_ui::services::drops;
use bluecosm_ui::widgets::applets::with_wheel;
use bluecosm_ui::widgets::dotted::Dotted;
use bluecosm_ui::widgets::press::Press;
use bluecosm_ui::widgets::switch::between;
use iced::{
    Alignment, Color, Element, Length, Task, Theme, border,
    border::Radius,
    widget::{
        column, container, image, mouse_area, operation, operation::AbsoluteOffset, row,
        scrollable, space, stack, text,
    },
};
use jiff::Timestamp;

use super::{BODY, HEAD, Message, SMALL, Tab, head, word_button};
use crate::{Bar, clips, pointing};

/// The line around the hub, which the rows stop at
pub const EDGE: f32 = 1.0;
const RADIUS: f32 = 12.0;
/// The tiles of pictures, of other files, and of what was copied
const PICTURE: f32 = 82.0;
const FILE: f32 = 126.0;
const CLIP: f32 = 134.0;
/// The one that takes files, usually and while it says so
const PLUS: f32 = 44.0;
const DROP: f32 = 122.0;
const SPACING: f32 = 8.0;
/// Under a title, and at both sides of the words in a tile
const GAP: f32 = 4.0;
const INSET: f32 = 10.0;
const LINE: f32 = 15.0;
/// The buttons in the corner of a tile
const SMALL_BUTTON: f32 = 20.0;
/// How far a row goes for each step of the wheel
const STEP: f32 = 60.0;
/// How long it says that something was copied
const SAYS: Duration = Duration::from_millis(1600);
const BUTTON: (f32, f32) = (20.0, 8.0);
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
    /// How far the first tile says that files can be dropped
    invites: Motion,
    /// Drags things out, once the compositor lets it
    hand: Option<Box<drops::Hand>>,
    /// Whether it does so now
    pub carries: bool,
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
            invites: Motion::new(0.0, 220),
            hand: None,
            carries: false,
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.invites.is_moving(now)
    }

    /// Files may have changed since it was open the last time.
    pub fn opened(&mut self) {
        self.small.clear();
    }

    fn hold(&mut self, holds: bool, now: Instant) {
        self.holds = holds;
        self.invites.go(f32::from(u8::from(holds)), now);
    }

    pub fn closed(&mut self) {
        self.kept.forget();
        self.holds = false;
        self.invites.jump(0.0);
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
    Pin(usize),
    ClearClip(usize),
    ClearClips,
    /// Drags a file or something copied to another window
    TakeFile(PathBuf),
    TakeClip(usize),
    /// The wheel was turned over one of the rows
    Roll(&'static str, f32),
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
                let title = fl!("panel-hub-shelf-choose-title");
                let all_files = fl!("panel-hub-shelf-all-files");
                return Task::perform(
                    async move { files::open_several(&title, (&all_files, &["*"])).await },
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
            Do::Pin(index) => self.copied.clips.pin(index),
            Do::ClearClip(index) => self.update_clips(clips::Message::Clear(Some(index))),
            Do::ClearClips => self.clear_or_undo_clips(),
            Do::TakeFile(file) => {
                let picture = shelf.picture(&file);
                let look = self.look_of(picture, Icon::Document);
                let hand = self.hub.shelf.hand.as_ref();
                if hand.is_some_and(|hand| hand.carry_files(vec![file], &look)) {
                    self.carry();
                }
            }
            Do::TakeClip(index) => {
                let Some(clip) = self.copied.clips.get(index) else {
                    return Task::none();
                };
                let picture = match &clip.picture {
                    Some(apps::Picture::Image(picture)) => Some(picture.clone()),
                    _ => None,
                };
                let look = self.look_of(picture, Kind::of(clip).icon());
                let hand = self.hub.shelf.hand.as_ref();
                if hand.is_some_and(|hand| hand.carry_forms(clip.forms.clone(), &look)) {
                    self.carry();
                }
            }
            Do::Roll(row, by) => {
                let offset = AbsoluteOffset {
                    x: by * -STEP,
                    y: 0.0,
                };
                return operation::scroll_by(row, offset);
            }
        }
        Task::none()
    }

    /// What shows at the pointer while something is dragged
    fn look_of(&self, picture: Option<image::Handle>, icon: Icon) -> drops::Look {
        drops::Look {
            picture,
            icon,
            surface: self.kit.surface_color(),
            ink: self.kit.accent_color(),
        }
    }

    /// Something is dragged out now. The hub closes once that leaves it, to show what is below.
    fn carry(&mut self) {
        let shelf = &mut self.hub.shelf;
        shelf.carries = true;
        (shelf.file, shelf.clip) = (None, None);
        self.pointing.is_held = false;
        self.pointing.stay();
        self.draws = true;
    }

    fn write_shelf(&self) {
        if let Err(why) = self.hub.shelf.kept.write() {
            eprintln!("The shelf can't be kept: {why}");
        }
    }

    /// Loses what was on the shelf for long enough.
    pub fn tidy_shelf(&mut self) {
        if self.hub.at.is_none() {
            // The pictures would only take room. They stay while the hub closes, since they can be seen then.
            self.hub.shelf.small.clear();
        }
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
            drops::Event::Ready(hand) => self.hub.shelf.hand = Some(hand),
            drops::Event::Carries(true) => self.pointing.stay(),
            drops::Event::Carries(false) => return self.pointing.leave_soon(),
            drops::Event::Carried(is_over) => {
                self.hub.shelf.carries = false;
                if !is_over {
                    return self.pointing.leave_soon();
                }
                // The pointer only says that it is here once it moves
                self.pointing.hold();
                self.draws = true;
            }
            drops::Event::Over(at) => {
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
                let from_middle = (at.x - screen.size.width / 2.0).abs();
                let holds = from_middle < half * self.panel.size.scale();
                if holds && !is_open && !self.arranges {
                    self.open_hub(screen.window, Some(Tab::Shelf));
                } else if holds && !was_held {
                    self.turn_to(Tab::Shelf);
                }
                self.hub.shelf.hold(holds, self.now);
                if holds && !was_held {
                    // It doesn't close while they are held there
                    self.pointing.stay();
                }
                if was_held && !holds {
                    return self.pointing.leave_soon();
                }
                self.draws = holds != was_held;
            }
            // Only those who ask for it hear it
            drops::Event::Files(_) => {}
            drops::Event::Away => {
                self.hub.shelf.hold(false, self.now);
                self.draws = was_held;
                if was_held {
                    return self.pointing.leave_soon();
                }
            }
            drops::Event::Dropped(files) => {
                self.hub.shelf.hold(false, self.now);
                self.draws = true;
                if was_held {
                    return self.update_shelf(Do::Add(files));
                }
            }
        }
        Task::none()
    }

    pub fn shelf(&self, kit: Colors) -> Element<'_, Message> {
        // Two titles, the gaps under them, and the one between the rows
        let height = (self.panel.hub.room().height - 2.0 * (HEAD + GAP) - SPACING) / 2.0;
        let shelf = &self.hub.shelf;
        let clips = &self.copied.clips;
        let side = self.beside();
        let clear_files = clear(shelf.kept.can_undo(), shelf.kept.is_empty());
        let clear_clips = clear(clips.cleared() > 0, !clips.has_loose());
        let copied = if shelf.says_copied {
            fl!("panel-hub-shelf-copied")
        } else {
            fl!("panel-hub-shelf-copied-lately")
        };
        column![
            title(
                kit,
                fl!("panel-hub-shelf-files"),
                None,
                (clear_files, Do::ClearFiles),
                side
            ),
            self.files(kit, height).map(Message::Shelf),
            space().height(SPACING - GAP),
            title(
                kit,
                copied,
                Some(copied_sign(kit, shelf.says_copied)),
                (clear_clips, Do::ClearClips),
                side
            ),
            self.clips(kit, height).map(Message::Shelf),
        ]
        .spacing(GAP)
        .into()
    }

    /// From the ends of a row to its first and last tile, where the other tabs start and end
    fn beside(&self) -> f32 {
        self.panel.hub.size.insets().0 - EDGE
    }

    fn files(&self, kit: Colors, height: f32) -> Element<'_, Do> {
        let shelf = &self.hub.shelf;
        let drop = self.drop_here(kit, height);
        let tiles = shelf.kept.all();
        let tiles = tiles.map(|file| (flow::key(file), self.file(kit, file, height)));
        line_of(
            kit,
            "hub-files",
            [(0, drop)].into_iter().chain(tiles),
            (self.beside(), height),
        )
    }

    /// Takes files that are dropped, and lets choose some after a click
    fn drop_here(&self, kit: Colors, height: f32) -> Element<'_, Do> {
        let shelf = &self.hub.shelf;
        let invites = if shelf.kept.is_empty() {
            1.0
        } else {
            shelf.invites.at(self.now)
        };
        let ink = between(
            kit.quiet_color(),
            kit.accent_color(),
            shelf.invites.at(self.now),
        );
        let words = (invites > 0.0).then(|| {
            let words = kit.words(
                fl!("panel-hub-shelf-drop-here"),
                BODY,
                ink.scale_alpha(invites),
            );
            container(words).width(66.0 * invites).clip(true)
        });
        let content = row![kit.sized(Icon::Plus, ink, 18.0)].push(words);
        let content = content.spacing(8.0 * invites).align_y(Alignment::Center);
        let width = mix(PLUS, DROP, invites);
        let content = container(content).center_x(width).center_y(height);
        let press = Press::new(content, Do::Choose);
        let press = if shelf.holds {
            press.back(RADIUS, kit.tint_color())
        } else {
            press
                .back(RADIUS, Color::TRANSPARENT)
                .lit(kit.hover_color())
        };
        let ring = Dotted {
            color: ink,
            radius: RADIUS,
        };
        container(stack![Element::from(press), Element::from(ring)])
            .width(width)
            .height(height)
            .into()
    }

    fn file(&self, kit: Colors, file: &Path, height: f32) -> Element<'_, Do> {
        let shelf = &self.hub.shelf;
        let (look, width): (Element<'_, Do>, f32) = match shelf.picture(file) {
            Some(picture) => (filling(picture, PICTURE, height), PICTURE),
            None => {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let icon = Some((Icon::Document, 20.0));
                let icon =
                    icon.map(|(icon, size)| (kit.sized(icon, kit.quiet_color(), size), size));
                (card(kit, icon, &name, 2, FILE), FILE)
            }
        };
        let is_pointed = shelf.file.as_deref() == Some(file);
        let off = is_pointed
            .then(|| corner_button(kit, Icon::Close, false, Do::TakeOff(file.to_owned())));
        let look = with_buttons(look, off.into_iter().collect(), (width, height));
        let tile = tile(kit, look, Do::Open(file.to_owned())).drag(Do::TakeFile(file.to_owned()));
        mouse_area(tile)
            .on_enter(Do::PointFile(Some(file.to_owned())))
            .on_exit(Do::PointFile(None))
            .into()
    }

    fn clips(&self, kit: Colors, height: f32) -> Element<'_, Do> {
        let clips = &self.copied.clips;
        if clips.is_empty() {
            let words = kit.words(fl!("panel-clipboard-empty"), BODY, kit.quiet_color());
            return container(words)
                .center_y(height)
                .padding(iced::padding::left(self.beside()))
                .into();
        }
        let tiles = clips.in_row().map(|(index, clip, is_current)| {
            let is_pointed = self.hub.shelf.clip == Some(index);
            let pin = (is_pointed || clip.is_pinned)
                .then(|| corner_button(kit, Icon::Pin, clip.is_pinned, Do::Pin(index)));
            let off =
                is_pointed.then(|| corner_button(kit, Icon::Close, false, Do::ClearClip(index)));
            let buttons = pin.into_iter().chain(off).collect();
            let look = with_buttons(clip_look(kit, clip, height), buttons, (CLIP, height));
            let tile = tile(kit, look, Do::Copy(index))
                .line(is_current.then(|| kit.accent_color()))
                .drag(Do::TakeClip(index));
            let tile = mouse_area(tile)
                .on_enter(Do::PointClip(Some(index)))
                .on_exit(Do::PointClip(None));
            (flow::key(&clip.words), tile.into())
        });
        line_of(kit, "hub-clips", tiles, (self.beside(), height))
    }
}

impl Shelf {
    fn picture(&self, file: &Path) -> Option<image::Handle> {
        let picture = self.small.get(file)?.as_ref()?;
        Some(picture.small.clone())
    }
}

/// What something copied is, as far as that shows
#[derive(Debug, PartialEq)]
enum Kind<'a> {
    Picture,
    Files,
    /// Without the start that all of them have
    Link(&'a str),
    Color(iced::Color),
    Words,
}

impl<'a> Kind<'a> {
    fn of(clip: &'a Clip) -> Self {
        if clip.picture.is_some() {
            Self::Picture
        } else if clip.forms.kinds().any(|kind| kind == "text/uri-list") {
            Self::Files
        } else {
            Self::of_words(&clip.words)
        }
    }

    fn of_words(words: &'a str) -> Self {
        let mut starts = ["https://", "http://"].into_iter();
        if let Some(link) = starts.find_map(|start| words.strip_prefix(start))
            && !link.contains(' ')
        {
            return Self::Link(link.trim_end_matches('/'));
        }
        let digits = words.strip_prefix('#').unwrap_or_default();
        let is_color = matches!(digits.len(), 3 | 6 | 8);
        match words.parse() {
            Ok(color) if is_color => Self::Color(color),
            _ => Self::Words,
        }
    }

    fn icon(&self) -> Icon {
        match self {
            Self::Picture => Icon::Picture,
            Self::Link(_) => Icon::Link,
            Self::Files | Self::Color(_) | Self::Words => Icon::Document,
        }
    }
}

fn clip_look<'a>(kit: Colors, clip: &Clip, height: f32) -> Element<'a, Do> {
    let lines = (height / LINE) as u32;
    let icon = |icon| Some((kit.sized(icon, kit.quiet_color(), 16.0), 16.0));
    match Kind::of(clip) {
        Kind::Picture => match &clip.picture {
            Some(apps::Picture::Image(picture)) => filling(picture.clone(), CLIP, height),
            _ => card(
                kit,
                icon(Icon::Picture),
                &fl!("panel-hub-shelf-picture"),
                1,
                CLIP,
            ),
        },
        Kind::Files => card(kit, icon(Icon::Document), &clip.words, lines, CLIP),
        Kind::Link(link) => card(kit, icon(Icon::Link), link, lines, CLIP),
        Kind::Color(color) => {
            const SIZE: f32 = 26.0;
            let leaf = Radius {
                top_left: SIZE / 2.0,
                top_right: 4.0,
                bottom_right: SIZE / 2.0,
                bottom_left: 4.0,
            };
            let swatch = container(space().width(SIZE).height(SIZE)).style(move |_: &Theme| {
                let line = border::rounded(leaf).color(kit.line_color()).width(1);
                container::Style::default().background(color).border(line)
            });
            card(kit, Some((swatch.into(), SIZE)), &clip.words, 1, CLIP)
        }
        Kind::Words => card(kit, None, &clip.words, lines, CLIP),
    }
}

/// Words with something in front of them, in a tile of this width
fn card<'a>(
    kit: Colors,
    start: Option<(Element<'a, Do>, f32)>,
    words: &str,
    lines: u32,
    width: f32,
) -> Element<'a, Do> {
    const APART: f32 = 9.0;
    let (start, before) = start.map_or((None, 0.0), |(start, width)| (Some(start), width + APART));
    let room = width - 2.0 * INSET - before;
    let words = text(kit.fit_lines(words, (SMALL, LINE), room, lines))
        .size(SMALL)
        .line_height(text::LineHeight::Absolute(LINE.into()))
        .font(kit.font())
        .color(kit.text())
        .width(room)
        .wrapping(text::Wrapping::WordOrGlyph);
    let content = row![].push(start).push(words);
    let content = content.spacing(APART).align_y(Alignment::Center);
    container(content)
        .padding([0.0, INSET])
        .center_y(Length::Fill)
        .into()
}

fn filling<'a>(picture: image::Handle, width: f32, height: f32) -> Element<'a, Do> {
    image(picture)
        .width(width)
        .height(height)
        .content_fit(iced::ContentFit::Cover)
        .border_radius(RADIUS)
        .into()
}

/// A small round button that lies over a tile
fn corner_button<'a>(kit: Colors, icon: Icon, is_on: bool, press: Do) -> Element<'a, Do> {
    let ink = if is_on {
        kit.accent_color()
    } else {
        kit.text()
    };
    Press::round(kit, icon, (ink, ink), (SMALL_BUTTON, 12.0), Some(press))
        .back(SMALL_BUTTON / 2.0, kit.surface_color())
        .lit(kit.tint_color())
        .pops(u32::from(is_on))
        .into()
}

/// A file or something copied, which can be pressed
fn tile<'a>(kit: Colors, look: impl Into<Element<'a, Do>>, press: Do) -> Press<'a, Do> {
    Press::new(look, press)
        .back(RADIUS, kit.hover_color())
        .lit(kit.line_color())
}

/// The tick that pops up once something was copied
fn copied_sign<'a>(kit: Colors, says: bool) -> Element<'a, Message> {
    const SIZE: f32 = 15.0;
    let tick = container(kit.sized(Icon::Check, kit.on_accent(), 10.0)).center(SIZE);
    Press::new(tick, None)
        .back(SIZE / 2.0, kit.accent_color())
        .sized(f32::from(u8::from(says)))
        .into()
}

fn with_buttons<'a>(
    look: Element<'a, Do>,
    buttons: Vec<Element<'a, Do>>,
    (width, height): (f32, f32),
) -> Element<'a, Do> {
    let buttons = container(row(buttons).spacing(3))
        .align_right(Length::Fill)
        .align_bottom(Length::Fill)
        .padding(4);
    container(stack![look, buttons])
        .width(width)
        .height(height)
        .into()
}

/// Tiles in a row that scrolls to the side, also with a wheel that only goes up and down
fn line_of<'a>(
    kit: Colors,
    name: &'static str,
    tiles: impl Iterator<Item = (u64, Element<'a, Do>)>,
    (side, height): (f32, f32),
) -> Element<'a, Do> {
    let tiles = Flow::row(kit.glass_surface(), SPACING, tiles);
    let tiles = container(tiles).padding([0.0, side]);
    let line = scrollable(tiles)
        .id(name)
        .direction(scrollable::Direction::Horizontal(
            scrollable::Scrollbar::hidden(),
        ))
        .width(Length::Fill)
        .height(height);
    with_wheel(line, move |by| Do::Roll(name, by))
}

fn title<'a>(
    kit: Colors,
    name: String,
    sign: Option<Element<'a, Message>>,
    (clear, wish): (Option<String>, Do),
    side: f32,
) -> Element<'a, Message> {
    let clear = clear.map(|words| word_button(kit, words, false, BUTTON, Message::Shelf(wish)));
    // The words of the button end where the other tabs do
    let sides = iced::padding::left(side).right(side - BUTTON.1);
    container(head(kit, name, sign, clear))
        .padding(sides)
        .into()
}

fn clear(can_undo: bool, is_empty: bool) -> Option<String> {
    if can_undo {
        Some(fl!("panel-hub-put-back"))
    } else {
        (!is_empty).then(|| fl!("panel-hub-clear"))
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn copied_words_show_what_they_are() {
        let link = Kind::of_words("https://ferry.example/timetable/");
        assert_eq!(link, Kind::Link("ferry.example/timetable"));
        let words = "https://ferry.example says six";
        assert_eq!(Kind::of_words(words), Kind::Words);
        let color = iced::Color::from_rgb8(0xe0, 0xa4, 0x58);
        assert_eq!(Kind::of_words("#e0a458"), Kind::Color(color));
        assert_eq!(Kind::of_words("e0a458"), Kind::Words);
        assert_eq!(Kind::of_words("#42"), Kind::Words);
    }
}
