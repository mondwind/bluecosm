//! How loud a microphone hears, and a short sound to test an output. Both go through `pw-cat`,
//! which comes with `PipeWire`.

use std::{f32::consts::TAU, io, process::Stdio};

use futures::{SinkExt, Stream};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Command,
};

/// The name of the test sound, to tell it from the sound of apps
pub const OWN_SOUND: &str = "bluecosm-test-sound";
const RATE: u32 = 48_000;
/// How many numbers make up one level. This gives 25 levels a second.
const WINDOW: usize = RATE as usize / 25;
/// Quieter than this counts as silence, in decibels
const SILENCE: f32 = -60.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Side {
    Left,
    Right,
}

fn pw_cat(direction: &str, channels: u32, device: &str) -> Command {
    let mut command = Command::new("pw-cat");
    command
        .args([direction, "--raw", "--format=s16", "--latency=20ms"])
        .arg(format!("--rate={RATE}"))
        .arg(format!("--channels={channels}"))
        .args(["--target", device])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .kill_on_drop(true);
    command
}

/// The level of a microphone from 0 to 1, for as long as somebody asks. Nothing is kept.
pub fn level(device: &str) -> impl Stream<Item = f32> + use<> {
    let device = device.to_owned();
    iced::stream::channel(4, async move |mut levels| {
        if let Err(why) = follow(&device, &mut levels).await {
            eprintln!("The level of {device} can't be shown: {why}");
        }
        // Starting over at once wouldn't help
        std::future::pending().await
    })
}

async fn follow(device: &str, levels: &mut futures::channel::mpsc::Sender<f32>) -> io::Result<()> {
    let mut recorder = pw_cat("--record", 1, device)
        .arg("-")
        .stdout(Stdio::piped())
        .spawn()?;
    let mut sound = recorder.stdout.take().ok_or(io::ErrorKind::BrokenPipe)?;
    let mut window = vec![0; WINDOW * 2];
    loop {
        sound.read_exact(&mut window).await?;
        let (numbers, _) = window.as_chunks();
        let level = loudness(numbers.iter().copied().map(i16::from_le_bytes));
        if levels.send(level).await.is_err() {
            return Ok(());
        }
    }
}

/// How loud something is for an ear, from 0 to 1
fn loudness(sound: impl Iterator<Item = i16>) -> f32 {
    let highest = sound.map(i16::unsigned_abs).max().unwrap_or(0);
    let decibels = 20.0 * (f32::from(highest) / f32::from(i16::MAX)).log10();
    (1.0 - decibels / SILENCE).clamp(0.0, 1.0)
}

/// Plays two soft notes on one side of an output.
pub async fn play(device: String, side: Side) {
    let play = async {
        let mut player = pw_cat("--playback", 2, &device)
            .args(["--media-role=Test", "--properties"])
            .arg(format!("{{ node.name = {OWN_SOUND} }}"))
            .arg("-")
            .stdin(Stdio::piped())
            .spawn()?;
        if let Some(mut input) = player.stdin.take() {
            input.write_all(&notes(side)).await?;
        }
        player.wait().await
    };
    if let Err(why) = play.await {
        eprintln!("The test sound didn't play: {why}");
    }
}

fn notes(side: Side) -> Vec<u8> {
    /// When each note starts in seconds, and how high it is
    const NOTES: [(f32, f32); 2] = [(0.0, 659.3), (0.16, 987.8)];
    const LENGTH: f32 = 0.9;
    let count = (LENGTH * RATE as f32) as u32;
    let sound = (0..count).flat_map(|index| {
        let time = index as f32 / RATE as f32;
        let note = |(start, height): (f32, f32)| {
            let time = time - start;
            if time < 0.0 {
                return 0.0;
            }
            // It comes in without a click and fades like a bell
            let shape = (time / 0.008).min(1.0) * (-time * 7.0).exp();
            shape * ((TAU * height * time).sin() + 0.25 * (TAU * 2.0 * height * time).sin())
        };
        let end = ((LENGTH - time) / 0.05).min(1.0);
        let loud = NOTES.into_iter().map(note).sum::<f32>() * end * 0.25;
        let loud = (loud * f32::from(i16::MAX)) as i16;
        match side {
            Side::Left => [loud, 0],
            Side::Right => [0, loud],
        }
    });
    sound.flat_map(i16::to_le_bytes).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn silence_is_nothing_and_loud_is_full() {
        assert_eq!(loudness([0; 10].into_iter()), 0.0);
        assert_eq!(loudness([0, i16::MAX].into_iter()), 1.0);
        let speech = loudness([1000, -1500, 800].into_iter());
        assert!((0.4..0.7).contains(&speech), "{speech}");
    }

    #[test]
    fn the_test_sound_stays_on_its_side() {
        let sound = notes(Side::Right);
        let (frames, rest) = sound.as_chunks::<4>();
        assert!(rest.is_empty());
        assert!(frames.iter().all(|frame| frame[..2] == [0, 0]));
        assert!(frames.iter().any(|frame| frame[2..] != [0, 0]));
        assert_eq!(notes(Side::Left).len(), sound.len());
    }
}
