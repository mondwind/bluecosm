# Switch between eza and bat, and the plain ls and cat, in your terminal
toggle-rust-shell:
    #!/usr/bin/env bash
    set -euo pipefail
    off="${XDG_CONFIG_HOME:-${HOME}/.config}/bluecosm/plain-shell"
    if [[ -e "${off}" ]]; then
        rm "${off}"
        echo "ls runs eza and cat runs bat again. Open a new terminal to use them."
    else
        mkdir -p "${off%/*}"
        touch "${off}"
        echo "ls and cat are the plain commands again. Open a new terminal to use them."
    fi
