//! The list of notifications in the panel.

use std::{collections::HashMap, time::Instant};

use bluecosm_core::desktop::panel::Applet;
use bluecosm_shell::fl;
use bluecosm_ui::apps;
use bluecosm_ui::kit::Icon;
use bluecosm_ui::motion::{Slide, Spring};
use bluecosm_ui::services::desk::Wish;
use bluecosm_ui::services::inbox::{self, Inbox, Note};
use bluecosm_ui::services::notify::Why;
use iced::{
    Element, Task,
    widget::{column, container},
};

use super::Bar;

/// How high the list gets before it scrolls
const HEIGHT: f32 = 380.0;

#[derive(Default)]
pub struct Notes {
    pub inbox: Inbox,
    /// The apps that show all of theirs, and how far
    more: HashMap<String, (bool, Spring)>,
}

impl Notes {
    pub fn is_moving(&self, now: Instant) -> bool {
        self.more.values().any(|(_, motion)| motion.is_moving(now))
    }
}

#[derive(Debug, Clone)]
pub enum Message {
    Update(inbox::Update),
    /// Shows the app of a notification
    Show(u32),
    Clear(u32),
    ClearApp(String),
    ClearAll,
    Undo,
    More(String),
}

impl Bar {
    pub fn update_inbox(&mut self, message: Message) -> Task<super::Message> {
        let inbox = &mut self.notes.inbox;
        match message {
            Message::Update(update) => {
                match &update {
                    inbox::Update::Arrived(note) => self.note_arrived(note.as_ref().clone()),
                    inbox::Update::Gone(id) => self.note_gone(*id),
                }
                // What is only for a moment isn't kept
                if !matches!(&update, inbox::Update::Arrived(note) if note.is_brief) {
                    self.notes.inbox.update(update);
                }
            }
            Message::Show(id) => {
                let Some(note) = inbox.take(id) else {
                    return Task::none();
                };
                self.close();
                return self.answer(note);
            }
            Message::Clear(id) => inbox.clear(|note| note.id == id),
            Message::ClearApp(app) => inbox.clear(|note| note.app == app),
            Message::ClearAll => inbox.clear(|_| true),
            Message::Undo => inbox.undo(),
            Message::More(app) => {
                let closed = || (false, Spring::fold(0.0));
                let (is_open, motion) = self.notes.more.entry(app).or_insert_with(closed);
                *is_open = !*is_open;
                motion.go(f32::from(u8::from(*is_open)), self.now);
            }
        }
        Task::none()
    }

    /// Once the menu is gone, what was cleared in it can't come back.
    pub fn forget_cleared(&mut self) -> Task<super::Message> {
        if self.is_seen(Applet::Notifications) {
            return Task::none();
        }
        self.notes.more.clear();
        let gone = self.notes.inbox.forget();
        self.end_notes(gone, Why::Dismissed)
    }

    /// Brings the window of an app to the front, or starts it if it has none.
    pub fn show_app(&self, note: Note) -> Task<super::Message> {
        let names: Vec<String> = note.desktop.into_iter().chain([note.app]).collect();
        let is_its = |app: &str| names.iter().any(|name| name.eq_ignore_ascii_case(app));
        let window = self.desk.windows.iter().find(|window| is_its(&window.app));
        if let Some(window) = window {
            return Task::done(super::Message::Wish(Wish::Show(window.id.clone())));
        }
        let start = tokio::task::spawn_blocking(move || {
            apps::open_app(&names).map_err(|why| why.to_string())
        });
        Task::perform(start, |done| {
            super::text_of(done.unwrap_or_else(|why| Err(why.to_string())))
        })
    }

    pub fn note_rows(&self) -> Vec<Element<'_, super::Message>> {
        let kit = self.menu_kit;
        let send = super::Message::Inbox;
        let inbox = &self.notes.inbox;
        let mut rows = Vec::new();
        if inbox.is_empty() {
            rows.push(kit.menu_remark(fl!("panel-notifications-empty")));
        } else {
            let mut list = Vec::new();
            for (app, notes) in inbox.by_app() {
                let Some((newest, older)) = notes.split_first() else {
                    continue;
                };
                list.push(self.note(newest));
                if older.is_empty() {
                    continue;
                }
                let open = self.notes.more.get(app);
                let open = open.map_or(0.0, |(_, motion)| motion.at(self.now));
                let count = older.len();
                let shown = self.formats.number(count as i64, 0);
                let words = fl!(
                    "panel-notifications-more-from",
                    count = count,
                    shown = shown.as_str(),
                    app = app
                );
                let more = send(Message::More(app.to_owned()));
                list.push(kit.program_row(&words, None, Some(open), 26.0, Some(more)));
                if open > 0.0 {
                    let clear = send(Message::ClearApp(app.to_owned()));
                    let words = fl!("panel-notifications-clear-app", app = app);
                    let clear = kit.program_row(&words, None, None, 26.0, Some(clear));
                    let older = column(older.iter().map(|note| self.note(note))).push(clear);
                    list.push(Slide::new(older, open, kit.glass_surface()).into());
                }
            }
            let list = container(kit.scroll(column(list))).max_height(HEIGHT);
            rows.push(list.into());
        }
        rows.push(kit.separator());
        let cleared = inbox.cleared();
        if cleared > 0 {
            let shown = self.formats.number(cleared as i64, 0);
            let end = Some(kit.menu_end(fl!(
                "panel-cleared-count",
                count = cleared,
                shown = shown.as_str()
            )));
            rows.push(kit.menu_row(Icon::Undo, fl!("panel-undo"), end, send(Message::Undo)));
        }
        if !inbox.is_empty() {
            let clear = send(Message::ClearAll);
            rows.push(kit.menu_row(Icon::Bin, fl!("panel-notifications-clear-all"), None, clear));
        }
        rows
    }

    fn note(&self, note: &Note) -> Element<'_, super::Message> {
        let kit = self.menu_kit;
        let age = inbox::age(note.time);
        let about = if note.app.is_empty() || note.app == note.title {
            age
        } else {
            let app = kit.shortened(&note.app, 90.0);
            format!("{app} · {age}")
        };
        kit.menu_note(
            note.picture.clone(),
            [&note.title, &about, &note.words],
            super::Message::Inbox(Message::Show(note.id)),
            super::Message::Inbox(Message::Clear(note.id)),
        )
    }
}
