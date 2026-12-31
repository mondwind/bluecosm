//! The Updates & storage page: a newer version of the system, the one from before, and room on the
//! disk that nothing needs any more.

use std::time::Instant;

use bluecosm_core::attempt::Line;
use bluecosm_core::system::leftovers::{self, Leftovers, Room, size};
use bluecosm_core::system::updates::{self, Error, Status, Version};
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::page::{Group, Pill};
use bluecosm_ui::widgets::versions::Standing;
use iced::{Element, Task};

use crate::{Found, Page};

const AUTOMATIC: &str = "Automatic updates";

pub const SETTINGS: &[Found] = &[
    Found(Page::Updates, "Update now"),
    Found(Page::Updates, AUTOMATIC),
    Found(Page::Previous, "Go back to the previous version"),
    Found(Page::Space, "Remove what isn’t used"),
];

/// How things stand, unless that can’t be read. It is large for a message.
type Read = Box<Result<Status, Error>>;

#[derive(Debug, Clone)]
pub enum Message {
    /// Whether an update was already running, and how things stand
    Loaded(bool, Read),
    Check,
    Update,
    Rollback,
    RollbackAndPause,
    Refreshed(Read),
    RolledBack(Read, bool),
    Automatic(bool),
    AutomaticIs(bool, Option<Error>),
    Restart,
    Restarted(Result<(), Error>),
    Found(Result<Leftovers, Error>, Option<Room>),
    CleanUp,
    CleanedUp(Option<Error>, Result<Leftovers, Error>, Option<Room>),
    Ask(Question),
    Cancel,
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Updates(message)
    }
}

/// What asks once more before it happens
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    Restart,
    Rollback,
    CleanUp,
}

/// What is under way. Only one of these runs at a time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Busy {
    Loading,
    Checking,
    Updating,
    GoingBack,
    Switching,
    Cleaning,
}

impl Busy {
    /// About how long it takes. The line does most of its way in that time, and the rest when it is done.
    fn length(self) -> f32 {
        match self {
            Self::Loading | Self::Switching => 2.0,
            Self::Checking | Self::GoingBack => 6.0,
            Self::Cleaning => 20.0,
            Self::Updating => 180.0,
        }
    }
}

pub struct State {
    page: Option<Page>,
    /// None until it has been read
    status: Option<Status>,
    automatic: bool,
    leftovers: Option<Leftovers>,
    room: Option<Room>,
    busy: Option<(Busy, Instant)>,
    filled: Motion,
    asked: Shown<Question>,
    problem: Option<String>,
    /// Whether it has looked for an update since the window opened
    has_looked: bool,
}

/// How far the line is after this many seconds. It never arrives, because nobody knows how long it takes.
fn reach(passed: f32, length: f32) -> f32 {
    0.92 * (1.0 - (-passed / length).exp())
}

fn find() -> Task<Message> {
    Task::perform(leftovers::find(), |found| {
        Message::Found(found, Room::read())
    })
}

impl State {
    pub fn new() -> Self {
        Self {
            page: None,
            status: None,
            automatic: false,
            leftovers: None,
            room: None,
            busy: None,
            filled: Motion::new(0.0, 1800),
            asked: Shown::new(260),
            problem: None,
            has_looked: false,
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        let page = Some(page).filter(|page| page.root() == Page::Updates);
        let was = std::mem::replace(&mut self.page, page);
        if page == was {
            return Task::none();
        }
        self.asked.show(None, now);
        if page.is_none() || was.is_some() {
            return Task::none();
        }
        self.problem = None;
        let automatic = Task::perform(updates::automatic_updates(), |on| {
            Message::AutomaticIs(on, None)
        });
        let status = if self.busy.is_none() {
            self.begin(Busy::Loading, now);
            let load = async { (updates::is_updating().await, updates::status().await) };
            Task::perform(load, |(updating, status)| {
                Message::Loaded(updating, Box::new(status))
            })
        } else {
            Task::none()
        };
        Task::batch([automatic, status, find()])
    }

    pub fn reset(&mut self, now: Instant) {
        self.asked.show(None, now);
    }

    /// Moves the line on, a little every time that the window looks for changes.
    pub fn refresh(&mut self, now: Instant) {
        if let Some((busy, since)) = self.busy.filter(|_| self.page.is_some()) {
            let passed = now.saturating_duration_since(since).as_secs_f32();
            // To where it should be when it gets there
            self.filled.go(reach(passed + 2.0, busy.length()), now);
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.page.is_some()
            && (self.asked.is_moving(now) || (self.busy.is_some() && self.filled.is_moving(now)))
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        self.asked.current().is_some() && self.asked.is_moving(now)
    }

    fn begin(&mut self, busy: Busy, now: Instant) {
        self.busy = Some((busy, now));
        self.problem = None;
        self.asked.show(None, now);
        self.filled.restart(0.0, reach(2.0, busy.length()), now);
    }

    fn is_busy(&self, with: Busy) -> bool {
        self.busy.is_some_and(|(busy, _)| busy == with)
    }

    fn complain(&mut self, error: Option<Error>) {
        if let Some(Error::Failed(why)) = error {
            self.problem = Some(why);
        }
    }

    fn work(
        &mut self,
        busy: Busy,
        work: impl Future<Output = Result<Status, Error>> + Send + 'static,
        now: Instant,
    ) -> Task<Message> {
        self.begin(busy, now);
        Task::perform(work, |status| Message::Refreshed(Box::new(status)))
    }

    fn settle(&mut self, status: Result<Status, Error>) {
        self.busy = None;
        match status {
            Ok(status) => self.status = Some(status),
            Err(error) => self.complain(Some(error)),
        }
    }

    fn found(&mut self, found: Result<Leftovers, Error>, room: Option<Room>) {
        self.room = room;
        match found {
            Ok(leftovers) => self.leftovers = Some(leftovers),
            Err(error) => self.complain(Some(error)),
        }
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        // Whatever was clicked meanwhile would get in the way of what is under way
        let starts = matches!(
            message,
            Message::Check
                | Message::Update
                | Message::Rollback
                | Message::RollbackAndPause
                | Message::Automatic(_)
                | Message::CleanUp
                | Message::Restart
        );
        if starts && self.busy.is_some() {
            return Task::none();
        }
        match message {
            Message::Loaded(is_updating, status) => {
                self.settle(*status);
                if is_updating {
                    return self.work(Busy::Updating, updates::follow_update(), now);
                }
                let can_look = self
                    .status
                    .as_ref()
                    .is_some_and(|status| !status.is_local());
                if can_look && !self.has_looked && self.problem.is_none() {
                    return self.update(Message::Check, now);
                }
            }
            Message::Check => {
                self.has_looked = true;
                return self.work(Busy::Checking, updates::check(), now);
            }
            Message::Update => return self.work(Busy::Updating, updates::update(), now),
            Message::Rollback => return self.work(Busy::GoingBack, updates::rollback(), now),
            Message::RollbackAndPause => {
                self.begin(Busy::GoingBack, now);
                return Task::perform(updates::rollback_and_pause(), |result| match result {
                    Ok((status, automatic)) => Message::RolledBack(Box::new(Ok(status)), automatic),
                    Err(err) => Message::RolledBack(Box::new(Err(err)), true),
                });
            }
            Message::Refreshed(status) => self.settle(*status),
            Message::RolledBack(status, automatic) => {
                let ok = status.is_ok();
                self.settle(*status);
                if ok {
                    self.automatic = automatic;
                }
            }
            Message::Automatic(on) => {
                self.begin(Busy::Switching, now);
                return Task::perform(updates::set_automatic_updates(on), |(on, error)| {
                    Message::AutomaticIs(on, error)
                });
            }
            Message::AutomaticIs(on, error) => {
                self.automatic = on;
                if self.is_busy(Busy::Switching) {
                    self.busy = None;
                }
                self.complain(error);
            }
            Message::Restart => {
                self.asked.show(None, now);
                return Task::perform(updates::restart(), Message::Restarted);
            }
            Message::Restarted(done) => self.complain(done.err()),
            Message::Found(found, room) => self.found(found, room),
            Message::CleanUp => {
                let Some(leftovers) = self.leftovers.clone() else {
                    return Task::none();
                };
                self.begin(Busy::Cleaning, now);
                let clean = async move {
                    let error = leftovers::remove(leftovers).await.err();
                    (error, leftovers::find().await)
                };
                return Task::perform(clean, |(error, found)| {
                    Message::CleanedUp(error, found, Room::read())
                });
            }
            Message::CleanedUp(error, found, room) => {
                self.busy = None;
                self.found(found, room);
                self.complain(error);
            }
            Message::Ask(question) => {
                let is_open = self.asked.current() == Some(&question);
                self.asked.show((!is_open).then_some(question), now);
            }
            Message::Cancel => self.asked.show(None, now),
        }
        Task::none()
    }

    // The pages

    fn line(&self, now: Instant) -> Option<Line> {
        self.busy.map(|_| Line {
            filled: self.filled.at(now),
            shown: 1.0,
            failed: false,
        })
    }

    /// A question under what it is about, while it is open or on its way
    fn question<'a>(
        &self,
        kit: Colors,
        question: Question,
        now: Instant,
    ) -> Option<Element<'a, crate::Message>> {
        let open = self.asked.at(&question, now);
        let opens = self.asked.current() == Some(&question);
        if open <= 0.0 {
            return None;
        }
        let drops = self
            .status
            .as_ref()
            .is_some_and(|status| status.staged.is_some());
        let (title, words, buttons) = match question {
            Question::Restart => (
                "Restart now?".to_owned(),
                "Save your work first. All open apps will close.".to_owned(),
                vec![
                    kit.pill("Cancel", Pill::Plain, Some(Message::Cancel.into())),
                    kit.pill("Restart", Pill::Main, Some(Message::Restart.into())),
                ],
            ),
            Question::Rollback if self.automatic => {
                let note = if drops {
                    crate::fl!("settings-rollback-pause-drops-note")
                } else {
                    crate::fl!("settings-rollback-pause-note")
                };
                (
                    "Go back to the previous version?".to_owned(),
                    note,
                    vec![
                        kit.pill("Cancel", Pill::Plain, Some(Message::Cancel.into())),
                        kit.pill(
                            crate::fl!("settings-rollback-keep-updates"),
                            Pill::Plain,
                            Some(Message::Rollback.into()),
                        ),
                        kit.pill(
                            crate::fl!("settings-rollback-and-pause"),
                            Pill::Main,
                            Some(Message::RollbackAndPause.into()),
                        ),
                    ],
                )
            }
            Question::Rollback => (
                "Go back to the previous version?".to_owned(),
                if drops {
                    "It starts at the next restart, and the update that is ready is dropped. Your files and apps \
                     stay as they are."
                        .to_owned()
                } else {
                    "It starts at the next restart. Your files and apps stay as they are."
                        .to_owned()
                },
                vec![
                    kit.pill("Cancel", Pill::Plain, Some(Message::Cancel.into())),
                    kit.pill("Go back", Pill::Main, Some(Message::Rollback.into())),
                ],
            ),
            Question::CleanUp => (
                "Remove what isn’t used?".to_owned(),
                "Everything on this page goes. Flatpak downloads a part again if an app needs it later.".to_owned(),
                vec![
                    kit.pill("Cancel", Pill::Plain, Some(Message::Cancel.into())),
                    kit.pill("Remove", Pill::Danger, Some(Message::CleanUp.into())),
                ],
            ),
        };
        let answers = kit.answers(buttons);
        let asked = iced::widget::column![kit.question(title), kit.explain(words), answers];
        Some(kit.slide(kit.under(asked.spacing(6)), open, opens))
    }

    fn problem<'a>(&'a self, kit: Colors) -> Option<Element<'a, crate::Message>> {
        let problem = self.problem.as_deref()?;
        Some(kit.under(kit.complaint(problem)))
    }

    fn automatic<'a>(&self, kit: Colors, note: &'a str) -> Element<'a, crate::Message> {
        let set = Message::Automatic(!self.automatic).into();
        kit.toggle(AUTOMATIC, Some(note.into()), self.automatic, set)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let busy = self.busy.map(|(busy, _)| busy);
        let button = |words, look, message: Message| {
            kit.pill(words, look, busy.is_none().then(|| message.into()))
        };
        let restart = || button("Restart", Pill::Main, Message::Ask(Question::Restart));
        let check = || button("Check again", Pill::Plain, Message::Check);
        let unknown = Status::default();
        let status = self.status.as_ref().unwrap_or(&unknown);

        let (title, words, buttons) = match busy {
            Some(Busy::Loading) => ("Reading the system’s version", String::new(), vec![]),
            Some(Busy::Checking) => ("Looking for updates", String::new(), vec![]),
            Some(Busy::Updating) => (
                "Updating",
                "This can take a while. You can keep working, or close this window.".to_owned(),
                vec![],
            ),
            _ if status.rollback_queued => (
                "The previous version starts next",
                "Restart to use it. “Previous version” below can undo this.".to_owned(),
                vec![restart()],
            ),
            _ => {
                if let Some(staged) = &status.staged {
                    let words = format!("{} is ready.", describe(staged));
                    let title = "Restart to finish updating";
                    (title, words, vec![restart(), check()])
                } else if let Some(available) = &status.available {
                    let words = format!("{}.", describe(available));
                    let update = button("Update now", Pill::Main, Message::Update);
                    ("An update is available", words, vec![update, check()])
                } else if status.is_local() {
                    let words =
                        "It was installed from an image on a PC, and not from the published one.";
                    let title = "This system can’t find updates online";
                    (title, words.to_owned(), vec![])
                } else if status.booted.is_some() {
                    let words = "Updating now also updates your apps.".to_owned();
                    let update = button("Update now", Pill::Other, Message::Update);
                    ("Bluecosm is up to date", words, vec![update, check()])
                } else {
                    let title = "The system’s version isn’t known";
                    (title, String::new(), vec![check()])
                }
            }
        };
        let runs = matches!(
            busy,
            Some(Busy::Loading | Busy::Checking | Busy::Updating | Busy::GoingBack)
        );
        let standing = kit.standing(Standing {
            title: title.to_owned(),
            words,
            line: self.line(now).filter(|_| runs),
            buttons,
        });
        let mut top = vec![standing];
        top.extend(self.question(kit, Question::Restart, now));
        if status.rollback_queued && self.automatic {
            top.push(kit.under(kit.complaint(crate::fl!("settings-rollback-automatic-warning"))));
        }
        top.extend(self.problem(kit));

        let previous = status.previous.as_ref();
        let previous = previous.map_or("None yet".to_owned(), |version| version.name.clone());
        let space = match &self.leftovers {
            Some(leftovers) if !leftovers.is_empty() => format!("Up to {}", size(leftovers.size())),
            Some(_) => "Nothing to remove".to_owned(),
            None => String::new(),
        };
        let mut groups = vec![
            Group {
                title: None,
                rows: top,
            },
            Group {
                title: None,
                rows: vec![
                    self.automatic(
                        kit,
                        "Every day, in the background. A new version starts at the next restart.",
                    ),
                    kit.inner_page(
                        Page::Previous.title(),
                        previous,
                        crate::Message::Go(Page::Previous),
                    ),
                    kit.inner_page(Page::Space.title(), space, crate::Message::Go(Page::Space)),
                ],
            },
        ];
        groups.extend(
            status
                .booted
                .as_ref()
                .map(|booted| about(kit, "This system", booted, true)),
        );
        kit.groups(groups)
    }

    pub fn view_previous(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let busy = self.busy.map(|(busy, _)| busy);
        let button = |words, look, message: Message| {
            kit.pill(words, look, busy.is_none().then(|| message.into()))
        };
        let unknown = Status::default();
        let status = self.status.as_ref().unwrap_or(&unknown);
        let (title, words, buttons) = match &status.previous {
            _ if self.is_busy(Busy::Loading) => ("Reading the system’s version", "", vec![]),
            None => (
                "There is no previous version yet",
                "The one that runs now becomes the previous version with the next update.",
                vec![],
            ),
            Some(_) if status.rollback_queued => (
                "The previous version starts next",
                "Restart to use it, or stay with the version that runs now.",
                vec![
                    button("Restart", Pill::Main, Message::Ask(Question::Restart)),
                    button("Undo", Pill::Plain, Message::Rollback),
                ],
            ),
            Some(_) => (
                "If an update broke something",
                "You can go back to the version from before it. Your files and apps stay as they are.",
                vec![button(
                    "Go back",
                    Pill::Other,
                    Message::Ask(Question::Rollback),
                )],
            ),
        };
        let runs = matches!(busy, Some(Busy::Loading | Busy::GoingBack));
        let mut top = vec![kit.standing(Standing {
            title: title.to_owned(),
            words: words.to_owned(),
            line: self.line(now).filter(|_| runs),
            buttons,
        })];
        top.extend(self.question(kit, Question::Restart, now));
        top.extend(self.question(kit, Question::Rollback, now));
        if status.rollback_queued && self.automatic {
            top.push(kit.under(kit.complaint(crate::fl!("settings-rollback-automatic-warning"))));
        }
        top.extend(self.problem(kit));
        let mut groups = vec![Group {
            title: None,
            rows: top,
        }];
        if let Some(previous) = &status.previous {
            groups.push(Group {
                title: None,
                rows: vec![self.automatic(
                    kit,
                    "Turn this off to stay on the previous version. The next update would bring the newer one back.",
                )],
            });
            // Only of interest after changing to another image
            let differs = status
                .booted
                .as_ref()
                .is_some_and(|booted| booted.image != previous.image);
            groups.push(about(kit, "Previous version", previous, differs));
            let booted = status.booted.as_ref();
            groups.extend(booted.map(|booted| about(kit, "Running now", booted, differs)));
        }
        kit.groups(groups)
    }

    pub fn view_space(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let is_cleaning = self.is_busy(Busy::Cleaning);
        let leftovers = self
            .leftovers
            .as_ref()
            .filter(|leftovers| !leftovers.is_empty());
        let (title, words) = match (&self.leftovers, leftovers) {
            _ if is_cleaning => ("Removing".to_owned(), "This can take a minute."),
            (None, _) if self.problem.is_none() => (
                "Looking for what nothing uses".to_owned(),
                "This can take a moment.",
            ),
            (None, _) => ("Nothing to show".to_owned(), ""),
            (_, None) => (
                "Nothing to remove".to_owned(),
                "Everything that Flatpak and podman keep is in use.",
            ),
            (_, Some(leftovers)) => (
                format!("{} that nothing uses", size(leftovers.size())),
                "No app and no container needs what is on this page. Your own files are never touched.",
            ),
        };
        let remove = leftovers.filter(|_| !is_cleaning).map(|_| {
            let ask = self.busy.is_none();
            let ask = ask.then(|| Message::Ask(Question::CleanUp).into());
            kit.pill("Remove all", Pill::Other, ask)
        });
        let mut top = vec![kit.standing(Standing {
            title,
            words: words.to_owned(),
            line: self.line(now).filter(|_| is_cleaning),
            buttons: remove.into_iter().collect(),
        })];
        top.extend(self.question(kit, Question::CleanUp, now));
        top.extend(self.problem(kit));
        let mut groups = vec![Group {
            title: None,
            rows: top,
        }];
        if let Some(leftovers) = leftovers {
            let runtimes = leftovers.runtimes.iter().map(|runtime| {
                let version = format!("Version {}", runtime.version);
                kit.noted(&runtime.name, version, kit.end_words(size(runtime.size)))
            });
            let runtimes: Vec<_> = runtimes.collect();
            if !runtimes.is_empty() {
                groups.push(Group {
                    title: Some("Parts of Flatpak".into()),
                    rows: runtimes,
                });
            }
            let images = leftovers.images;
            if images.count > 0 {
                let count = match images.count {
                    1 => "1 image".to_owned(),
                    count => format!("{count} images"),
                };
                let note = format!("{count} left over from building with podman");
                groups.push(Group {
                    title: Some("Containers".into()),
                    rows: vec![kit.noted(
                        "Images without a name",
                        note,
                        kit.end_words(size(images.size)),
                    )],
                });
            }
        }
        groups.extend(self.room.map(|room| {
            let words = format!("{} free of {}", size(room.free), size(room.all));
            Group {
                title: Some("Disk".into()),
                rows: vec![kit.disk(words, room.used())],
            }
        }));
        kit.groups(groups)
    }
}

fn describe(version: &Version) -> String {
    if version.built.is_empty() {
        format!("Version {}", version.name)
    } else {
        format!("Version {}, built {}", version.name, version.built)
    }
}

fn about<'a>(
    kit: Colors,
    title: &'static str,
    version: &Version,
    has_image: bool,
) -> Group<'a, crate::Message> {
    let mut rows = vec![kit.fact("Version", version.name.clone())];
    if !version.built.is_empty() {
        rows.push(kit.fact("Built", version.built.clone()));
    }
    if has_image {
        rows.push(kit.fact("Image", version.image.clone()));
    }
    Group {
        title: Some(title.into()),
        rows,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_moves_on_and_never_arrives() {
        let line: Vec<f32> = (0..600)
            .map(|second| reach(second as f32, Busy::Updating.length()))
            .collect();
        assert!(line.is_sorted() && line[0] == 0.0 && line[599] < 0.93);
    }

    #[test]
    fn says_what_is_wrong_but_not_that_somebody_changed_their_mind() {
        let mut state = State::new();
        state.complain(Some(Error::Cancelled));
        assert_eq!(state.problem, None);
        state.complain(Some(Error::Failed("No network".to_owned())));
        assert_eq!(state.problem.as_deref(), Some("No network"));
    }
}
