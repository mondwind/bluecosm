//! The Wi-Fi page: networks you know, networks in range, and what you can do with each. All of
//! that slides open under its row, one thing at a time.

use std::time::Instant;

use bluecosm_core::attempt::{Attempts, News, follow};
use bluecosm_core::hardware::system::{Change, System};
use bluecosm_core::hardware::wifi::{self, Network, Secret, Security, Wifi};
use bluecosm_ui::kit::{Colors, Icon};
use bluecosm_ui::motion::Shown;
use bluecosm_ui::widgets::page::{Code, Group, NetworkRow, Pill, RowState, Status};
use iced::{
    Element, Task,
    widget::{column, operation::focus, row, space, svg},
};
use qrcode::{EcLevel, QrCode};
use zbus::Connection;

/// With this many networks there is a field to search them
const MANY: usize = 15;
/// `NetworkManager`'s own editor, which COSMIC uses too
const EDITOR: &str = "nm-connection-editor";
/// The names of the fields
const PASSWORD: &str = "password";
const IDENTITY: &str = "identity";

#[derive(Debug, Clone)]
pub enum Message {
    /// The pointer is on a network, or left it
    Point(String, bool),
    /// The same for the word “Connected”
    PointAtStatus(bool),
    Toggle(Panel),
    Open(Panel),
    Close,
    Adapter(String),
    Join(String),
    /// How an attempt to join goes
    News(u64, News),
    Leave,
    Forget(String),
    Identity(String),
    Password(String),
    /// Shows the password, or hides it
    Look,
    Submit(String),
    /// From the first field to the second
    Next,
    Secret(String, Option<Secret>),
    Search(String),
    Add,
    /// Opens `NetworkManager`'s own editor for a network
    Edit(String),
}

/// What is open under a row
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    Adapters,
    Options(String),
    Forget(String),
    Password(String),
    Code(String),
}

/// A network that someone shares
struct Shared {
    name: String,
    /// None until it has been read
    words: Option<Result<(String, svg::Handle), ()>>,
}

pub struct State {
    pub wifi: Option<Wifi>,
    adapter: Option<String>,
    open: Shown<Panel>,
    pointed: Shown<String>,
    status_pointed: Shown<()>,
    /// By the names of the networks
    attempts: Attempts<String>,
    /// The network that is being joined for the first time. NetworkManager saves it at once, but
    /// its row stays where it is until that worked.
    newcomer: Option<String>,
    secret: Secret,
    visible: bool,
    code: Option<Shared>,
    query: String,
    /// The field to put the cursor in, once it is there
    focus: Option<&'static str>,
    /// The network to ask a password for as soon as it is found
    wanted: Option<String>,
}

impl State {
    pub fn new(wanted: Option<String>) -> Self {
        Self {
            wifi: None,
            adapter: None,
            open: Shown::new(260),
            pointed: Shown::new(150),
            status_pointed: Shown::new(180),
            attempts: Attempts::new(true),
            newcomer: None,
            secret: Secret::default(),
            visible: false,
            code: None,
            query: String::new(),
            focus: None,
            wanted,
        }
    }

    pub fn adapter(&self) -> Option<String> {
        self.adapter.clone()
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.open.is_moving(now)
            || self.pointed.is_moving(now)
            || self.status_pointed.is_moving(now)
            || self.attempts.is_moving(now)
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
        self.secret = Secret::default();
        self.query.clear();
    }

    /// Takes over what the system says now.
    pub fn refresh(&mut self, new: Option<Wifi>, now: Instant) {
        let old = std::mem::replace(&mut self.wifi, new);
        let Some(wifi) = &mut self.wifi else {
            return;
        };
        if let Some(old) = old
            && old.adapter == wifi.adapter
        {
            // Rows shouldn't move away from under the pointer
            keep_order(&old.networks, &mut wifi.networks);
        }
        let connected = wifi.connected.as_ref();
        self.attempts.settle(|name| connected == Some(name), now);
        let found = |wanted: &mut String| wifi.networks.iter().any(|known| known.name == *wanted);
        if let Some(name) = self.wanted.take_if(found) {
            self.ask(name, now);
        }
    }

    /// Shows a change before it has happened, so the window answers at once.
    pub fn expect(&mut self, change: &Change, now: Instant) {
        if let (Change::Wifi(on), Some(wifi)) = (change, &mut self.wifi) {
            wifi.on = *on;
            self.open.show(None, now);
        }
    }

    /// The names of all networks on the page
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let networks = self.wifi.iter().filter(|wifi| wifi.on);
        networks.flat_map(|wifi| wifi.networks.iter().map(|network| network.name.as_str()))
    }

    fn network(&self, name: &str) -> Option<&Network> {
        let networks = self.wifi.iter().flat_map(|wifi| &wifi.networks);
        networks.into_iter().find(|network| network.name == name)
    }

    fn is_known(&self, network: &Network) -> bool {
        network.connected || (network.is_known() && self.newcomer.as_ref() != Some(&network.name))
    }

    fn ask(&mut self, name: String, now: Instant) {
        self.secret = Secret::default();
        self.visible = false;
        self.focus = Some(match self.network(&name).map(|network| network.security) {
            Some(Security::Enterprise) => IDENTITY,
            _ => PASSWORD,
        });
        self.open.show(Some(Panel::Password(name)), now);
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    /// Puts the cursor in a field that has just opened.
    pub fn focus_new_field(&mut self) -> Task<crate::Message> {
        self.focus.take().map_or_else(Task::none, focus)
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<crate::Message> {
        match message {
            Message::Point(name, true) => self.pointed.show(Some(name), now),
            // Another row may have the pointer already
            Message::Point(name, false) if self.pointed.current() == Some(&name) => {
                self.pointed.show(None, now);
            }
            Message::PointAtStatus(on) => self.status_pointed.show(on.then_some(()), now),
            Message::Toggle(panel) => {
                let close = match (self.open.current(), &panel) {
                    // The arrow also closes what came from its list
                    (Some(Panel::Forget(open)), Panel::Options(name)) => open == name,
                    (open, panel) => open == Some(panel),
                };
                if close {
                    self.open.show(None, now);
                    return Task::none();
                }
                let share = match &panel {
                    Panel::Code(name) => Some(name.clone()),
                    _ => None,
                };
                self.open.show(Some(panel), now);
                if let Some(name) = share {
                    return self.share(name);
                }
            }
            Message::Open(panel) => self.open.show(Some(panel), now),
            Message::Close => self.open.show(None, now),
            Message::Adapter(name) => {
                self.adapter = Some(name);
                self.open.show(None, now);
                return Task::done(crate::Message::Refresh);
            }
            Message::Join(name) => {
                let Some(network) = self.network(&name) else {
                    return Task::none();
                };
                if network.needs_password() {
                    self.ask(name, now);
                    return Task::none();
                }
                return self.join(name, None, now);
            }
            Message::Submit(name) => {
                if self.can_submit(&name) {
                    let secret = std::mem::take(&mut self.secret);
                    return self.join(name, Some(secret), now);
                }
            }
            Message::News(attempt, news) => {
                let Some((name, failure)) = self.attempts.hear(attempt, news, now) else {
                    return Task::none();
                };
                self.newcomer = None;
                let asks = |network: &Network| network.is_secured() && network.is_in_range();
                if failure.is_some_and(|failure| failure.password)
                    && self.network(&name).is_some_and(asks)
                {
                    self.attempts.hand_over(&name);
                    self.ask(name, now);
                }
                return Task::done(crate::Message::Changed);
            }
            Message::Leave => {
                self.open.show(None, now);
                self.status_pointed.show(None, now);
                return self.run(|bus, wifi| async move { wifi::leave(&bus, &wifi).await });
            }
            Message::Forget(name) => {
                self.open.show(None, now);
                let network = self.network(&name).cloned();
                return self.run(|bus, _| async move {
                    match network {
                        Some(network) => wifi::forget(&bus, &network).await,
                        None => Ok(()),
                    }
                });
            }
            Message::Identity(identity) => self.secret.identity = identity,
            Message::Password(password) => self.secret.password = password,
            Message::Look => self.visible = !self.visible,
            Message::Next => return focus(PASSWORD),
            Message::Secret(name, secret) => {
                let Some(network) = self.network(&name) else {
                    return Task::none();
                };
                let words = if network.is_secured() && secret.is_none() {
                    Err(())
                } else {
                    let picture = picture(&wifi::qr_words(network, secret.as_ref())).ok_or(());
                    let password = secret.map(|secret| secret.password).unwrap_or_default();
                    picture.map(|picture| (password, picture))
                };
                if let Some(code) = self.code.as_mut().filter(|code| code.name == name) {
                    code.words = Some(words);
                }
            }
            Message::Search(query) => self.query = query,
            Message::Add => {
                let new = ["--type=802-11-wireless", "-c"].map(str::to_owned);
                return crate::run(EDITOR, new.to_vec());
            }
            Message::Edit(id) => {
                self.open.show(None, now);
                return crate::run(EDITOR, vec![format!("--edit={id}")]);
            }
            Message::Point(..) => {}
        }
        Task::none()
    }

    fn share(&mut self, name: String) -> Task<crate::Message> {
        self.code = Some(Shared {
            name: name.clone(),
            words: None,
        });
        let network = self.network(&name).cloned();
        Task::perform(
            async move { wifi::secret(&Connection::system().await.ok()?, &network?).await },
            move |secret| Message::Secret(name.clone(), secret).into(),
        )
    }

    fn join(&mut self, name: String, secret: Option<Secret>, now: Instant) -> Task<crate::Message> {
        let (Some(wifi), Some(network)) = (self.wifi.clone(), self.network(&name).cloned()) else {
            return Task::none();
        };
        self.open.show(None, now);
        // The adapter gives up on another network for this one
        self.attempts.replace(|_| true);
        self.newcomer = (!network.is_known()).then(|| name.clone());
        let attempt = self.attempts.start(name, now);
        let news = follow(|steps| async move {
            let bus = Connection::system().await?;
            wifi::join(&bus, &wifi, &network, secret.as_ref(), &steps).await
        });
        Task::run(news, move |news| Message::News(attempt, news).into())
    }

    /// Changes something, and then looks at how things are.
    fn run<F>(
        &self,
        change: impl FnOnce(Connection, Wifi) -> F + Send + 'static,
    ) -> Task<crate::Message>
    where
        F: Future<Output = zbus::Result<()>> + Send + 'static,
    {
        let Some(wifi) = self.wifi.clone() else {
            return Task::none();
        };
        let work = async move { change(Connection::system().await?, wifi).await };
        Task::perform(work, |done| {
            if let Err(why) = done {
                eprintln!("Changing Wi-Fi failed: {why}");
            }
            crate::Message::Refresh
        })
    }

    fn can_submit(&self, name: &str) -> bool {
        let Some(network) = self.network(name) else {
            return false;
        };
        let length = self.secret.password.chars().count();
        match network.security {
            // WPA/WPA2/WPA3 passwords have at least 8 characters
            Security::Wpa
            | Security::Wpa2
            | Security::Wpa2Wpa3
            | Security::Wpa3
            | Security::Password => length >= 8,
            Security::Enterprise => length > 0 && !self.secret.identity.is_empty(),
            _ => length > 0,
        }
    }

    pub fn main_switch<'a>(&self, kit: Colors) -> Option<Element<'a, crate::Message>> {
        let on = self.wifi.as_ref()?.on;
        let switch = crate::Message::Change(Change::Wifi(!on));
        Some(kit.main_switch(on, switch))
    }

    pub fn view(&self, kit: Colors, system: &System, now: Instant) -> Element<'_, crate::Message> {
        let mut groups = Vec::new();
        let Some(wifi) = &self.wifi else {
            return kit.groups([Group {
                title: None,
                rows: vec![kit.centered(None, crate::fl!("settings-wifi-no-adapter"))],
            }]);
        };
        if wifi.adapters.len() > 1 {
            groups.push(self.adapters(kit, wifi, now));
        }
        if !wifi.on || wifi.networks.is_empty() {
            let note = if !wifi.on && system.bluetooth_is_off() {
                kit.centered(
                    Some(Icon::Airplane),
                    crate::fl!("settings-wifi-airplane-mode"),
                )
            } else {
                kit.centered(None, crate::fl!("settings-wifi-no-networks"))
            };
            groups.push(Group {
                title: None,
                rows: vec![note],
            });
        } else {
            let (known, others): (Vec<_>, Vec<_>) = wifi
                .networks
                .iter()
                .partition(|network| self.is_known(network));
            if !known.is_empty() {
                groups.push(Group {
                    title: Some(crate::fl!("settings-wifi-known").into()),
                    rows: self.rows(kit, known, now),
                });
            }
            if !others.is_empty() {
                let in_range = wifi.networks.iter().filter(|network| network.is_in_range());
                let many = in_range.count() >= MANY;
                groups.push(Group {
                    title: Some(crate::fl!("settings-wifi-visible").into()),
                    rows: self.visible(kit, others, many, now),
                });
            }
        }
        groups.push(Group {
            title: None,
            rows: vec![kit.elsewhere(crate::fl!("settings-wifi-add-network"), Message::Add.into())],
        });
        kit.groups(groups)
    }

    fn adapters<'a>(
        &'a self,
        kit: Colors,
        wifi: &'a Wifi,
        now: Instant,
    ) -> Group<'a, crate::Message> {
        let open = self.open.at(&Panel::Adapters, now);
        let toggle = Message::Toggle(Panel::Adapters).into();
        let mut rows = vec![kit.unfold(
            crate::fl!("settings-wifi-adapter"),
            &wifi.adapter,
            open,
            toggle,
        )];
        if open > 0.0 {
            let choices = wifi.adapters.iter().map(|name| {
                let choose = Message::Adapter(name.clone()).into();
                kit.pick(name, *name == wifi.adapter, choose)
            });
            rows.push(kit.slide(column(choices), open, true));
        }
        Group { title: None, rows }
    }

    fn visible<'a>(
        &'a self,
        kit: Colors,
        networks: Vec<&'a Network>,
        many: bool,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        if !many {
            return self.rows(kit, networks, now);
        }
        let query = self.query.trim().to_lowercase();
        let hint = crate::fl!("settings-wifi-search-networks");
        let field = kit.search(&hint, &self.query, |query| Message::Search(query).into());
        let mut rows = vec![kit.under(field)];
        let found: Vec<_> = networks
            .into_iter()
            .filter(|network| network.name.to_lowercase().contains(&query))
            .collect();
        if found.is_empty() {
            rows.push(kit.centered(None, crate::fl!("settings-wifi-no-match")));
        }
        rows.extend(self.rows(kit, found, now));
        rows
    }

    fn rows<'a>(
        &'a self,
        kit: Colors,
        networks: Vec<&'a Network>,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let rows = networks.into_iter();
        rows.flat_map(|network| self.row(kit, network, now))
            .collect()
    }

    /// A network, and what is open under it
    fn row<'a>(
        &'a self,
        kit: Colors,
        network: &'a Network,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let name = &network.name;
        let open = |panel: fn(String) -> Panel| self.open.at(&panel(name.clone()), now);
        let toggle = |panel: fn(String) -> Panel| Message::Toggle(panel(name.clone())).into();
        let join: crate::Message = Message::Join(name.clone()).into();
        let busy = self.attempts.words(name);
        let failure = self.attempts.failure(name);
        let status = if network.connected {
            Status::Connected {
                pointed: self.status_pointed.at(&(), now),
                point: Message::PointAtStatus(true).into(),
                leave: Message::PointAtStatus(false).into(),
                disconnect: Message::Leave.into(),
            }
        } else if let Some(words) = busy {
            Status::Busy(words.into())
        } else if failure.is_some() {
            Status::Failed {
                retry: join.clone(),
                shake: self.attempts.shake(name, now),
            }
        } else {
            Status::Joinable(join.clone())
        };
        let sharing = self.open.current() == Some(&Panel::Code(name.clone()));
        let code = self.is_known(network).then(|| Code {
            toggle: toggle(Panel::Code),
            open: sharing,
        });
        // A new network has nothing to choose, but it can have failed
        let options = (self.is_known(network) || failure.is_some()).then(|| {
            let shown = open(Panel::Options).max(open(Panel::Forget));
            (toggle(Panel::Options), shown)
        });
        let mut rows = vec![kit.network(NetworkRow {
            name,
            secured: network.is_secured(),
            security_note: security_description(network.security).into(),
            arcs: network.arcs(),
            state: RowState {
                status,
                pointed: self.pointed.at(name, now),
                press: (!network.connected && busy.is_none()).then_some(join),
                point: Message::Point(name.clone(), true).into(),
                leave: Message::Point(name.clone(), false).into(),
                line: self.attempts.line(name, now),
            },
            code,
            options,
        })];
        // One can still be on its way out while another opens
        let mut push = |panel: fn(String) -> Panel,
                        content: &dyn Fn() -> Element<'a, crate::Message>| {
            let opens = self.open.current() == Some(&panel(name.clone()));
            let progress = open(panel);
            // Each keeps its place, or a field would lose the cursor once another has closed
            rows.push(if progress > 0.0 {
                kit.slide(content(), progress, opens)
            } else {
                space().into()
            });
        };
        push(Panel::Code, &|| self.code(kit, name));
        push(Panel::Options, &|| options_of(kit, network, failure));
        push(Panel::Forget, &|| forget(kit, name));
        push(Panel::Password, &|| self.password(kit, network));
        rows
    }

    fn code<'a>(&'a self, kit: Colors, name: &str) -> Element<'a, crate::Message> {
        let code = self.code.as_ref().filter(|code| code.name == name);
        let content: Element<_> = match code.and_then(|code| code.words.as_ref()) {
            Some(Ok((password, picture))) => {
                let words = column![
                    kit.explain(crate::fl!("settings-wifi-scan-qr")),
                    kit.plain(password)
                ]
                .spacing(8);
                row![kit.code(picture.clone()), words]
                    .spacing(16)
                    .align_y(iced::Center)
                    .into()
            }
            Some(Err(())) => kit.explain(crate::fl!("settings-wifi-qr-unavailable")),
            // It takes a moment to read, so there is nothing to say yet
            None => kit.explain(""),
        };
        kit.under(content)
    }

    fn password<'a>(&'a self, kit: Colors, network: &'a Network) -> Element<'a, crate::Message> {
        let name = &network.name;
        let submit: crate::Message = Message::Submit(name.clone()).into();
        let identity = (network.security == Security::Enterprise).then(|| {
            let hint = crate::fl!("settings-wifi-identity");
            Element::from(
                kit.field(&hint, &self.secret.identity)
                    .on_change(|identity| Message::Identity(identity).into())
                    .on_submit(Message::Next.into())
                    .id(IDENTITY),
            )
        });
        let password_hint = crate::fl!("settings-wifi-password");
        let password = kit
            .field(&password_hint, &self.secret.password)
            .on_change(|password| Message::Password(password).into())
            .on_submit(submit.clone())
            .id(PASSWORD)
            .secret(self.visible, Message::Look.into());
        let connect = self.can_submit(name).then_some(submit);
        let answers = kit.answers(vec![
            kit.pill(
                crate::fl!("settings-cancel"),
                Pill::Plain,
                Some(Message::Close.into()),
            ),
            kit.pill(crate::fl!("settings-connect"), Pill::Main, connect),
        ]);
        let content = column![kit.explain(crate::fl!("settings-wifi-ask-password"))]
            .push(identity)
            .push(password)
            .push(answers)
            .spacing(8);
        kit.under(content)
    }
}

fn security_description(security: Security) -> String {
    match security {
        Security::Open => crate::fl!("settings-wifi-sec-open"),
        Security::EnhancedOpen => crate::fl!("settings-wifi-sec-owe"),
        Security::Wep => crate::fl!("settings-wifi-sec-wep"),
        Security::Wpa => crate::fl!("settings-wifi-sec-wpa"),
        Security::Wpa2 => crate::fl!("settings-wifi-sec-wpa2"),
        Security::Wpa2Wpa3 => crate::fl!("settings-wifi-sec-wpa2-wpa3"),
        Security::Wpa3 => crate::fl!("settings-wifi-sec-wpa3"),
        Security::Password => crate::fl!("settings-wifi-sec-password"),
        Security::Enterprise => crate::fl!("settings-wifi-sec-enterprise"),
    }
}

fn options_of<'a>(
    kit: Colors,
    network: &Network,
    failure: Option<&'a str>,
) -> Element<'a, crate::Message> {
    let leave = network.connected.then(|| {
        (
            crate::fl!("settings-disconnect"),
            false,
            Message::Leave.into(),
        )
    });
    let edit = network.saved_id().map(|id| {
        let edit = Message::Edit(id.to_owned()).into();
        (crate::fl!("settings-settings"), true, edit)
    });
    let forget = Message::Toggle(Panel::Forget(network.name.clone())).into();
    let forget =
        network
            .is_known()
            .then_some((crate::fl!("settings-wifi-forget-network"), false, forget));
    kit.actions(
        failure.map(Into::into),
        [leave, edit, forget].into_iter().flatten(),
    )
}

fn forget<'a>(kit: Colors, name: &str) -> Element<'a, crate::Message> {
    // Back to the list that this came from
    let cancel = Message::Open(Panel::Options(name.to_owned()));
    let answers = kit.answers(vec![
        kit.pill(
            crate::fl!("settings-cancel"),
            Pill::Plain,
            Some(cancel.into()),
        ),
        kit.pill(
            crate::fl!("settings-wifi-forget"),
            Pill::Danger,
            Some(Message::Forget(name.to_owned()).into()),
        ),
    ]);
    let content = column![
        kit.question(crate::fl!("settings-wifi-forget-question")),
        kit.explain(crate::fl!("settings-wifi-forget-note")),
        answers
    ]
    .spacing(6);
    kit.under(content)
}

/// Draws a QR code. None if the words don't fit in one.
fn picture(words: &str) -> Option<svg::Handle> {
    let code = QrCode::with_error_correction_level(words, EcLevel::M).ok()?;
    let width = code.width();
    let dark = |(index, color)| {
        (color == qrcode::Color::Dark)
            .then(|| format!("M{} {}h1v1h-1z", index % width, index / width))
    };
    let squares: String = code
        .to_colors()
        .into_iter()
        .enumerate()
        .filter_map(dark)
        .collect();
    let drawing = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {width} {width}" shape-rendering="crispEdges"><path fill="#161616" d="{squares}"/></svg>"##
    );
    Some(svg::Handle::from_memory(drawing.into_bytes()))
}

/// Keeps networks where they were. The one in use comes first, and new ones come last.
fn keep_order(old: &[Network], new: &mut [Network]) {
    new.sort_by_key(|network| {
        let place = old.iter().position(|known| known.name == network.name);
        (!network.connected, place.unwrap_or(usize::MAX))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_a_code_a_camera_can_read() {
        assert!(picture("WIFI:T:WPA;S:Home;P:quiet-desk-42;;").is_some());
        assert!(picture(&"x".repeat(5000)).is_none());
    }
}
