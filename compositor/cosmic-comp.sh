#!/usr/bin/env bash
# Starts the window manager. Bluecosm's desktop gets COSMIC's with Bluecosm's title bars, and everything
# else COSMIC's own: the login screen, and accounts without Bluecosm's desktop.
# It goes to /usr/bin/cosmic-comp. COSMIC's session starts that, and passes on a socket, which only
# "exec" keeps open.
set -uo pipefail

folder="${BLUECOSM_COMPOSITORS:-/usr/libexec/bluecosm}"
# Here from the start until it has run for a few seconds, see steady.rs
starts="${XDG_STATE_HOME:-${HOME:-}/.local/state}/bluecosm/compositor-starts"

# "COSMIC with its own title bars" on the login screen sets this
if [[ "${BLUECOSM_COMPOSITOR:-}" == original ]]; then
    why="it was chosen"
elif ! timeout 3 systemctl --user is-enabled --quiet bluecosm-panel.service 2> /dev/null; then
    why="Bluecosm's desktop is off"
elif [[ -e "${starts}" ]]; then
    # Only this time, so that a new version gets another try
    rm -f "${starts}"
    why="Bluecosm's stopped right after its last start"
elif ! { mkdir -p "${starts%/*}" && : > "${starts}"; } 2> /dev/null; then
    why="${starts} can't be written"
else
    export BLUECOSM_COMPOSITOR_STARTS="${starts}"
    exec "${folder}/cosmic-comp" "$@"
fi
echo "Using COSMIC's own window manager, because ${why}" >&2
exec "${folder}/original/cosmic-comp" "$@"
