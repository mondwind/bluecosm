//! When menus open and close, by pointing or by a click.
//!
//! Opened by pointing, a menu closes once the pointer has left, and other windows keep the keyboard. After
//! a click on its applet or in it, or if a key opened it, it stays until Escape or a click somewhere else.

use std::time::Duration;

use bluecosm_core::desktop::panel::{Applet, Place};
use bluecosm_ui::widgets::hub::Tab;
use bluecosm_ui::widgets::islands::Pointed;
use iced::{Task, window};

use super::{Bar, Opened};

/// How long the pointer is gone before a menu closes
pub const CLOSES: Duration = Duration::from_millis(320);

#[derive(Default)]
pub struct Pointing {
    /// The menu that is open, and on which display. None as soon as it starts to close.
    pub open: Option<(window::Id, Opened)>,
    /// Whether it stays when the pointer leaves
    pub is_held: bool,
    /// Whether pointing opened it and its applet wasn't clicked since
    pub is_fresh: bool,
    /// Counts what it waits for, so that only the last one happens
    waits: u32,
}

#[derive(Debug, Clone)]
pub enum Message {
    Pointed(window::Id, Pointed),
    /// The time to open or close has come, if nothing else happened since
    Open(window::Id, Place, Applet, u32),
    Close(u32),
}

impl Pointing {
    pub fn wait(
        &mut self,
        time: Duration,
        message: impl FnOnce(u32) -> Message,
    ) -> Task<super::Message> {
        self.waits += 1;
        let message = super::Message::Pointing(message(self.waits));
        Task::perform(tokio::time::sleep(time), move |()| message)
    }

    pub fn waits_no_more(&mut self) {
        self.waits += 1;
    }

    /// Whether nothing else happened since
    pub fn waits_for(&self, wait: u32) -> bool {
        self.waits == wait
    }

    pub fn opened(&mut self, window: window::Id, opened: Opened) {
        self.waits += 1;
        self.open = Some((window, opened));
        self.is_held = false;
        self.is_fresh = false;
    }

    pub fn closed(&mut self) {
        self.waits += 1;
        self.open = None;
        self.is_held = false;
        self.is_fresh = false;
    }

    pub fn hold(&mut self) {
        self.waits += 1;
        self.is_held = self.open.is_some();
        self.is_fresh = false;
    }

    fn is_on(&self, window: window::Id, place: Place) -> bool {
        self.open
            .is_some_and(|(at, opened)| at == window && opened.place == place)
    }
}

impl Bar {
    pub fn update_pointing(&mut self, message: Message) -> Task<super::Message> {
        if matches!(message, Message::Pointed(_, Pointed::At(Place::Middle, _))) {
            self.hub.is_seen = true;
        }
        match message {
            Message::Pointed(_, Pointed::Press) => {
                self.pointing.hold();
                // From now on, clicks beside it count too
                self.draws = true;
            }
            Message::Pointed(window, Pointed::At(place, Some(applet))) => {
                let opened = Opened { place, applet };
                // The icons of programs each have a menu of their own
                let is_there =
                    self.pointing.open == Some((window, opened)) && applet != Applet::StatusArea;
                if is_there {
                    self.pointing.waits += 1;
                } else {
                    return self.point_at(window, place, applet);
                }
            }
            Message::Pointed(window, Pointed::At(place, None)) => {
                self.pointing.waits += 1;
                if !self.pointing.is_on(window, place) {
                    return self.leave();
                }
            }
            // While something is dragged, the pointer belongs to nobody
            Message::Pointed(_, Pointed::Away) if self.hub.shelf.carries => {}
            Message::Pointed(_, Pointed::Away) => {
                self.pointing.waits += 1;
                return self.leave();
            }
            Message::Open(window, place, applet, wait) => {
                if !self.pointing.waits_for(wait) || self.pointing.is_held || self.arranges {
                    return Task::none();
                }
                return self.open_by_pointing(window, place, applet, wait);
            }
            Message::Close(wait) => {
                if self.pointing.waits_for(wait) && !self.pointing.is_held {
                    self.close();
                }
            }
        }
        Task::none()
    }

    /// Opens the menu of an applet if the pointer stays on it.
    pub fn point_at(
        &mut self,
        window: window::Id,
        place: Place,
        applet: Applet,
    ) -> Task<super::Message> {
        if !self.panel.opens_on_hover {
            self.pointing.waits += 1;
            return if self.pointing.is_on(window, place) {
                Task::none()
            } else {
                self.leave()
            };
        }
        let delay = Duration::from_millis(self.panel.hover_delay.into());
        self.pointing
            .wait(delay, |wait| Message::Open(window, place, applet, wait))
    }

    fn leave(&mut self) -> Task<super::Message> {
        if self.pointing.open.is_none() || self.pointing.is_held {
            return Task::none();
        }
        self.pointing.wait(CLOSES, Message::Close)
    }

    fn open_by_pointing(
        &mut self,
        window: window::Id,
        place: Place,
        applet: Applet,
        wait: u32,
    ) -> Task<super::Message> {
        match applet {
            // What it offers could not be clicked if the hub opened
            Applet::Centre if self.pops.has_offer() => Task::none(),
            Applet::Centre => {
                if self.pops.has_note() {
                    self.open_note(window);
                } else {
                    self.open_hub(window, None);
                }
                self.pointing.is_fresh = true;
                Task::none()
            }
            Applet::StatusArea => self.point_at_program(window, place, wait),
            applet if self.menu(applet).is_some() => {
                let task = self.show(window, Opened { place, applet });
                self.pointing.is_fresh = true;
                task
            }
            // It only does something when it is clicked
            _ if self.pointing.is_on(window, place) => Task::none(),
            _ => self.leave(),
        }
    }

    /// A click on an applet. The first one after pointing opened its menu keeps that open, since many
    /// people point and click in one go.
    pub fn click(
        &mut self,
        window: window::Id,
        place: Place,
        applet: Applet,
    ) -> Task<super::Message> {
        let opened = Opened { place, applet };
        if applet == Applet::Centre && self.pops.has_note() {
            // The first click opens it if pointing doesn't
            if self.panel.opens_on_hover || self.pops.opened.is_some() {
                if self.pops.opened.is_none() {
                    self.open_note(window);
                }
                return self.update_pops(super::pops::Message::Show);
            }
            self.open_note(window);
            self.pointing.hold();
            return Task::none();
        }
        if self.pointing.open == Some((window, opened)) {
            // The clock is also the tab of the calendar
            let turns = applet == Applet::Centre && self.hub.tab != Tab::Calendar;
            if turns {
                self.turn_to(Tab::Calendar);
            }
            if turns || self.pointing.is_fresh {
                self.pointing.hold();
            } else {
                self.close();
            }
            return Task::none();
        }
        let task = if applet == Applet::Centre {
            self.open_hub(window, None);
            Task::none()
        } else {
            self.show(window, opened)
        };
        self.pointing.hold();
        task
    }
}
