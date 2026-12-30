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
check "SELinux is enforcing" bash -c '[[ $(getenforce) == Enforcing ]]'
exit "${failed}"
