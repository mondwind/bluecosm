//! The Wi-Fi page: networks you know, networks in range, and what you can do with each. All of
//! that slides open under its row, one thing at a time.

use std::time::Instant;

use bluecosm_shell::{
    kit::{Colors, Icon},
    motion::Shown,
    page::{Group, More, NetworkRow, Pill, RowState, Status},
    system::{Change, System},
    wifi::{self, Network, Secret, Security, Wifi},
};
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

const ASK: &str = "Enter the password or encryption key. You can also connect by pressing the \
                   “WPS” button on the router.";
const FORGET: &str = "You’ll need to enter a password again to use this Wi-Fi network in the \
                      future.";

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
    Joined(u64, bool),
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
struct Code {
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
    /// The network that is being joined
    joining: Option<String>,
    /// Counts attempts, so that the end of an old one isn't taken for that of a new one
    attempts: u64,
    secret: Secret,
    visible: bool,
    code: Option<Code>,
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
            joining: None,
            attempts: 0,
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
    }

    /// Closes everything, for when the page is left.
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
            Message::Joined(attempt, joined) if attempt == self.attempts => {
                let refresh = Task::done(crate::Message::Refresh);
                let Some(name) = self.joining.take().filter(|_| !joined) else {
                    return refresh;
                };
                let asks = |network: &Network| network.is_secured() && network.is_in_range();
                if self.network(&name).is_some_and(asks) {
                    self.ask(name, now);
                }
                return refresh;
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
            Message::Point(..) | Message::Joined(..) => {}
        }
        Task::none()
    }

    fn share(&mut self, name: String) -> Task<crate::Message> {
        self.code = Some(Code {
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
        self.joining = Some(name);
        self.attempts += 1;
        let attempt = self.attempts;
        let work = async move {
            let bus = Connection::system().await?;
            wifi::join(&bus, &wifi, &network, secret.as_ref()).await
        };
        Task::perform(work, move |joined| {
            let joined = joined.unwrap_or_else(|why| {
                eprintln!("Joining a network failed: {why}");
                false
            });
            Message::Joined(attempt, joined).into()
        })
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
            // WPA passwords have at least 8 characters
            Security::Password => length >= 8,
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
                rows: vec![kit.centered(None, "No Wi-Fi adapter has been found.")],
            }]);
        };
        if wifi.adapters.len() > 1 {
            groups.push(self.adapters(kit, wifi, now));
        }
        if !wifi.on || wifi.networks.is_empty() {
            let note = if !wifi.on && system.bluetooth_is_off() {
                kit.centered(Some(Icon::Airplane), "Airplane mode is on.")
            } else {
                kit.centered(None, "No networks have been found.")
            };
            groups.push(Group {
                title: None,
                rows: vec![note],
            });
        } else {
            let (known, others): (Vec<_>, Vec<_>) =
                wifi.networks.iter().partition(|network| network.is_known());
            if !known.is_empty() {
                groups.push(Group {
                    title: Some("Known networks"),
                    rows: self.rows(kit, known, now),
                });
            }
            if !others.is_empty() {
                let in_range = wifi.networks.iter().filter(|network| network.is_in_range());
                let many = in_range.count() >= MANY;
                groups.push(Group {
                    title: Some("Visible networks"),
                    rows: self.visible(kit, others, many, now),
                });
            }
        }
        groups.push(Group {
            title: None,
            rows: vec![kit.elsewhere("Add network", Message::Add.into())],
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
        let mut rows = vec![kit.unfold("Wi-Fi adapter", &wifi.adapter, open, toggle)];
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
        let field = kit.search("Search networks", &self.query, |query| {
            Message::Search(query).into()
        });
        let mut rows = vec![kit.under(field)];
        let found: Vec<_> = networks
            .into_iter()
            .filter(|network| network.name.to_lowercase().contains(&query))
            .collect();
        if found.is_empty() {
            rows.push(kit.centered(None, "No networks match your search."));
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
        let joining = self.joining.as_ref() == Some(name);
        let status = if network.connected {
            Status::Connected {
                pointed: self.status_pointed.at(&(), now),
                point: Message::PointAtStatus(true).into(),
                leave: Message::PointAtStatus(false).into(),
                disconnect: Message::Leave.into(),
            }
        } else if joining {
            Status::Busy("Connecting…")
        } else {
            Status::Joinable(join.clone())
        };
        let sharing = self.open.current() == Some(&Panel::Code(name.clone()));
        let more = network.is_known().then(|| More {
            code: toggle(Panel::Code),
            code_open: sharing,
            options: toggle(Panel::Options),
            options_open: open(Panel::Options).max(open(Panel::Forget)),
        });
        let mut rows = vec![kit.network(NetworkRow {
            name,
            secured: network.is_secured(),
            arcs: network.arcs(),
            state: RowState {
                status,
                pointed: self.pointed.at(name, now),
                press: (!network.connected && !joining).then_some(join),
                point: Message::Point(name.clone(), true).into(),
                leave: Message::Point(name.clone(), false).into(),
            },
            more,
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
        push(Panel::Options, &|| options(kit, network));
        push(Panel::Forget, &|| forget(kit, name));
        push(Panel::Password, &|| self.password(kit, network));
        rows
    }

    fn code<'a>(&'a self, kit: Colors, name: &str) -> Element<'a, crate::Message> {
        let code = self.code.as_ref().filter(|code| code.name == name);
        let content: Element<_> = match code.and_then(|code| code.words.as_ref()) {
            Some(Ok((password, picture))) => {
                let words = column![kit.explain("Scan to connect"), kit.plain(password)].spacing(8);
                row![kit.code(picture.clone()), words]
                    .spacing(16)
                    .align_y(iced::Center)
                    .into()
            }
            Some(Err(())) => kit.explain("QR code not available"),
            // It takes a moment to read, so there is nothing to say yet
            None => kit.explain(""),
        };
        kit.under(content)
    }

    fn password<'a>(&'a self, kit: Colors, network: &'a Network) -> Element<'a, crate::Message> {
        let name = &network.name;
        let submit: crate::Message = Message::Submit(name.clone()).into();
        let identity = (network.security == Security::Enterprise).then(|| {
            Element::from(
                kit.field("Identity", &self.secret.identity)
                    .on_change(|identity| Message::Identity(identity).into())
                    .on_submit(Message::Next.into())
                    .id(IDENTITY),
            )
        });
        let password = kit
            .field("Password", &self.secret.password)
            .on_change(|password| Message::Password(password).into())
            .on_submit(submit.clone())
            .id(PASSWORD)
            .secret(self.visible, Message::Look.into());
        let connect = self.can_submit(name).then_some(submit);
        let answers = kit.answers(vec![
            kit.pill("Cancel", Pill::Plain, Some(Message::Close.into())),
            kit.pill("Connect", Pill::Main, connect),
        ]);
        let content = column![kit.explain(ASK)]
            .push(identity)
            .push(password)
            .push(answers)
            .spacing(8);
        kit.under(content)
    }
}

fn options<'a>(kit: Colors, network: &Network) -> Element<'a, crate::Message> {
    let leave = network
        .connected
        .then(|| ("Disconnect", false, Message::Leave.into()));
    let edit = network.saved_id().map(|id| {
        let edit = Message::Edit(id.to_owned()).into();
        ("Settings", true, edit)
    });
    let forget = Message::Toggle(Panel::Forget(network.name.clone())).into();
    let forget = Some(("Forget this network", false, forget));
    kit.actions([leave, edit, forget].into_iter().flatten())
}

fn forget<'a>(kit: Colors, name: &str) -> Element<'a, crate::Message> {
    // Back to the list that this came from
    let cancel = Message::Open(Panel::Options(name.to_owned()));
    let answers = kit.answers(vec![
        kit.pill("Cancel", Pill::Plain, Some(cancel.into())),
        kit.pill(
            "Forget",
            Pill::Danger,
            Some(Message::Forget(name.to_owned()).into()),
        ),
    ]);
    let content = column![
        kit.question("Forget this Wi-Fi network?"),
        kit.explain(FORGET),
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
