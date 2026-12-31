//! Optional apps, and whether virtual machines can run. It is a page inside Apps.

use std::time::Instant;

use bluecosm_core::system::extras::{self, Entry};
use bluecosm_core::system::updates::Error;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::Shown;
use bluecosm_ui::widgets::page::{Group, Pill};
use iced::{Element, Task};

use crate::{Found, Page};

const MACHINES: &str = "Run virtual machines";

pub const SETTINGS: &[Found] = &[
    Found(Page::Extras, "Optional apps"),
    Found(Page::Extras, MACHINES),
];

#[derive(Debug, Clone)]
pub enum Message {
    Read(Result<Vec<Entry>, Error>),
    Install(Entry),
    AskRemove(&'static str),
    Remove(Entry),
    Cancel,
    /// What went wrong, if anything, and the apps as they are now
    Changed(Option<Error>, Result<Vec<Entry>, Error>),
    Machines(bool),
    MachinesAre(Option<bool>, Option<Error>),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Extras(message)
    }
}

pub struct State {
    is_here: bool,
    /// None until they have been read
    apps: Option<Vec<Entry>>,
    /// None if the image doesn't have them
    machines: Option<bool>,
    /// The app that is being installed or removed. Only one at a time.
    changing: Option<&'static str>,
    is_switching: bool,
    asked: Shown<&'static str>,
    problem: Option<String>,
}

impl State {
    pub fn new() -> Self {
        Self {
            is_here: false,
            apps: None,
            machines: None,
            changing: None,
            is_switching: false,
            asked: Shown::new(260),
            problem: None,
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let was_here = std::mem::replace(&mut self.is_here, page == Page::Extras);
        self.asked.show(None, now);
        if was_here || !self.is_here {
            return Task::none();
        }
        self.problem = None;
        // Again each time, because other programs change these too
        Task::batch([
            Task::perform(extras::list(), Message::Read),
            Task::perform(extras::virtual_machines(), |on| {
                Message::MachinesAre(on, None)
            }),
        ])
    }

    pub fn reset(&mut self, now: Instant) {
        self.asked.show(None, now);
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.is_here && self.asked.is_moving(now)
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.asked.current().is_some() && self.asked.is_moving(now)
    }

    fn complain(&mut self, error: Option<Error>) {
        if let Some(Error::Failed(why)) = error {
            self.problem = Some(why);
        }
    }

    fn read(&mut self, apps: Result<Vec<Entry>, Error>) {
        match apps {
            Ok(apps) => self.apps = Some(apps),
            Err(error) => self.complain(Some(error)),
        }
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Read(apps) => self.read(apps),
            Message::Install(entry) | Message::Remove(entry) if self.changing.is_none() => {
                self.asked.show(None, now);
                self.changing = Some(entry.app.name);
                self.problem = None;
                let change = async move {
                    let done = match entry.installed {
                        Some(place) => extras::remove(entry.app, place).await,
                        None => extras::install(entry.app).await,
                    };
                    (done.err(), extras::list().await)
                };
                return Task::perform(change, |(error, apps)| Message::Changed(error, apps));
            }
            Message::Install(_) | Message::Remove(_) => {}
            Message::Changed(error, apps) => {
                self.changing = None;
                self.read(apps);
                self.complain(error);
            }
            Message::AskRemove(name) => {
                let is_open = self.asked.current() == Some(&name);
                self.asked.show((!is_open).then_some(name), now);
            }
            Message::Cancel => self.asked.show(None, now),
            Message::Machines(on) if !self.is_switching => {
                self.is_switching = true;
                self.problem = None;
                return Task::perform(extras::set_virtual_machines(on), |(on, error)| {
                    Message::MachinesAre(on, error)
                });
            }
            Message::Machines(_) => {}
            Message::MachinesAre(on, error) => {
                self.is_switching = false;
                self.machines = on;
                self.complain(error);
            }
        }
        Task::none()
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let Some(apps) = &self.apps else {
            return kit.centered(None, "Reading the installed apps…");
        };
        let mut rows = Vec::new();
        let problem = self.problem.as_deref();
        rows.extend(problem.map(|problem| kit.under(kit.complaint(problem))));
        for entry in apps {
            let app = entry.app;
            let is_idle = self.changing.is_none();
            let end = match (self.changing, entry.installed) {
                (Some(name), Some(_)) if name == app.name => kit.end_words("Removing…"),
                (Some(name), None) if name == app.name => kit.end_words("Installing…"),
                (_, Some(_)) => {
                    let ask = is_idle.then(|| Message::AskRemove(app.name).into());
                    kit.pill("Remove", Pill::Plain, ask)
                }
                (_, None) => {
                    let install = is_idle.then(|| Message::Install(*entry).into());
                    kit.pill("Install", Pill::Other, install)
                }
            };
            rows.push(kit.noted(app.name, app.description, end));
            let open = self.asked.at(&app.name, now);
            if open > 0.0 {
                let answers = [
                    ("Keep it", Message::Cancel.into()),
                    ("Remove", Message::Remove(*entry).into()),
                ];
                let words = "The app is uninstalled. Your files and settings for it stay.";
                let ask = kit.ask(format!("Remove {}?", app.name), words, answers);
                let opens = self.asked.current() == Some(&app.name);
                rows.push(kit.slide(ask, open, opens));
            }
        }
        let mut groups = vec![Group {
            title: Some("From Flathub and Homebrew".into()),
            rows,
        }];
        groups.extend(self.machines.map(|on| Group {
            title: Some("Virtual machines".into()),
            rows: vec![kit.toggle(
                MACHINES,
                Some("Virtual Machine Manager runs other systems in a window. Nothing of it runs while this is off.".into()),
                on,
                Message::Machines(!on).into(),
            )],
        }));
        kit.groups(groups)
    }
}
