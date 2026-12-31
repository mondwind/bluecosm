#!/usr/bin/env bash
# Starts Bluecosm's panel and target inside the Bluecosm session.
# Restarts Bluecosm's panel with exponential backoff if it crashes so panel and
# org.freedesktop.Notifications stay Bluecosm-native without falling back to COSMIC.
set -uo pipefail

if command -v systemctl > /dev/null; then
    systemctl --user start --no-block bluecosm-session.target || true
fi

panel=
waiter=
trap '[[ -z "${panel}" ]] || kill "${panel}" 2>/dev/null; [[ -z "${waiter}" ]] || kill "${waiter}" 2>/dev/null; exit 0' TERM INT HUP

pause=1
max_pause=30
while true; do
    started=${SECONDS}
    /usr/bin/bluecosm-panel "$@" &
    panel=$!
    wait "${panel}" && exit 0
    panel=
    if ((SECONDS - started >= 60)); then
        pause=1
    fi
    echo "Bluecosm's panel stopped unexpectedly; restarting in ${pause}s." >&2
    sleep "${pause}" &
    waiter=$!
    wait "${waiter}" || true
    waiter=
    pause=$((pause * 2))
    if ((pause > max_pause)); then
        pause=${max_pause}
    fi
done
