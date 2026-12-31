#!/usr/bin/env bash
# Starts the native Bluecosm Wayland session by scoping Bluecosm's wrappers and desktop entry
# overrides to this session's PATH and XDG_DATA_DIRS, leaving stock COSMIC untouched.
set -euo pipefail

# Match start-cosmic: acquire the user's login-shell environment before prepending session paths.
# Embed the script path directly instead of relying on $0, which fish does not set for `-c`.
if [[ -n "${SHELL:-}" && "${1:-}" != "--in-login-shell" ]]; then
    self=$(realpath -e -- "$0" 2> /dev/null || printf '%s' "$0")
    quoted_self="'${self//\'/\'\\\'\'}'"
    exec "${SHELL}" -l -c "exec ${quoted_self} --in-login-shell"
fi

orig_path="${PATH}"
had_xdg_data_dirs=0
orig_xdg_data_dirs=""
if [[ -v XDG_DATA_DIRS ]]; then
    had_xdg_data_dirs=1
    orig_xdg_data_dirs="${XDG_DATA_DIRS}"
fi

export PATH="/usr/libexec/bluecosm/session-bin:${orig_path}"
export XDG_DATA_DIRS="/usr/share/bluecosm/session:${orig_xdg_data_dirs:-/usr/local/share:/usr/share}"
export BLUECOSM_SESSION=1
# Ensure start-cosmic execs cosmic-session directly instead of wrapping in dbus-run-session.
if [[ -z "${DBUS_SESSION_BUS_ADDRESS:-}" && -S "/run/user/${UID}/bus" ]]; then
    export DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/${UID}/bus"
fi

if command -v systemctl > /dev/null; then
    while IFS= read -r unit; do
        [[ -n "${unit}" ]] || continue
        if [[ "$(systemctl --user show -p PartOf --value "${unit}" 2> /dev/null || true)" == "bluecosm-session.target" ]]; then
            systemctl --user reset-failed "${unit}" 2> /dev/null || true
        fi
    done < <(systemctl --user --no-legend --state=failed --plain list-units 2> /dev/null | cut -f1 -d' ' || true)

    systemctl --user import-environment PATH XDG_DATA_DIRS BLUECOSM_SESSION || true
fi

cleaned=0
child=
cleanup() {
    ((cleaned == 0)) || return 0
    cleaned=1
    if command -v systemctl > /dev/null; then
        systemctl --user stop --no-block bluecosm-session.target 2> /dev/null || true
        systemctl --user unset-environment BLUECOSM_SESSION 2> /dev/null || true
        PATH="${orig_path}" systemctl --user import-environment PATH 2> /dev/null || true
        if ((had_xdg_data_dirs == 1)); then
            XDG_DATA_DIRS="${orig_xdg_data_dirs}" systemctl --user import-environment XDG_DATA_DIRS 2> /dev/null || true
        else
            systemctl --user unset-environment XDG_DATA_DIRS 2> /dev/null || true
        fi
    fi
}

# shellcheck disable=SC2329 # invoked by on_signal trap handler
signal_tree() {
    local pid=$1 sig=$2 child_pid children_file
    for children_file in "/proc/${pid}/task/"*/children; do
        [[ -r "${children_file}" ]] || continue
        for child_pid in $(<"${children_file}"); do
            signal_tree "${child_pid}" "${sig}"
        done
    done
    kill "-${sig}" "${pid}" 2> /dev/null || true
}

# shellcheck disable=SC2329 # invoked via trap
on_signal() {
    if [[ -n "${child}" ]]; then
        signal_tree "${child}" TERM
        wait "${child}" 2> /dev/null || true
    fi
    cleanup
    exit 143
}

trap cleanup EXIT
trap on_signal TERM HUP INT

/usr/bin/start-cosmic --in-login-shell &
child=$!
status=0
wait "${child}" || status=$?
cleanup
exit "${status}"
