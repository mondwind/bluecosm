//! The Bluetooth page: devices you know, devices nearby, and what you can do with each. As on the
//! Wi-Fi page, all of that slides open under its row, one thing at a time.

use std::time::{Duration, Instant};

use bluecosm_core::attempt::{Attempts, News, follow};
use bluecosm_core::hardware::bluetooth::{
    self, Adapter, Bluetooth, Device, Event, Question, Request, Trouble,
};
use bluecosm_core::hardware::system::Change;
use bluecosm_core::locale::region::Formats;
use bluecosm_ui::kit::Colors;
use bluecosm_ui::motion::Shown;
use bluecosm_ui::widgets::page::{DeviceRow, Group, Pill, RowState, Status};
use bluecosm_ui::widgets::reveal::reveal;
use iced::{
    Element, Subscription, Task,
    widget::{column, operation::focus, space},
};
use zbus::{Connection, OwnedObjectPath};

/// The name of the field for a new name
const NAME: &str = "device-name";
/// `BlueZ` takes no longer names, in bytes
const LONGEST_NAME: usize = 248;

type Path = OwnedObjectPath;

#[derive(Debug, Clone)]
pub enum Message {
    /// The pointer is on a device, or left it
    Point(Path, bool),
    /// The same for the word “Connected”
    PointAtStatus(bool),
    Toggle(Panel),
    Open(Panel),
    Adapter(Path),
    Connect(Path),
    /// How an attempt to connect goes
    News(u64, News),
    Disconnect(Path),
    Forget(Path),
    /// What a device was busy with is over, well or not
    Ended(Path),
    Name(String),
    Rename(Path),
    Session(Event),
    /// The answer to a device that wants to pair
    Answer(bool),
    Trouble(Trouble),
    Start(Trouble),
    Started,
}

/// What is open under a row
#[derive(Debug, Clone, PartialEq)]
pub enum Panel {
    Options(Path),
    Forget(Path),
    Rename(Path),
    Pair(Path),
}

impl Panel {
    fn device(&self) -> &Path {
        match self {
            Self::Options(path) | Self::Forget(path) | Self::Rename(path) | Self::Pair(path) => {
                path
            }
        }
    }
}

struct Busy {
    device: Path,
    words: String,
    /// It is over, and only waits for the news of how things are now
    ended: bool,
}

pub struct State {
    formats: Formats,
    /// None if `BlueZ` doesn't answer
    bluetooth: Option<Bluetooth>,
    trouble: Option<Trouble>,
    /// While `BlueZ` is being started
    starting: bool,
    /// The one whose page is open, or was
    adapter: Option<Path>,
    /// The connection that devices ask their questions on
    connection: Option<Connection>,
    open: Shown<Panel>,
    pointed: Shown<Path>,
    status_pointed: Shown<()>,
    attempts: Attempts<Path>,
    /// What else happens with devices
    busy: Vec<Busy>,
    request: Option<Request>,
    /// Whether that request still waits
    asking: bool,
    /// The new name that is being typed
    name: String,
    focus: bool,
}

impl State {
    pub fn new() -> Self {
        Self {
            formats: Formats::of_env(),
            bluetooth: None,
            trouble: None,
            starting: false,
            adapter: None,
            connection: None,
            open: Shown::new(260),
            pointed: Shown::new(150),
            status_pointed: Shown::new(180),
            attempts: Attempts::new(false),
            busy: Vec::new(),
            request: None,
            asking: false,
            name: String::new(),
            focus: false,
        }
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.open.is_moving(now)
            || self.pointed.is_moving(now)
            || self.status_pointed.is_moving(now)
            || self.attempts.is_moving(now)
    }

    fn adapters(&self) -> impl Iterator<Item = &Adapter> {
        self.bluetooth.iter().flat_map(|all| &all.adapters)
    }

    fn device(&self, path: &Path) -> Option<&Device> {
        let mut devices = self.bluetooth.iter().flat_map(|all| &all.devices);
        devices.find(|device| device.path == *path)
    }

    /// The adapter whose page is open, or was
    pub fn adapter(&self) -> Option<&Adapter> {
        let path = self.adapter.as_ref()?;
        self.adapters().find(|adapter| adapter.path == *path)
    }

    /// The names of the devices that this computer knows
    pub fn names(&self) -> impl Iterator<Item = &str> {
        let on = self.bluetooth.iter().filter(|all| all.is_on());
        let devices = on.flat_map(|all| &all.devices);
        devices
            .filter(|device| device.is_known())
            .map(|device| device.name.as_str())
    }

    /// Runs while the page is open.
    pub fn session(&self) -> Subscription<crate::Message> {
        let on = self.adapters().filter(|adapter| adapter.on);
        let paths: Vec<Path> = on.map(|adapter| adapter.path.clone()).collect();
        if paths.is_empty() {
            return Subscription::none();
        }
        Subscription::run_with(paths, |paths| bluetooth::session(paths.clone()))
            .map(|event| Message::Session(event).into())
    }

    /// Closes everything. A device that waits for an answer gets a no.
    pub fn reset(&mut self, now: Instant) -> Task<crate::Message> {
        self.open.show(None, now);
        self.pointed.show(None, now);
        self.status_pointed.show(None, now);
        self.refuse()
    }

    /// For when the page closes
    pub fn leave(&mut self, now: Instant) -> Task<crate::Message> {
        let refused = self.reset(now);
        self.attempts.drop_failures();
        let Some(bus) = self.connection.take() else {
            return refused;
        };
        let adapters = self.adapters().filter(|adapter| adapter.on);
        let paths = adapters.map(|adapter| adapter.path.clone()).collect();
        let hide = in_time(bluetooth::hide(bus, paths));
        refused.chain(Task::perform(hide, |()| crate::Message::Ignore))
    }

    /// Takes over what the system says now.
    pub fn refresh(&mut self, new: Option<Bluetooth>, now: Instant) -> Task<crate::Message> {
        let old = std::mem::replace(&mut self.bluetooth, new);
        self.busy.retain(|busy| !busy.ended);
        let Some(new) = &mut self.bluetooth else {
            return Task::perform(bluetooth::trouble(), |trouble| {
                Message::Trouble(trouble).into()
            });
        };
        self.trouble = None;
        let connected = |path: &Path| {
            let mut devices = new.devices.iter();
            devices.any(|device| device.connected && device.path == *path)
        };
        self.attempts.settle(connected, now);
        if let Some(old) = old {
            // Rows shouldn't move away from under the pointer
            keep_order(&old.devices, &mut new.devices);
        }
        let open = self.open.current().map(Panel::device);
        if let Some(path) = open {
            let paired = self.device(path).is_some_and(|device| device.paired);
            let pairing = matches!(self.open.current(), Some(Panel::Pair(_)));
            // BlueZ doesn't always say that a code isn't needed any more
            if pairing && paired {
                self.asking = false;
                self.open.show(None, now);
            }
        }
        Task::none()
    }

    /// Shows a change before it has happened, so the window answers at once.
    pub fn expect(&mut self, change: &Change, now: Instant) {
        let (only, on) = match change {
            Change::Bluetooth(on) => (None, *on),
            Change::BluetoothAdapter(adapter, on) => (Some(adapter), *on),
            _ => return,
        };
        if let Some(bluetooth) = &mut self.bluetooth {
            bluetooth.expect(only, on);
            self.open.show(None, now);
        }
    }

    /// Whether something slides open right now
    pub fn is_opening(&self, now: Instant) -> bool {
        self.open.current().is_some() && self.open.is_moving(now)
    }

    /// Puts the cursor in a field that has just opened.
    pub fn focus_new_field(&mut self) -> Task<crate::Message> {
        if std::mem::take(&mut self.focus) {
            focus(NAME)
        } else {
            Task::none()
        }
    }

    pub fn update(&mut self, message: Message, now: Instant) -> Task<crate::Message> {
        match message {
            Message::Point(path, true) => self.pointed.show(Some(path), now),
            // Another row may have the pointer already
            Message::Point(path, false) if self.pointed.current() == Some(&path) => {
                self.pointed.show(None, now);
            }
            Message::PointAtStatus(on) => self.status_pointed.show(on.then_some(()), now),
            Message::Toggle(panel) => {
                // The arrow also closes what came from its list
                let open = self.open.current().filter(|open| {
                    open.device() == panel.device() && !matches!(open, Panel::Pair(_))
                });
                let panel = open.is_none().then_some(panel);
                self.open.show(panel, now);
                return self.refuse();
            }
            Message::Open(panel) => {
                if let Panel::Rename(path) = &panel {
                    let name = self.device(path).map(|device| device.name.clone());
                    self.name = name.unwrap_or_default();
                    self.focus = true;
                }
                self.open.show(Some(panel), now);
            }
            Message::Adapter(path) => {
                self.adapter = Some(path);
                self.open.show(None, now);
                return Task::done(crate::Message::Go(crate::Page::BluetoothAdapter));
            }
            Message::Connect(path) => {
                self.open.show(None, now);
                let refused = self.refuse();
                if self.words_for(&path).is_some() {
                    return refused;
                }
                let attempt = self.attempts.start(path.clone(), now);
                let bus = self.bus();
                let news = follow(|_| async move {
                    let connected = async { bluetooth::connect(&bus.await?, &path).await };
                    connected.await.map_err(|why| {
                        eprintln!("A device didn't connect: {why}");
                        bluetooth::failure(&why)
                    })
                });
                let news = Task::run(news, move |news| Message::News(attempt, news).into());
                return refused.chain(news);
            }
            Message::News(attempt, news) => {
                if let Some((path, _)) = self.attempts.hear(attempt, news, now) {
                    self.close_question(path, now);
                    return Task::done(crate::Message::Changed);
                }
            }
            Message::Disconnect(path) => {
                self.open.show(None, now);
                self.status_pointed.show(None, now);
                let device = path.clone();
                return self.run(
                    path,
                    crate::fl!("settings-bt-disconnecting"),
                    async move |bus| bluetooth::disconnect(&bus, &device).await,
                );
            }
            Message::Forget(path) => {
                self.open.show(None, now);
                let Some(device) = self.device(&path).cloned() else {
                    return Task::none();
                };
                return self.run(
                    path,
                    crate::fl!("settings-bt-forgetting"),
                    async move |bus| bluetooth::forget(&bus, &device).await,
                );
            }
            Message::Ended(path) => {
                for busy in &mut self.busy {
                    busy.ended |= busy.device == path;
                }
                self.close_question(path, now);
                return Task::done(crate::Message::Changed);
            }
            Message::Name(name) => self.name = name,
            Message::Rename(path) => {
                let Some(name) = valid_name(&self.name).map(str::to_owned) else {
                    return Task::none();
                };
                self.open.show(None, now);
                let mut devices = self.bluetooth.iter_mut().flat_map(|all| &mut all.devices);
                if let Some(device) = devices.find(|device| device.path == path) {
                    device.name.clone_from(&name);
                }
                let work = async move {
                    bluetooth::rename(&Connection::system().await?, &path, &name).await
                };
                return Task::perform(work, |done| {
                    report(done);
                    crate::Message::Changed
                });
            }
            Message::Session(event) => return self.hear(event, now),
            Message::Answer(yes) => {
                self.open.show(None, now);
                if !yes {
                    return self.refuse();
                }
                self.asking = false;
                if let Some(Question::Matches(_, reply) | Question::Allows(reply)) =
                    self.request.as_ref().map(|request| &request.question)
                {
                    reply.give(true);
                }
            }
            Message::Trouble(trouble) => self.trouble = Some(trouble),
            Message::Start(trouble) => {
                self.starting = true;
                return Task::perform(bluetooth::start(trouble), |()| Message::Started.into());
            }
            Message::Started => {
                self.starting = false;
                return Task::done(crate::Message::Changed);
            }
            Message::Point(..) => {}
        }
        Task::none()
    }

    fn hear(&mut self, event: Event, now: Instant) -> Task<crate::Message> {
        match event {
            Event::Ready(connection) => self.connection = Some(connection),
            Event::Cancelled => {
                self.asking = false;
                if matches!(self.open.current(), Some(Panel::Pair(_))) {
                    self.open.show(None, now);
                }
            }
            Event::Asks(request) => {
                let device = request.device.clone();
                let same = self.request.as_ref().map(|old| &old.device) == Some(&device);
                // It tells again for every digit that is typed
                let refused = if same {
                    // The count of digits takes a line of its own
                    reveal()
                } else {
                    self.refuse()
                };
                self.asking = true;
                self.request = Some(request);
                self.open.show(Some(Panel::Pair(device.clone())), now);
                // The device may be new, or on the page of another adapter
                let mut tasks = vec![refused, Task::done(crate::Message::Changed)];
                if self.adapters().count() > 1 {
                    let inside = |adapter: &&Adapter| {
                        let rest = device.as_str().strip_prefix(adapter.path.as_str());
                        rest.is_some_and(|rest| rest.starts_with('/'))
                    };
                    let adapter = self.adapters().find(inside);
                    let adapter = adapter.map(|adapter| adapter.path.clone());
                    if adapter.is_some() {
                        self.adapter = adapter;
                        let page = crate::Page::BluetoothAdapter;
                        tasks.push(Task::done(crate::Message::Go(page)));
                    }
                }
                return Task::batch(tasks);
            }
        }
        Task::none()
    }

    /// Says no to the device that waits, if one does.
    fn refuse(&mut self) -> Task<crate::Message> {
        if !std::mem::take(&mut self.asking) {
            return Task::none();
        }
        let Some(request) = &self.request else {
            return Task::none();
        };
        // What was cancelled here didn't fail
        self.attempts.drop(&request.device);
        match &request.question {
            Question::Matches(_, reply) | Question::Allows(reply) => reply.give(false),
            Question::Passkey(..) | Question::Pin(_) => {
                let device = request.device.clone();
                let work = async move {
                    bluetooth::cancel_pairing(&Connection::system().await?, &device).await
                };
                return Task::perform(work, |done| {
                    report(done);
                    crate::Message::Ignore
                });
            }
        }
        Task::none()
    }

    /// Closes the question of a device, if it is open.
    fn close_question(&mut self, device: Path, now: Instant) {
        if self.open.current() == Some(&Panel::Pair(device)) {
            self.asking = false;
            self.open.show(None, now);
        }
    }

    /// The connection that questions come on, or another one before there is any
    fn bus(&self) -> impl Future<Output = zbus::Result<Connection>> + Send + use<> {
        let connection = self.connection.clone();
        async move {
            match connection {
                Some(bus) => Ok(bus),
                None => Connection::system().await,
            }
        }
    }

    /// Does something with a device, which says so until it is over.
    fn run<F>(
        &mut self,
        device: Path,
        words: String,
        work: impl FnOnce(Connection) -> F + Send + 'static,
    ) -> Task<crate::Message>
    where
        F: Future<Output = zbus::Result<()>> + Send + 'static,
    {
        if self.busy.iter().any(|busy| busy.device == device) {
            return Task::none();
        }
        self.busy.push(Busy {
            device: device.clone(),
            words,
            ended: false,
        });
        let bus = self.bus();
        let work = async move { work(bus.await?).await };
        Task::perform(work, move |done| {
            report(done);
            Message::Ended(device.clone()).into()
        })
    }

    /// The switch for one adapter, or for all
    pub fn main_switch<'a>(
        &self,
        kit: Colors,
        adapter: Option<&Adapter>,
    ) -> Option<Element<'a, crate::Message>> {
        let bluetooth = self.bluetooth.as_ref()?;
        if bluetooth.adapters.is_empty() {
            return None;
        }
        let (on, change) = match adapter {
            Some(Adapter { path, on, .. }) => (*on, Change::BluetoothAdapter(path.clone(), !on)),
            None => (bluetooth.is_on(), Change::Bluetooth(!bluetooth.is_on())),
        };
        Some(kit.main_switch(on, crate::Message::Change(change)))
    }

    pub fn view(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        let alone = |row| {
            kit.groups([Group {
                title: None,
                rows: vec![row],
            }])
        };
        let Some(bluetooth) = &self.bluetooth else {
            return alone(self.issue(kit));
        };
        match bluetooth.adapters.as_slice() {
            [] => alone(kit.centered(None, crate::fl!("settings-bt-no-adapter"))),
            [adapter] => self.devices(kit, bluetooth, adapter, now),
            _ if !bluetooth.is_on() => alone(kit.remark(crate::fl!("settings-bt-off"))),
            adapters => {
                let on = adapters.iter().filter(|adapter| adapter.on);
                let rows = adapters.iter().map(|adapter| {
                    let mut devices = bluetooth.devices.iter();
                    let connected =
                        devices.any(|device| device.connected && device.adapter == adapter.path);
                    let value = if connected {
                        crate::fl!("settings-bt-connected")
                    } else {
                        String::new()
                    };
                    let open = Message::Adapter(adapter.path.clone()).into();
                    kit.inner_page(&adapter.name, value, open)
                });
                kit.groups([
                    Group {
                        title: None,
                        rows: vec![kit.remark(visible_as(on))],
                    },
                    Group {
                        title: Some(crate::fl!("settings-bt-adapters").into()),
                        rows: rows.collect(),
                    },
                ])
            }
        }
    }

    /// The page of one of several adapters
    pub fn view_adapter(&self, kit: Colors, now: Instant) -> Element<'_, crate::Message> {
        match (&self.bluetooth, self.adapter()) {
            (Some(bluetooth), Some(adapter)) => self.devices(kit, bluetooth, adapter, now),
            _ => self.view(kit, now),
        }
    }

    fn issue(&self, kit: Colors) -> Element<'_, crate::Message> {
        let (words, button) = match self.trouble {
            // It takes a moment to find out
            None => (String::new(), None),
            Some(Trouble::Missing) => (crate::fl!("settings-bt-service-missing"), None),
            Some(Trouble::Disabled) => (
                crate::fl!("settings-bt-service-disabled"),
                Some(crate::fl!("settings-bt-enable")),
            ),
            Some(Trouble::Inactive) => (
                crate::fl!("settings-bt-service-inactive"),
                Some(crate::fl!("settings-bt-activate")),
            ),
        };
        let start = self.trouble.filter(|_| !self.starting);
        let start = start.map(|trouble| Message::Start(trouble).into());
        kit.issue(
            words,
            button.map(|button| kit.pill(button, Pill::Main, start)),
        )
    }

    fn devices<'a>(
        &'a self,
        kit: Colors,
        bluetooth: &'a Bluetooth,
        adapter: &'a Adapter,
        now: Instant,
    ) -> Element<'a, crate::Message> {
        let remark = if adapter.on {
            kit.remark(visible_as([adapter]))
        } else {
            kit.remark(crate::fl!("settings-bt-off"))
        };
        let mut groups = vec![Group {
            title: None,
            rows: vec![remark],
        }];
        if adapter.on {
            let devices = bluetooth.devices.iter();
            let here = devices.filter(|device| device.adapter == adapter.path);
            let (known, near): (Vec<_>, Vec<_>) = here.partition(|device| device.is_known());
            let near = near.into_iter().filter(|device| {
                device.is_recognizable() || self.words_for(&device.path).is_some()
            });
            let mut add = |title: String, devices: Vec<&'a Device>| {
                if !devices.is_empty() {
                    let rows = devices.into_iter();
                    groups.push(Group {
                        title: Some(title.into()),
                        rows: rows.flat_map(|device| self.row(kit, device, now)).collect(),
                    });
                }
            };
            add(crate::fl!("settings-bt-known"), known);
            add(crate::fl!("settings-bt-nearby"), near.collect());
        }
        kit.groups(groups)
    }

    /// What is going on with a device
    fn words_for(&self, device: &Path) -> Option<String> {
        let busy = self.busy.iter().find(|busy| busy.device == *device);
        let asks = || {
            let request = self.request.as_ref().filter(|_| self.asking);
            request.is_some_and(|request| request.device == *device)
        };
        busy.map(|busy| busy.words.clone())
            .or_else(|| self.attempts.words(device).map(str::to_owned))
            .or_else(|| asks().then(|| crate::fl!("settings-bt-connecting")))
    }

    /// A device, and what is open under it
    fn row<'a>(
        &'a self,
        kit: Colors,
        device: &'a Device,
        now: Instant,
    ) -> Vec<Element<'a, crate::Message>> {
        let path = &device.path;
        let open = |panel: fn(Path) -> Panel| self.open.at(&panel(path.clone()), now);
        let connect: crate::Message = Message::Connect(path.clone()).into();
        let busy = self.words_for(path);
        let is_busy = busy.is_some();
        let failure = self.attempts.failure(path);
        let status = if let Some(words) = busy {
            Status::Busy(words.into())
        } else if device.connected {
            // Only the row under the pointer changes its word
            let here = self.pointed.current() == Some(path);
            Status::Connected {
                pointed: if here {
                    self.status_pointed.at(&(), now)
                } else {
                    0.0
                },
                point: Message::PointAtStatus(true).into(),
                leave: Message::PointAtStatus(false).into(),
                disconnect: Message::Disconnect(path.clone()).into(),
            }
        } else if failure.is_some() {
            Status::Failed {
                retry: connect.clone(),
                shake: self.attempts.shake(path, now),
            }
        } else {
            Status::Joinable(connect.clone())
        };
        // A new device has nothing to choose, but it can have failed
        let options = (device.is_known() || failure.is_some()).then(|| {
            let toggle = Message::Toggle(Panel::Options(path.clone())).into();
            let from_list = open(Panel::Forget).max(open(Panel::Rename));
            (toggle, open(Panel::Options).max(from_list))
        });
        let mut rows = vec![kit.device(DeviceRow {
            name: &device.name,
            note: device.battery.map(|percent| {
                crate::fl!(
                    "settings-bt-battery",
                    percent = self.formats.number(i64::from(percent), 0)
                )
            }),
            icon: device.icon,
            state: RowState {
                status,
                pointed: self.pointed.at(path, now),
                press: (!device.connected && !is_busy).then_some(connect),
                point: Message::Point(path.clone(), true).into(),
                leave: Message::Point(path.clone(), false).into(),
                line: self.attempts.line(path, now),
            },
            options,
        })];
        // One can still be on its way out while another opens
        let mut push = |panel: fn(Path) -> Panel,
                        content: &dyn Fn() -> Element<'a, crate::Message>| {
            let opens = self.open.current() == Some(&panel(path.clone()));
            let progress = open(panel);
            // Each keeps its place, or a field would lose the cursor once another has closed
            rows.push(if progress > 0.0 {
                kit.slide(content(), progress, opens)
            } else {
                space().into()
            });
        };
        push(Panel::Options, &|| options_of(kit, device, failure));
        push(Panel::Forget, &|| forget(kit, path));
        push(Panel::Rename, &|| self.rename(kit, path));
        push(Panel::Pair, &|| self.pair(kit, device));
        rows
    }

    fn rename<'a>(&'a self, kit: Colors, path: &Path) -> Element<'a, crate::Message> {
        let rename: crate::Message = Message::Rename(path.clone()).into();
        let field = kit
            .field("", &self.name)
            .on_change(|name| Message::Name(name).into())
            .on_submit(rename.clone())
            .id(NAME);
        let answers = kit.answers(vec![
            back(kit, path),
            kit.pill(
                crate::fl!("settings-bt-rename"),
                Pill::Main,
                valid_name(&self.name).map(|_| rename),
            ),
        ]);
        let content = column![
            kit.question(crate::fl!("settings-bt-rename-title")),
            Element::from(field),
            answers
        ];
        kit.under(content.spacing(8))
    }

    fn pair<'a>(&'a self, kit: Colors, device: &'a Device) -> Element<'a, crate::Message> {
        let request = self.request.as_ref();
        let Some(request) = request.filter(|request| request.device == device.path) else {
            return kit.under(column![]);
        };
        let name = device.name.as_str();
        let (title, words, code, asks) = match &request.question {
            Question::Matches(code, _) => (
                crate::fl!("settings-bt-pin-title"),
                crate::fl!("settings-bt-pin-body", name = name),
                Some(code),
                true,
            ),
            Question::Allows(_) => (
                crate::fl!("settings-bt-pair-title"),
                crate::fl!("settings-bt-pair-wants", name = name),
                None,
                true,
            ),
            Question::Passkey(code, _) => (
                crate::fl!("settings-bt-pair-title"),
                crate::fl!("settings-bt-pair-type-passkey", name = name),
                Some(code),
                false,
            ),
            Question::Pin(code) => (
                crate::fl!("settings-bt-pair-title"),
                crate::fl!("settings-bt-pair-type-pin", name = name),
                Some(code),
                false,
            ),
        };
        let typed = match request.question {
            // Many keyboards don't tell, and stay at 0
            Question::Passkey(_, typed @ 1..) => Some(kit.centered_note(crate::fl!(
                "settings-bt-pair-keys",
                typed = self.formats.number(i64::from(typed), 0),
                total = self.formats.number(6, 0)
            ))),
            _ => None,
        };
        let mut answers = vec![kit.pill(
            crate::fl!("settings-bt-cancel"),
            Pill::Plain,
            Some(Message::Answer(false).into()),
        )];
        if asks {
            let confirm = Some(Message::Answer(true).into());
            answers.push(kit.pill(crate::fl!("settings-bt-confirm"), Pill::Main, confirm));
        }
        let content = column![kit.question(title), kit.explain(words)]
            .push(code.map(|code| kit.digits(code)))
            .push(typed)
            .push(kit.answers(answers));
        kit.under(content.spacing(8))
    }
}

/// Goes back to the list that this came from.
fn back<'a>(kit: Colors, path: &Path) -> Element<'a, crate::Message> {
    let list = Message::Open(Panel::Options(path.clone()));
    kit.pill(
        crate::fl!("settings-bt-cancel"),
        Pill::Plain,
        Some(list.into()),
    )
}

fn options_of<'a>(
    kit: Colors,
    device: &Device,
    failure: Option<&'a str>,
) -> Element<'a, crate::Message> {
    let path = &device.path;
    let disconnect = Message::Disconnect(path.clone()).into();
    let rename = Message::Open(Panel::Rename(path.clone())).into();
    let forget = Message::Open(Panel::Forget(path.clone())).into();
    let options = [
        (
            device.connected,
            (crate::fl!("settings-bt-disconnect"), false, disconnect),
        ),
        (
            device.is_known(),
            (crate::fl!("settings-bt-rename"), false, rename),
        ),
        (
            device.paired,
            (crate::fl!("settings-bt-forget"), false, forget),
        ),
    ];
    let fitting = options.into_iter().filter(|(fits, _)| *fits);
    kit.actions(failure.map(Into::into), fitting.map(|(_, option)| option))
}

fn forget<'a>(kit: Colors, path: &Path) -> Element<'a, crate::Message> {
    let forget = Message::Forget(path.clone()).into();
    let answers = kit.answers(vec![
        back(kit, path),
        kit.pill(crate::fl!("settings-bt-forget"), Pill::Danger, Some(forget)),
    ]);
    let content = column![
        kit.question(crate::fl!("settings-bt-forget-title")),
        kit.explain(crate::fl!("settings-bt-forget-body")),
        answers
    ];
    kit.under(content.spacing(6))
}

/// Says under which names others see this computer.
fn visible_as<'a>(adapters: impl IntoIterator<Item = &'a Adapter>) -> String {
    let mut names: Vec<String> = Vec::new();
    for adapter in adapters {
        let name = format!("“{}”", adapter.name);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let names = names.join(", ");
    crate::fl!("settings-bt-visible-as", names = names.as_str())
}

fn valid_name(name: &str) -> Option<&str> {
    let name = name.trim();
    (1..=LONGEST_NAME).contains(&name.len()).then_some(name)
}

/// Keeps devices where they were. New ones come last.
fn keep_order(old: &[Device], new: &mut [Device]) {
    new.sort_by_key(|device| {
        let place = old.iter().position(|known| known.path == device.path);
        place.unwrap_or(usize::MAX)
    });
}

/// Ends something that takes too long, so that the window can close.
async fn in_time(work: impl Future<Output = ()>) {
    // Then BlueZ stops by itself, a little later
    let _ = tokio::time::timeout(Duration::from_secs(2), work).await;
}

fn report(done: zbus::Result<()>) {
    if let Err(why) = done {
        eprintln!("Bluetooth: {why}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_that_bluez_takes() {
        assert_eq!(valid_name("  Desk mouse "), Some("Desk mouse"));
        assert_eq!(valid_name("   "), None);
        assert_eq!(valid_name(&"é".repeat(125)), None);
    }

    #[test]
    fn says_each_name_once() {
        let adapter = |path: &str, name: &str| Adapter {
            path: zbus::ObjectPath::try_from(path.to_owned()).unwrap().into(),
            name: name.to_owned(),
            on: true,
        };
        let adapters = [
            adapter("/a", "desk"),
            adapter("/b", "desk"),
            adapter("/c", "usb"),
        ];
        assert_eq!(
            visible_as(&adapters),
            crate::fl!("settings-bt-visible-as", names = "“desk”, “usb”")
        );
    }
}
