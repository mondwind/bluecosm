# Update the system, Flatpaks and Homebrew now
update:
    #!/usr/bin/env bash
    set -euo pipefail
    if systemctl is-active --quiet uupd.service; then
        echo "An automatic update is already running. Follow it with: journalctl -fu uupd.service"
        exit 1
    fi
    sudo bootc upgrade
    flatpak update -y
    brew=/home/linuxbrew/.linuxbrew/bin/brew
    if [[ -x "${brew}" ]]; then
        "${brew}" upgrade
    fi
    echo "A new system version, if there was one, starts at the next restart."

# Go back to the previous system version at the next restart
rollback:
    #!/usr/bin/env bash
    set -euo pipefail
    sudo bootc status
    read -rp "Go back to the version listed as rollback? [y/N] " answer
    [[ "${answer}" == [yY] ]] || exit 0
    sudo bootc rollback
    echo "Restart to use the previous version. Automatic updates are still on: ujust toggle-updates turns them off."

# Turn automatic updates on or off
toggle-updates:
    #!/usr/bin/env bash
    set -euo pipefail
    if systemctl is-enabled --quiet uupd.timer; then
        sudo systemctl disable --now uupd.timer
        echo "Automatic updates are off."
    else
        sudo systemctl enable --now uupd.timer
        echo "Automatic updates are on."
    fi

# Show the running, waiting and previous system versions
status:
    sudo bootc status
