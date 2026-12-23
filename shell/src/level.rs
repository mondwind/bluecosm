//! How loud the microphone is right now. COSMIC's sound service doesn't tell, so this listens
//! through PipeWire's own recorder. It keeps only the loudest sample, and stores nothing.

use std::{io, process::Stdio};

use futures::{SinkExt, Stream};
use tokio::{io::AsyncReadExt, process::Command};

const RATE: &str = "8000";
/// One reading: 50 ms of 16-bit samples
const CHUNK: usize = 800;
/// Quieter than this counts as silence
const FLOOR: f32 = -55.0;
/// How much the level may drop from one reading to the next, so it doesn't flicker
const FALL: f32 = 0.07;

/// Levels from 0 to 1, for as long as someone is watching.
pub fn follow() -> impl Stream<Item = f32> {
    iced::stream::channel(1, async |mut levels| {
        if let Err(why) = listen(&mut levels).await {
            eprintln!("The microphone level: {why}");
        }
        let _ = levels.send(0.0).await;
    })
}

async fn listen(levels: &mut futures::channel::mpsc::Sender<f32>) -> io::Result<()> {
    // setpriv ends the recorder together with the menu, however the menu ends
    let mut recorder = Command::new("setpriv")
        .args(["--pdeathsig", "TERM", "pw-record"])
        .args(["--raw", "--format", "s16", "--channels", "1"])
        .args(["--rate", RATE, "--latency", "50ms"])
        // A meter, not a recording: Bluetooth headphones keep their good sound for music
        .args(["--properties", "{ stream.monitor = true }", "-"])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    let mut sound = recorder.stdout.take().expect("stdout is piped");
    let mut chunk = [0; CHUNK];
    let mut level = 0.0_f32;
    loop {
        sound.read_exact(&mut chunk).await?;
        level = loudness(&chunk).max(level - FALL);
        if levels.send(level).await.is_err() {
            return Ok(());
        }
    }
}

/// The loudest sample on a scale that matches hearing: 0 is silence and 1 the loudest there is.
fn loudness(chunk: &[u8]) -> f32 {
    let peak = chunk
        .as_chunks::<2>()
        .0
        .iter()
        .map(|sample| i16::from_le_bytes(*sample).unsigned_abs())
        .max()
        .unwrap_or(0);
    let decibels = 20.0 * (f32::from(peak) / 32768.0).log10();
    ((decibels - FLOOR) / -FLOOR).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(peak: i16) -> Vec<u8> {
        [0, peak, 0, -peak]
            .iter()
            .flat_map(|sample| sample.to_le_bytes())
            .collect()
    }

    #[test]
    fn measures_loudness() {
        assert_eq!(loudness(&tone(0)), 0.0);
        assert_eq!(loudness(&tone(20)), 0.0);
        assert!((0.4..0.8).contains(&loudness(&tone(2000))));
        assert!(loudness(&tone(i16::MAX)) > 0.99);
    }
}
