#!/usr/bin/env bash
# Starts Bluecosm's lock screen inside the Bluecosm session.
# Falls back to stock COSMIC's lock screen if Bluecosm's keeps crashing.
set -uo pipefail

lock=
trap '[[ -z "${lock}" ]] || kill "${lock}" 2>/dev/null; exit 0' TERM INT HUP

crashes=()
while true; do
    /usr/bin/bluecosm-lock &
    lock=$!
    wait "${lock}" && exit 0
    now=${SECONDS}
    crashes+=("${now}")
    if ((${#crashes[@]} >= 4 && now - crashes[-4] < 60)); then
        echo "Bluecosm's lock screen keeps crashing, so COSMIC's takes over." >&2
        exec /usr/bin/cosmic-greeter "$@"
    fi
done
