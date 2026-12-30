// SPDX-License-Identifier: GPL-3.0-only
//! Background session daemon for Bluecosm (no GUI dependencies).
//!
//! Does what has to happen while no window is open. It saves power once the battery is low, and goes
//! back to the mode from before when the computer is plugged in. It also turns Do Not Disturb on and
//! off, keeps the time zone right on a journey, and keeps GNOME's apps in the look of the desktop. It
//! has no window, and runs as long as the session.
//!
//! `bluecosm-saver --undress` takes that look away again, for when the desktop goes back to COSMIC's.
//! `bluecosm-saver --coming` says when something in the calendars starts, for the lock screen.

use std::{
    env,
    fmt::Display,
    process::ExitCode,
    time::{Duration, Instant},
};

use bluecosm_core::{
    hardware::power,
    locale::{calendars, place, quiet},
    theme::gnome,
};
use tokio::time::sleep;

/// How long something that ended waits before it starts again. That doubles each time.
const FIRST_PAUSE: Duration = Duration::from_secs(5);
const LONGEST_PAUSE: Duration = Duration::from_mins(30);

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if env::args().any(|word| word == "--undress") {
        if let Err(why) = gnome::take_away() {
            eprintln!("GNOME's apps keep the look of Bluecosm: {why}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    if env::args().any(|word| word == calendars::COMING) {
        for start in calendars::what_comes().await {
            println!("{start}");
        }
        return ExitCode::SUCCESS;
    }
    // One goes on without the others
    tokio::join!(
        keep_up("The battery isn't watched", power::keep_looking_after),
        keep_up("Do Not Disturb isn't timed", quiet::keep),
        place::follow(),
        keep_up("GNOME's apps aren't looked after", async || {
            gnome::keep().await;
            Ok::<_, std::convert::Infallible>(())
        }),
    );
    ExitCode::SUCCESS
}

/// Starts something again whenever it ends, less and less often if that is soon.
async fn keep_up<E: Display>(trouble: &str, work: impl AsyncFn() -> Result<(), E>) {
    let mut pause = FIRST_PAUSE;
    loop {
        let start = Instant::now();
        let why = match work().await {
            Ok(()) => "it ended".to_owned(),
            Err(why) => why.to_string(),
        };
        // It worked for long, so this is a new trouble
        if start.elapsed() > LONGEST_PAUSE {
            pause = FIRST_PAUSE;
        }
        eprintln!("{trouble}: {why}. Next try in {} s", pause.as_secs());
        sleep(pause).await;
        pause = LONGEST_PAUSE.min(pause * 2);
    }
}
