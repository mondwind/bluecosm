# shellcheck shell=bash
# Rust tools under familiar names, for interactive Bash only, so scripts never see
# them. zz- because Fedora sets its own ls aliases in this folder first.
if [[ -n "${BASH_VERSION:-}" && $- == *i* ]]; then
    # Switched off per user by `ujust toggle-rust-shell`
    if [[ ! -e "${XDG_CONFIG_HOME:-${HOME}/.config}/bluecosm/plain-shell" ]]; then
        # eza has other meanings for some options of ls, such as -t, and reads names from its input
        # if that isn't a terminal. Then it is the usual ls.
        __bluecosm_ls() {
            local word
            [[ -t 0 ]] || { command ls --color=auto "$@"; return; }
            for word in "$@"; do
                case "${word}" in
                    --) break ;;
                    --* | -*[!laA1dhrR]*) command ls --color=auto "$@"; return ;;
                esac
            done
            eza --group-directories-first "$@"
        }
        alias ls=__bluecosm_ls
        alias ll='eza --group-directories-first --long'
        alias l.='eza --list-dirs .*'
        alias cat='bat --plain --paging=never'
    fi
    # z jumps to a folder you have visited before
    eval "$(zoxide init bash)"
fi
