//! Volume, output device and microphone, through COSMIC's own sound service.

use std::{collections::BTreeMap, time::Duration};

use cosmic_settings_audio_client::{self as audio, CosmicAudioProxy, Event};
use futures::{SinkExt, Stream, StreamExt};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

#[derive(Debug, Clone)]
pub enum Update {
    /// The service is there, and takes commands through this.
    Connected(UnboundedSender<Command>),
    Event(Event),
    Disconnected,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    Volume(u32),
    Mute(u32, bool),
    Choose(u32),
}

#[derive(Debug, Default)]
pub struct Sound {
    devices: BTreeMap<u32, Device>,
    output: Option<u32>,
    input: Option<u32>,
    commands: Option<UnboundedSender<Command>>,
}

#[derive(Debug, Default)]
struct Device {
    /// Whether it plays or records, and its name. Apps have a volume too, but never get this.
    known: Option<(Direction, String)>,
    volume: u32,
    muted: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Direction {
    Output,
    Input,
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
            Update::Event(Event::Node(id, node)) => {
                let direction = if node.is_sink {
                    Direction::Output
                } else {
                    Direction::Input
                };
                let name = [node.description, node.device_profile_description, node.name]
                    .into_iter()
                    .find(|name| !name.is_empty());
                self.devices.entry(id).or_default().known = name.map(|name| (direction, name));
            }
            Update::Event(Event::NodeVolume(id, volume, _)) => {
                self.devices.entry(id).or_default().volume = volume;
            }
            Update::Event(Event::NodeMute(id, muted)) => {
                self.devices.entry(id).or_default().muted = muted;
            }
            Update::Event(Event::DefaultSink(id)) => self.output = Some(id),
            Update::Event(Event::DefaultSource(id)) => self.input = Some(id),
            Update::Event(Event::RemoveNode(id)) => {
                self.devices.remove(&id);
            }
            Update::Event(_) => {}
        }
    }

    fn chosen(&self, direction: Direction) -> Option<u32> {
        match direction {
            Direction::Output => self.output,
            Direction::Input => self.input,
        }
    }

    fn device(&self, direction: Direction) -> Option<(u32, &Device)> {
        let id = self.chosen(direction)?;
        self.devices
            .get(&id)
            .filter(|device| device.known.is_some())
            .map(|device| (id, device))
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

    /// Every output or microphone: its number, its name and whether it is the one in use.
    pub fn devices(&self, direction: Direction) -> impl Iterator<Item = (u32, &str, bool)> {
        let chosen = self.chosen(direction);
        self.devices.iter().filter_map(move |(id, device)| {
            let (known, name) = device.known.as_ref()?;
            (*known == direction).then_some((*id, name.as_str(), chosen == Some(*id)))
        })
    }

    pub fn set_volume(&mut self, volume: u32) {
        let Some((id, output)) = self.device(Direction::Output) else {
            return;
        };
        let muted = output.muted;
        // Show it at once, so the slider doesn't lag behind the pointer
        self.devices.entry(id).or_default().volume = volume;
        self.send(Command::Volume(volume));
        if muted && volume > 0 {
            self.toggle_mute(Direction::Output);
        }
    }

    pub fn toggle_mute(&mut self, direction: Direction) {
        let Some((id, device)) = self.device(direction) else {
            return;
        };
        let muted = !device.muted;
        self.devices.entry(id).or_default().muted = muted;
        self.send(Command::Mute(id, muted));
    }

    pub fn choose(&mut self, direction: Direction, id: u32) {
        match direction {
            Direction::Output => self.output = Some(id),
            Direction::Input => self.input = Some(id),
        }
        self.send(Command::Choose(id));
    }

    fn send(&self, command: Command) {
        if let Some(commands) = &self.commands {
            // It fails only when the service has just gone, and Disconnected follows
            let _ = commands.send(command);
        }
    }
}

/// Follows the service, and reconnects when it restarts.
pub fn follow() -> impl Stream<Item = Update> {
    iced::stream::channel(64, async |mut updates| {
        loop {
            if let Err(why) = session(&mut updates).await {
                eprintln!("COSMIC's sound service: {why}");
            }
            if updates.send(Update::Disconnected).await.is_err() {
                return;
            }
            tokio::time::sleep(Duration::from_secs(2)).await;
        }
    })
}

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
                    match command {
                        Command::Volume(volume) => { client.conn.set_sink_volume(volume).await??; }
                        Command::Mute(id, mute) => { client.conn.set_node_mute(id, mute).await??; }
                        Command::Choose(id) => client.conn.set_default(id, true).await??,
                    }
                }
            }
        }
    }
}

/// Dragging the slider asks for many volumes in a row. Only the last one matters.
fn latest(first: Command, waiting: &mut UnboundedReceiver<Command>) -> Vec<Command> {
    let mut commands = vec![first];
    while let Ok(next) = waiting.try_recv() {
        if matches!(
            (commands.last(), &next),
            (Some(Command::Volume(_)), Command::Volume(_))
        ) {
            commands.pop();
        }
        commands.push(next);
    }
    commands
}

#[cfg(test)]
mod tests {
    use super::*;
    use cosmic_settings_audio_client::NodeInfo;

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

    #[test]
    fn keeps_outputs_and_microphones_apart() {
        let mut sound = Sound::default();
        for event in [
            Event::NodeVolume(1, 40, None),
            Event::Node(1, node("Speakers", true)),
            Event::Node(2, node("Microphone", false)),
            Event::NodeVolume(2, 90, None),
            Event::NodeMute(2, true),
            Event::Node(3, node("Monitor", true)),
            Event::NodeVolume(4, 70, None),
            Event::DefaultSink(1),
            Event::DefaultSource(2),
        ] {
            sound.apply(Update::Event(event));
        }
        assert_eq!(sound.volume(), Some(40));
        assert_eq!(sound.muted(Direction::Output), Some(false));
        assert_eq!(sound.muted(Direction::Input), Some(true));
        let outputs: Vec<_> = sound.devices(Direction::Output).collect();
        assert_eq!(outputs, [(1, "Speakers", true), (3, "Monitor", false)]);
        let inputs: Vec<_> = sound.devices(Direction::Input).collect();
        assert_eq!(inputs, [(2, "Microphone", true)]);
        sound.apply(Update::Event(Event::RemoveNode(1)));
        assert_eq!(sound.volume(), None);
    }

    #[test]
    fn keeps_only_the_last_volume_of_a_drag() {
        let (sender, mut waiting) = unbounded_channel();
        for command in [
            Command::Volume(20),
            Command::Volume(30),
            Command::Mute(1, false),
            Command::Volume(35),
        ] {
            sender.send(command).unwrap();
        }
        assert_eq!(
            latest(Command::Volume(10), &mut waiting),
            [
                Command::Volume(30),
                Command::Mute(1, false),
                Command::Volume(35)
            ]
        );
    }
}
