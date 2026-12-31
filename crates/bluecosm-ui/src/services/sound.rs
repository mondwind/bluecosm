//! Volumes, devices and what plays, through COSMIC's own sound service.

use std::{
    collections::BTreeMap,
    time::{Duration, Instant},
};

use cosmic_settings_audio_client::{
    self as audio, Availability, CosmicAudioProxy, Event, PlaybackInfo, ProfileInfo, RouteInfo,
};
use futures::{SinkExt, Stream, StreamExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::services::listen::OWN_SOUND;
use bluecosm_core::config::Setting;

const SOUND: &str = "com.system76.CosmicAudio";
/// How long the service may still report a volume from before the last change
const ECHO: Duration = Duration::from_millis(250);
/// The balance in the middle, from 0 for left to twice this for right
pub const MIDDLE: u32 = 100;

#[derive(Debug, Clone)]
pub enum Update {
    /// The service is there, and takes commands through this.
    Connected(UnboundedSender<Command>),
    Event(Event),
    Disconnected,
}

/// What the service should do, mostly with the number of a device or an app
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Command {
    Volume(u32, u32),
    Balance(u32, u32),
    Mute(u32, bool),
    Choose(u32),
    /// An app, and the output that it plays on
    PlayOn(u32, u32),
    /// A sound card, and its profile
    Profile(u32, u32),
    Plug(Plug),
}

/// One of the places to plug something into, or the speakers next to it
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plug {
    card: u32,
    /// The part of the card that several of them share
    part: u32,
    route: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Output,
    Input,
}

impl Direction {
    /// Whether the volume goes up to 150 %, with COSMIC's defaults
    pub const fn amplified(self) -> Setting<bool> {
        match self {
            Self::Output => Setting::new(SOUND, "amplification_sink", true),
            Self::Input => Setting::new(SOUND, "amplification_source", false),
        }
    }
}

#[derive(Debug, Default)]
pub struct Sound {
    nodes: BTreeMap<u32, Node>,
    cards: BTreeMap<u32, Card>,
    output: Option<u32>,
    input: Option<u32>,
    commands: Option<UnboundedSender<Command>>,
    /// The last volume that was asked for here
    asked: Option<(u32, Instant)>,
}

/// Something with a volume
#[derive(Debug, Default)]
pub struct Node {
    /// What it is, once the service has said so
    kind: Option<Kind>,
    pub volume: u32,
    pub muted: bool,
    balance: Option<f32>,
    /// The output that an app plays on, if it is a certain one
    plays_on: Option<u32>,
}

#[derive(Debug)]
enum Kind {
    Device(Device),
    App(PlaybackInfo),
}

#[derive(Debug)]
struct Device {
    direction: Direction,
    /// The name that programs use
    id: String,
    name: String,
    profile: String,
    /// The sound card, and the part of it
    card: Option<(u32, u32)>,
}

#[derive(Debug, Default)]
struct Card {
    name: String,
    icon: String,
    /// Speakers, sockets and microphones
    routes: BTreeMap<u32, RouteInfo>,
    active_routes: BTreeMap<u32, RouteInfo>,
    profiles: BTreeMap<u32, ProfileInfo>,
    profile: Option<ProfileInfo>,
}

/// Where sound comes from the output in use
#[derive(Debug, Clone, PartialEq)]
pub struct Spot {
    device: u32,
    plug: Option<Plug>,
    pub kind: SpotKind,
    pub name: String,
    /// Whether people know it by its name, unlike what is built in
    pub has_name: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpotKind {
    Speakers,
    Headphones,
    Display,
    Other,
}

impl Spot {
    /// What to call it: “the speakers”, or the name of a device
    pub fn title(&self) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        match self.kind {
            _ if self.has_name => Cow::Borrowed(&self.name),
            SpotKind::Speakers => Cow::Owned(crate::fl!("common-sound-speakers")),
            SpotKind::Headphones => Cow::Owned(crate::fl!("common-sound-headphones")),
            SpotKind::Display => Cow::Owned(crate::fl!("common-sound-display")),
            SpotKind::Other => Cow::Borrowed(&self.name),
        }
    }

    /// The same after “Use”
    pub fn short_title(&self) -> std::borrow::Cow<'_, str> {
        use std::borrow::Cow;
        match self.title() {
            Cow::Borrowed(title) => Cow::Borrowed(title.strip_prefix("the ").unwrap_or(title)),
            Cow::Owned(title) => {
                let stripped = title
                    .strip_prefix("the ")
                    .or_else(|| title.strip_prefix("die "))
                    .or_else(|| title.strip_prefix("der "));
                match stripped {
                    Some(rest) => Cow::Owned(rest.to_owned()),
                    None => Cow::Owned(title),
                }
            }
        }
    }

    /// What to say once it is unplugged
    pub fn gone(&self) -> String {
        if self.kind == SpotKind::Headphones {
            return crate::fl!("common-sound-headphones-gone");
        }
        let short = self.short_title();
        let mut letters = short.chars();
        let first = letters.next().into_iter().flat_map(char::to_uppercase);
        let title: String = first.chain(letters).collect();
        crate::fl!("common-sound-device-gone", title = title.as_str())
    }
}

impl Node {
    fn device(&self) -> Option<&Device> {
        match &self.kind {
            Some(Kind::Device(device)) => Some(device),
            _ => None,
        }
    }

    /// How far to one side it is, where `MIDDLE` is both sides alike
    pub fn balance(&self) -> u32 {
        let balance = self.balance.unwrap_or(1.0);
        (balance * MIDDLE as f32).round() as u32
    }
}

/// An app that plays something
pub struct App<'a> {
    pub id: u32,
    pub info: &'a PlaybackInfo,
    pub node: &'a Node,
}

impl<'a> App<'a> {
    pub fn name(&self) -> &'a str {
        let names = [
            &self.info.application_name,
            &self.info.application_id,
            &self.info.media_name,
        ];
        let mut names = names.into_iter().flatten().map(String::as_str);
        names
            .find(|name| !name.is_empty())
            .unwrap_or(&self.info.node_name)
    }

    /// What it plays, if it says so
    pub fn title(&self) -> Option<&'a str> {
        let title = self.info.media_name.as_deref()?;
        (!title.is_empty() && title != self.name()).then_some(title)
    }
}

/// A sound card and what it can do
pub struct Profiles<'a> {
    pub card: u32,
    pub name: &'a str,
    /// Their numbers and names, and whether each is the one in use
    pub all: Vec<(u32, &'a str, bool)>,
}

impl Card {
    fn is_there(&self, route: &RouteInfo) -> bool {
        // What has just been unplugged may still count as active, so ask the list
        let known = self.routes.get(&route.index).unwrap_or(route);
        known.availability != Availability::No
    }

    /// The speakers or the socket that this part of the card uses
    fn route(&self, direction: Direction, part: u32) -> Option<&RouteInfo> {
        let fits = |route: &&RouteInfo| {
            let output = direction == Direction::Output;
            route.is_sink == output && route.devices.contains(&part) && self.is_there(route)
        };
        let mut active = self.active_routes.values();
        active
            .find(fits)
            .or_else(|| self.routes.values().find(fits))
    }

    /// Whether all sockets for this part are empty
    fn is_unplugged(&self, direction: Direction, part: u32) -> bool {
        let output = direction == Direction::Output;
        let mut routes = self.routes.values();
        routes.any(|route| route.is_sink == output && route.devices.contains(&part))
            && self.route(direction, part).is_none()
    }
}

/// Shortens names of sound cards the way COSMIC does.
fn shorten(name: &str) -> String {
    let short = name
        .replace("High Definition", "HD")
        .replace("DisplayPort", "DP")
        .replace("Controller", "");
    short.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Sound {
    pub fn apply(&mut self, update: Update) {
        match update {
            Update::Connected(commands) => {
                *self = Self {
                    commands: Some(commands),
                    ..Self::default()
                };
            }
            Update::Disconnected => *self = Self::default(),
            Update::Event(event) => self.hear(event),
        }
    }

    fn hear(&mut self, event: Event) {
        match event {
            Event::Node(id, node) => {
                let device = Device {
                    direction: if node.is_sink {
                        Direction::Output
                    } else {
                        Direction::Input
                    },
                    name: if node.description.is_empty() {
                        node.name.clone()
                    } else {
                        shorten(&node.description)
                    },
                    id: node.name,
                    profile: node.device_profile_description,
                    card: node.device_id.zip(node.card_profile_device),
                };
                self.nodes.entry(id).or_default().kind = Some(Kind::Device(device));
            }
            Event::Playback(id, info) => {
                self.nodes.entry(id).or_default().kind = Some(Kind::App(info));
            }
            Event::PlaybackTarget(id, output) => {
                self.nodes.entry(id).or_default().plays_on = output;
            }
            Event::NodeVolume(id, volume, balance) => {
                let own = self.asked;
                if own.is_some_and(|(asked, when)| asked == id && when.elapsed() < ECHO) {
                    return;
                }
                let node = self.nodes.entry(id).or_default();
                (node.volume, node.balance) = (volume, balance);
            }
            Event::NodeMute(id, muted) => self.nodes.entry(id).or_default().muted = muted,
            Event::DefaultSink(id) => self.output = Some(id),
            Event::DefaultSource(id) => self.input = Some(id),
            Event::RemoveNode(id) => {
                self.nodes.remove(&id);
                for node in self.nodes.values_mut() {
                    node.plays_on.take_if(|output| *output == id);
                }
            }
            Event::Device(id, device) => {
                let card = self.cards.entry(id).or_default();
                card.name = shorten(&device.description);
                card.icon = device.icon_name;
            }
            Event::RemoveDevice(id) => {
                self.cards.remove(&id);
            }
            Event::Route(id, index, route) => {
                let card = self.cards.entry(id).or_default();
                card.routes.insert(index, route);
            }
            Event::ActiveRoute(id, _, route) => {
                // One is active for each part of the card
                let card = self.cards.entry(id).or_default();
                card.active_routes.insert(route.device, route);
            }
            Event::Profile(id, index, profile) => {
                let card = self.cards.entry(id).or_default();
                card.profiles.insert(index, profile);
            }
            Event::ActiveProfile(id, profile) => {
                self.cards.entry(id).or_default().profile = Some(profile);
            }
            Event::MonoAudio(_) | Event::Unknown => {}
        }
    }

    pub fn is_connected(&self) -> bool {
        self.commands.is_some()
    }

    fn chosen(&self, direction: Direction) -> Option<u32> {
        match direction {
            Direction::Output => self.output,
            Direction::Input => self.input,
        }
    }

    /// The device in use, with its number
    pub fn device(&self, direction: Direction) -> Option<(u32, &Node)> {
        let id = self.chosen(direction)?;
        let node = self.nodes.get(&id)?;
        let shows = node.device().is_some_and(|device| self.shows(device));
        shows.then_some((id, node))
    }

    /// The name of the device in use that programs know it by
    pub fn device_id(&self, direction: Direction) -> Option<&str> {
        let (_, node) = self.device(direction)?;
        node.device().map(|device| device.id.as_str())
    }

    /// The volume in percent.
    pub fn volume(&self) -> Option<u32> {
        self.device(Direction::Output)
            .map(|(_, output)| output.volume)
    }

    /// Whether the output or the microphone is muted. None if there isn't one.
    pub fn muted(&self, direction: Direction) -> Option<bool> {
        self.device(direction).map(|(_, device)| device.muted)
    }

    fn route(&self, device: &Device) -> Option<(Plug, &RouteInfo)> {
        let (card, part) = device.card?;
        let route = self.cards.get(&card)?.route(device.direction, part)?;
        let plug = Plug {
            card,
            part,
            route: route.index,
        };
        Some((plug, route))
    }

    /// A microphone that isn't plugged in stays out of sight, as in COSMIC.
    fn shows(&self, device: &Device) -> bool {
        let unplugged = device.card.is_some_and(|(card, part)| {
            let card = self.cards.get(&card);
            card.is_some_and(|card| card.is_unplugged(device.direction, part))
        });
        device.direction == Direction::Output || !unplugged
    }

    fn name(&self, device: &Device) -> String {
        let start = match self.route(device) {
            Some((_, route)) => shorten(&route.description),
            None => device.profile.clone(),
        };
        if start.is_empty() || start == device.name {
            device.name.clone()
        } else {
            format!("{start} - {}", device.name)
        }
    }

    /// Every output or microphone: its number, its name and whether it is the one in use.
    pub fn devices(&self, direction: Direction) -> Vec<(u32, String, bool)> {
        let chosen = self.chosen(direction);
        let mut devices: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|(id, node)| {
                let device = node.device()?;
                (device.direction == direction && self.shows(device))
                    .then(|| (*id, self.name(device), chosen == Some(*id)))
            })
            .collect();
        devices.sort_by(|one, other| one.1.cmp(&other.1));
        devices
    }

    /// The apps that play something, by name
    pub fn apps(&self) -> Vec<App<'_>> {
        let mut apps: Vec<_> = self
            .nodes
            .iter()
            .filter_map(|(&id, node)| match &node.kind {
                Some(Kind::App(info)) if info.node_name != OWN_SOUND => {
                    Some(App { id, info, node })
                }
                _ => None,
            })
            .collect();
        apps.sort_by(|one, other| one.name().cmp(other.name()));
        apps
    }

    /// The output that an app plays on
    pub fn output_of(&self, app: &App<'_>) -> Option<u32> {
        app.node.plays_on.or(self.output)
    }

    /// The sound cards by name, with what each can do now
    pub fn profiles(&self) -> Vec<Profiles<'_>> {
        let mut cards: Vec<_> = self
            .cards
            .iter()
            .filter(|(_, card)| !card.name.is_empty() && !card.profiles.is_empty())
            .map(|(&id, card)| {
                let active = card.profile.as_ref().map(|profile| profile.index);
                let all = card.profiles.values().filter_map(|profile| {
                    let on = active == Some(profile.index);
                    (on || profile.availability != Availability::No).then_some((
                        profile.index,
                        profile.description.as_str(),
                        on,
                    ))
                });
                Profiles {
                    card: id,
                    name: &card.name,
                    all: all.collect(),
                }
            })
            .collect();
        cards.sort_by_key(|card| card.name);
        cards
    }

    /// Where sound comes out now
    pub fn spot(&self) -> Option<Spot> {
        let (id, node) = self.device(Direction::Output)?;
        let device = node.device()?;
        let route = self.route(device);
        let icon = device
            .card
            .and_then(|(card, _)| self.cards.get(&card))
            .map_or("", |card| card.icon.as_str());
        let port = route.map_or("", |(_, route)| route.port_type.as_str());
        let has = |words: [&str; 2]| {
            let mut words = words.into_iter();
            words.any(|word| port.contains(word) || icon.contains(word))
        };
        let kind = if has(["headphone", "headset"]) {
            SpotKind::Headphones
        } else if has(["hdmi", "displayport"]) {
            SpotKind::Display
        } else if has(["speaker", "speakers"]) {
            SpotKind::Speakers
        } else {
            SpotKind::Other
        };
        Some(Spot {
            device: id,
            plug: route.map(|(plug, _)| plug),
            kind,
            name: device.name.clone(),
            has_name: icon.contains("bluetooth") || icon.contains("usb"),
        })
    }

    /// How to get back to a spot, if it is still there
    pub fn way_to(&self, spot: &Spot) -> Option<Command> {
        let device = self.nodes.get(&spot.device)?.device()?;
        if self.output != Some(spot.device) {
            return Some(Command::Choose(spot.device));
        }
        // Another socket of the same card
        let plug = spot.plug?;
        let (card, _) = device.card?;
        let card = self.cards.get(&card)?;
        let route = card.routes.get(&plug.route)?;
        card.is_there(route).then_some(Command::Plug(plug))
    }

    /// Changes something, and shows it at once, so that a line doesn't lag behind the pointer.
    pub fn change(&mut self, command: Command) {
        match command {
            Command::Volume(id, volume) => {
                self.asked = Some((id, Instant::now()));
                let node = self.nodes.entry(id).or_default();
                node.volume = volume;
                let unmute = node.muted && volume > 0;
                self.send(command);
                if unmute {
                    self.change(Command::Mute(id, false));
                }
                return;
            }
            Command::Balance(id, balance) => {
                self.asked = Some((id, Instant::now()));
                let node = self.nodes.entry(id).or_default();
                node.balance = Some(balance as f32 / MIDDLE as f32);
            }
            Command::Mute(id, muted) => self.nodes.entry(id).or_default().muted = muted,
            Command::Choose(id) => {
                let device = self.nodes.get(&id).and_then(Node::device);
                match device.map(|device| device.direction) {
                    Some(Direction::Output) => self.output = Some(id),
                    Some(Direction::Input) => self.input = Some(id),
                    None => {}
                }
            }
            Command::PlayOn(app, output) => {
                self.nodes.entry(app).or_default().plays_on = Some(output);
            }
            Command::Profile(card, index) => {
                if let Some(card) = self.cards.get_mut(&card) {
                    card.profile = card.profiles.get(&index).cloned();
                }
            }
            Command::Plug(_) => {}
        }
        self.send(command);
    }

    /// Lowers everything that is above 100 %, when that isn't allowed any more.
    pub fn lower(&mut self, direction: Direction) {
        let loud = |node: &Node| {
            let plays = match &node.kind {
                Some(Kind::Device(device)) => device.direction == direction,
                Some(Kind::App(_)) => direction == Direction::Output,
                None => false,
            };
            plays && node.volume > 100
        };
        let nodes = self.nodes.iter().filter(|(_, node)| loud(node));
        let loud: Vec<_> = nodes.map(|(id, _)| *id).collect();
        for id in loud {
            self.nodes.entry(id).or_default().volume = 100;
            self.send(Command::Volume(id, 100));
        }
    }

    pub fn set_volume(&mut self, volume: u32) {
        if let Some((id, _)) = self.device(Direction::Output) {
            self.change(Command::Volume(id, volume));
        }
    }

    pub fn choose(&mut self, id: u32) {
        self.change(Command::Choose(id));
    }

    pub fn toggle_mute(&mut self, direction: Direction) {
        if let Some((id, device)) = self.device(direction) {
            let muted = !device.muted;
            self.change(Command::Mute(id, muted));
        }
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            // It fails only when the service has just gone, and Disconnected follows
            let _ = commands.send(command);
        }
    }
}

/// Follows the service, and reconnects when it restarts. If it stays away, it is looked for less
/// and less often.
pub fn follow() -> impl Stream<Item = Update> {
    iced::stream::channel(64, async |mut updates| {
        let mut pause = SOON;
        loop {
            let start = Instant::now();
            if let Err(why) = session(&mut updates).await {
                eprintln!("COSMIC's sound service: {why}");
            }
            // It worked for a while, so it probably only restarts
            if start.elapsed() > LATE {
                pause = SOON;
            }
            if updates.send(Update::Disconnected).await.is_err() {
                return;
            }
            tokio::time::sleep(pause).await;
            pause = (pause * 2).min(LATE);
        }
    })
}

/// How long to wait for the service at first, and at most
const SOON: Duration = Duration::from_secs(2);
const LATE: Duration = Duration::from_secs(64);

async fn session(
    updates: &mut futures::channel::mpsc::Sender<Update>,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut client = audio::connect().await?;
    let mut events = std::pin::pin!(client.recv_events().await??);
    let (sender, mut commands) = unbounded_channel();
    updates.send(Update::Connected(sender)).await?;
    loop {
        tokio::select! {
            event = events.next() => match event {
                Some(event) => updates.send(Update::Event(event?)).await?,
                None => return Ok(()),
            },
            Some(command) = commands.recv() => {
                for command in latest(command, &mut commands) {
                    // Something that has just gone can't be changed, which its event says too
                    if let Err(why) = carry_out(&mut client, command).await? {
                        eprintln!("COSMIC's sound service didn't do {command:?}: {why}");
                    }
                }
            }
        }
    }
}

async fn carry_out(
    client: &mut audio::Client,
    command: Command,
) -> audio::zlink::Result<Result<(), audio::Error>> {
    let service = &mut client.conn;
    Ok(match command {
        Command::Volume(id, volume) => service.set_node_volume(id, volume).await?.map(drop),
        Command::Balance(id, balance) => {
            let balance = balance as f32 / MIDDLE as f32;
            let set = service.set_node_volume_balance(id, Some(balance));
            set.await?.map(drop)
        }
        Command::Mute(id, mute) => service.set_node_mute(id, mute).await?.map(drop),
        Command::Choose(id) => service.set_default(id, true).await?,
        Command::PlayOn(app, output) => service.set_playback_sink(app, output).await?,
        Command::Profile(card, profile) => service.set_profile(card, profile, true).await?,
        Command::Plug(Plug { card, part, route }) => {
            service.set_route(card, part, route, true).await?
        }
    })
}

/// Dragging a line asks for many volumes in a row. Only the last one matters.
fn latest(first: Command, waiting: &mut UnboundedReceiver<Command>) -> Vec<Command> {
    let mut commands = vec![first];
    while let Ok(next) = waiting.try_recv() {
        let outdated = matches!(
            (commands.last(), &next),
            (Some(Command::Volume(old, _)), Command::Volume(new, _))
            | (Some(Command::Balance(old, _)), Command::Balance(new, _)) if old == new
        );
        if outdated {
            commands.pop();
        }
        commands.push(next);
    }
    commands
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_settings_audio_client::{DeviceInfo, NodeInfo};

    fn node(description: &str, is_sink: bool) -> NodeInfo {
        NodeInfo {
            name: "node".into(),
            description: description.into(),
            device_profile_description: String::new(),
            device_id: None,
            card_profile_device: None,
            is_sink,
        }
    }

    fn hear(sound: &mut Sound, events: impl IntoIterator<Item = Event>) {
        for event in events {
            sound.apply(Update::Event(event));
        }
    }

    #[test]
    fn keeps_outputs_and_microphones_apart() {
        let mut sound = Sound::default();
        hear(
            &mut sound,
            [
                Event::NodeVolume(1, 40, None),
                Event::Node(1, node("Speakers", true)),
                Event::Node(2, node("Microphone", false)),
                Event::NodeVolume(2, 90, None),
                Event::NodeMute(2, true),
                Event::Node(3, node("Monitor", true)),
                Event::NodeVolume(4, 70, None),
                Event::DefaultSink(1),
                Event::DefaultSource(2),
            ],
        );
        assert_eq!(sound.volume(), Some(40));
        assert_eq!(sound.muted(Direction::Output), Some(false));
        assert_eq!(sound.muted(Direction::Input), Some(true));
        assert_eq!(
            sound.devices(Direction::Output),
            [
                (3, "Monitor".to_owned(), false),
                (1, "Speakers".to_owned(), true)
            ]
        );
        assert_eq!(
            sound.devices(Direction::Input),
            [(2, "Microphone".to_owned(), true)]
        );
        hear(&mut sound, [Event::RemoveNode(1)]);
        assert_eq!(sound.volume(), None);
    }

    /// Speakers and a socket for headphones that share a part of a sound card
    fn laptop(headphones: Availability) -> Vec<Event> {
        let route = |index, name: &str, kind: &str, availability| RouteInfo {
            index,
            description: name.into(),
            port_type: kind.into(),
            devices: vec![7],
            device: 7,
            is_sink: true,
            availability,
            ..RouteInfo::default()
        };
        let speakers = route(0, "Speaker", "speaker", Availability::Unknown);
        let socket = route(1, "Headphones", "headphones", headphones);
        let active = if headphones == Availability::Yes {
            socket.clone()
        } else {
            speakers.clone()
        };
        let card = DeviceInfo {
            name: "card".into(),
            description: "Built-in Audio Controller".into(),
            icon_name: "audio-card-analog".into(),
        };
        vec![
            Event::Device(9, card),
            Event::Route(9, 0, speakers),
            Event::Route(9, 1, socket),
            Event::ActiveRoute(9, active.index, active),
        ]
    }

    #[test]
    fn follows_headphones_in_and_out() {
        let mut sound = Sound::default();
        let output = NodeInfo {
            device_id: Some(9),
            card_profile_device: Some(7),
            ..node("Built-in Audio", true)
        };
        hear(&mut sound, laptop(Availability::No));
        hear(&mut sound, [Event::Node(1, output), Event::DefaultSink(1)]);
        let speakers = sound.spot().unwrap();
        assert_eq!(speakers.title(), crate::fl!("common-sound-speakers"));
        assert_eq!(speakers.gone(), {
            let short = speakers.short_title();
            let mut letters = short.chars();
            let title: String = letters
                .next()
                .into_iter()
                .flat_map(char::to_uppercase)
                .chain(letters)
                .collect();
            crate::fl!("common-sound-device-gone", title = title.as_str())
        });
        assert_eq!(
            sound.devices(Direction::Output)[0].1,
            "Speaker - Built-in Audio"
        );

        hear(&mut sound, laptop(Availability::Yes));
        let headphones = sound.spot().unwrap();
        assert_eq!(
            headphones.gone(),
            crate::fl!("common-sound-headphones-gone")
        );
        // Both are on the same device, so going back means another socket
        let back = sound.way_to(&speakers).unwrap();
        assert!(matches!(back, Command::Plug(Plug { route: 0, .. })));

        hear(&mut sound, laptop(Availability::No));
        assert_eq!(sound.spot(), Some(speakers));
        assert_eq!(sound.way_to(&headphones), None);
    }

    #[test]
    fn a_volume_that_moves_unmutes() {
        let mut sound = Sound::default();
        let (commands, mut sent) = unbounded_channel();
        sound.apply(Update::Connected(commands));
        hear(
            &mut sound,
            [
                Event::Node(1, node("Speakers", true)),
                Event::NodeMute(1, true),
                Event::NodeVolume(1, 130, None),
                Event::DefaultSink(1),
            ],
        );
        sound.lower(Direction::Input);
        assert_eq!(sound.volume(), Some(130));
        sound.lower(Direction::Output);
        assert_eq!(sound.volume(), Some(100));
        assert_eq!(sound.muted(Direction::Output), Some(true));
        sound.set_volume(35);
        assert_eq!(sound.muted(Direction::Output), Some(false));
        // What the service still says about the volume before doesn't count
        hear(&mut sound, [Event::NodeVolume(1, 100, None)]);
        assert_eq!(sound.volume(), Some(35));
        let sent: Vec<_> = std::iter::from_fn(|| sent.try_recv().ok()).collect();
        assert_eq!(
            sent,
            [
                Command::Volume(1, 100),
                Command::Volume(1, 35),
                Command::Mute(1, false)
            ]
        );
    }

    #[test]
    fn keeps_only_the_last_volume_of_a_drag() {
        let (sender, mut waiting) = unbounded_channel();
        for command in [
            Command::Volume(1, 20),
            Command::Volume(1, 30),
            Command::Volume(2, 50),
            Command::Mute(1, false),
            Command::Volume(1, 35),
        ] {
            sender.send(command).unwrap();
        }
        assert_eq!(
            latest(Command::Volume(1, 10), &mut waiting),
            [
                Command::Volume(1, 30),
                Command::Volume(2, 50),
                Command::Mute(1, false),
                Command::Volume(1, 35)
            ]
        );
    }
}
