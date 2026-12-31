#!/usr/bin/env bash
# Measures what bluecosm-panel, bluecosm-dock, bluecosm-lock and bluecosm-saver do while nobody uses the computer: how often they wake
# up, how often they draw, and how much CPU time they spend. Fails if that is more than PERFORMANCE.md allows.
#
#   checks/at-rest.sh [folder with them]
#
# It needs sway, which runs without a screen here, and dbus-daemon. It takes almost a minute and a half.
set -euo pipefail

programs=$(realpath "${1:-target/debug}")
# How long they may take to start, and how long they are watched, in seconds
start=20
length=60
# One new minute on the clock is in that time, which takes about 35, or 70 on a busy machine
most_wakeups=120
most_pictures=6
# Guard against busy-spin loops that consume CPU without voluntary context switches
most_cpu_ms=5000
clk_tck=$(getconf CLK_TCK)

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

names=(bluecosm-panel bluecosm-dock bluecosm-lock bluecosm-saver)
# These show nothing until somebody needs them, or never
hidden=(bluecosm-lock bluecosm-saver)
declare -A ids wakeups pictures cpu_before
for name in "${names[@]}"; do
    WAYLAND_DISPLAY="${socket}" WAYLAND_DEBUG=client ICED_BACKEND=tiny-skia \
        "${programs}/${name}" >"${root}/${name}.log" 2>&1 &
    ids[${name}]=$!
done

wakeups() {
    local pid=${ids[$1]} total=0 f line v
    for f in "/proc/${pid}"/task/*/status; do
        [[ -r "${f}" ]] || continue
        while IFS= read -r line; do
            if [[ "${line}" == voluntary_ctxt_switches:* ]]; then
                v=${line#*:}
                v=${v//[[:space:]]/}
                total=$((total + ${v:-0}))
                break
            fi
        done <"${f}" 2>/dev/null || true
    done
    echo "${total}"
}
cpu_ticks() {
    awk '{ sub(/^.*\) /, ""); print $12 + $13 }' "/proc/${ids[$1]}/stat"
}
pictures() {
    grep -c -- '-> wl_surface[#@][0-9]*\.commit' "${root}/$1.log" || true
}
print_logs() {
    local name=$1
    grep -v '^\[' "${root}/${name}.log" || true
    tail -n 40 "${root}/${name}.log" || true
}

sleep "${start}"
for name in "${names[@]}"; do
    is_hidden=
    [[ " ${hidden[*]} " != *" ${name} "* ]] || is_hidden=yes
    if ! kill -0 "${ids[${name}]}" 2>/dev/null ||
        [[ -z "${is_hidden}" && "$(pictures "${name}")" == 0 ]]; then
        print_logs "${name}"
        echo "${name} didn't show up"
        exit 1
    fi
    wakeups[${name}]=$(wakeups "${name}")
    pictures[${name}]=$(pictures "${name}")
    cpu_before[${name}]=$(cpu_ticks "${name}")
done
sleep "${length}"
failed=0
for name in "${names[@]}"; do
    if ! kill -0 "${ids[${name}]}" 2>/dev/null; then
        echo "${name} crashed during the rest period."
        echo "What it said, and the last it told the compositor:"
        print_logs "${name}"
        failed=1
        continue
    fi
    woke=$(($(wakeups "${name}") - wakeups[${name}]))
    drew=$(($(pictures "${name}") - pictures[${name}]))
    cpu_now=$(cpu_ticks "${name}")
    cpu_ms=$(((cpu_now - cpu_before[${name}]) * 1000 / clk_tck))
    echo "In ${length} seconds at rest, ${name} woke up ${woke} times (at most ${most_wakeups})," \
        "drew ${drew} pictures (at most ${most_pictures})," \
        "and used ${cpu_ms} ms CPU (at most ${most_cpu_ms})."
    if ((woke > most_wakeups || drew > most_pictures || cpu_ms > most_cpu_ms)); then
        echo "Something in it doesn't rest. PERFORMANCE.md says what to do instead."
        echo "What it said, and the last it told the compositor:"
        print_logs "${name}"
        failed=1
    fi
done
exit "${failed}"
