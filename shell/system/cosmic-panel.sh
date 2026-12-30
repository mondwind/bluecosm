#!/usr/bin/env bash
# Hides COSMIC's own panel while Bluecosm's is in use, or shows it again: `cosmic-panel hide`.
# COSMIC's dock stays. Its notifications come and go with the panel. `leave` is for the end of the session:
# the panel is there the next time, and nothing starts now. It goes to /usr/libexec/bluecosm/cosmic-panel.
set -euo pipefail

file="cosmic/com.system76.CosmicPanel/v1/entries"
own="${XDG_CONFIG_HOME:-${HOME}/.config}/${file}"
# Only a panel that was hidden here comes back
hidden="${XDG_STATE_HOME:-${HOME}/.local/state}/bluecosm/cosmic-panel-hidden"

# The names of the panels that COSMIC shows, such as "Panel" and "Dock"
names() {
    local from="${own}"
    [[ -e "${from}" ]] || from="/usr/share/${file}"
    # Without a match there are no panels, which is fine
    grep -o '"[^"]*"' "${from}" || true
}

# Under another name until it is whole, because COSMIC reads it as soon as it changes
write() {
    mkdir -p "${own%/*}"
    printf '[%s]\n' "$(paste -sd, -)" > "${own}.new"
    mv "${own}.new" "${own}"
}

# Bluecosm's panel receives notifications, if the image has what lets COSMIC's step back for that
notifications=/usr/libexec/bluecosm/cosmic-notifications
stand_in="${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/bluecosm-no-notifications"

hide_notifications() {
    [[ -x "${notifications}" ]] || return 0
    # The session starts it again, which then waits. A name has no more than 15 letters here.
    pkill -u "$(id -u)" -x cosmic-notifica || true
}

show_notifications() {
    local id
    id=$(cat "${stand_in}" 2>/dev/null) || return 0
    # The number may belong to something else by now
    if [[ "${id}" =~ ^[0-9]+$ ]] && grep -qa cosmic-notifications "/proc/${id}/cmdline" 2>/dev/null; then
        kill -USR1 "${id}"
    fi
}

case "${1:-}" in
    hide)
        hide_notifications
        now=$(names)
        grep -qx '"Panel"' <<< "${now}" || exit 0
        mkdir -p "${hidden%/*}"
        touch "${hidden}"
        { grep -vx '"Panel"' <<< "${now}" || true; } | write
        ;;
    show | leave)
        [[ "$1" == leave ]] || show_notifications
        [[ -e "${hidden}" ]] || exit 0
        now=$(names)
        if ! grep -qx '"Panel"' <<< "${now}"; then
            # Not an empty name where there is no dock
            { echo '"Panel"'; [[ -z "${now}" ]] || echo "${now}"; } | write
        fi
        rm "${hidden}"
        ;;
    *)
        echo "Say hide, show or leave" >&2
        exit 2
        ;;
esac
