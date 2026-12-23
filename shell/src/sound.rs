//! Volume and output device, through COSMIC's own sound service.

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
    Output(u32),
}

#[derive(Debug, Default)]
pub struct Sound {
    outputs: BTreeMap<u32, Output>,
    current: Option<u32>,
    commands: Option<UnboundedSender<Command>>,
}

#[derive(Debug, Default)]
struct Output {
    name: Option<String>,
    volume: u32,
    muted: bool,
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
            Update::Event(Event::Node(id, node)) if node.is_sink => {
                let name = [node.description, node.device_profile_description, node.name]
                    .into_iter()
                    .find(|name| !name.is_empty());
                self.outputs.entry(id).or_default().name = name;
            }
            // Volumes also arrive for microphones and apps. Those never get a name here.
            Update::Event(Event::NodeVolume(id, volume, _)) => {
                self.outputs.entry(id).or_default().volume = volume;
            }
            Update::Event(Event::NodeMute(id, muted)) => {
                self.outputs.entry(id).or_default().muted = muted;
            }
            Update::Event(Event::DefaultSink(id)) => self.current = Some(id),
            Update::Event(Event::RemoveNode(id)) => {
                self.outputs.remove(&id);
            }
            Update::Event(_) => {}
        }
    }

    fn output(&self) -> Option<(u32, &Output)> {
        let id = self.current?;
        self.outputs
            .get(&id)
            .filter(|output| output.name.is_some())
            .map(|output| (id, output))
    }

    /// The volume in percent, and whether the sound is off.
    pub fn volume(&self) -> Option<(u32, bool)> {
        self.output()
            .map(|(_, output)| (output.volume, output.muted))
    }

    /// Every output: its number, its name and whether it is the one in use.
    pub fn outputs(&self) -> impl Iterator<Item = (u32, &str, bool)> {
        self.outputs.iter().filter_map(|(id, output)| {
            Some((*id, output.name.as_deref()?, self.current == Some(*id)))
        })
    }

    pub fn set_volume(&mut self, volume: u32) {
        let Some((id, muted)) = self.output().map(|(id, output)| (id, output.muted)) else {
            return;
        };
        // Show it at once, so the slider doesn't lag behind the pointer
        self.outputs.entry(id).or_default().volume = volume;
        self.send(Command::Volume(volume));
        if muted && volume > 0 {
            self.toggle_mute();
        }
    }

    pub fn toggle_mute(&mut self) {
        let Some((id, muted)) = self.output().map(|(id, output)| (id, output.muted)) else {
            return;
        };
        self.outputs.entry(id).or_default().muted = !muted;
        self.send(Command::Mute(id, !muted));
    }

    pub fn choose(&mut self, id: u32) {
        self.current = Some(id);
        self.send(Command::Output(id));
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
                        Command::Output(id) => client.conn.set_default(id, true).await??,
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
    fn lists_outputs_and_not_microphones() {
        let mut sound = Sound::default();
        for event in [
            Event::NodeVolume(1, 40, None),
            Event::Node(1, node("Speakers", true)),
            Event::Node(2, node("Microphone", false)),
            Event::NodeVolume(2, 90, None),
            Event::Node(3, node("Monitor", true)),
            Event::DefaultSink(1),
        ] {
            sound.apply(Update::Event(event));
        }
        assert_eq!(sound.volume(), Some((40, false)));
        let outputs: Vec<_> = sound.outputs().collect();
        assert_eq!(outputs, [(1, "Speakers", true), (3, "Monitor", false)]);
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
