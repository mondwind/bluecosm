#!/usr/bin/env bash
# Starts Bluecosm's panel and target inside the Bluecosm session.
# Falls back to stock COSMIC's panel if Bluecosm's keeps crashing.
set -uo pipefail

if command -v systemctl > /dev/null; then
    systemctl --user start --no-block bluecosm-session.target || true
fi

panel=
trap '[[ -z "${panel}" ]] || kill "${panel}" 2>/dev/null; exit 0' TERM INT HUP

crashes=()
while true; do
    /usr/bin/bluecosm-panel "$@" &
    panel=$!
    wait "${panel}" && exit 0
    now=${SECONDS}
    crashes+=("${now}")
    if ((${#crashes[@]} >= 4 && now - crashes[-4] < 60)); then
        echo "Bluecosm's panel keeps crashing, so COSMIC's takes over." >&2
        if command -v systemctl > /dev/null; then
            systemctl --user stop --no-block bluecosm-dock.service 2> /dev/null || true
        fi
        exec /usr/bin/cosmic-panel "$@"
    fi
    sleep 1
done
