//! Saves power once the battery is low, if that is wanted in the settings, and goes back to the mode
//! from before when the computer is plugged in. It has no window, and runs as long as the session.

use std::process::ExitCode;

use bluecosm_shell::power;

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    match power::keep_looking_after().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("The battery can't be watched: {why}");
            ExitCode::FAILURE
        }
    }
}
