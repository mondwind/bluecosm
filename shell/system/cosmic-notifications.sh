#!/usr/bin/env bash
# COSMIC's session starts its notifications by the name `cosmic-notifications`. The image puts this there
# instead, so that Bluecosm's panel receives them while it is in use. `cosmic-panel show` asks this to
# start COSMIC's own after all.
set -uo pipefail

cosmic=/usr/libexec/bluecosm/cosmic-notifications
running="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/bluecosm-no-notifications"

pause=
# It takes the place of this, so it keeps the line to COSMIC's panel that the session gave
start() {
    [[ -z "${pause}" ]] || kill "${pause}" 2>/dev/null
    rm -f "${running}"
    exec "${cosmic}" "$@"
}

arguments=("$@")
trap 'start "${arguments[@]}"' USR1
trap '[[ -z "${pause}" ]] || kill "${pause}" 2>/dev/null; rm -f "${running}"; exit 0' TERM INT HUP
echo "$$" >"${running}"

if ! systemctl --user is-enabled --quiet bluecosm-panel.service ||
    systemctl --user is-failed --quiet bluecosm-panel.service; then
    start "$@"
fi

while true; do
    sleep infinity &
    pause=$!
    wait "${pause}"
done
