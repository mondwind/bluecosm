# Install or update Isle, an island at the top of the screen
install-isle:
    #!/usr/bin/env bash
    set -euo pipefail
    script=$(curl -fsSL --retry 3 https://raw.githubusercontent.com/mondwind/isle/cosmic/get-cosmic.sh)
    bash -c "${script}"

# Remove Isle and give COSMIC its clock and notifications back
uninstall-isle:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ ! -x "${HOME}/.local/bin/isle-cosmic-uninstall" ]]; then
        echo "Isle isn't installed."
        exit 0
    fi
    "${HOME}/.local/bin/isle-cosmic-uninstall"
