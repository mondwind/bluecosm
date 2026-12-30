#!/usr/bin/env bash
# Starts the window manager inside Bluecosm's session. It goes to
# /usr/libexec/bluecosm/session-bin/cosmic-comp, leaving /usr/bin/cosmic-comp untouched for the
# login screen and stock COSMIC. `cosmic-session` passes on a socket, which only `exec` keeps open.
set -uo pipefail

ours="${BLUECOSM_COMP_BIN:-/usr/libexec/bluecosm/cosmic-comp}"
original="${BLUECOSM_ORIGINAL_COMP_BIN:-/usr/bin/cosmic-comp}"
# Here from the start until it has run for a few seconds, see steady.rs
starts="${XDG_STATE_HOME:-${HOME:-}/.local/state}/bluecosm/compositor-starts"

if [[ "${BLUECOSM_COMPOSITOR:-}" == original ]]; then
    why="it was chosen"
elif [[ ! -x "${ours}" ]]; then
    why="Bluecosm's window manager is not installed"
elif [[ -e "${starts}" ]]; then
    # Only this time, so that a new version gets another try
    rm -f "${starts}"
    why="Bluecosm's stopped right after its last start"
elif ! { mkdir -p "${starts%/*}" && : > "${starts}"; } 2> /dev/null; then
    why="${starts} can't be written"
else
    export BLUECOSM_COMPOSITOR_STARTS="${starts}"
    exec "${ours}" "$@"
fi
echo "Using COSMIC's own window manager, because ${why}" >&2
exec "${original}" "$@"
