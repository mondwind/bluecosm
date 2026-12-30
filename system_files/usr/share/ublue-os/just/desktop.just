# Turn on Bluecosm's own desktop: panel, dock, launcher, quick menu, lock screen and settings
install-bluecosm-desktop:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ "$(id -u)" == 0 ]]; then
        echo "Run this without sudo: it changes the desktop of your own account."
        exit 1
    fi
    entry=com.system76.CosmicSettings.desktop
    own="${XDG_DATA_HOME:-${HOME}/.local/share}/applications/${entry}"
    # "Settings" in the app library and the dock opens Bluecosm's
    if [[ -e "${own}" && ! -L "${own}" ]]; then
        echo "Kept your own ${own}, so \"Settings\" opens what that says."
    else
        mkdir -p "${own%/*}"
        ln -sfn "/usr/share/bluecosm/desktop/${entry}" "${own}"
    fi
    systemctl --user enable --quiet bluecosm-panel.service bluecosm-saver.service
    if ! systemctl --user is-active --quiet cosmic-session.target; then
        echo "Bluecosm's desktop is on. It starts when you log in to COSMIC."
        exit 0
    fi
    # Ones that were started by hand would close the new ones, or do everything twice
    for name in bluecosm-panel bluecosm-dock bluecosm-saver; do
        if ! systemctl --user is-active --quiet "${name}.service"; then
            pkill -u "$(id -u)" -x "${name}" || true
        fi
    done
    sleep 1
    systemctl --user reset-failed bluecosm-panel.service bluecosm-dock.service bluecosm-saver.service 2>/dev/null || true
    systemctl --user start bluecosm-panel.service bluecosm-dock.service bluecosm-saver.service
    sleep 2
    if ! systemctl --user is-active --quiet bluecosm-panel.service; then
        echo "The panel didn't start. This shows why: journalctl --user -u bluecosm-panel.service"
        echo "To go back to COSMIC's: ujust uninstall-bluecosm-desktop"
        exit 1
    fi
    echo "Bluecosm's desktop is on. To go back to COSMIC's: ujust uninstall-bluecosm-desktop"
    echo "Once you log in again, the dock's Settings icon opens Bluecosm's settings, windows get its title bars, and its lock screen comes."

# Turn off Bluecosm's desktop and go back to COSMIC's panel, dock and settings
uninstall-bluecosm-desktop:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ "$(id -u)" == 0 ]]; then
        echo "Run this without sudo: it changes the desktop of your own account."
        exit 1
    fi
    entry=com.system76.CosmicSettings.desktop
    own="${XDG_DATA_HOME:-${HOME}/.local/share}/applications/${entry}"
    systemctl --user disable --now --quiet bluecosm-panel.service bluecosm-saver.service
    systemctl --user stop --quiet bluecosm-dock.service
    /usr/libexec/bluecosm/cosmic-panel show
    bluecosm-dock give-back
    # Icons, font and stylesheet, also of GNOME's apps
    bluecosm-saver --undress || true
    if [[ "$(readlink "${own}")" == "/usr/share/bluecosm/desktop/${entry}" ]]; then
        rm "${own}"
    fi
    echo "COSMIC's own panel, dock, launcher and settings are back. Your arrangement of Bluecosm's panel is kept."
    echo "Once you log in again, the dock's Settings icon opens COSMIC's settings, and its title bars and lock screen are back."
    quiet="${XDG_CONFIG_HOME:-${HOME}/.config}/cosmic/com.system76.CosmicNotifications/v1/do_not_disturb"
    if [[ "$(cat "${quiet}" 2>/dev/null)" == true ]]; then
        echo "Do Not Disturb is on. You can turn it off at the bell in the panel."
    fi
