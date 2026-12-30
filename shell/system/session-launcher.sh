#!/usr/bin/env bash
# cosmic-session spawns cosmic-launcher once at login as a resident daemon (for Alt+Tab).
# Keep that daemon running so cosmic-launcher.scope stays healthy and Alt+Tab is instant.
# When cosmic-comp invokes `cosmic-launcher` with no arguments (Super), open Bluecosm's launcher.
set -uo pipefail

if [[ $# -eq 0 && "$(cat "/proc/${PPID}/comm" 2> /dev/null || true)" != "cosmic-session" ]]; then
    /usr/bin/bluecosm-dock launcher && exit 0
fi
exec /usr/bin/cosmic-launcher "$@"
