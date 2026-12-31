#!/usr/bin/env bash
# Runs inside the test VM as root: `just vm-test`. Reports every check, then
# fails if any of them failed.
# shellcheck disable=SC2016,SC2317,SC2329  # the quoted commands expand in their own shell
set -uo pipefail
failed=0

check() {
    local what=$1 output
    shift
    if output=$("$@" 2>&1); then
        echo "ok    ${what}"
    else
        echo "FAIL  ${what}"
        printf '%s\n' "${output}" | tail -n 15 | sed 's/^/        /'
        failed=1
    fi
}

no_failed_units() {
    local units
    units=$(systemctl list-units --failed --plain --no-legend)
    echo "${units}"
    [[ -z "${units}" ]]
}

check "startup finishes" timeout 90 bash -c \
    'until [[ "$(systemctl is-system-running)" =~ ^(running|degraded)$ ]]; do sleep 1; done'
check "no failed services" no_failed_units
check "booted from the Bluecosm image" bash -c \
    'bootc status --json | jq -e ".status.booted.image.image.image | contains(\"bluecosm\")"'
check "login screen is running" systemctl is-active cosmic-greeter.service
check "automatic updates are on" systemctl is-active uupd.timer
check "ujust works" ujust --list
check "unsigned images are rejected by default" bash -c \
    'p=/etc/containers/policy.json; [[ -f $p ]] || p=/usr/share/containers/policy.json; jq -e ".default[0].type == \"reject\"" $p'
check "network and DNS work" curl -fsSI --retry 3 --max-time 15 https://dl.flathub.org/repo/flathub.flatpakrepo
check "nothing blocks bootc updates at shutdown" bash -c '! systemctl is-active boot.automount'
check "sudo and su have their security labels" bash -c \
    '[[ $(matchpathcon -V /usr/bin/sudo /usr/bin/su | grep -c verified) == 2 ]] && matchpathcon /usr/bin/sudo | grep sudo_exec_t'
zed_homebrew_cask() {
    local user home
    # Wait briefly if brew-setup.service is still unpacking on first boot
    timeout 30 bash -c \
        'while [[ "$(systemctl show -p ActiveState --value brew-setup.service)" == activating ]]; do sleep 1; done'
    user=$(awk -F: '$3 >= 1000 && $3 != 65534 { print $1; exit }' /etc/passwd)
    [[ -n "${user}" ]] || { echo "no regular user found"; return 1; }
    home=$(getent passwd "${user}" | cut -d: -f6)
    cleanup_zed() {
        su - "${user}" -c '/home/linuxbrew/.linuxbrew/bin/brew uninstall --cask zed' >/dev/null 2>&1 || true
    }
    trap cleanup_zed RETURN
    su - "${user}" -c '/home/linuxbrew/.linuxbrew/bin/brew install --cask zed'
    find /home/linuxbrew/.linuxbrew/Caskroom/zed -mindepth 1 -maxdepth 1 -type d ! -name '.*' | grep -q .
    /home/linuxbrew/.linuxbrew/bin/zed --version
    test -s "${home}/.local/share/applications/dev.zed.Zed.desktop"
}

check "SELinux is enforcing" bash -c '[[ $(getenforce) == Enforcing ]]'
check "image metadata and os-release are stamped" bash -c \
    'jq -e ".[\"image-name\"] == \"bluecosm\"" /usr/share/bluecosm/image-info.json && grep -qE "^PRETTY_NAME=\"Bluecosm " /etc/os-release'

uutils_selinux_live() {
    # shellcheck disable=SC2010
    ls -Z /usr/bin/sudo | grep -q sudo_exec_t || return 1
    stat -c '%C' /usr/bin/sudo | grep -q . || return 1
    local d
    d=$(mktemp -d) || return 1
    trap 'rm -rf "${d}"' RETURN
    mkdir -Z "${d}/sub" || return 1
    test -d "${d}/sub" || return 1
}

sudo_rs_live() {
    [[ "$(sudo -u test id -un)" == "test" ]] || return 1
    [[ "$(BLUECOSM_ENV_CHECK=ok sudo -E printenv BLUECOSM_ENV_CHECK)" == "ok" ]] || return 1
    sudo -l -U test >/dev/null || return 1
    [[ "$(su - test -c 'whoami')" == "test" ]] || return 1
}

vfat_cp_rp_live() {
    local src img mnt
    src=$(mktemp) || return 1
    img=$(mktemp --suffix=.img) || return 1
    mnt=$(mktemp -d) || return 1
    trap 'umount "${mnt}" >/dev/null 2>&1 || true; rm -rf "${src}" "${img}" "${mnt}"' RETURN
    echo "efi-test" > "${src}" || return 1
    if command -v mkfs.vfat >/dev/null; then
        truncate -s 2M "${img}" || return 1
        mkfs.vfat "${img}" >/dev/null || return 1
        mount -o loop "${img}" "${mnt}" || return 1
        cp -rp "${src}" "${mnt}/test.txt" || return 1
        cmp -s "${src}" "${mnt}/test.txt" || return 1
    elif [[ -d /boot/efi ]]; then
        local dst="/boot/efi/.bluecosm-cp-test-$$"
        trap 'rm -f "${dst}"; rm -rf "${src}" "${img}" "${mnt}"' RETURN
        cp -rp "${src}" "${dst}" || return 1
        cmp -s "${src}" "${dst}" || return 1
    else
        echo "no mkfs.vfat or /boot/efi available"
        return 1
    fi
}

check "uutils SELinux flags work live" uutils_selinux_live
check "sudo-rs and su-rs work under enforcing SELinux" sudo_rs_live
check "GNU cp -rp works on VFAT without ACL error" vfat_cp_rp_live
check "Zed installs via Homebrew cask on Linux" zed_homebrew_cask
exit "${failed}"
