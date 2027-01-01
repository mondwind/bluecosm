//! The status area in the panel: a button for each icon, and the menu of one of them.

use std::{
    collections::HashMap,
    hash::{Hash, Hasher},
    time::Instant,
};

use crate::widgets::tray::{self, Address, Item, Kind, Programs, Row};
use bluecosm_core::desktop::panel::{Applet, Place};
use bluecosm_ui::kit::Icon;
use bluecosm_ui::motion::{Slide, Spring};
use bluecosm_ui::widgets::applets::Sign;
use futures::{StreamExt, stream};
use iced::{
    Element, Subscription, Task,
    widget::{column, mouse_area, row},
    window,
};

use super::{Bar, Opened};

#[derive(Default)]
pub struct Tray {
    items: Vec<Item>,
    programs: Option<Programs>,
    /// The icon that the pointer was on last
    pointed: Option<Address>,
    /// The icon whose menu shows, and what is in that
    open: Option<Address>,
    rows: Vec<Row>,
    /// The rows that show the rows under them, and how far
    more: HashMap<i32, (bool, Spring)>,
    /// Counts the menus that were opened, to tell them apart
    pub menus: usize,
}

impl Tray {
    pub fn is_moving(&self, now: Instant) -> bool {
        self.more.values().any(|(_, motion)| motion.is_moving(now))
    }

    fn find(&self, address: &Address) -> Option<(Item, Programs)> {
        let item = self.items.iter().find(|item| item.address == *address)?;
        Some((item.clone(), self.programs.clone()?))
    }
}

/// An icon whose menu is open
struct Followed(Item, Programs);

impl Hash for Followed {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.address.hash(state);
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Update(tray::Update),
    Press(window::Id, Place, Address),
    /// Whether the program did something, or the click is for its menu
    Pressed(window::Id, Place, Address, bool),
    /// The pointer is on an icon now
    Point(window::Id, Place, Address),
    Ask(window::Id, Place, Address),
    /// The menu to open. If pointing asked for it, also what that waited for.
    Menu(window::Id, Place, Address, Vec<Row>, Option<u32>),
    /// The same menu, which may have changed
    Rows(Address, Vec<Row>),
    /// The program changed the menu that is open
    Changed,
    More(i32),
    Choose(i32),
    Told(Result<(), String>),
}

impl Bar {
    pub fn update_tray(&mut self, message: Message) -> Task<super::Message> {
        let task = match message {
            Message::Update(tray::Update::Ready(programs)) => {
                self.tray.programs = Some(programs);
                Task::none()
            }
            Message::Update(tray::Update::Items(items)) => {
                self.tray.items = items;
                self.draws |= self.panel.place_of(Applet::StatusArea).is_some();
                let open = self.tray.open.as_ref();
                if open.is_some_and(|open| self.tray.find(open).is_none()) {
                    self.close_tray();
                }
                Task::none()
            }
            Message::Press(window, place, address) => {
                let Some((item, programs)) = self.tray.find(&address) else {
                    return Task::none();
                };
                Task::perform(programs.press(item), move |did| {
                    Message::Pressed(window, place, address.clone(), did)
                })
            }
            Message::Pressed(_, _, _, true) => {
                self.close();
                Task::none()
            }
            Message::Pressed(window, place, address, false)
            | Message::Ask(window, place, address) => {
                if self.shows(Applet::StatusArea) && self.tray.open.as_ref() == Some(&address) {
                    if self.pointing.is_fresh {
                        self.pointing.hold();
                    } else {
                        self.close_tray();
                    }
                    return Task::none();
                }
                return self.ask_program(window, place, address, None);
            }
            Message::Point(window, place, address) => {
                self.tray.pointed = Some(address);
                return self.point_at(window, place, Applet::StatusArea);
            }
            Message::Menu(window, place, address, rows, wait) => {
                let is_late = wait.is_some_and(|wait| {
                    !self.pointing.waits_for(wait) || self.pointing.is_held || self.arranges
                });
                if rows.is_empty() || is_late {
                    return Task::none();
                }
                self.tray.open = Some(address);
                self.tray.rows = rows;
                self.tray.more.clear();
                self.tray.menus += 1;
                let applet = Applet::StatusArea;
                let task = self.show(window, Opened { place, applet });
                if wait.is_some() {
                    self.pointing.is_fresh = true;
                } else {
                    self.pointing.hold();
                }
                return task;
            }
            Message::Rows(address, rows) => {
                let is_new = !rows.is_empty() && rows != self.tray.rows;
                if self.tray.open == Some(address) && is_new {
                    self.tray.rows = rows;
                    self.draws = true;
                }
                Task::none()
            }
            Message::Changed => return self.refresh_tray(),
            Message::More(row) => {
                let closed = || (false, Spring::fold(0.0));
                let (is_open, motion) = self.tray.more.entry(row).or_insert_with(closed);
                *is_open = !*is_open;
                motion.go(f32::from(u8::from(*is_open)), self.now);
                Task::none()
            }
            Message::Choose(row) => {
                let open = self.tray.open.clone();
                self.close();
                let Some((item, programs)) = open.and_then(|open| self.tray.find(&open)) else {
                    return Task::none();
                };
                Task::perform(programs.choose(item, row), Message::Told)
            }
            Message::Told(told) => {
                if let Err(why) = told {
                    eprintln!("The program didn't hear of the click: {why}");
                }
                Task::none()
            }
        };
        task.map(super::Message::Tray)
    }

    /// Opens the menu of a program once that has said what is in it.
    fn ask_program(
        &self,
        window: window::Id,
        place: Place,
        address: Address,
        wait: Option<u32>,
    ) -> Task<super::Message> {
        let Some((item, programs)) = self.tray.find(&address) else {
            return Task::none();
        };
        Task::perform(programs.menu(item, true), move |rows| {
            let menu = Message::Menu(window, place, address.clone(), rows, wait);
            super::Message::Tray(menu)
        })
    }

    /// Opens the menu of the icon that the pointer is on, unless it is open already.
    pub fn point_at_program(
        &self,
        window: window::Id,
        place: Place,
        wait: u32,
    ) -> Task<super::Message> {
        let is_open = self.pointing.open.is_some_and(|(at, opened)| {
            at == window
                && opened.applet == Applet::StatusArea
                && self.tray.open == self.tray.pointed
        });
        match self.tray.pointed.clone().filter(|_| !is_open) {
            Some(address) => self.ask_program(window, place, address, Some(wait)),
            None => Task::none(),
        }
    }

    fn close_tray(&mut self) {
        if self.shows(Applet::StatusArea) {
            self.close();
        }
    }

    fn open_item(&self) -> Option<(Item, Programs)> {
        let open = self.tray.open.as_ref();
        let open = open.filter(|_| self.shows(Applet::StatusArea));
        open.and_then(|open| self.tray.find(open))
    }

    /// Hears of changes in the menu that is open.
    pub fn follow_tray(&self) -> Subscription<super::Message> {
        let Some((item, programs)) = self.open_item() else {
            return Subscription::none();
        };
        Subscription::run_with(Followed(item, programs), |Followed(item, programs)| {
            let changes = programs.clone().menu_changes(item.clone());
            stream::once(changes).flat_map(|changes| match changes {
                Ok(changes) => changes.boxed(),
                Err(why) => {
                    eprintln!("The menu of a program stays as it is: {why}");
                    stream::empty().boxed()
                }
            })
        })
        .map(|()| super::Message::Tray(Message::Changed))
    }

    /// Reads the menu that is open again.
    fn refresh_tray(&self) -> Task<super::Message> {
        let Some((item, programs)) = self.open_item() else {
            return Task::none();
        };
        let address = item.address.clone();
        Task::perform(programs.menu(item, false), move |rows| {
            super::Message::Tray(Message::Rows(address.clone(), rows))
        })
    }

    /// None if there are no icons
    pub fn status_area(
        &self,
        window: window::Id,
        place: Place,
        is_open: bool,
    ) -> Option<Element<'_, super::Message>> {
        let kit = self.kit;
        if self.arranges {
            // All of them move together
            let mut signs: Vec<_> = self.tray.items.iter().map(sign).collect();
            if signs.is_empty() {
                signs.push(Sign::Icon(Applet::StatusArea.icon()));
            }
            let press = super::Message::Open(window, place, Applet::StatusArea);
            return Some(kit.applet(signs, kit.text(), false, press));
        }
        if self.tray.items.is_empty() {
            return None;
        }
        let icons = self.tray.items.iter().map(|item| {
            let is_open = is_open && self.tray.open.as_ref() == Some(&item.address);
            let ink = kit.accent_ink(is_open);
            let press = Message::Press(window, place, item.address.clone());
            let ask = Message::Ask(window, place, item.address.clone());
            let point = Message::Point(window, place, item.address.clone());
            mouse_area(kit.applet(vec![sign(item)], ink, is_open, super::Message::Tray(press)))
                .on_right_press(super::Message::Tray(ask))
                .on_enter(super::Message::Tray(point))
                .into()
        });
        Some(row(icons).spacing(1).into())
    }

    pub fn program_menu(&self) -> Element<'_, super::Message> {
        let kit = self.menu_kit;
        let mut rows = Vec::new();
        let open = self.tray.open.as_ref();
        if let Some((item, _)) = open.and_then(|open| self.tray.find(open))
            && !item.title.is_empty()
        {
            rows.push(kit.menu_title(kit.shortened(&item.title, 240.0)));
        }
        rows.extend(self.program_rows(&self.tray.rows, 0.0));
        self.framed(kit, rows)
    }

    fn program_rows<'a>(
        &'a self,
        rows: &'a [Row],
        indent: f32,
    ) -> Vec<Element<'a, super::Message>> {
        let kit = self.menu_kit;
        let has_marks = rows.iter().any(|row| matches!(row.kind, Kind::Mark(_)));
        // Further in than the words of the row above them
        let inner = if has_marks { 26.0 + 16.0 } else { 16.0 };
        let mut shown = Vec::new();
        for row in rows {
            if row.kind == Kind::Separator {
                shown.push(kit.separator());
                continue;
            }
            let mark = has_marks.then_some(row.kind == Kind::Mark(true));
            let open = self.tray.more.get(&row.id);
            let open = open.map_or(0.0, |(_, motion)| motion.at(self.now));
            let more = (row.kind == Kind::More).then_some(open);
            let press = match row.kind {
                Kind::More => Message::More(row.id),
                _ => Message::Choose(row.id),
            };
            let press = row.is_enabled.then_some(super::Message::Tray(press));
            shown.push(kit.program_row(&row.label, mark, more, indent, press));
            if let Some(progress) = more.filter(|more| *more > 0.0) {
                let rows = column(self.program_rows(&row.rows, indent + inner));
                let rows = Slide::new(rows, progress, kit.glass_surface());
                shown.push(rows.in_menu().into());
            }
        }
        shown
    }
}

fn sign(item: &Item) -> Sign<'_> {
    match &item.picture {
        Some(picture) if item.is_symbolic => Sign::Symbol(picture),
        Some(picture) => Sign::Picture(picture),
        None => Sign::Icon(Icon::Window),
    }
}
