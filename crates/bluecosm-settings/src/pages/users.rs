//! The Users page: the accounts on this computer. Each opens in place, and so does a new one.

use std::{
    path::PathBuf,
    time::{Duration, Instant},
};

use bluecosm_core::desktop::files;
use bluecosm_core::system::auto_login;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::services::accounts::{self, Account, COLORS, New};
use bluecosm_ui::widgets::gallery::{Dot, Offer};
use bluecosm_ui::widgets::page::{Group, Pill};
use bluecosm_ui::widgets::people::{Entry, Password, Person, Removal};
use iced::{
    Element, Task,
    widget::{column, operation},
};

use crate::{Page, SearchItem};

pub const SETTINGS: &[SearchItem] = &[
    SearchItem {
        page: Page::Users,
        en_name: "Add user",
        localized: || crate::fl!("settings-users-add"),
    },
    SearchItem {
        page: Page::Users,
        en_name: "Full name",
        localized: || crate::fl!("settings-users-full-name"),
    },
    SearchItem {
        page: Page::Users,
        en_name: "Username",
        localized: || crate::fl!("settings-users-username"),
    },
    SearchItem {
        page: Page::Users,
        en_name: "Change password",
        localized: || crate::fl!("settings-users-change-password"),
    },
    SearchItem {
        page: Page::Users,
        en_name: "Administrator",
        localized: || crate::fl!("settings-users-admin"),
    },
    SearchItem {
        page: Page::Users,
        en_name: "Remove user",
        localized: || crate::fl!("settings-users-remove"),
    },
    SearchItem {
        page: Page::Users,
        en_name: "Choose profile image",
        localized: || crate::fl!("settings-users-choose-image"),
    },
];
const AUTO: SearchItem = SearchItem {
    page: Page::Users,
    en_name: "Log in automatically",
    localized: || crate::fl!("settings-users-auto-login"),
};
const PILL: Duration = Duration::from_secs(6);
/// The login screen in miniature has room for this many
const FACES: usize = 4;
const PICTURES: files::Kind = ("Pictures", &["*.jpg", "*.jpeg", "*.png", "*.webp", "*.jxl"]);
const FULL: &str = "users-full";
const SECRET: &str = "users-password";

#[derive(Debug, Clone)]
pub enum Message {
    /// The accounts as they are after this many changes, and who logs in automatically
    Read(u64, Vec<Account>, Option<String>),
    Toggle(List),
    Panel(Panel),
    Cancel,

    Full(String),
    User(String),
    Password(String),
    Again(String),
    Look,

    SaveFull,
    SaveUser,
    SavePassword,
    Color(usize),
    ChooseFile,
    File(Option<PathBuf>),
    Admin,
    Auto,
    AutoYes,
    KeepFiles(bool),
    Remove,

    NewFull(String),
    NewUser(String),
    NewAdmin,
    Add,

    /// Whether something worked: what to say about it, or what didn't
    Done(Result<String, String>),
    Dismiss,
    Late(u64),
}

impl From<Message> for crate::Message {
    fn from(message: Message) -> Self {
        Self::Users(message)
    }
}

/// What slides open in the list: an account by its number, or a new one
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum List {
    Account(u64),
    New,
}

/// What slides open for an account
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Panel {
    Picture,
    Password,
    Auto,
    Remove,
}

pub struct State {
    is_here: bool,
    all: Vec<Account>,
    /// Who logs in automatically, if this computer can do that
    auto: Option<String>,
    can_auto: bool,

    open: Shown<List>,
    panel: Shown<Panel>,
    /// What is typed about the open account
    full: String,
    user: String,
    password: String,
    again: String,
    is_visible: bool,
    keeps_files: bool,
    new: New,
    /// Whether somebody typed the new username, so that it doesn't follow the name any more
    is_own_user: bool,

    /// Something is on its way, maybe until somebody gave a password
    is_busy: bool,
    changes: u64,

    note: String,
    notes: u64,
    pill: Motion,
}

type Asked = Result<(), zbus::Error>;

impl State {
    pub fn new() -> Self {
        Self {
            is_here: false,
            all: Vec::new(),
            auto: None,
            can_auto: auto_login::is_possible(),
            open: Shown::new(260),
            panel: Shown::new(260),
            full: String::new(),
            user: String::new(),
            password: String::new(),
            again: String::new(),
            is_visible: false,
            keeps_files: true,
            new: New::default(),
            is_own_user: false,
            is_busy: false,
            changes: 0,
            note: String::new(),
            notes: 0,
            pill: Motion::new(0.0, 220),
        }
    }

    pub fn go(&mut self, page: Page, now: Instant) -> Task<Message> {
        self.reset(now);
        self.is_here = page == Page::Users;
        self.refresh()
    }

    pub fn reset(&mut self, now: Instant) {
        self.show(None, now);
        self.pill.go(0.0, now);
    }

    pub fn refresh(&self) -> Task<Message> {
        // What the page shows already may not have happened yet
        if !self.is_here || self.is_busy {
            return Task::none();
        }
        self.read()
    }

    fn read(&self) -> Task<Message> {
        let changes = self.changes;
        let known = self.all.clone();
        let read = async move {
            let all = accounts::read(known).await;
            all.inspect_err(|why| eprintln!("The accounts can't be read: {why}"))
                .unwrap_or_default()
        };
        Task::perform(read, move |all| {
            Message::Read(changes, all, auto_login::who())
        })
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.is_here
            && (self.open.is_moving(now) || self.panel.is_moving(now) || self.pill.is_moving(now))
    }

    pub fn is_opening(&self, now: Instant) -> bool {
        (self.open.current().is_some() && self.open.is_moving(now))
            || (self.panel.current().is_some() && self.panel.is_moving(now))
    }

    pub fn settings(&self) -> impl Iterator<Item = &'static SearchItem> {
        SETTINGS.iter().chain(self.can_auto.then_some(&AUTO))
    }

    /// Opens an account, or nothing, and forgets what was typed.
    fn show(&mut self, list: Option<List>, now: Instant) {
        self.open.show(list, now);
        self.forget(now);
        if let Some(List::Account(id)) = list
            && let Some(account) = self.all.iter().find(|account| account.id == id)
        {
            self.full.clone_from(&account.full);
            self.user.clone_from(&account.user);
        }
        if list.is_some() {
            self.new = New::default();
            self.is_own_user = false;
        }
    }

    fn forget(&mut self, now: Instant) {
        self.panel.show(None, now);
        self.password.clear();
        self.again.clear();
        self.is_visible = false;
        self.keeps_files = true;
    }

    fn opened(&self) -> Option<&Account> {
        let Some(List::Account(id)) = self.open.current() else {
            return None;
        };
        self.all.iter().find(|account| account.id == *id)
    }

    fn tell(&mut self, note: String, now: Instant) -> Task<Message> {
        self.note = note;
        self.notes += 1;
        self.pill.go(1.0, now);
        let notes = self.notes;
        Task::perform(tokio::time::sleep(PILL), move |()| Message::Late(notes))
    }

    /// Asks the system for a change, and says what came of it
    fn ask(
        &mut self,
        asked: impl Future<Output = Asked> + Send + 'static,
        done: impl Into<String>,
        failed_log: &'static str,
        failed_ui: String,
    ) -> Task<Message> {
        self.is_busy = true;
        self.changes += 1;
        let done = done.into();
        let answer = async move {
            asked.await.map(|()| done).map_err(|why| {
                eprintln!("{failed_log}: {why}");
                if accounts::was_refused(&why) {
                    crate::fl!("settings-users-err-admin")
                } else {
                    failed_ui
                }
            })
        };
        Task::perform(answer, Message::Done)
    }

    fn is_only_admin(&self, account: &Account) -> bool {
        account.is_admin && self.all.iter().filter(|other| other.is_admin).count() == 1
    }

    /// Why this can't be the username of an account, or of a new one
    fn wrong_user(&self, name: &str, id: Option<u64>) -> Option<String> {
        let mut others = self.all.iter().filter(|other| Some(other.id) != id);
        if name.is_empty() {
            None
        } else if !accounts::is_username(name) {
            Some(crate::fl!("settings-users-err-invalid-user"))
        } else if others.any(|other| other.user == name) {
            Some(crate::fl!("settings-users-err-taken"))
        } else {
            None
        }
    }

    fn has_password(&self) -> bool {
        !self.password.is_empty() && self.password == self.again
    }

    fn can_add(&self) -> bool {
        !self.is_busy
            && !self.new.full.trim().is_empty()
            && !self.new.user.is_empty()
            && self.wrong_user(&self.new.user, None).is_none()
            && self.has_password()
    }

    fn is_changed_full(&self, account: &Account) -> bool {
        self.full.trim() != account.full && !self.is_busy
    }

    fn is_changed_user(&self, account: &Account) -> bool {
        let wrong = self.wrong_user(&self.user, Some(account.id));
        !self.user.is_empty() && self.user != account.user && wrong.is_none() && !self.is_busy
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<Message> {
        match message {
            Message::Read(changes, all, auto) if changes == self.changes && !self.is_busy => {
                let is_gone = |id| !all.iter().any(|account| account.id == id);
                if matches!(self.open.current(), Some(List::Account(id)) if is_gone(*id)) {
                    self.show(None, now);
                }
                self.all = all;
                self.auto = auto;
            }
            Message::Read(..) => {}
            Message::Toggle(list) => {
                let opens = self.open.current() != Some(&list);
                self.show(opens.then_some(list), now);
                if opens && list == List::New {
                    return operation::focus(FULL);
                }
            }
            Message::Panel(panel) => {
                let opens = self.panel.current() != Some(&panel);
                self.forget(now);
                self.panel.show(opens.then_some(panel), now);
                if opens && panel == Panel::Password {
                    return operation::focus(SECRET);
                }
            }
            Message::Cancel if self.open.current() == Some(&List::New) => self.show(None, now),
            Message::Cancel => self.forget(now),

            Message::Full(words) => self.full = words,
            Message::User(words) => self.user = words,
            Message::Password(words) => self.password = words,
            Message::Again(words) => self.again = words,
            Message::Look => self.is_visible = !self.is_visible,
            Message::KeepFiles(keeps) => self.keeps_files = keeps,

            Message::NewFull(words) => {
                if !self.is_own_user {
                    self.new.user = accounts::username_for(&words);
                }
                self.new.full = words;
            }
            Message::NewUser(words) => {
                self.is_own_user = !words.is_empty();
                self.new.user = words;
            }
            Message::NewAdmin => self.new.is_admin = !self.new.is_admin,
            Message::Add if self.can_add() => {
                let mut colors = 0..COLORS.len();
                let is_free = |color: &usize| self.all.iter().all(|one| one.color() != *color);
                self.new.color = colors
                    .find(is_free)
                    .unwrap_or(self.all.len() % COLORS.len());
                self.new.full = self.new.full.trim().to_owned();
                self.new.password.clone_from(&self.password);
                let new = std::mem::take(&mut self.new);
                let done = crate::fl!("settings-users-added", name = new.full.as_str());
                self.show(None, now);
                return self.ask(
                    accounts::add(new),
                    done,
                    "The account wasn't added",
                    crate::fl!("settings-users-err-add"),
                );
            }
            Message::Add => {}

            Message::Done(done) => {
                self.is_busy = false;
                let (Ok(note) | Err(note)) = done;
                let read = self.read();
                if note.is_empty() {
                    return read;
                }
                return Task::batch([read, self.tell(note, now)]);
            }
            Message::Dismiss => self.pill.go(0.0, now),
            Message::Late(notes) if notes == self.notes => self.pill.go(0.0, now),
            Message::Late(_) => {}
            // The rest changes the account that is open
            message => {
                if let Some(account) = self.opened().cloned()
                    && !self.is_busy
                {
                    return self.change(message, account, now);
                }
            }
        }
        Task::none()
    }

    fn change(&mut self, message: Message, account: Account, now: Instant) -> Task<Message> {
        match message {
            Message::SaveFull if self.is_changed_full(&account) => {
                let name = self.full.trim().to_owned();
                self.full.clone_from(&name);
                let set = accounts::set_full_name(account, name);
                return self.ask(
                    set,
                    "",
                    "The name wasn't changed",
                    crate::fl!("settings-users-err-name"),
                );
            }
            Message::SaveUser if self.is_changed_user(&account) => {
                let name = self.user.clone();
                let logs_in = self.auto.as_ref() == Some(&account.user);
                let set = async move {
                    accounts::set_username(account, name.clone()).await?;
                    if logs_in {
                        auto(Some(name)).await?;
                    }
                    Ok(())
                };
                return self.ask(
                    set,
                    "",
                    "The username wasn't changed",
                    crate::fl!("settings-users-err-username"),
                );
            }
            Message::SavePassword if self.has_password() => {
                let password = std::mem::take(&mut self.password);
                self.forget(now);
                let done = crate::fl!("settings-users-password-changed", name = account.name());
                let set = accounts::set_password(account, password);
                return self.ask(
                    set,
                    done,
                    "The password wasn't changed",
                    crate::fl!("settings-users-err-password"),
                );
            }
            Message::Color(color) => {
                let set = accounts::set_color(account, color);
                return self.ask(
                    set,
                    "",
                    "The picture wasn't changed",
                    crate::fl!("settings-users-err-picture"),
                );
            }
            Message::ChooseFile => {
                let title = crate::fl!("settings-users-choose-image");
                let chosen = async move {
                    let chosen = files::open(&title, PICTURES).await;
                    chosen
                        .inspect_err(|why| eprintln!("The file window didn't open: {why}"))
                        .ok()
                        .flatten()
                };
                return Task::perform(chosen, Message::File);
            }
            Message::File(Some(file)) => {
                self.panel.show(None, now);
                let set = accounts::set_picture(account, file);
                return self.ask(
                    set,
                    "",
                    "That picture can't be used",
                    crate::fl!("settings-users-err-picture-file"),
                );
            }
            Message::Admin => {
                let is_admin = !account.is_admin;
                let mut all = self.all.iter_mut();
                if let Some(shown) = all.find(|shown| shown.id == account.id) {
                    shown.is_admin = is_admin;
                }
                let set = accounts::set_admin(account, is_admin);
                return self.ask(
                    set,
                    "",
                    "The account wasn't changed",
                    crate::fl!("settings-users-err-change"),
                );
            }
            Message::Auto if self.auto.as_ref() != Some(&account.user) => {
                return self.update(Message::Panel(Panel::Auto), now);
            }
            Message::Auto => {
                self.forget(now);
                self.auto = None;
                return self.ask(
                    auto(None),
                    "",
                    "Automatic login wasn't changed",
                    crate::fl!("settings-users-err-auto"),
                );
            }
            Message::AutoYes => {
                self.forget(now);
                self.auto = Some(account.user.clone());
                let set = auto(Some(account.user));
                return self.ask(
                    set,
                    "",
                    "Automatic login wasn't changed",
                    crate::fl!("settings-users-err-auto"),
                );
            }
            Message::Remove if !account.is_mine && !self.is_only_admin(&account) => {
                let keeps = self.keeps_files;
                let name = account.name();
                let done = if keeps {
                    crate::fl!("settings-users-removed-keep", name = name)
                } else {
                    crate::fl!("settings-users-removed-all", name = name)
                };
                let logs_in = self.auto.as_ref() == Some(&account.user);
                self.forget(now);
                let remove = async move {
                    if logs_in {
                        auto(None).await?;
                    }
                    accounts::remove(account, !keeps).await
                };
                return self.ask(
                    remove,
                    done,
                    "The account wasn't removed",
                    crate::fl!("settings-users-err-remove"),
                );
            }
            _ => {}
        }
        Task::none()
    }

    // What shows

    pub fn picture(&self, kit: Colors, width: f32, now: Instant) -> Element<'_, crate::Message> {
        let auto = self.all.iter().find(|one| self.logs_in(one));
        let caption = match auto {
            Some(account) => crate::fl!("settings-users-caption-auto", name = account.name()),
            None => crate::fl!("settings-users-caption-login"),
        };
        let people = self.all.iter().take(FACES);
        let people = people.map(|account| self.person(account, now));
        kit.login_screen(people, caption, width)
    }

    fn person<'a>(&self, account: &'a Account, now: Instant) -> Person<'a, crate::Message> {
        let list = List::Account(account.id);
        Person {
            account,
            open: self.open.at(&list, now),
            press: Message::Toggle(list).into(),
        }
    }

    fn logs_in(&self, account: &Account) -> bool {
        self.can_auto && self.auto.as_ref() == Some(&account.user)
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let mut rows = Vec::new();
        for account in &self.all {
            let person = self.person(account, now);
            let open = person.open;
            let value = if account.is_mine {
                crate::fl!("settings-users-you")
            } else {
                String::new()
            };
            let opens = self.open.current() == Some(&List::Account(account.id));
            rows.push(kit.person(person, value));
            if open > 0.0 {
                rows.push(kit.slide(self.view_account(kit, account, now), open, opens));
            }
        }
        let open = self.open.at(&List::New, now);
        let opens = self.open.current() == Some(&List::New);
        rows.push(kit.add_row(
            crate::fl!("settings-users-add"),
            Message::Toggle(List::New).into(),
        ));
        // It is there from the start, so that its field can be ready for typing
        if opens || open > 0.0 {
            rows.push(kit.slide(self.view_new(kit), open, opens));
        }
        kit.groups([Group {
            title: Some(crate::fl!("settings-users-title").into()),
            rows,
        }])
    }

    fn password(&self, submit: Option<Message>) -> Password<'_, crate::Message> {
        Password {
            words: &self.password,
            again: &self.again,
            is_visible: self.is_visible,
            change: |words| Message::Password(words).into(),
            change_again: |words| Message::Again(words).into(),
            look: Message::Look.into(),
            submit: submit.map(Into::into),
        }
    }

    fn view_account<'a>(
        &'a self,
        kit: Colors,
        account: &'a Account,
        now: Instant,
    ) -> Element<'a, crate::Message> {
        // One that closes keeps what it says, although another one opens
        let opens = self.open.current() == Some(&List::Account(account.id));
        let panel = |panel: Panel, content: &dyn Fn() -> Element<'a, crate::Message>| {
            let open = self.panel.at(&panel, now);
            let shows = self.panel.current() == Some(&panel);
            (opens && (shows || open > 0.0)).then(|| kit.slide(content(), open, shows))
        };
        let (full, user) = if opens {
            (&self.full, &self.user)
        } else {
            (&account.full, &account.user)
        };
        let press = |press: Panel| Message::Panel(press).into();

        let picture = panel(Panel::Picture, &|| {
            let dots = COLORS.into_iter().enumerate().map(|(index, color)| Dot {
                color: Some(color),
                on: account.color() == index
                    && account
                        .picture
                        .as_ref()
                        .is_none_or(|picture| picture.color.is_some()),
                press: Message::Color(index).into(),
                point: None,
            });
            let file = kit.quiet_row(
                crate::fl!("settings-users-choose-image"),
                Message::ChooseFile.into(),
            );
            column![kit.dots(dots), file].into()
        });
        let wrong = self.wrong_user(user, Some(account.id));
        let save = |changed: bool, message: Message| changed.then(|| message.into());
        let password = panel(Panel::Password, &|| {
            let save = self.has_password().then_some(Message::SavePassword);
            let answers = kit.answers(vec![
                kit.pill(
                    crate::fl!("settings-users-cancel"),
                    Pill::Plain,
                    Some(Message::Cancel.into()),
                ),
                kit.pill(
                    crate::fl!("settings-users-save"),
                    Pill::Main,
                    save.clone().map(Into::into),
                ),
            ]);
            let fields = kit.new_password(self.password(save), SECRET);
            kit.under_field(column![fields, answers].spacing(6))
        });
        let admin = if self.is_only_admin(account) {
            kit.told(
                crate::fl!("settings-users-admin"),
                crate::fl!("settings-users-admin-only"),
            )
        } else {
            kit.toggle(
                crate::fl!("settings-users-admin"),
                Some(crate::fl!("settings-users-admin-note").into()),
                account.is_admin,
                Message::Admin.into(),
            )
        };
        let auto = self.can_auto.then(|| {
            kit.toggle(
                crate::fl!("settings-users-auto-login"),
                Some(crate::fl!("settings-users-auto-login-note").into()),
                self.logs_in(account),
                Message::Auto.into(),
            )
        });
        let ask_auto = panel(Panel::Auto, &|| {
            let what = crate::fl!("settings-users-auto-login-body", name = account.name());
            let answers = kit.answers(vec![
                kit.pill(
                    crate::fl!("settings-users-cancel"),
                    Pill::Plain,
                    Some(Message::Cancel.into()),
                ),
                kit.pill(
                    crate::fl!("settings-users-auto-login"),
                    Pill::Main,
                    Some(Message::AutoYes.into()),
                ),
            ]);
            let question = kit.question(crate::fl!("settings-users-auto-login-title"));
            kit.under(column![question, kit.explain(what), answers].spacing(6))
        });
        let end = if account.is_mine {
            (self.all.len() > 1)
                .then(|| kit.end_note(crate::fl!("settings-users-cant-remove-self")))
        } else {
            let can_go = !self.is_only_admin(account);
            can_go
                .then(|| kit.danger_row(crate::fl!("settings-users-remove"), press(Panel::Remove)))
        };
        let ask_remove = panel(Panel::Remove, &|| {
            kit.remove_person(Removal {
                name: account.name(),
                keeps_files: self.keeps_files,
                keep_files: |keeps| Message::KeepFiles(keeps).into(),
                cancel: Message::Cancel.into(),
                remove: Message::Remove.into(),
            })
        });

        column![kit.picture_row(account, press(Panel::Picture))]
            .push(picture)
            .push(kit.entry_row(Entry {
                name: crate::fl!("settings-users-full-name").into(),
                words: full,
                change: Some(|words| Message::Full(words).into()),
                save: save(opens && self.is_changed_full(account), Message::SaveFull),
                note: None,
                is_wrong: false,
            }))
            .push(kit.entry_row(Entry {
                name: crate::fl!("settings-users-username").into(),
                words: user,
                change: (!account.is_mine).then_some(|words| Message::User(words).into()),
                save: save(opens && self.is_changed_user(account), Message::SaveUser),
                note: if account.is_mine {
                    Some(crate::fl!("settings-users-username-other").into())
                } else {
                    wrong.map(Into::into)
                },
                is_wrong: !account.is_mine,
            }))
            .push(kit.button_row(
                crate::fl!("settings-users-password"),
                crate::fl!("settings-users-change-password"),
                press(Panel::Password),
            ))
            .push(password)
            .push(admin)
            .push(auto)
            .push(ask_auto)
            .push(end)
            .push(ask_remove)
            .into()
    }

    fn view_new(&self, kit: Colors) -> Element<'_, crate::Message> {
        let add = self.can_add().then_some(Message::Add);
        let full = kit
            .field(crate::fl!("settings-users-full-name"), &self.new.full)
            .on_change(|words| Message::NewFull(words).into())
            .id(FULL);
        let user = kit
            .field(crate::fl!("settings-users-username"), &self.new.user)
            .on_change(|words| Message::NewUser(words).into());
        let wrong = self.wrong_user(&self.new.user, None);
        let suggested = !self.new.user.is_empty() && !self.is_own_user;
        let note = match wrong {
            Some(wrong) => Some(kit.wrong(wrong)),
            None => suggested.then(|| kit.explain(crate::fl!("settings-users-suggested"))),
        };
        let answers = kit.answers(vec![
            kit.pill(
                crate::fl!("settings-users-cancel"),
                Pill::Plain,
                Some(Message::Cancel.into()),
            ),
            kit.pill(
                crate::fl!("settings-users-add"),
                Pill::Main,
                add.clone().map(Into::into),
            ),
        ]);
        let password = kit.new_password(self.password(add), SECRET);
        let fields = column![full, user].push(note).push(password).spacing(6);
        let admin = kit.toggle(
            crate::fl!("settings-users-admin"),
            Some(crate::fl!("settings-users-admin-note").into()),
            self.new.is_admin,
            Message::NewAdmin.into(),
        );
        column![kit.under(fields), admin, kit.under(answers)].into()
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

/// Lets this account in without a password at start-up, or none
async fn auto(user: Option<String>) -> Asked {
    auto_login::choose(user.as_deref())
        .await
        .map_err(Into::into)
}
