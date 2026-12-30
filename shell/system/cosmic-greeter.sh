#!/usr/bin/env bash
# COSMIC's session starts its lock screen by the name `cosmic-greeter`, which is its login screen too.
# The image puts this there instead, so that Bluecosm's lock screen comes with Bluecosm's desktop.
# Everything else, also a lock screen that keeps crashing, goes to COSMIC's own.
set -uo pipefail

cosmic=/usr/libexec/bluecosm/cosmic-greeter
bluecosm=/usr/bin/bluecosm-lock

if [[ "$(id -un)" == cosmic-greeter ]] ||
    ! systemctl --user is-enabled --quiet bluecosm-panel.service; then
    exec "${cosmic}" "$@"
fi

lock=
trap '[[ -z "${lock}" ]] || kill "${lock}" 2>/dev/null; exit 0' TERM INT HUP

# When it crashes, the compositor keeps the screen locked and shows nothing. It locks again as soon as
# it is back, and so does COSMIC's.
crashes=()
while true; do
    "${bluecosm}" &
    lock=$!
    wait "${lock}" && exit 0
    now=${SECONDS}
    crashes+=("${now}")
    if ((${#crashes[@]} >= 4 && now - crashes[-4] < 60)); then
        echo "Bluecosm's lock screen keeps crashing, so COSMIC's takes over." >&2
        exec "${cosmic}" "$@"
    fi
done
