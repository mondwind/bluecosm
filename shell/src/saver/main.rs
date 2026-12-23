//! Does what has to happen while no window is open. It saves power once the battery is low, and goes
//! back to the mode from before when the computer is plugged in. It also turns Do Not Disturb on and
//! off. It has no window, and runs as long as the session.

use std::process::ExitCode;

use bluecosm_shell::{power, quiet};

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    // One goes on without the other
    let (power, quiet) = tokio::join!(
        async {
            let done = power::keep_looking_after().await;
            done.inspect_err(|why| eprintln!("The battery can't be watched: {why}"))
        },
        async {
            let done = quiet::keep().await;
            done.inspect_err(|why| eprintln!("Do Not Disturb can't be timed: {why}"))
        }
    );
    if power.is_ok() && quiet.is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
