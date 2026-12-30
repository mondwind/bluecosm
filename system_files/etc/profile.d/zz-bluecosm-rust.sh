# shellcheck shell=bash
# Rust tools under familiar names, for interactive Bash only, so scripts never see
# them. zz- because Fedora sets its own ls aliases in this folder first.
if [[ -n "${BASH_VERSION:-}" && $- == *i* ]]; then
    # Switched off per user by `ujust toggle-rust-shell`
    if [[ ! -e "${XDG_CONFIG_HOME:-${HOME}/.config}/bluecosm/plain-shell" ]]; then
        # ls stays, because eza has other meanings for some of its options, such as -t
        alias ll='eza --group-directories-first --long'
        alias l.='eza --list-dirs .*'
        alias cat='bat --plain --paging=never'
    fi
    # z jumps to a folder you have visited before
    eval "$(zoxide init bash)"
fi
