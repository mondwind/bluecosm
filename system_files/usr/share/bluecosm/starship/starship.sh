# shellcheck shell=bash
# Starts Starship in Bash, on the host and in containers that share your home
# folder. Written by `ujust install-starship` and loaded from ~/.bashrc.

if [[ $- == *i* && -x "${HOME}/.local/bin/starship" ]]; then
    # Work out which container this is, for the badge in the prompt. Start clean,
    # because a container can inherit these from the terminal that entered it.
    unset BLUECOSM_TOOLBOX BLUECOSM_DISTROBOX BLUECOSM_CONTAINER BLUECOSM_BOX_OS
    if [[ -e /run/.containerenv || -e /.dockerenv ]]; then
        __bluecosm_name=""
        if [[ -r /run/.containerenv ]]; then
            __bluecosm_name=$(sed -n 's/^name="\(.*\)"$/\1/p' /run/.containerenv)
        fi
        if [[ -e /run/.toolboxenv ]]; then
            export BLUECOSM_TOOLBOX="${__bluecosm_name:-toolbox}"
        elif [[ -n "${DISTROBOX_ENTER_PATH:-}" ]]; then
            export BLUECOSM_DISTROBOX="${__bluecosm_name:-${CONTAINER_ID:-distrobox}}"
        else
            export BLUECOSM_CONTAINER="${__bluecosm_name:-${HOSTNAME:-container}}"
        fi
        if [[ -r /etc/os-release ]]; then
            # shellcheck source=/dev/null
            BLUECOSM_BOX_OS=$(. /etc/os-release && printf '%s' "${ID:-linux}${VERSION_ID:+ ${VERSION_ID}}")
            export BLUECOSM_BOX_OS
        fi
        unset __bluecosm_name
    fi
    eval "$("${HOME}/.local/bin/starship" init bash)"
fi
