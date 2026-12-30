//! Workspaces and the windows on them, as the compositor tells, and asking it to go to one.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    thread,
};

use cosmic_protocols::{
    toplevel_info::v1::client::{
        zcosmic_toplevel_handle_v1::{self, ZcosmicToplevelHandleV1},
        zcosmic_toplevel_info_v1::{self, ZcosmicToplevelInfoV1},
    },
    toplevel_management::v1::client::zcosmic_toplevel_manager_v1::ZcosmicToplevelManagerV1,
    workspace::v2::client::{
        zcosmic_workspace_handle_v2::{self, TilingState, ZcosmicWorkspaceHandleV2},
        zcosmic_workspace_manager_v2::ZcosmicWorkspaceManagerV2,
    },
};
use futures::{Stream, channel::mpsc};
use iced::Rectangle;
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum,
    backend::ObjectId,
    delegate_noop, event_created_child,
    globals::{GlobalList, GlobalListContents, registry_queue_init},
    protocol::{
        wl_output::{self, WlOutput},
        wl_registry::{self, WlRegistry},
        wl_seat::WlSeat,
    },
};
use wayland_protocols::ext::{
    foreign_toplevel_list::v1::client::{
        ext_foreign_toplevel_handle_v1::{self, ExtForeignToplevelHandleV1},
        ext_foreign_toplevel_list_v1::{self, ExtForeignToplevelListV1},
    },
    workspace::v1::client::{
        ext_workspace_group_handle_v1::{self, ExtWorkspaceGroupHandleV1},
        ext_workspace_handle_v1::{self, ExtWorkspaceHandleV1},
        ext_workspace_manager_v1::{self, ExtWorkspaceManagerV1},
    },
};

/// Everything at one moment
#[derive(Debug, Clone, Default)]
pub struct Desk {
    /// In their order
    pub workspaces: Vec<Workspace>,
    /// In the order in which they were opened
    pub windows: Vec<Window>,
    /// The names of the displays with their size
    pub displays: HashMap<String, (f32, f32)>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Workspace {
    pub id: ObjectId,
    pub name: String,
    /// The displays that it can be on
    pub displays: Vec<String>,
    pub is_active: bool,
    pub is_urgent: bool,
    pub is_tiled: bool,
    place: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Window {
    pub id: ObjectId,
    /// The same on every connection to the compositor
    pub identifier: String,
    pub title: String,
    pub app: String,
    pub workspaces: Vec<ObjectId>,
    /// Where it is on each display
    pub areas: HashMap<String, Rectangle>,
    pub is_active: bool,
    pub is_maximized: bool,
    pub is_minimized: bool,
    pub is_full_screen: bool,
}

/// What to ask of the compositor
#[derive(Debug, Clone, PartialEq)]
pub enum Wish {
    Go(ObjectId),
    /// Brings a window to the front, and its workspace too
    Show(ObjectId),
    Close(ObjectId),
    /// Puts a window out of sight. `Show` brings it back.
    Hide(ObjectId),
    Tile(ObjectId, bool),
}

impl Desk {
    /// Whether nobody could tell them apart in a panel. The title of a window counts only while it
    /// is in use and `titles` is on, and where windows are only if `areas` is.
    pub fn looks_like(&self, other: &Self, titles: bool, areas: bool) -> bool {
        let is_alike = |(one, other): (&Window, &Window)| {
            let title = !titles || !other.is_active || one.title == other.title;
            let area = !areas || one.areas == other.areas;
            title
                && area
                && one.id == other.id
                && one.app == other.app
                && one.workspaces == other.workspaces
                && (one.is_active, one.is_maximized) == (other.is_active, other.is_maximized)
                && one.is_minimized == other.is_minimized
        };
        self.workspaces == other.workspaces
            && self.windows.len() == other.windows.len()
            && self.windows.iter().zip(&other.windows).all(is_alike)
    }

    /// The workspaces of a display
    pub fn on<'a>(&'a self, display: &'a str) -> impl Iterator<Item = &'a Workspace> {
        let is_there = move |workspace: &&'a Workspace| {
            // Until the display is known, all of them are better than none
            display.is_empty() || workspace.displays.iter().any(|name| name == display)
        };
        self.workspaces.iter().filter(is_there)
    }

    /// The windows of a workspace that can be seen on it
    pub fn windows_on<'a>(&'a self, workspace: &'a ObjectId) -> impl Iterator<Item = &'a Window> {
        let is_there =
            |window: &&'a Window| !window.is_minimized && window.workspaces.contains(workspace);
        self.windows.iter().filter(is_there)
    }

    pub fn active_on<'a>(&'a self, display: &'a str) -> Option<&'a Workspace> {
        self.on(display).find(|workspace| workspace.is_active)
    }
}

/// Asks the compositor for things. It can be copied freely.
#[derive(Debug, Clone)]
pub struct Asking {
    connection: Connection,
    known: Arc<Mutex<Known>>,
}

impl Asking {
    pub fn ask(&self, wish: &Wish) {
        let known = lock(&self.known);
        match wish {
            Wish::Go(id) => {
                if let Some(space) = known.spaces.iter().find(|space| space.handle.id() == *id) {
                    space.handle.activate();
                }
                if let Some(manager) = &known.manager {
                    manager.commit();
                }
            }
            Wish::Tile(id, is_tiled) => {
                let space = known.spaces.iter().find(|space| space.handle.id() == *id);
                if let Some(cosmic) = space.and_then(|space| space.cosmic.as_ref()) {
                    cosmic.set_tiling_state(if *is_tiled {
                        TilingState::TilingEnabled
                    } else {
                        TilingState::FloatingOnly
                    });
                }
                if let Some(manager) = &known.manager {
                    manager.commit();
                }
            }
            Wish::Show(id) => {
                if let (Some(manager), Some(seat), Some(handle)) =
                    (&known.windows, &known.seat, known.cosmic_window(id))
                {
                    manager.activate(handle, seat);
                }
            }
            Wish::Hide(id) => {
                if let (Some(manager), Some(handle)) = (&known.windows, known.cosmic_window(id)) {
                    manager.set_minimized(handle);
                }
            }
            Wish::Close(id) => {
                if let (Some(manager), Some(handle)) = (&known.windows, known.cosmic_window(id)) {
                    manager.close(handle);
                }
            }
        }
        if let Err(why) = self.connection.flush() {
            eprintln!("The compositor can't be asked: {why}");
        }
    }
}

#[derive(Debug, Clone)]
pub enum Update {
    /// Comes first
    Ready(Asking),
    Desk(Desk),
}

/// Tells about all workspaces and windows, now and whenever something changes.
pub fn follow() -> impl Stream<Item = Update> {
    let (sender, receiver) = mpsc::unbounded();
    thread::spawn(move || {
        if let Err(why) = listen(sender) {
            eprintln!("Workspaces and windows stay unknown: {why}");
        }
    });
    receiver
}

fn listen(sender: mpsc::UnboundedSender<Update>) -> Result<(), Box<dyn std::error::Error>> {
    let connection = Connection::connect_to_env()?;
    let (globals, mut events): (_, EventQueue<Listener>) = registry_queue_init(&connection)?;
    let queue = events.handle();
    let known = Arc::new(Mutex::new(Known::bind(&globals, &queue)?));
    let mut listener = Listener { known, sender };
    let asking = Asking {
        connection: connection.clone(),
        known: Arc::clone(&listener.known),
    };
    listener.send(Update::Ready(asking));
    // The first one with everything, and then the names of the displays
    events.roundtrip(&mut listener)?;
    while !listener.sender.is_closed() {
        listener.tell();
        events.blocking_dispatch(&mut listener)?;
    }
    Ok(())
}

fn lock(known: &Mutex<Known>) -> MutexGuard<'_, Known> {
    known.lock().unwrap_or_else(PoisonError::into_inner)
}

struct Listener {
    known: Arc<Mutex<Known>>,
    sender: mpsc::UnboundedSender<Update>,
}

impl Listener {
    fn send(&self, update: Update) {
        // If nobody listens any more, this ends anyway
        let _ = self.sender.unbounded_send(update);
    }

    /// Says what has changed, once all of it has arrived.
    fn tell(&self) {
        let mut known = lock(&self.known);
        if std::mem::take(&mut known.has_news) {
            let desk = known.desk();
            drop(known);
            self.send(Update::Desk(desk));
        }
    }
}

/// What the compositor has told so far, with what it takes to ask for something
#[derive(Debug, Default)]
struct Known {
    manager: Option<ExtWorkspaceManagerV1>,
    cosmic_manager: Option<ZcosmicWorkspaceManagerV2>,
    info: Option<ZcosmicToplevelInfoV1>,
    windows: Option<ZcosmicToplevelManagerV1>,
    seat: Option<WlSeat>,
    outputs: Vec<Output>,
    groups: Vec<Group>,
    spaces: Vec<Space>,
    tops: Vec<Top>,
    has_news: bool,
}

#[derive(Debug)]
struct Output {
    global: u32,
    handle: WlOutput,
    name: String,
    size: (i32, i32),
    is_turned: bool,
    scale: i32,
}

#[derive(Debug)]
struct Group {
    handle: ExtWorkspaceGroupHandleV1,
    outputs: Vec<ObjectId>,
    spaces: Vec<ObjectId>,
}

#[derive(Debug)]
struct Space {
    handle: ExtWorkspaceHandleV1,
    cosmic: Option<ZcosmicWorkspaceHandleV2>,
    name: String,
    place: Vec<u32>,
    state: ext_workspace_handle_v1::State,
    is_tiled: bool,
}

#[derive(Debug)]
struct Top {
    handle: ExtForeignToplevelHandleV1,
    cosmic: Option<ZcosmicToplevelHandleV1>,
    identifier: String,
    title: String,
    app: String,
    spaces: Vec<ObjectId>,
    areas: HashMap<ObjectId, Rectangle>,
    state: Vec<u32>,
}

impl Known {
    fn bind(
        globals: &GlobalList,
        queue: &QueueHandle<Listener>,
    ) -> Result<Self, wayland_client::globals::BindError> {
        let mut known = Self {
            seat: globals.bind(queue, 1..=1, ()).ok(),
            // Before what refers to them
            cosmic_manager: globals.bind(queue, 1..=2, ()).ok(),
            info: globals.bind(queue, 2..=3, ()).ok(),
            windows: globals.bind(queue, 1..=4, ()).ok(),
            ..Self::default()
        };
        for global in globals.contents().clone_list() {
            if global.interface == WlOutput::interface().name {
                let version = global.version.min(4);
                let handle = globals.registry().bind(global.name, version, queue, ());
                known.add_output(global.name, handle);
            }
        }
        known.manager = Some(globals.bind(queue, 1..=1, ())?);
        let _: ExtForeignToplevelListV1 = globals.bind(queue, 1..=1, ())?;
        Ok(known)
    }

    fn add_output(&mut self, global: u32, handle: WlOutput) {
        self.outputs.push(Output {
            global,
            handle,
            name: String::new(),
            size: (0, 0),
            is_turned: false,
            scale: 1,
        });
    }

    fn output_name(&self, id: &ObjectId) -> Option<&String> {
        let mut outputs = self.outputs.iter();
        let output = outputs.find(|output| output.handle.id() == *id)?;
        Some(&output.name)
    }

    fn cosmic_window(&self, id: &ObjectId) -> Option<&ZcosmicToplevelHandleV1> {
        let mut tops = self.tops.iter();
        tops.find(|top| top.handle.id() == *id)?.cosmic.as_ref()
    }

    fn desk(&self) -> Desk {
        let mut workspaces: Vec<Workspace> = self
            .spaces
            .iter()
            .filter(|space| !space.state.contains(ext_workspace_handle_v1::State::Hidden))
            .map(|space| {
                let id = space.handle.id();
                let groups = self
                    .groups
                    .iter()
                    .filter(|group| group.spaces.contains(&id));
                let outputs = groups.flat_map(|group| &group.outputs);
                Workspace {
                    name: space.name.clone(),
                    displays: outputs
                        .filter_map(|output| self.output_name(output).cloned())
                        .collect(),
                    is_active: space.state.contains(ext_workspace_handle_v1::State::Active),
                    is_urgent: space.state.contains(ext_workspace_handle_v1::State::Urgent),
                    is_tiled: space.is_tiled,
                    place: space.place.clone(),
                    id,
                }
            })
            .collect();
        workspaces.sort_by(|one, other| one.place.cmp(&other.place));
        let is = |top: &Top, state: zcosmic_toplevel_handle_v1::State| {
            top.state.contains(&(state as u32))
        };
        let windows = self.tops.iter().map(|top| Window {
            id: top.handle.id(),
            identifier: top.identifier.clone(),
            title: top.title.clone(),
            app: top.app.clone(),
            workspaces: top.spaces.clone(),
            areas: top
                .areas
                .iter()
                .filter_map(|(output, area)| Some((self.output_name(output)?.clone(), *area)))
                .collect(),
            is_active: is(top, zcosmic_toplevel_handle_v1::State::Activated),
            is_maximized: is(top, zcosmic_toplevel_handle_v1::State::Maximized),
            is_minimized: is(top, zcosmic_toplevel_handle_v1::State::Minimized),
            is_full_screen: is(top, zcosmic_toplevel_handle_v1::State::Fullscreen),
        });
        let displays = self.outputs.iter().map(|output| {
            let (width, height) = if output.is_turned {
                (output.size.1, output.size.0)
            } else {
                output.size
            };
            let scale = output.scale.max(1) as f32;
            let size = (width as f32 / scale, height as f32 / scale);
            (output.name.clone(), size)
        });
        Desk {
            workspaces,
            windows: windows.collect(),
            displays: displays.collect(),
        }
    }
}

/// The numbers in an array from the compositor
fn numbers(bytes: &[u8]) -> Vec<u32> {
    let (numbers, _) = bytes.as_chunks();
    numbers.iter().copied().map(u32::from_ne_bytes).collect()
}

impl Dispatch<WlRegistry, GlobalListContents> for Listener {
    fn event(
        listener: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &GlobalListContents,
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let mut known = lock(&listener.known);
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == WlOutput::interface().name => {
                let handle = registry.bind(name, version.min(4), queue, ());
                known.add_output(name, handle);
            }
            wl_registry::Event::GlobalRemove { name } => {
                known.outputs.retain(|output| output.global != name);
                known.has_news = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<WlOutput, ()> for Listener {
    fn event(
        listener: &mut Self,
        handle: &WlOutput,
        event: wl_output::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let mut known = lock(&listener.known);
        let mut outputs = known.outputs.iter_mut();
        let Some(output) = outputs.find(|output| output.handle == *handle) else {
            return;
        };
        match event {
            wl_output::Event::Name { name } => output.name = name,
            wl_output::Event::Scale { factor } => output.scale = factor,
            wl_output::Event::Geometry {
                transform: WEnum::Value(transform),
                ..
            } => {
                use wl_output::Transform;
                output.is_turned = matches!(
                    transform,
                    Transform::_90 | Transform::_270 | Transform::Flipped90 | Transform::Flipped270
                );
            }
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) => output.size = (width, height),
            wl_output::Event::Done => known.has_news = true,
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceManagerV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &ExtWorkspaceManagerV1,
        event: ext_workspace_manager_v1::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let mut known = lock(&listener.known);
        match event {
            ext_workspace_manager_v1::Event::WorkspaceGroup { workspace_group } => {
                known.groups.push(Group {
                    handle: workspace_group,
                    outputs: Vec::new(),
                    spaces: Vec::new(),
                });
            }
            ext_workspace_manager_v1::Event::Workspace { workspace } => {
                let manager = known.cosmic_manager.as_ref();
                // Only the second version can tell about a workspace of this kind
                let cosmic = manager
                    .filter(|manager| manager.version() >= 2)
                    .map(|manager| manager.get_cosmic_workspace(&workspace, queue, workspace.id()));
                known.spaces.push(Space {
                    handle: workspace,
                    cosmic,
                    name: String::new(),
                    place: Vec::new(),
                    state: ext_workspace_handle_v1::State::empty(),
                    is_tiled: false,
                });
            }
            ext_workspace_manager_v1::Event::Done => known.has_news = true,
            _ => {}
        }
    }

    event_created_child!(Listener, ExtWorkspaceManagerV1, [
        ext_workspace_manager_v1::EVT_WORKSPACE_GROUP_OPCODE => (ExtWorkspaceGroupHandleV1, ()),
        ext_workspace_manager_v1::EVT_WORKSPACE_OPCODE => (ExtWorkspaceHandleV1, ()),
    ]);
}

impl Dispatch<ExtWorkspaceGroupHandleV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        handle: &ExtWorkspaceGroupHandleV1,
        event: ext_workspace_group_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_group_handle_v1::Event;
        let mut known = lock(&listener.known);
        if matches!(event, Event::Removed) {
            known.groups.retain(|group| group.handle != *handle);
            handle.destroy();
            return;
        }
        let mut groups = known.groups.iter_mut();
        let Some(group) = groups.find(|group| group.handle == *handle) else {
            return;
        };
        match event {
            Event::OutputEnter { output } => group.outputs.push(output.id()),
            Event::OutputLeave { output } => group.outputs.retain(|other| *other != output.id()),
            Event::WorkspaceEnter { workspace } => group.spaces.push(workspace.id()),
            Event::WorkspaceLeave { workspace } => {
                group.spaces.retain(|other| *other != workspace.id());
            }
            _ => {}
        }
    }
}

impl Dispatch<ExtWorkspaceHandleV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        handle: &ExtWorkspaceHandleV1,
        event: ext_workspace_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_workspace_handle_v1::Event;
        let mut known = lock(&listener.known);
        let mut spaces = known.spaces.iter_mut();
        let Some(index) = spaces.position(|space| space.handle == *handle) else {
            return;
        };
        match event {
            Event::Name { name } => known.spaces[index].name = name,
            Event::Coordinates { coordinates } => {
                known.spaces[index].place = numbers(&coordinates);
            }
            Event::State {
                state: WEnum::Value(state),
            } => known.spaces[index].state = state,
            Event::Removed => {
                if let Some(cosmic) = known.spaces.remove(index).cosmic {
                    cosmic.destroy();
                }
                handle.destroy();
            }
            _ => {}
        }
    }
}

impl Dispatch<ZcosmicWorkspaceHandleV2, ObjectId> for Listener {
    fn event(
        listener: &mut Self,
        _: &ZcosmicWorkspaceHandleV2,
        event: zcosmic_workspace_handle_v2::Event,
        id: &ObjectId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let zcosmic_workspace_handle_v2::Event::TilingState {
            state: WEnum::Value(state),
        } = event
        {
            let mut known = lock(&listener.known);
            let mut spaces = known.spaces.iter_mut();
            if let Some(space) = spaces.find(|space| space.handle.id() == *id) {
                space.is_tiled = state == TilingState::TilingEnabled;
                known.has_news = true;
            }
        }
    }
}

impl Dispatch<ExtForeignToplevelListV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &ExtForeignToplevelListV1,
        event: ext_foreign_toplevel_list_v1::Event,
        (): &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        if let ext_foreign_toplevel_list_v1::Event::Toplevel { toplevel } = event {
            let mut known = lock(&listener.known);
            let info = known.info.as_ref();
            let cosmic = info.map(|info| info.get_cosmic_toplevel(&toplevel, queue, toplevel.id()));
            known.tops.push(Top {
                handle: toplevel,
                cosmic,
                identifier: String::new(),
                title: String::new(),
                app: String::new(),
                spaces: Vec::new(),
                areas: HashMap::new(),
                state: Vec::new(),
            });
        }
    }

    event_created_child!(Listener, ExtForeignToplevelListV1, [
        ext_foreign_toplevel_list_v1::EVT_TOPLEVEL_OPCODE => (ExtForeignToplevelHandleV1, ()),
    ]);
}

impl Dispatch<ExtForeignToplevelHandleV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        handle: &ExtForeignToplevelHandleV1,
        event: ext_foreign_toplevel_handle_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use ext_foreign_toplevel_handle_v1::Event;
        let mut known = lock(&listener.known);
        let mut tops = known.tops.iter();
        let Some(index) = tops.position(|top| top.handle == *handle) else {
            return;
        };
        match event {
            Event::Title { title } => known.tops[index].title = title,
            Event::Identifier { identifier } => known.tops[index].identifier = identifier,
            Event::AppId { app_id } => known.tops[index].app = app_id,
            Event::Done => known.has_news = true,
            Event::Closed => {
                if let Some(cosmic) = known.tops.remove(index).cosmic {
                    cosmic.destroy();
                }
                handle.destroy();
                known.has_news = true;
            }
            _ => {}
        }
    }
}

impl Dispatch<ZcosmicToplevelInfoV1, ()> for Listener {
    fn event(
        listener: &mut Self,
        _: &ZcosmicToplevelInfoV1,
        event: zcosmic_toplevel_info_v1::Event,
        (): &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if matches!(event, zcosmic_toplevel_info_v1::Event::Done) {
            lock(&listener.known).has_news = true;
        }
    }

    // Only the first version makes these by itself
    event_created_child!(Listener, ZcosmicToplevelInfoV1, [
        zcosmic_toplevel_info_v1::EVT_TOPLEVEL_OPCODE => (ZcosmicToplevelHandleV1, ObjectId::null()),
    ]);
}

impl Dispatch<ZcosmicToplevelHandleV1, ObjectId> for Listener {
    fn event(
        listener: &mut Self,
        _: &ZcosmicToplevelHandleV1,
        event: zcosmic_toplevel_handle_v1::Event,
        id: &ObjectId,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        use zcosmic_toplevel_handle_v1::Event;
        let mut known = lock(&listener.known);
        let mut tops = known.tops.iter_mut();
        let Some(top) = tops.find(|top| top.handle.id() == *id) else {
            return;
        };
        match event {
            Event::ExtWorkspaceEnter { workspace } => top.spaces.push(workspace.id()),
            Event::ExtWorkspaceLeave { workspace } => {
                top.spaces.retain(|other| *other != workspace.id());
            }
            Event::OutputLeave { output } => {
                top.areas.remove(&output.id());
            }
            Event::State { state } => top.state = numbers(&state),
            Event::Geometry {
                output,
                x,
                y,
                width,
                height,
            } => {
                let area = [x, y, width, height].map(|number| number as f32);
                let area = Rectangle {
                    x: area[0],
                    y: area[1],
                    width: area[2],
                    height: area[3],
                };
                top.areas.insert(output.id(), area);
            }
            _ => {}
        }
    }
}

delegate_noop!(Listener: ignore WlSeat);
delegate_noop!(Listener: ignore ZcosmicWorkspaceManagerV2);
delegate_noop!(Listener: ignore ZcosmicToplevelManagerV1);
