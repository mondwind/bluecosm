//! Does what has to happen while no window is open. It saves power once the battery is low, and goes
//! back to the mode from before when the computer is plugged in. It also turns Do Not Disturb on and
//! off, keeps the time zone right on a journey, and keeps GNOME's apps in the look of the desktop. It
//! has no window, and runs as long as the session.
//!
//! `bluecosm-saver --undress` takes that look away again, for when the desktop goes back to COSMIC's.

use std::{env, process::ExitCode};

use bluecosm_shell::{gnome, place, power, quiet};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    if env::args().any(|word| word == "--undress") {
        if let Err(why) = gnome::take_away() {
            eprintln!("GNOME's apps keep the look of Bluecosm: {why}");
            return ExitCode::FAILURE;
        }
        return ExitCode::SUCCESS;
    }
    // One goes on without the others
    tokio::join!(
        async {
            if let Err(why) = power::keep_looking_after().await {
                eprintln!("The battery can't be watched: {why}");
            }
        },
        async {
            if let Err(why) = quiet::keep().await {
                eprintln!("Do Not Disturb can't be timed: {why}");
            }
        },
        place::follow(),
        gnome::keep(),
    );
    ExitCode::SUCCESS
}
