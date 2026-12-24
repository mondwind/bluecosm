//! The status area in the panel: a button for each icon, and the menu of one of them.

use std::{collections::HashMap, time::Instant};

use bluecosm_shell::{
    applets::Sign,
    kit::Icon,
    motion::{Motion, Slide},
    panel::{Applet, Place},
    tray::{self, Address, Item, Kind, Programs, Row},
};
use iced::{
    Element, Task,
    widget::{column, mouse_area, row},
    window,
};

use super::Bar;

#[derive(Default)]
pub struct Tray {
    items: Vec<Item>,
    programs: Option<Programs>,
    /// The icon whose menu shows, and what is in that
    open: Option<Address>,
    rows: Vec<Row>,
    /// The rows that show the rows under them, and how far
    more: HashMap<i32, (bool, Motion)>,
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

#[derive(Debug, Clone)]
pub enum Message {
    Update(tray::Update),
    Press(window::Id, Place, Address),
    /// Whether the program did something, or the click is for its menu
    Pressed(window::Id, Place, Address, bool),
    Ask(window::Id, Place, Address),
    Menu(window::Id, Place, Address, Vec<Row>),
    /// The same menu, which may have changed
    Rows(Address, Vec<Row>),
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
                    self.close_tray();
                    return Task::none();
                }
                let Some((item, programs)) = self.tray.find(&address) else {
                    return Task::none();
                };
                Task::perform(programs.menu(item), move |rows| {
                    Message::Menu(window, place, address.clone(), rows)
                })
            }
            Message::Menu(window, place, address, rows) => {
                if rows.is_empty() {
                    return Task::none();
                }
                self.tray.open = Some(address);
                self.tray.rows = rows;
                self.tray.more.clear();
                self.tray.menus += 1;
                if self.is_open_at(window, place, Applet::StatusArea) {
                    return Task::none();
                }
                return self.open(window, place, Applet::StatusArea);
            }
            Message::Rows(address, rows) => {
                if self.tray.open == Some(address) && !rows.is_empty() {
                    self.tray.rows = rows;
                }
                Task::none()
            }
            Message::More(row) => {
                let closed = || (false, Motion::new(0.0, 240));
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

    fn close_tray(&mut self) {
        if self.shows(Applet::StatusArea) {
            self.close();
        }
    }

    /// Reads the menu that is open again, since programs change them.
    pub fn refresh_tray(&self) -> Task<super::Message> {
        let open = self.tray.open.as_ref();
        let open = open.filter(|_| self.shows(Applet::StatusArea));
        let Some((item, programs)) = open.and_then(|open| self.tray.find(open)) else {
            return Task::none();
        };
        let address = item.address.clone();
        Task::perform(programs.menu(item), move |rows| {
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
            return Some(kit.applet(kit.signs(signs, kit.text()), false, press));
        }
        if self.tray.items.is_empty() {
            return None;
        }
        let icons = self.tray.items.iter().map(|item| {
            let is_open = is_open && self.tray.open.as_ref() == Some(&item.address);
            let signs = kit.signs(vec![sign(item)], kit.accent_ink(is_open));
            let press = Message::Press(window, place, item.address.clone());
            let ask = Message::Ask(window, place, item.address.clone());
            mouse_area(kit.applet(signs, is_open, super::Message::Tray(press)))
                .on_right_press(super::Message::Tray(ask))
                .into()
        });
        Some(row(icons).spacing(1).into())
    }

    pub fn program_menu(&self) -> Element<'_, super::Message> {
        let mut rows = Vec::new();
        let open = self.tray.open.as_ref();
        if let Some((item, _)) = open.and_then(|open| self.tray.find(open))
            && !item.title.is_empty()
        {
            rows.push(self.kit.menu_title(self.kit.shortened(&item.title, 240.0)));
        }
        rows.extend(self.program_rows(&self.tray.rows, 0.0));
        self.framed(self.kit, rows)
    }

    fn program_rows<'a>(
        &'a self,
        rows: &'a [Row],
        indent: f32,
    ) -> Vec<Element<'a, super::Message>> {
        let kit = self.kit;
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
                shown.push(Slide::new(rows, progress, kit.surface_color()).into());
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
