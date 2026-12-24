#!/usr/bin/env bash
# Measures what bluecosm-panel does while nobody uses the computer: how often it wakes up, and how
# often it draws. Fails if that is more than PERFORMANCE.md allows.
#
#   checks/at-rest.sh [folder with bluecosm-panel]
#
# It needs sway, which runs without a screen here, and dbus-daemon. It takes almost a minute and a half.
set -euo pipefail

programs=$(realpath "${1:-target/debug}")
# How long the panel may take to start, and how long it is watched, in seconds
start=20
length=60
# One new minute on the clock is in that time, which takes about 35, or 70 on a busy machine
most_wakeups=120
most_pictures=6

if [[ -z "${INSIDE:-}" ]]; then
    INSIDE=1 exec dbus-run-session -- "$0" "${programs}"
fi

# Nothing of the user's own takes part
root=$(mktemp -d)
trap 'kill $(jobs -p) 2>/dev/null || true; wait; rm -rf "${root}"' EXIT
export HOME="${root}" XDG_RUNTIME_DIR="${root}/run"
export XDG_CONFIG_HOME="${root}/config" XDG_STATE_HOME="${root}/state" XDG_CACHE_HOME="${root}/cache"
mkdir -m 700 "${XDG_RUNTIME_DIR}"
unset DISPLAY WAYLAND_DISPLAY
export DBUS_SYSTEM_BUS_ADDRESS="unix:path=${root}/no-system"

echo 'output HEADLESS-1 resolution 1920x1080' >"${root}/sway"
# Fedora's may raise its own priority, which containers don't let any program do. A copy may not, so it runs.
cp "$(command -v sway)" "${root}/compositor"
WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1 \
    "${root}/compositor" --config "${root}/sway" >"${root}/sway.log" 2>&1 &
for _ in {1..50}; do
    socket=$(find "${XDG_RUNTIME_DIR}" -name 'wayland-*' -type s -printf '%f\n' | head -n 1)
    [[ -n "${socket}" ]] && break
    sleep 0.2
done
if [[ -z "${socket}" ]]; then
    cat "${root}/sway.log"
    echo "sway didn't start"
    exit 1
fi

WAYLAND_DISPLAY="${socket}" WAYLAND_DEBUG=client ICED_BACKEND=tiny-skia \
    "${programs}/bluecosm-panel" >"${root}/panel.log" 2>&1 &
panel=$!

wakeups() {
    cat "/proc/${panel}"/task/*/status | awk '/^voluntary_ctxt_switches/ { all += $2 } END { print all }'
}
pictures() {
    grep -c -- '-> wl_surface[#@][0-9]*\.commit' "${root}/panel.log" || true
}

sleep "${start}"
if ! kill -0 "${panel}" 2>/dev/null || (($(pictures) == 0)); then
    grep -v '^\[' "${root}/panel.log" || true
    echo "The panel didn't show up"
    exit 1
fi
wakeups=$(wakeups)
pictures=$(pictures)
sleep "${length}"
wakeups=$(($(wakeups) - wakeups))
pictures=$(($(pictures) - pictures))

echo "In ${length} seconds at rest, the panel woke up ${wakeups} times (at most ${most_wakeups})" \
    "and drew ${pictures} pictures (at most ${most_pictures})."
if ((wakeups > most_wakeups || pictures > most_pictures)); then
    echo "Something in the panel doesn't rest. PERFORMANCE.md says what to do instead."
    echo "What it said, and the last it told the compositor:"
    grep -v '^\[' "${root}/panel.log" || true
    tail -n 40 "${root}/panel.log"
    exit 1
fi
