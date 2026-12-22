# Install or update the Starship prompt with Bluecosm's settings
install-starship:
    #!/usr/bin/env bash
    set -euo pipefail
    share=/usr/share/bluecosm/starship
    config="${HOME}/.config/starship.toml"
    tmp=$(mktemp -d)
    trap 'rm -rf "${tmp}"' EXIT
    # The static build, so the same program runs in every toolbox and distrobox
    file="starship-$(uname -m)-unknown-linux-musl.tar.gz"
    url=https://github.com/starship/starship/releases/latest/download
    curl -fsSL --retry 3 -o "${tmp}/${file}" "${url}/${file}"
    sum=$(curl -fsSL --retry 3 "${url}/${file}.sha256")
    echo "${sum%% *}  ${tmp}/${file}" | sha256sum --check --quiet
    tar -xzf "${tmp}/${file}" -C "${tmp}" starship
    install -Dm755 "${tmp}/starship" "${HOME}/.local/bin/starship"

    if [[ -e "${config}" ]] && ! cmp -s "${share}/starship.toml" "${config}"; then
        backup="${config}.backup-$(date +%Y%m%d-%H%M%S)"
        cp "${config}" "${backup}"
        echo "Your previous Starship settings are saved as ${backup}"
    fi
    install -Dm644 "${share}/starship.toml" "${config}"
    # In your home folder, because containers can't see the host's /usr/share
    install -Dm644 "${share}/starship.sh" "${HOME}/.config/bluecosm/starship.sh"
    if ! grep -qF '# >>> bluecosm starship >>>' "${HOME}/.bashrc" 2>/dev/null; then
        # Start on a new line if the file doesn't end with one
        if [[ -s "${HOME}/.bashrc" && -n $(tail -c1 "${HOME}/.bashrc") ]]; then
            echo >> "${HOME}/.bashrc"
        fi
        printf '%s\n' '# >>> bluecosm starship >>>' \
            'if [ -r "$HOME/.config/bluecosm/starship.sh" ]; then . "$HOME/.config/bluecosm/starship.sh"; fi' \
            '# <<< bluecosm starship <<<' >> "${HOME}/.bashrc"
    fi
    echo "Starship is installed. Open a new terminal, or enter a toolbox, to see it."

# Remove the Starship prompt
uninstall-starship:
    #!/usr/bin/env bash
    set -euo pipefail
    hook="${HOME}/.config/bluecosm/starship.sh"
    config="${HOME}/.config/starship.toml"
    if [[ ! -e "${hook}" ]]; then
        echo "Starship wasn't installed with ujust install-starship."
        exit 0
    fi
    if [[ -e "${HOME}/.bashrc" ]]; then
        sed -i --follow-symlinks '/^# >>> bluecosm starship >>>$/,/^# <<< bluecosm starship <<<$/d' "${HOME}/.bashrc"
    fi
    rm -f "${hook}" "${HOME}/.local/bin/starship"
    if cmp -s /usr/share/bluecosm/starship/starship.toml "${config}"; then
        rm "${config}"
    elif [[ -e "${config}" ]]; then
        echo "Kept ${config}, because it differs from Bluecosm's settings."
    fi
    echo "Starship is removed. Open a new terminal to get the plain prompt back."
