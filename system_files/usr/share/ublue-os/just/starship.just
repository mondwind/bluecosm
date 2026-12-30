# Install or update the Starship prompt with Bluecosm's settings
install-starship:
    #!/usr/bin/env bash
    set -euo pipefail
    share=/usr/share/bluecosm/starship
    config="${HOME}/.config/starship.toml"
    tmp=$(mktemp -d)
    trap 'rm -rf "${tmp}"' EXIT
    # The static build, so the same program runs in every toolbox and distrobox. Its checksums come with the
    # image, so nobody can change both. For a new version, take them from the release's .sha256 files.
    version=1.28.1
    case "$(uname -m)" in
        x86_64) sum=e37c84a07c3ed34da273934c2474380ddac1f1c67a6593051e8a938b04e3e168 ;;
        aarch64) sum=d75976c3c9dc52da148657e7615ac04f7aa93ae0c87e5c67cd938e252812bdb4 ;;
        *) echo "There is no Starship for this processor."; exit 1 ;;
    esac
    file="starship-$(uname -m)-unknown-linux-musl.tar.gz"
    curl -fsSL --retry 3 -o "${tmp}/${file}" \
        "https://github.com/starship/starship/releases/download/v${version}/${file}"
    echo "${sum}  ${tmp}/${file}" | sha256sum --check --quiet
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
