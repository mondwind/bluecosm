//! The status area: icons of programs that run in the background, and their menus.
//!
//! Programs announce their icons to a watcher, of which there is one in a session. This is the watcher
//! if there is no other, such as the one of COSMIC's own panel.

use std::{collections::HashMap, fs, path::Path, time::Duration};

use futures::{Stream, StreamExt, channel::mpsc, stream};
use iced::widget::image;
use zbus::{
    Connection, MatchRule, MessageStream, OwnedVariant, Proxy, Variant, fdo,
    fdo::{DBusProxy, RequestNameFlags},
    message::{Header, Type},
    object_server::SignalEmitter,
};

use bluecosm_core::bus;
use bluecosm_ui::apps::{self, Picture};

const WATCHER: &str = "org.kde.StatusNotifierWatcher";
const WATCHER_PATH: &str = "/StatusNotifierWatcher";
const ITEM: &str = "org.kde.StatusNotifierItem";
const ITEM_PATH: &str = "/StatusNotifierItem";
const MENU: &str = "com.canonical.dbusmenu";
/// Programs can change several things of their icon at once
const PAUSE: Duration = Duration::from_millis(80);
/// How long a program may take to answer
const PATIENCE: Duration = Duration::from_secs(2);
/// Icons are drawn from pictures of at least this size, if there are any
const SHARP: i32 = 32;
/// How deep in the folder of a program its icons can be
const DEPTH: usize = 5;

/// An icon in the status area
#[derive(Debug, Clone)]
pub struct Item {
    pub address: Address,
    /// Empty if the program doesn't say
    pub title: String,
    pub picture: Option<Picture>,
    /// Whether it has one colour, which is that of the words around it
    pub is_symbolic: bool,
    /// Where its menu is, if it has one
    menu: Option<String>,
    /// Whether a click is only for the menu
    is_menu: bool,
}

/// Where a program tells about its icon
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Address {
    program: String,
    path: String,
}

impl Address {
    /// The list of the watcher has them as one text
    fn of(words: &str) -> Self {
        let (program, path) = match words.find('/') {
            Some(start) => words.split_at(start),
            None => (words, ITEM_PATH),
        };
        Self {
            program: program.to_owned(),
            path: path.to_owned(),
        }
    }
}

/// A row of a menu
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: i32,
    pub kind: Kind,
    pub label: String,
    pub is_enabled: bool,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Plain,
    Separator,
    /// One that can be on or off
    Mark(bool),
    /// One that opens more rows
    More,
}

#[derive(Debug, Clone)]
pub enum Update {
    /// Comes first
    Ready(Programs),
    Items(Vec<Item>),
}

/// Asks programs for their menus, and tells them about clicks. It can be copied freely.
#[derive(Debug, Clone)]
pub struct Programs(Connection);

/// A row as programs send it: its number, what it is like, and the rows under it
type Layout = (i32, HashMap<String, OwnedVariant>, Vec<OwnedVariant>);

impl Programs {
    /// Clicks an icon. False if the click is for its menu.
    pub async fn press(self, item: Item) -> bool {
        if item.is_menu {
            return false;
        }
        let press = async {
            let proxy = item_proxy(&self.0, &item.address).await?;
            proxy.call::<_, _, ()>("Activate", &(0_i32, 0_i32)).await
        };
        match tokio::time::timeout(PATIENCE, press).await {
            Ok(Ok(())) => true,
            // Some have only a menu, and say so in no other way
            Ok(Err(_)) => item.menu.is_none(),
            // It has heard of it, but something keeps it from answering
            Err(_) => true,
        }
    }

    /// What is in the menu of an icon now. It may only just open, or show already.
    pub async fn menu(self, item: Item, opens: bool) -> Vec<Row> {
        let read = async {
            let menu = self.menu_proxy(&item).await?;
            if opens {
                // Those that make their menu only now need to know. Others don't answer this.
                let _: zbus::Result<bool> = menu.call("AboutToShow", &(0_i32,)).await;
            }
            let nothing: &[&str] = &[];
            let layout = menu.call("GetLayout", &(0_i32, -1_i32, nothing)).await?;
            let (_, root): (u32, Layout) = layout;
            zbus::Result::Ok(root.2.iter().filter_map(|row| Row::read(row)).collect())
        };
        match tokio::time::timeout(PATIENCE, read).await {
            Ok(Ok(rows)) => tidy(rows),
            Ok(Err(why)) => {
                eprintln!("The menu of {} can't be read: {why}", item.title);
                Vec::new()
            }
            Err(_) => Vec::new(),
        }
    }

    /// Something whenever the program changes this menu
    pub async fn menu_changes(self, item: Item) -> zbus::Result<impl Stream<Item = ()>> {
        let rule = MatchRule::builder().msg_type(Type::Signal);
        let rule = rule.sender(item.address.program).interface(MENU);
        let rule = rule.path(item.menu.unwrap_or_default()).build()?;
        let changes = MessageStream::for_match_rule(rule, &self.0, None).await?;
        Ok(bus::together(changes.map(|_| ())))
    }

    /// Clicks a row of a menu.
    pub async fn choose(self, item: Item, row: i32) -> Result<(), String> {
        let menu = self
            .menu_proxy(&item)
            .await
            .map_err(|why| why.to_string())?;
        let event = (row, "clicked", Variant::I32(0), 0_u32);
        let told: zbus::Result<()> = menu.call("Event", &event).await;
        told.map_err(|why| why.to_string())
    }

    async fn menu_proxy(&self, item: &Item) -> zbus::Result<Proxy<'static>> {
        let path = item.menu.clone().unwrap_or_default();
        Proxy::new(&self.0, item.address.program.clone(), path, MENU).await
    }
}

impl Row {
    fn read(row: &Variant<'_>) -> Option<Self> {
        let row = match row {
            Variant::Variant(inner) => return Self::read(inner),
            Variant::Structure(row) => row,
            _ => return None,
        };
        let [Variant::I32(id), Variant::Dict(about), Variant::Array(rows)] = row.fields() else {
            return None;
        };
        let about: HashMap<&str, &Variant<'_>> = about
            .iter()
            .filter_map(|(name, value)| match (name, value) {
                (Variant::Str(name), Variant::Variant(value)) => Some((name.as_str(), &**value)),
                (Variant::Str(name), value) => Some((name.as_str(), value)),
                _ => None,
            })
            .collect();
        let words = |name| match about.get(name) {
            Some(Variant::Str(words)) => words.as_str(),
            _ => "",
        };
        let is = |name| !matches!(about.get(name), Some(Variant::Bool(false)));
        if !is("visible") {
            return None;
        }
        let rows: Vec<Self> = rows.iter().filter_map(Self::read).collect();
        let kind = if words("type") == "separator" {
            Kind::Separator
        } else if !rows.is_empty() || words("children-display") == "submenu" {
            Kind::More
        } else if words("toggle-type").is_empty() {
            Kind::Plain
        } else {
            Kind::Mark(matches!(about.get("toggle-state"), Some(Variant::I32(1))))
        };
        Some(Self {
            id: *id,
            kind,
            label: label(words("label")),
            is_enabled: is("enabled"),
            rows,
        })
    }
}

/// The words of a row, without the marks for its key
fn label(words: &str) -> String {
    let mut label = String::with_capacity(words.len());
    let mut signs = words.chars();
    while let Some(sign) = signs.next() {
        if sign == '_' {
            // Two of them are one that is meant
            label.extend(signs.next());
        } else {
            label.push(sign);
        }
    }
    label
}

/// Leaves out lines that have nothing above or below them.
fn tidy(rows: Vec<Row>) -> Vec<Row> {
    let mut tidied: Vec<Row> = Vec::with_capacity(rows.len());
    for mut row in rows {
        let after_line = tidied.last().is_none_or(|row| row.kind == Kind::Separator);
        if row.kind == Kind::Separator && after_line {
            continue;
        }
        row.rows = tidy(row.rows);
        tidied.push(row);
    }
    if tidied.last().is_some_and(|row| row.kind == Kind::Separator) {
        tidied.pop();
    }
    tidied
}

/// Tells about all icons, now and whenever something changes.
pub fn follow() -> impl Stream<Item = Update> {
    let (sender, receiver) = mpsc::unbounded();
    let work = stream::once(async move {
        if let Err(why) = listen(sender).await {
            eprintln!("The status area stays empty: {why}");
        }
    });
    // The work itself has nothing to tell
    stream::select(receiver, work.filter_map(async |()| None))
}

async fn listen(sender: mpsc::UnboundedSender<Update>) -> zbus::Result<()> {
    // It has a connection of its own, since it is asked like any other
    let _watcher = watch().await?;
    let bus = Connection::session().await?;
    let signals = |interface: &'static str| {
        let bus = &bus;
        async move {
            let rule = MatchRule::builder().msg_type(Type::Signal);
            let rule = rule.interface(interface).build()?;
            MessageStream::for_match_rule(rule, bus, None).await
        }
    };
    let owners = DBusProxy::new(&bus).await?;
    let owners = owners
        .receive_name_owner_changed_with_args(&[(0, WATCHER)])
        .await?;
    let mut changes = stream::select(
        stream::select(signals(ITEM).await?, signals(WATCHER).await?).map(|_| false),
        owners.map(|_| true),
    );

    let _ = sender.unbounded_send(Update::Ready(Programs(bus.clone())));
    let mut pictures = HashMap::new();
    greet(&bus).await;
    loop {
        let items = items(&bus, &mut pictures).await;
        if sender.unbounded_send(Update::Items(items)).is_err() {
            return Ok(());
        }
        let Some(mut is_new_watcher) = changes.next().await else {
            return Ok(());
        };
        let pause = tokio::time::sleep(PAUSE);
        tokio::pin!(pause);
        loop {
            tokio::select! {
                () = &mut pause => break,
                Some(is_new) = changes.next() => is_new_watcher |= is_new,
            }
        }
        if is_new_watcher {
            greet(&bus).await;
        }
    }
}

/// Tells the watcher that somebody shows the icons. Some programs have none otherwise.
async fn greet(bus: &Connection) {
    let told = async {
        let watcher = Proxy::new(bus, WATCHER, WATCHER_PATH, WATCHER).await?;
        let name = bus.unique_name().map(ToString::to_string);
        let name = name.unwrap_or_default();
        let register = "RegisterStatusNotifierHost";
        watcher.call::<_, _, ()>(register, &(name,)).await
    };
    let told: zbus::Result<()> = told.await;
    if let Err(why) = told {
        eprintln!("Programs may not show their icons: {why}");
    }
}

type Pictures = HashMap<(String, String), Option<Picture>>;

async fn items(bus: &Connection, pictures: &mut Pictures) -> Vec<Item> {
    let known = properties(bus, WATCHER, WATCHER_PATH, WATCHER).await;
    let known = known.unwrap_or_default();
    let known = known.get("RegisteredStatusNotifierItems").cloned();
    let known = known.and_then(|known| Vec::<String>::try_from(known).ok());
    let addresses = known.unwrap_or_default().into_iter();
    let read = addresses.map(|words| async move {
        let address = Address::of(&words);
        let about = properties(bus, &address.program, &address.path, ITEM);
        let about = tokio::time::timeout(PATIENCE, about).await.ok()?.ok()?;
        Some((address, about))
    });
    let mut items = Vec::new();
    for (address, about) in futures::future::join_all(read).await.into_iter().flatten() {
        items.extend(item(address, &about, pictures).await);
    }
    items
}

async fn properties(
    bus: &Connection,
    program: &str,
    path: &str,
    interface: &str,
) -> zbus::Result<HashMap<String, OwnedVariant>> {
    let of = "org.freedesktop.DBus.Properties";
    let of = Proxy::new(bus, program, path, of).await?;
    of.call("GetAll", &(interface,)).await
}

async fn item_proxy(bus: &Connection, address: &Address) -> zbus::Result<Proxy<'static>> {
    let Address { program, path } = address.clone();
    Proxy::new(bus, program, path, ITEM).await
}

/// None if the program wants its icon hidden
async fn item(
    address: Address,
    about: &HashMap<String, OwnedVariant>,
    pictures: &mut Pictures,
) -> Option<Item> {
    let words = |name: &str| match about.get(name).map(|value| &**value) {
        Some(Variant::Str(words)) => words.as_str().to_owned(),
        Some(Variant::ObjectPath(path)) => path.as_str().to_owned(),
        _ => String::new(),
    };
    let status = words("Status");
    if status == "Passive" {
        return None;
    }
    let calls = status == "NeedsAttention";
    let pick = |usual: &str, calling: &str| {
        let calling = if calls { words(calling) } else { String::new() };
        if calling.is_empty() {
            words(usual)
        } else {
            calling
        }
    };
    let name = pick("IconName", "AttentionIconName");
    let folder = words("IconThemePath");
    let mut picture = None;
    if !name.is_empty() {
        let key = (name.clone(), folder.clone());
        if !pictures.contains_key(&key) {
            // This looks through folders
            let (name, folder) = key.clone();
            let find = move || in_folder(&name, Path::new(&folder)).or_else(|| apps::named(&name));
            let found = tokio::task::spawn_blocking(find).await.ok().flatten();
            pictures.insert(key.clone(), found);
        }
        picture = pictures.get(&key).cloned().flatten();
    }
    let is_symbolic = name.ends_with("-symbolic") && matches!(picture, Some(Picture::Svg(_)));
    if picture.is_none() {
        let calling = about.get("AttentionIconPixmap").filter(|_| calls);
        let drawn = calling.and_then(|drawn| pixels(drawn));
        picture = drawn.or_else(|| pixels(about.get("IconPixmap")?));
    }
    let tip = match about.get("ToolTip").map(|tip| &**tip) {
        Some(Variant::Structure(tip)) => match tip.fields() {
            [_, _, Variant::Str(title), ..] => title.as_str().to_owned(),
            _ => String::new(),
        },
        _ => String::new(),
    };
    // Some have none of these
    let title = [words("Title"), tip, words("Id")];
    let menu = words("Menu");
    Some(Item {
        address,
        title: title
            .into_iter()
            .find(|it| !it.is_empty())
            .unwrap_or_default(),
        picture,
        is_symbolic,
        // Some without a menu name one that doesn't exist
        menu: (menu.len() > 1 && menu != "/NO_DBUSMENU").then_some(menu),
        is_menu: matches!(
            about.get("ItemIsMenu").map(|it| &**it),
            Some(Variant::Bool(true))
        ),
    })
}

/// An icon that a program brings along
fn in_folder(name: &str, folder: &Path) -> Option<Picture> {
    fn look(name: &str, folder: &Path, depth: usize) -> Option<std::path::PathBuf> {
        let entries = fs::read_dir(folder).ok()?.flatten();
        let mut folders = Vec::new();
        for entry in entries {
            let path = entry.path();
            if path.is_dir() {
                folders.push(path);
            } else if path.file_stem().is_some_and(|stem| stem == name) {
                return Some(path);
            }
        }
        if depth == 0 {
            return None;
        }
        // Large ones first, as names of folders go
        folders.sort();
        let mut folders = folders.iter().rev();
        folders.find_map(|folder| look(name, folder, depth - 1))
    }
    if folder.as_os_str().is_empty() || name.contains('/') {
        return None;
    }
    apps::open(&look(name, folder, DEPTH)?)
}

/// The best of the pictures that a program has drawn itself
fn pixels(drawn: &Variant<'_>) -> Option<Picture> {
    let Variant::Array(drawn) = drawn else {
        return None;
    };
    let sizes = drawn.iter().filter_map(|one| {
        let Variant::Structure(one) = one else {
            return None;
        };
        match one.fields() {
            [
                Variant::I32(width),
                Variant::I32(height),
                Variant::Array(bytes),
            ] => Some((*width, *height, bytes)),
            _ => None,
        }
    });
    let best = sizes.min_by_key(|(width, ..)| (*width < SHARP, (*width - SHARP).abs()))?;
    let (width, height, bytes) = best;
    let bytes = bytes.iter().map(|byte| match byte {
        Variant::U8(byte) => *byte,
        _ => 0,
    });
    let bytes = to_rgba(bytes.collect());
    let (width, height) = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    let is_whole = width > 0 && bytes.len() as u64 == u64::from(width) * u64::from(height) * 4;
    is_whole.then(|| Picture::Image(image::Handle::from_rgba(width, height, bytes)))
}

/// They come with the opacity first
fn to_rgba(mut bytes: Vec<u8>) -> Vec<u8> {
    for pixel in bytes.as_chunks_mut::<4>().0 {
        pixel.rotate_left(1);
    }
    bytes
}

/// The list of icons, for a session that has no other
#[derive(Default)]
struct Watcher {
    /// Each with the name of its program on the bus, which goes away with it
    items: Vec<(String, String)>,
    has_host: bool,
}

#[zbus::interface(name = "org.kde.StatusNotifierWatcher")]
impl Watcher {
    async fn register_status_notifier_item(
        &mut self,
        service: &str,
        #[zbus(header)] header: Header<'_>,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        let sender = header.sender().map(ToString::to_string);
        let sender = sender.unwrap_or_default();
        // Some tell only the path, and others only their name
        let item = if service.starts_with('/') {
            format!("{sender}{service}")
        } else {
            format!("{service}{ITEM_PATH}")
        };
        if self.items.iter().any(|(known, _)| *known == item) {
            return Ok(());
        }
        self.items.push((item.clone(), sender));
        Self::status_notifier_item_registered(&emitter, &item).await?;
        Ok(())
    }

    async fn register_status_notifier_host(
        &mut self,
        _service: &str,
        #[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
    ) -> fdo::Result<()> {
        self.has_host = true;
        Self::status_notifier_host_registered(&emitter).await?;
        Ok(())
    }

    #[zbus(property)]
    fn registered_status_notifier_items(&self) -> Vec<String> {
        self.items.iter().map(|(item, _)| item.clone()).collect()
    }

    #[zbus(property)]
    fn is_status_notifier_host_registered(&self) -> bool {
        self.has_host
    }

    #[zbus(property)]
    #[expect(clippy::unused_self, reason = "an interface has only methods")]
    fn protocol_version(&self) -> i32 {
        0
    }

    #[zbus(signal)]
    async fn status_notifier_item_registered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_item_unregistered(
        emitter: &SignalEmitter<'_>,
        service: &str,
    ) -> zbus::Result<()>;

    #[zbus(signal)]
    async fn status_notifier_host_registered(emitter: &SignalEmitter<'_>) -> zbus::Result<()>;
}

/// Offers to be the watcher. If there is one, this takes over when that one ends.
async fn watch() -> zbus::Result<Connection> {
    let bus = Connection::session().await?;
    bus.object_server()
        .at(WATCHER_PATH, Watcher::default())
        .await?;
    let mut gone = DBusProxy::new(&bus)
        .await?
        .receive_name_owner_changed()
        .await?;
    bus.request_name_with_flags(WATCHER, RequestNameFlags::ALLOW_REPLACEMENT)
        .await?;
    let watcher = bus.clone();
    tokio::spawn(async move {
        while let Some(change) = gone.next().await {
            let Ok(change) = change.args() else {
                continue;
            };
            if change.new_owner().is_none()
                && let Err(why) = forget(&watcher, change.name()).await
            {
                eprintln!("An icon may stay without its program: {why}");
            }
        }
    });
    Ok(bus)
}

/// Takes away the icons of a program that is gone.
async fn forget(bus: &Connection, program: &str) -> zbus::Result<()> {
    let server = bus.object_server();
    let watcher = server.interface::<_, Watcher>(WATCHER_PATH).await?;
    let gone: Vec<_> = {
        let mut known = watcher.get_mut().await;
        let gone = known.items.extract_if(.., |(_, sender)| sender == program);
        gone.collect()
    };
    for (item, _) in gone {
        Watcher::status_notifier_item_unregistered(watcher.signal_emitter(), &item).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_programs_in_the_list() {
        let ayatana = Address::of(":1.42/org/ayatana/NotificationItem/steam");
        assert_eq!(ayatana.program, ":1.42");
        assert_eq!(ayatana.path, "/org/ayatana/NotificationItem/steam");
        assert_eq!(Address::of("org.kde.item-2-1").path, ITEM_PATH);
    }

    #[test]
    fn leaves_out_the_marks_for_keys() {
        assert_eq!(label("_Quit"), "Quit");
        assert_eq!(label("snake__case"), "snake_case");
    }

    #[test]
    fn leaves_out_lines_without_neighbours() {
        let row = |kind| Row {
            id: 1,
            kind,
            label: String::new(),
            is_enabled: true,
            rows: Vec::new(),
        };
        let (line, plain) = (Kind::Separator, Kind::Plain);
        let rows = [line, plain, line, line, plain, line].map(row);
        let kinds: Vec<_> = tidy(rows.into()).into_iter().map(|row| row.kind).collect();
        assert_eq!(kinds, [plain, line, plain]);
    }

    #[test]
    fn puts_the_opacity_last() {
        assert_eq!(to_rgba(vec![4, 1, 2, 3]), [1, 2, 3, 4]);
    }
}
