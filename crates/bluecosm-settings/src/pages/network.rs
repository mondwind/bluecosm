//! The Network page: connections over cable and VPN, and what you can do with each. As on the
//! Wi-Fi page, all of that slides open under its row, one thing at a time.

use std::{borrow::Cow, path::PathBuf, time::Instant};

use bluecosm_core::attempt::{Attempts, News, follow};
use bluecosm_core::desktop::files;
use bluecosm_core::hardware::network::{self, Adapter, Connections, Login, Profile, Vpn};
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::{Motion, Shown};
use bluecosm_ui::widgets::page::{Address, ConnectionRow, Group, Pill, RowState, Status};
use iced::{
    Element, Task, clipboard,
    widget::{column, operation::focus, space},
};
use zbus::Connection;

/// `NetworkManager`'s own editor, which COSMIC uses too
const EDITOR: &str = "nm-connection-editor";
const VPN_EXTS: &[&str] = &["*.ovpn", "*.conf"];
/// The names of the fields
const USER: &str = "vpn-user";
const PASSWORD: &str = "vpn-password";
const DEVICE: &str = "vpn-device";
/// How long “Copied” shows
const COPIED: std::time::Duration = std::time::Duration::from_millis(1600);

/// A row of the page. A profile can be there for each adapter.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// None for a VPN
    adapter: Option<String>,
    id: String,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The pointer is on a row, or left it
    Point(Row, bool),
    /// The same for the word “Connected”
    PointAtStatus(bool),
    Toggle(Panel),
    Open(Panel),
    Close,
    Connect(Row),
    /// How an attempt to connect goes
    News(u64, News),
    Disconnect(Row),
    Disconnected(Row),
    Remove(Row),
    User(String),
    Password(String),
    /// Shows the password, or hides it
    Look,
    /// From the first field to the second
    Next,
    LogIn(Row),
    Copy(Row, String),
    /// “Copied” has shown for long enough
    CopyShown(u64),
    AddProfile,
    /// Opens `NetworkManager`'s own editor
    Edit(String),
    AddVpn,
    Chosen(Result<Option<PathBuf>, String>),
    Device(String),
    Import,
    Imported(Result<String, network::ImportError>, bool),
}

/// What is open under a row
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    Options(Row),
    Remove(Row),
    LogIn(Row),
    /// Under “Add VPN”: a name for the device of a `WireGuard` VPN, or what went wrong
    Device,
    Trouble,
}

struct Copied {
    row: Row,
    number: u64,
    shown: Motion,
}

pub struct State {
    connections: Option<Connections>,
    formats: Formats,
    open: Shown<Panel>,
    pointed: Shown<Row>,
    status_pointed: Shown<()>,
    attempts: Attempts<Row>,
    /// What is being disconnected, and whether that is over
    ending: Vec<(Row, bool)>,
    login: Login,
    /// Whether the last login was wrong
    refused: bool,
    visible: bool,
    copied: Option<Copied>,
    /// Counts copies, so that the end of an old one doesn't end a new one
    copies: u64,
    /// The file of a new VPN, and the name for its device
    file: Option<PathBuf>,
    device: String,
    /// While the window that asks for a file is open, or the file is read
    adding: bool,
    trouble: String,
    /// The ID of a new VPN, to connect to as soon as it is found
    wanted: Option<String>,
    /// The field to put the cursor in, once it is there
    focus: Option<&'static str>,
}

fn wired(adapter: &Adapter, profile: &Profile) -> Row {
    Row {
        adapter: Some(adapter.name.clone()),
        id: profile.id.clone(),
    }
}

fn row_of(vpn: &Vpn) -> Row {
    Row {
        adapter: None,
        id: vpn.id.clone(),
    }
}

/// What a row is about
enum Thing<'a> {
    Wired(&'a Adapter, &'a Profile),
    Vpn(&'a Vpn),
}

fn find<'a>(connections: &'a Connections, row: &Row) -> Option<Thing<'a>> {
    let Some(adapter) = &row.adapter else {
        let mut vpns = connections.vpns.iter();
        return vpns.find(|vpn| vpn.id == row.id).map(Thing::Vpn);
    };
    let mut adapters = connections.adapters.iter();
    let adapter = adapters.find(|known| known.name == *adapter)?;
    let mut profiles = adapter.profiles.iter();
    let profile = profiles.find(|profile| profile.id == row.id)?;
    Some(Thing::Wired(adapter, profile))
}

impl Thing<'_> {
    fn is_connected(&self) -> bool {
        match self {
            Self::Wired(_, profile) => profile.is_connected(),
            Self::Vpn(vpn) => vpn.is_connected(),
        }
    }
}

/// What a row shows, and what its list offers
struct Look<'a> {
    row: Row,
    name: &'a str,
    icon: Icon,
    address: Option<&'a str>,
    connected: bool,
    /// None if there is a cable
    unplugged: Option<String>,
    removable: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            connections: None,
            formats: Formats::of_env(),
            open: Shown::new(260),
            pointed: Shown::new(150),
            status_pointed: Shown::new(180),
            attempts: Attempts::new(true),
            ending: Vec::new(),
            login: Login::default(),
            refused: false,
            visible: false,
            copied: None,
            copies: 0,
            file: None,
            device: String::new(),
            adding: false,
            trouble: String::new(),
            wanted: None,
            focus: None,
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        let mut copied = self.copied.iter();
        self.open.is_moving(now)
            || self.pointed.is_moving(now)
            || self.status_pointed.is_moving(now)
            || self.attempts.is_moving(now)
            || copied.any(|copied| copied.shown.is_moving(now))
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    /// For when the page is left
    pub fn leave(&mut self, now: Instant) {
        self.reset(now);
        self.attempts.drop_failures();
    }

    /// Closes everything.
    pub fn reset(&mut self, now: Instant) {
        self.open.show(None, now);
        self.pointed.show(None, now);
        self.status_pointed.show(None, now);
        self.login = Login::default();
    }

    /// Puts the cursor in a field that has just opened.
    pub fn focus_new_field(&mut self) -> Task<crate::Message> {
        self.focus.take().map_or_else(Task::none, focus)
    }

    /// The names of all connections on the page
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let all = self.connections.iter();
        all.flat_map(|all| {
            let adapters = all.adapters.iter();
            let wired = adapters.flat_map(|adapter| &adapter.profiles);
            let wired = wired.map(|profile| profile.name.as_str());
            wired.chain(all.vpns.iter().map(|vpn| vpn.name.as_str()))
        })
    }

    /// Takes over what the system says now. None if the page isn't open.
    pub fn refresh(&mut self, new: Option<Connections>, now: Instant) -> Task<crate::Message> {
        let Some(new) = new else {
            return Task::none();
        };
        self.ending.retain(|(_, over)| !over);
        let connected = |row: &Row| find(&new, row).is_some_and(|thing| thing.is_connected());
        self.attempts.settle(connected, now);
        let found = |id: &mut String| new.vpns.iter().any(|vpn| vpn.id == *id);
        let wanted = self.wanted.take_if(found);
        self.connections = Some(new);
        let Some(id) = wanted else {
            return Task::none();
        };
        let row = Row { adapter: None, id };
        self.connect(row, None, now)
    }

    fn find(&self, row: &Row) -> Option<Thing<'_>> {
        find(self.connections.as_ref()?, row)
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<crate::Message> {
        match message {
            Message::Point(row, true) => self.pointed.show(Some(row), now),
            // Another row may have the pointer already
            Message::Point(row, false) if self.pointed.current() == Some(&row) => {
                self.pointed.show(None, now);
            }
            Message::PointAtStatus(on) => self.status_pointed.show(on.then_some(()), now),
            Message::Toggle(panel) => {
                let close = match (self.open.current(), &panel) {
                    // The arrow also closes what else is open there
                    (Some(Panel::Remove(open) | Panel::LogIn(open)), Panel::Options(row)) => {
                        open == row
                    }
                    (open, panel) => open == Some(panel),
                };
                self.open.show((!close).then_some(panel), now);
            }
            Message::Open(panel) => self.open.show(Some(panel), now),
            Message::Close => self.open.show(None, now),
            Message::Connect(row) => {
                if let Some(Thing::Vpn(vpn)) = self.find(&row)
                    && vpn.asks
                {
                    self.ask(row, false, now);
                    return Task::none();
                }
                return self.connect(row, None, now);
            }
            Message::LogIn(row) => {
                if !self.login.password.is_empty() {
                    let login = std::mem::take(&mut self.login);
                    return self.connect(row, Some(login), now);
                }
            }
            Message::News(attempt, news) => {
                let Some((row, failure)) = self.attempts.hear(attempt, news, now) else {
                    return Task::none();
                };
                if failure.is_some_and(|failure| failure.password) && row.adapter.is_none() {
                    self.attempts.hand_over(&row);
                    self.ask(row, true, now);
                }
                return Task::done(crate::Message::Changed);
            }
            Message::Disconnect(row) => {
                self.open.show(None, now);
                self.status_pointed.show(None, now);
                return self.disconnect(row);
            }
            Message::Disconnected(row) => {
                for (ending, over) in &mut self.ending {
                    *over |= *ending == row;
                }
                return Task::done(crate::Message::Changed);
            }
            Message::Remove(row) => {
                self.open.show(None, now);
                self.attempts.drop(&row);
                return self.remove(&row);
            }
            Message::User(user) => self.login.user = user,
            Message::Password(password) => self.login.password = password,
            Message::Look => self.visible = !self.visible,
            Message::Next => return focus(PASSWORD),
            Message::Copy(row, address) => {
                self.copies += 1;
                let number = self.copies;
                let mut shown = Motion::new(0.0, 220);
                shown.restart(0.0, 1.0, now);
                self.copied = Some(Copied { row, number, shown });
                let wait = tokio::time::sleep(COPIED);
                let end = Task::perform(wait, move |()| Message::CopyShown(number).into());
                return Task::batch([clipboard::write(address), end]);
            }
            Message::CopyShown(number) => {
                self.copied.take_if(|copied| copied.number == number);
            }
            Message::AddProfile => {
                let new = ["--type=802-3-ethernet", "-c"].map(str::to_owned);
                return crate::run(EDITOR, new.to_vec());
            }
            Message::Edit(id) => {
                self.open.show(None, now);
                return crate::run(EDITOR, vec![format!("--edit={id}")]);
            }
            Message::AddVpn
            | Message::Chosen(_)
            | Message::Device(_)
            | Message::Import
            | Message::Imported(..) => return self.add(message, now),
            Message::Point(..) => {}
        }
        Task::none()
    }

    /// The way from a file to a new VPN
    fn add(&mut self, message: Message, now: Instant) -> Task<crate::Message> {
        match message {
            Message::AddVpn if !self.adding => {
                self.open.show(None, now);
                self.adding = true;
                let title = crate::fl!("settings-network-select-vpn-file");
                let kind = crate::fl!("settings-network-vpn-file-kind");
                return Task::perform(
                    async move { files::open(&title, (&kind, VPN_EXTS)).await },
                    |file| Message::Chosen(file.map_err(|why| why.to_string())).into(),
                );
            }
            Message::Chosen(Ok(Some(file))) => {
                if !network::is_wireguard(&file) {
                    return import(file, None);
                }
                self.adding = false;
                let name = file.file_stem().unwrap_or_default().to_string_lossy();
                self.device = network::device_name(&name).to_lowercase();
                self.file = Some(file);
                self.focus = Some(DEVICE);
                self.open.show(Some(Panel::Device), now);
            }
            Message::Chosen(Ok(None)) => self.adding = false,
            Message::Chosen(Err(why)) => {
                self.complain(
                    crate::fl!("settings-network-file-dialog-error", why = why.as_str()),
                    now,
                );
            }
            Message::Device(name) => self.device = network::device_name(&name),
            Message::Import => {
                if !self.device.is_empty()
                    && let Some(file) = self.file.take()
                {
                    self.adding = true;
                    self.open.show(None, now);
                    return import(file, Some(self.device.clone()));
                }
            }
            Message::Imported(Ok(id), connect) => {
                self.adding = false;
                self.wanted = connect.then_some(id);
                return Task::done(crate::Message::Changed);
            }
            Message::Imported(Err(why), _) => {
                let detail = match why {
                    network::ImportError::ReadFile(detail) => {
                        crate::fl!("settings-network-vpn-err-read", detail = detail.as_str())
                    }
                    network::ImportError::StartNmcli(detail) => {
                        crate::fl!("settings-network-vpn-err-start", detail = detail.as_str())
                    }
                    network::ImportError::MissingId => {
                        crate::fl!("settings-network-vpn-err-missing-id")
                    }
                    network::ImportError::Nmcli(detail) => detail,
                };
                self.complain(
                    crate::fl!("settings-network-vpn-add-error", why = detail.as_str()),
                    now,
                );
            }
            _ => {}
        }
        Task::none()
    }

    fn complain(&mut self, trouble: String, now: Instant) {
        self.adding = false;
        self.trouble = trouble;
        self.open.show(Some(Panel::Trouble), now);
    }

    fn ask(&mut self, row: Row, refused: bool, now: Instant) {
        let user = match self.find(&row) {
            Some(Thing::Vpn(vpn)) => vpn.user.clone(),
            _ => String::new(),
        };
        self.focus = Some(if user.is_empty() { USER } else { PASSWORD });
        self.login = Login {
            user,
            password: String::new(),
        };
        self.refused = refused;
        self.visible = false;
        self.open.show(Some(Panel::LogIn(row)), now);
    }

    fn connect(&mut self, row: Row, login: Option<Login>, now: Instant) -> Task<crate::Message> {
        if self.busy(&row).is_some() {
            return Task::none();
        }
        self.open.show(None, now);
        // An adapter gives up on another profile for this one
        if row.adapter.is_some() {
            self.attempts.replace(|other| other.adapter == row.adapter);
        }
        let Some(connections) = &self.connections else {
            return Task::none();
        };
        match find(connections, &row) {
            Some(Thing::Wired(adapter, profile)) => {
                let (adapter, profile) = (adapter.clone(), profile.clone());
                let attempt = self.attempts.start(row, now);
                let news = follow(|steps| async move {
                    let bus = Connection::system().await?;
                    network::connect_wired(&bus, &adapter, &profile, &steps).await
                });
                Task::run(news, move |news| Message::News(attempt, news).into())
            }
            Some(Thing::Vpn(vpn)) => {
                let vpn = vpn.clone();
                let attempt = self.attempts.start(row, now);
                let news =
                    follow(|steps| async move { network::connect_vpn(&vpn, login, &steps).await });
                Task::run(news, move |news| Message::News(attempt, news).into())
            }
            None => Task::none(),
        }
    }

    fn disconnect(&mut self, row: Row) -> Task<crate::Message> {
        let done = {
            let row = row.clone();
            move |done| {
                report(done);
                Message::Disconnected(row).into()
            }
        };
        let work = match self.find(&row) {
            Some(Thing::Wired(_, profile)) => {
                let profile = profile.clone();
                Task::perform(
                    async move {
                        network::disconnect_wired(&Connection::system().await?, &profile).await
                    },
                    done,
                )
            }
            Some(Thing::Vpn(vpn)) => {
                let vpn = vpn.clone();
                Task::perform(
                    async move { network::disconnect_vpn(&Connection::system().await?, &vpn).await },
                    done,
                )
            }
            None => return Task::none(),
        };
        self.ending.push((row, false));
        work
    }

    fn remove(&self, row: &Row) -> Task<crate::Message> {
        let done = |done| {
            report(done);
            crate::Message::Changed
        };
        match self.find(row) {
            Some(Thing::Wired(_, profile)) => {
                let profile = profile.clone();
                Task::perform(
                    async move { network::remove_wired(&Connection::system().await?, &profile).await },
                    done,
                )
            }
            Some(Thing::Vpn(vpn)) => {
                let vpn = vpn.clone();
                Task::perform(
                    async move { network::remove_vpn(&Connection::system().await?, &vpn).await },
                    done,
                )
            }
            None => Task::none(),
        }
    }

    /// What a row is busy with, if it is
    fn busy(&self, row: &Row) -> Option<Cow<'static, str>> {
        let ending = self.ending.iter().any(|(ending, _)| ending == row);
        if ending {
            Some(crate::fl!("settings-network-disconnecting").into())
        } else {
            self.attempts.words(row).map(Cow::Borrowed)
        }
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let Some(connections) = &self.connections else {
            // It takes a moment to read
            return space().into();
        };
        let adapters = &connections.adapters;
        let mut groups: Vec<_> = adapters
            .iter()
            .enumerate()
            .map(|(index, adapter)| {
                let title = if adapters.len() > 1 {
                    let number = self.formats.number((index + 1) as i64, 0);
                    crate::fl!("settings-network-wired-adapter-n", number = number.as_str())
                } else {
                    crate::fl!("settings-network-wired-connections")
                };
                Group {
                    title: Some(title.into()),
                    rows: self.profiles(kit, adapter, now),
                }
            })
            .collect();
        if groups.is_empty() {
            groups.push(Group {
                title: Some(crate::fl!("settings-network-wired-connections").into()),
                rows: vec![kit.centered(None, crate::fl!("settings-network-no-wired-adapter"))],
            });
        }
        if let Some(last) = groups.last_mut() {
            let add = kit.elsewhere(
                crate::fl!("settings-network-add-profile"),
                Message::AddProfile.into(),
            );
            last.rows.push(add);
        }
        let mut vpns: Vec<_> = connections
            .vpns
            .iter()
            .flat_map(|vpn| {
                let connected = vpn.is_connected();
                let look = Look {
                    row: row_of(vpn),
                    name: &vpn.name,
                    icon: if connected {
                        Icon::ShieldOn
                    } else {
                        Icon::Shield
                    },
                    address: None,
                    connected,
                    unplugged: None,
                    removable: true,
                };
                self.row(kit, look, now)
            })
            .collect();
        if vpns.is_empty() {
            vpns.push(kit.centered(None, crate::fl!("settings-network-no-vpn")));
        }
        vpns.push(kit.elsewhere(
            crate::fl!("settings-network-add-vpn"),
            Message::AddVpn.into(),
        ));
        vpns.push(self.slot(kit, &Panel::Device, now, || self.device(kit)));
        vpns.push(self.slot(kit, &Panel::Trouble, now, || self.trouble(kit)));
        groups.push(Group {
            title: Some(crate::fl!("settings-network-vpn-connections").into()),
            rows: vpns,
        });
        kit.groups(groups)
    }

    fn profiles<'a>(
        &'a self,
        kit: Colors,
        adapter: &'a Adapter,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let unplugged = (!adapter.plugged).then(|| crate::fl!("settings-network-cable-unplugged"));
        if adapter.profiles.is_empty() {
            let words = unplugged.unwrap_or_else(|| crate::fl!("settings-network-no-profiles"));
            return vec![kit.centered(None, words)];
        }
        let profiles = adapter.profiles.iter();
        profiles
            .flat_map(|profile| {
                let look = Look {
                    row: wired(adapter, profile),
                    name: &profile.name,
                    icon: if adapter.plugged {
                        Icon::Ethernet
                    } else {
                        Icon::Unplugged
                    },
                    address: profile.address.as_deref(),
                    connected: profile.is_connected(),
                    unplugged: unplugged.clone(),
                    removable: adapter.profiles.len() > 1,
                };
                self.row(kit, look, now)
            })
            .collect()
    }

    /// Something that is open, or its place. Each keeps its place, or a field would lose the
    /// cursor once another has closed.
    fn slot<'a>(
        &self,
        kit: Colors,
        panel: &Panel,
        now: Instant,
        content: impl FnOnce() -> Element<'a, crate::Message>,
    ) -> Element<'a, crate::Message> {
        let progress = self.open.at(panel, now);
        if progress > 0.0 {
            kit.slide(content(), progress, self.open.current() == Some(panel))
        } else {
            space().into()
        }
    }

    /// A connection, and what is open under it
    fn row<'a>(
        &'a self,
        kit: Colors,
        look: Look<'a>,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let row = &look.row;
        let panels = [Panel::Options, Panel::Remove, Panel::LogIn].map(|panel| panel(row.clone()));
        let [options, remove, log_in] = &panels;
        let toggle: crate::Message = Message::Toggle(options.clone()).into();
        let connect: crate::Message = Message::Connect(row.clone()).into();
        let busy = self.busy(row);
        let failure = self.attempts.failure(row);
        let asking = self.open.current() == Some(log_in);
        let status = if let Some(words) = busy
            .clone()
            .or_else(|| look.unplugged.clone().map(Into::into))
        {
            Status::Busy(words)
        } else if look.connected {
            // Only the row under the pointer changes its word
            let here = self.pointed.current() == Some(row);
            Status::Connected {
                pointed: if here {
                    self.status_pointed.at(&(), now)
                } else {
                    0.0
                },
                point: Message::PointAtStatus(true).into(),
                leave: Message::PointAtStatus(false).into(),
                disconnect: Message::Disconnect(row.clone()).into(),
            }
        } else if failure.is_some() {
            Status::Failed {
                retry: connect.clone(),
                shake: self.attempts.shake(row, now),
            }
        } else if asking {
            Status::Busy("".into())
        } else {
            Status::Joinable(connect.clone())
        };
        let press = match (&busy, &look.unplugged) {
            (None, None) if look.connected => Some(toggle.clone()),
            (None, None) if !asking => Some(connect),
            _ => None,
        };
        let address = look.address.filter(|_| busy.is_none()).map(|address| {
            let copied = self.copied.as_ref().filter(|copied| copied.row == *row);
            Address {
                words: address,
                copied: copied.map(|copied| copied.shown.at(now)),
                copy: Message::Copy(row.clone(), address.to_owned()).into(),
            }
        });
        let shown = self.open.at(options, now).max(self.open.at(remove, now));
        let line = kit.connection(ConnectionRow {
            name: look.name,
            icon: look.icon,
            address,
            state: RowState {
                status,
                pointed: self.pointed.at(row, now),
                press,
                point: Message::Point(row.clone(), true).into(),
                leave: Message::Point(row.clone(), false).into(),
                line: self.attempts.line(row, now),
            },
            options: (toggle, shown),
        });
        vec![
            line,
            self.slot(kit, options, now, || options_of(kit, &look, failure)),
            self.slot(kit, remove, now, || remove_from(kit, row)),
            self.slot(kit, log_in, now, || self.log_in(kit, row)),
        ]
    }

    fn log_in<'a>(&'a self, kit: Colors, row: &Row) -> Element<'a, crate::Message> {
        let submit: crate::Message = Message::LogIn(row.clone()).into();
        let title = if self.refused {
            crate::fl!("settings-network-vpn-failed")
        } else {
            crate::fl!("settings-network-auth-required")
        };
        let refused = self
            .refused
            .then(|| kit.complaint(crate::fl!("settings-network-auth-rejected")));
        let user_hint = crate::fl!("settings-network-username");
        let user = kit
            .field(&user_hint, &self.login.user)
            .on_change(|user| Message::User(user).into())
            .on_submit(Message::Next.into())
            .id(USER);
        let password_hint = crate::fl!("settings-network-password");
        let password = kit
            .field(&password_hint, &self.login.password)
            .on_change(|password| Message::Password(password).into())
            .on_submit(submit.clone())
            .id(PASSWORD)
            .secret(self.visible, Message::Look.into());
        let connect = (!self.login.password.is_empty()).then_some(submit);
        let content = column![kit.question(title)]
            .push(refused)
            .push(kit.explain(crate::fl!("settings-network-auth-explain")))
            .push(Element::from(user))
            .push(password)
            .push(kit.answers(vec![
                kit.pill(
                    crate::fl!("settings-cancel"),
                    Pill::Plain,
                    Some(Message::Close.into()),
                ),
                kit.pill(crate::fl!("settings-connect"), Pill::Main, connect),
            ]));
        kit.under(content.spacing(8))
    }

    fn device(&self, kit: Colors) -> Element<'_, crate::Message> {
        let import: crate::Message = Message::Import.into();
        let name = kit
            .field("", &self.device)
            .on_change(|name| Message::Device(name).into())
            .on_submit(import.clone())
            .id(DEVICE);
        let content = column![
            kit.question(crate::fl!("settings-network-add-wireguard")),
            kit.explain(crate::fl!("settings-network-wireguard-explain")),
            Element::from(name),
            kit.answers(vec![
                kit.pill(
                    crate::fl!("settings-cancel"),
                    Pill::Plain,
                    Some(Message::Close.into()),
                ),
                kit.pill(
                    crate::fl!("settings-connect"),
                    Pill::Main,
                    (!self.device.is_empty()).then_some(import),
                ),
            ])
        ];
        kit.under(content.spacing(8))
    }

    fn trouble(&self, kit: Colors) -> Element<'_, crate::Message> {
        let content = column![
            kit.question(crate::fl!("settings-network-vpn-error")),
            kit.explain(&self.trouble),
            kit.answers(vec![kit.pill(
                crate::fl!("settings-ok"),
                Pill::Main,
                Some(Message::Close.into()),
            )])
        ];
        kit.under(content.spacing(8))
    }
}

/// Adds the VPN in a file. One with a new device is also connected.
fn import(file: PathBuf, device: Option<String>) -> Task<crate::Message> {
    let connect = device.is_some();
    let work = async move { network::import(&file, device.as_deref()).await };
    Task::perform(work, move |added| Message::Imported(added, connect).into())
}

fn options_of<'a>(
    kit: Colors,
    look: &Look<'_>,
    failure: Option<&'a str>,
) -> Element<'a, crate::Message> {
    let row = &look.row;
    let disconnect = Message::Disconnect(row.clone()).into();
    let edit = Message::Edit(row.id.clone()).into();
    let remove = Message::Open(Panel::Remove(row.clone())).into();
    let options = [
        (
            look.connected,
            (crate::fl!("settings-disconnect"), false, disconnect),
        ),
        (true, (crate::fl!("settings-settings"), true, edit)),
        (
            look.removable,
            (crate::fl!("settings-network-remove-profile"), false, remove),
        ),
    ];
    let fitting = options.into_iter().filter(|(fits, _)| *fits);
    kit.actions(failure.map(Into::into), fitting.map(|(_, option)| option))
}

fn remove_from<'a>(kit: Colors, row: &Row) -> Element<'a, crate::Message> {
    let words = if row.adapter.is_some() {
        crate::fl!("settings-network-remove-wired-note")
    } else {
        crate::fl!("settings-network-remove-vpn-note")
    };
    // Back to the list that this came from
    let cancel = Message::Open(Panel::Options(row.clone())).into();
    let answers = kit.answers(vec![
        kit.pill(crate::fl!("settings-cancel"), Pill::Plain, Some(cancel)),
        kit.pill(
            crate::fl!("settings-remove"),
            Pill::Danger,
            Some(Message::Remove(row.clone()).into()),
        ),
    ]);
    let content = column![
        kit.question(crate::fl!("settings-network-remove-profile-question")),
        kit.explain(words),
        answers
    ];
    kit.under(content.spacing(6))
}

fn report(done: zbus::Result<()>) {
    if let Err(why) = done {
        eprintln!("Changing a connection failed: {why}");
    }
}
