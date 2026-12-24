#!/usr/bin/env bash
# Hides COSMIC's own panel while Bluecosm's is in use, or shows it again: `cosmic-panel hide`.
# COSMIC's dock stays. It goes to /usr/libexec/bluecosm/cosmic-panel.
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

case "${1:-}" in
    hide)
        now=$(names)
        grep -qx '"Panel"' <<< "${now}" || exit 0
        mkdir -p "${hidden%/*}"
        touch "${hidden}"
        { grep -vx '"Panel"' <<< "${now}" || true; } | write
        ;;
    show)
        [[ -e "${hidden}" ]] || exit 0
        now=$(names)
        if ! grep -qx '"Panel"' <<< "${now}"; then
            # Not an empty name where there is no dock
            { echo '"Panel"'; [[ -z "${now}" ]] || echo "${now}"; } | write
        fi
        rm "${hidden}"
        ;;
    *)
        echo "Say hide or show" >&2
        exit 2
        ;;
esac
