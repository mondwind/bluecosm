//! The About page: the name of this computer, what it is made of and what runs on it.

use std::time::{Duration, Instant};

use bluecosm_core::system::machine::{self, Machine};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::Motion;
use bluecosm_ui::services::accounts::was_refused;
use bluecosm_ui::widgets::gallery::Offer;
use bluecosm_ui::widgets::page::Group;
use iced::{Element, Task, widget::operation};

use crate::{Found, Page};

const NAME: &str = "Device name";
const NOTE: &str = "This name appears to other network or Bluetooth devices";
const WRONG: &str = "Use letters, numbers and hyphens";
const FIELD: &str = "about-name";
const PILL: Duration = Duration::from_secs(6);
/// How long after leaving the field its name is used, at most
const LOOK: Duration = Duration::from_millis(300);

pub const SETTINGS: &[Found] = &[
    Found(Page::About, NAME),
    Found(Page::About, "Hardware model"),
    Found(Page::About, "Memory"),
    Found(Page::About, "Processor"),
    Found(Page::About, "Graphics"),
    Found(Page::About, "Disk capacity"),
    Found(Page::About, "Operating system"),
    Found(Page::About, "Kernel version"),
    Found(Page::About, "Desktop environment"),
    Found(Page::About, "Windowing system"),
];

#[derive(Debug, Clone)]
pub enum Message {
    Read(Box<Machine>),
    Name(String),
    Type(String),
    Save,
    /// Time to look whether the field is still in use
    Look,
    InUse(bool),
    Done(Result<String, &'static str>),
    Dismiss,
    Late(u64),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::About(message)
    }
}

pub struct State {
    is_here: bool,
    machine: Machine,
    name: String,
    typed: String,
    is_looking: bool,
    /// A new name is on its way, maybe until somebody gave a password
    is_busy: bool,

    note: String,
    notes: u64,
    pill: Motion,
}

impl State {
    pub fn new() -> Self {
        Self {
            is_here: false,
            machine: Machine::default(),
            name: String::new(),
            typed: String::new(),
            is_looking: false,
            is_busy: false,
            note: String::new(),
            notes: 0,
            pill: Motion::new(0.0, 220),
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.pill.go(0.0, now);
        // Leaving the page is leaving the field too
        let saved = self.save();
        self.is_here = page == Page::About;
        if !self.is_here {
            return saved;
        }
        let machine = async { tokio::task::spawn_blocking(Machine::read).await };
        let machine = Task::perform(machine, |machine| {
            Message::Read(Box::new(machine.unwrap_or_default()))
        });
        Task::batch([saved, machine, self.refresh()])
    }

    pub fn reset(&mut self, now: Instant) {
        self.typed.clone_from(&self.name);
        self.pill.go(0.0, now);
    }

    pub fn refresh(&self) -> Task<Message> {
        if !self.is_here || self.is_busy {
            return Task::none();
        }
        let name = async {
            let name = machine::name().await;
            name.inspect_err(|why| eprintln!("The device name can't be read: {why}"))
                .unwrap_or_default()
        };
        Task::perform(name, Message::Name)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.pill.is_moving(now)
    }

    fn is_changed(&self) -> bool {
        self.typed != self.name && !self.name.is_empty()
    }

    fn save(&mut self) -> Task<Message> {
        if self.is_busy || !self.is_changed() || !machine::is_name(&self.typed) {
            return Task::none();
        }
        self.is_busy = true;
        let name = self.typed.clone();
        let set = async move {
            let set = machine::set_name(name.clone()).await;
            set.map(|()| name).map_err(|why| {
                eprintln!("The device name wasn't changed: {why}");
                if was_refused(&why) {
                    "That needs an administrator’s password"
                } else {
                    "The device name wasn’t changed"
                }
            })
        };
        Task::perform(set, Message::Done)
    }

    fn look(&mut self) -> Task<Message> {
        self.is_looking = true;
        Task::perform(tokio::time::sleep(LOOK), |()| Message::Look)
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Read(machine) => self.machine = *machine,
            Message::Name(name) => {
                if !self.is_changed() && !self.is_busy {
                    self.typed.clone_from(&name);
                    self.name = name;
                }
            }
            Message::Type(words) => {
                self.typed = words;
                if !self.is_looking {
                    return self.look();
                }
            }
            Message::Save => return self.save(),
            Message::Look => {
                self.is_looking = false;
                if self.is_here && self.is_changed() {
                    return operation::is_focused(FIELD).map(Message::InUse);
                }
            }
            Message::InUse(true) => return self.look(),
            Message::InUse(false) => return self.save(),
            Message::Done(done) => {
                self.is_busy = false;
                self.note = match done {
                    Ok(name) => {
                        let note = format!("This computer is now called {name}");
                        self.name = name;
                        note
                    }
                    Err(why) => {
                        // Or it would ask for the password again
                        self.typed.clone_from(&self.name);
                        why.to_owned()
                    }
                };
                self.notes += 1;
                self.pill.go(1.0, now);
                let notes = self.notes;
                return Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(notes));
            }
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Late(_) => {}
        }
        Task::none()
    }

    pub fn view(&self, kit: Colors) -> Element<'_, crate::Message> {
        let wrong = self.is_changed() && !machine::is_name(&self.typed);
        let field = kit
            .field(NAME, &self.typed)
            .on_change(|words| Message::Type(words).into())
            .on_submit(Message::Save.into())
            .id(FIELD);
        let machine = &self.machine;
        let graphics = machine.graphics.iter().map(|card| ("Graphics", card));
        let hardware = [
            ("Hardware model", &machine.model),
            ("Memory", &machine.memory),
            ("Processor", &machine.processor),
        ];
        let hardware = hardware
            .into_iter()
            .chain(graphics)
            .chain([("Disk capacity", &machine.disks)]);
        let system = [
            ("Operating system", &machine.system),
            ("Operating system architecture", &machine.architecture),
            ("Kernel version", &machine.kernel),
            ("Desktop environment", &machine.desktop),
            ("Windowing system", &machine.windowing),
        ];
        // What the system doesn't say has no row
        let fact = |(name, value): (&'static str, &'_ String)| {
            (!value.is_empty()).then(|| kit.fact(name, value.clone()))
        };
        kit.groups([
            Group {
                title: None,
                rows: vec![kit.named_field(NAME, NOTE, wrong.then_some(WRONG.into()), field)],
            },
            Group {
                title: Some("Hardware".into()),
                rows: hardware.filter_map(fact).collect(),
            },
            Group {
                title: Some("Operating system".into()),
                rows: system.into_iter().filter_map(fact).collect(),
            },
        ])
    }

    pub fn offer_view(&self, kit: Colors, now: Instant) -> Option<Element<'_, crate::Message>> {
        let shown = self.pill.at(now);
        let offer = Offer {
            words: self.note.clone(),
            dot: None,
            action: None,
            close: Some(Message::Dismiss.into()),
            left: None,
        };
        (shown > 0.0).then(|| kit.offer(offer, shown))
    }
}
