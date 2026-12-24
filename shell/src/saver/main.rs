//! Does what has to happen while no window is open. It saves power once the battery is low, and goes
//! back to the mode from before when the computer is plugged in. It also turns Do Not Disturb on and
//! off, and keeps the time zone right on a journey. It has no window, and runs as long as the
//! session.

use bluecosm_shell::{place, power, quiet};

#[tokio::main(flavor = "current_thread")]
async fn main() {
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
    );
}
