// SPDX-License-Identifier: GPL-3.0-only

//! Tells `cosmic-comp.sh`, which starts the compositor, that it runs well. Without that, the next
//! start uses COSMIC's own.

use std::{fs, time::Duration};

use calloop::{
    LoopHandle,
    timer::{TimeoutAction, Timer},
};
use tracing::warn;

use crate::state::State;

/// As long as this, and it counts as running well
const AFTER: Duration = Duration::from_secs(10);

pub fn tell(handle: &LoopHandle<'_, State>) {
    let Some(file) = std::env::var_os("BLUECOSM_COMPOSITOR_STARTS") else {
        return;
    };
    let timer = Timer::from_duration(AFTER);
    let added = handle.insert_source(timer, move |_, (), _| {
        if let Err(why) = fs::remove_file(&file) {
            warn!(?why, "The next start may use COSMIC's own compositor");
        }
        TimeoutAction::Drop
    });
    if let Err(why) = added {
        warn!(?why, "The next start uses COSMIC's own compositor");
    }
}
