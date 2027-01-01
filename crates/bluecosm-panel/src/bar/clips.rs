//! The menu with what was copied lately.

use bluecosm_core::desktop::panel::Applet;
use bluecosm_shell::fl;
use bluecosm_ui::kit::Icon;
use bluecosm_ui::services::clips::{self, Board, Clips};
use bluecosm_ui::widgets::hub::Tab;
use iced::{
    Element,
    widget::{column, container},
};

use super::Bar;

/// How high the list gets before it scrolls
const HEIGHT: f32 = 400.0;

#[derive(Default)]
pub struct Copied {
    pub clips: Clips,
    board: Option<Board>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Update(clips::Update),
    Copy(usize),
    Clear(Option<usize>),
    Undo,
}

impl Bar {
    pub fn update_clips(&mut self, message: Message) {
        let Copied { clips, board } = &mut self.copied;
        match message {
            Message::Update(clips::Update::Ready(new)) => *board = Some(new),
            Message::Update(clips::Update::Now(clip)) => clips.update(clip),
            Message::Copy(index) => {
                self.copy_clip(index);
                self.close();
            }
            Message::Clear(index) => {
                if clips.clear(index)
                    && let Some(board) = board
                {
                    board.empty();
                }
            }
            Message::Undo => {
                if let Some((clip, board)) = clips.undo().zip(board.as_ref()) {
                    board.copy(&clip);
                }
            }
        }
    }

    pub fn copy_clip(&self, index: usize) {
        let Copied { clips, board } = &self.copied;
        if let Some((clip, board)) = clips.get(index).zip(board.as_ref()) {
            board.copy(clip);
        }
    }

    pub fn clear_or_undo_clips(&mut self) {
        let was_cleared = self.copied.clips.cleared() > 0;
        self.update_clips(if was_cleared {
            Message::Undo
        } else {
            Message::Clear(None)
        });
    }

    /// Whether what is copied is kept
    pub fn keeps_clips(&self) -> bool {
        self.panel.place_of(Applet::Clipboard).is_some() || self.panel.hub.has(Tab::Shelf)
    }

    /// Once the menu is gone, what was cleared in it can't come back.
    pub fn forget_clips(&mut self) {
        if !self.keeps_clips() {
            // Nobody could see any more what is kept
            self.copied = Copied::default();
        } else if !self.is_seen(Applet::Clipboard) && !self.is_shelf_open() {
            self.copied.clips.forget();
        }
    }

    pub fn clipboard(&self) -> Element<'_, super::Message> {
        let kit = self.menu_kit;
        let send = super::Message::Clips;
        let clips = &self.copied.clips;
        let mut rows = Vec::new();
        if clips.is_empty() {
            rows.push(kit.menu_remark(fl!("panel-clipboard-empty")));
        } else {
            let list = clips.all().enumerate().map(|(index, (clip, is_current))| {
                let copy = send(Message::Copy(index));
                let clear = send(Message::Clear(Some(index)));
                kit.menu_clip(clip, is_current, copy, clear)
            });
            let list = kit.scroll(column(list));
            rows.push(container(list).max_height(HEIGHT).into());
        }
        let cleared = clips.cleared();
        if cleared > 0 || !clips.is_empty() {
            rows.push(kit.separator());
        }
        if cleared > 0 {
            let shown = self.formats.number(cleared as i64, 0);
            let end = Some(kit.menu_end(fl!(
                "panel-cleared-count",
                count = cleared,
                shown = shown.as_str()
            )));
            rows.push(kit.menu_row(Icon::Undo, fl!("panel-undo"), end, send(Message::Undo)));
        }
        if !clips.is_empty() {
            let clear = send(Message::Clear(None));
            rows.push(kit.menu_row(Icon::Bin, fl!("panel-clipboard-clear"), None, clear));
        }
        self.framed(kit, rows)
    }
}
