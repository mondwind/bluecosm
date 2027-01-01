//! Arranging the panel: applets can be dragged, and what is below them adds, moves and removes them.

use bluecosm_core::desktop::panel::{Applet, Panel, Place, Shape};
use bluecosm_shell::{
    fl,
    i18n::{applet_label, place_label},
};
use bluecosm_ui::kit::Icon;
use bluecosm_ui::widgets::islands::Unfold;
use iced::{Element, Task};

use super::{Bar, Message};

impl Bar {
    pub fn arrange(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Arrange(on) => {
                self.arranges = on;
                self.chosen = None;
                for screen in &mut self.screens {
                    screen.menu = None;
                    screen.open = Unfold::default();
                    screen.leaving = None;
                }
            }
            Message::Choose(applet) => self.chosen = Some(applet),
            Message::Drop(applet, Some((place, index))) => {
                // What can't be seen here still counts
                let index = self.whole_index(place, index);
                return self.change(|panel| panel.put(applet, place, index));
            }
            Message::Drop(applet, None) => {
                self.chosen = None;
                return self.change(|panel| panel.remove(applet));
            }
            Message::Put(applet, place) => {
                return self.change(|panel| {
                    let last = panel.at(place).len();
                    panel.put(applet, place, last);
                });
            }
            Message::Add(applet) => {
                self.chosen = Some(applet);
                return self.change(|panel| panel.add(applet));
            }
            Message::Text(applet) => return self.change(|panel| panel.toggle_text(applet)),
            Message::Shape(shape) => return self.change(|panel| panel.shape = shape),
            Message::Reset => {
                self.chosen = None;
                return self.change(|panel| {
                    let new = Panel::default();
                    for place in Place::ALL {
                        for applet in panel.at(place).to_vec() {
                            panel.remove(applet);
                        }
                    }
                    for place in Place::ALL {
                        for (index, applet) in new.at(place).iter().enumerate() {
                            panel.put(*applet, place, index);
                        }
                    }
                });
            }
            _ => {}
        }
        Task::none()
    }

    fn whole_index(&self, place: Place, index: usize) -> usize {
        let all = self.panel.at(place);
        let Some(screen) = self.screens.first() else {
            return index;
        };
        let shown = self.shown(screen, place);
        let next = shown.get(index);
        next.and_then(|next| all.iter().position(|applet| applet == next))
            .unwrap_or(all.len())
    }

    fn change(&mut self, change: impl FnOnce(&mut Panel)) -> Task<Message> {
        change(&mut self.panel);
        if let Err(why) = self.panel.write() {
            eprintln!("The panel wasn't saved: {why}");
        }
        Task::none()
    }

    /// What is below the panel while it is arranged
    pub fn arranging(&self) -> Element<'_, Message> {
        let kit = self.menu_kit;
        let mut parts = Vec::new();
        let title = match self.chosen {
            Some(applet) => {
                let there = self.panel.place_of(applet);
                let places = Place::ALL.into_iter().filter(|it| *it != Place::Middle);
                let steps = places
                    .map(|place| {
                        let put = Message::Put(applet, place);
                        kit.step(place_label(place), there == Some(place), put)
                    })
                    .collect();
                parts.push(kit.arranging_steps(steps));
                let mut rows = Vec::new();
                if applet.has_text() {
                    let shows = self.panel.shows_text(applet);
                    let switch = Some(kit.switch(shows));
                    let icon = applet.icon();
                    rows.push(kit.menu_row(
                        icon,
                        fl!("panel-arrange-show-words"),
                        switch,
                        Message::Text(applet),
                    ));
                }
                let remove = Message::Drop(applet, None);
                rows.push(kit.menu_row(Icon::Minus, fl!("panel-arrange-remove"), None, remove));
                parts.push(iced::widget::column(rows).into());
                kit.arranging_title(applet_label(applet), "")
            }
            None => kit.arranging_title(fl!("panel-arrange-title"), fl!("panel-arrange-hint")),
        };
        let mut spare = self.panel.spare().peekable();
        if spare.peek().is_some() {
            let spare =
                spare.map(|applet| (applet.icon(), applet_label(applet), Message::Add(applet)));
            parts.push(kit.spare(fl!("panel-arrange-spare"), spare));
        }
        let shapes = [
            (fl!("panel-shape-islands"), Shape::Islands),
            (fl!("panel-shape-notches"), Shape::Notches),
            (fl!("panel-shape-one-line"), Shape::OneLine),
        ];
        let shapes = shapes
            .map(|(name, shape)| kit.step(name, self.panel.shape == shape, Message::Shape(shape)));
        parts.push(kit.arranging_steps(shapes.into()));
        let settings = Message::Settings("panel");
        let rows = [
            kit.menu_row(
                Icon::Settings,
                fl!("panel-arrange-all-settings"),
                None,
                settings,
            ),
            kit.menu_row(
                Icon::Restart,
                fl!("panel-arrange-reset"),
                None,
                Message::Reset,
            ),
        ];
        parts.push(iced::widget::column(rows).into());
        kit.arranging(title, Message::Arrange(false), parts)
    }

    /// Which applets of a place can be seen, in their order
    fn shown(&self, screen: &super::Screen, place: Place) -> Vec<Applet> {
        let items = self.items(screen, place, place);
        items.iter().map(|item| item.applet).collect()
    }
}
