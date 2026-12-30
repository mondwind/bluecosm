#!/usr/bin/env bash
# The test VM: builds a disk from the current worktree and runs it, without sudo.
# Works on the host and from inside a toolbox or distrobox. See docs/dev-environment.md.
set -euo pipefail

self=$(realpath "$0")
repo=$(dirname "$(dirname "${self}")")

# KVM, libvirt and podman live on the host, so go there first
if [[ -f /run/.containerenv ]]; then
    settings=()
    for setting in VM_NAME VM_SSH_PORT VM_MEMORY VM_CPUS; do
        [[ -z "${!setting:-}" ]] || settings+=("${setting}=${!setting}")
    done
    if command -v distrobox-host-exec >/dev/null; then
        exec distrobox-host-exec env "${settings[@]}" "${self}" "$@"
    fi
    exec flatpak-spawn --host env "${settings[@]}" "${self}" "$@"
fi

cd "${repo}"
export LIBVIRT_DEFAULT_URI=qemu:///session
# Another name (with another VM_SSH_PORT) gives a second VM next to the first
name="${VM_NAME:-bluecosm}"
image="localhost/bluecosm:testing"
dir="${repo}/output/vm"
[[ "${name}" == bluecosm ]] || dir+="-${name}"
base="${dir}/base.qcow2" # as built, never booted
disk="${dir}/disk.qcow2" # what the VM changes, on top of the base
key="${dir}/id_ed25519"
port="${VM_SSH_PORT:-2222}"
memory="${VM_MEMORY:-4096}"
cpus="${VM_CPUS:-4}"

die() {
    echo "vm: $*" >&2
    exit 1
}

exists() { virsh dominfo "${name}" &>/dev/null; }
running() { [[ "$(virsh domstate "${name}" 2>/dev/null)" == running ]]; }

in_vm() {
    ssh -i "${key}" -p "${port}" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 -o BatchMode=yes \
        root@127.0.0.1 "$@"
}

# What the worktree looked like when the disk was built
revision() {
    local rev
    rev="$(git rev-parse --abbrev-ref HEAD) $(git rev-parse --short HEAD)"
    [[ -z "$(git status --porcelain)" ]] || rev+=" + uncommitted changes"
    echo "${rev}, $(date '+%Y-%m-%d %H:%M')"
}

remove() {
    if exists; then
        ! running || virsh destroy "${name}" >/dev/null
        virsh undefine "${name}" --nvram --tpm >/dev/null
    fi
}

warn_if_behind() {
    git fetch --quiet origin main || echo "vm: couldn't reach GitHub to look for newer changes" >&2
    local behind
    behind=$(git rev-list --count HEAD..origin/main)
    ((behind == 0)) || echo "vm: this branch lacks ${behind} commits that are on GitHub's main" >&2
}

# The image normally takes the desktop/helpers workspace and the window manager from GitHub, as
# published from main. The VM should show the worktree's. Unchanged ones come from podman's cache.
build_part() {
    local part=$1 containerfile=$2 context=$3 ignore
    ignore=$(mktemp)
    printf '%s\n' target output .git >"${ignore}"
    podman build --ignorefile "${ignore}" -f "${containerfile}" --tag "localhost/bluecosm-${part}:worktree" "${context}"
    rm -f "${ignore}"
}

make_disk() {
    command -v bcvk >/dev/null || die "bcvk is missing. On the host: sudo dnf install bcvk"
    mkdir -p "${dir}"
    revision >"${dir}/revision.new"
    warn_if_behind
    local parts=()
    build_part shell shell/Containerfile .
    parts+=("--build-context=ghcr.io/mondwind/bluecosm-shell:latest=container-image://localhost/bluecosm-shell:worktree")
    build_part comp compositor/Containerfile compositor
    parts+=("--build-context=ghcr.io/mondwind/bluecosm-comp:latest=container-image://localhost/bluecosm-comp:worktree")
    toolbox run -c bluecosm env EXTRA_BUILD_ARGS="${parts[*]}" just build
    rm -f "${base}.new"
    bcvk to-disk --format qcow2 --filesystem btrfs --disk-size 30G "${image}" "${base}.new"
    # Only now drop the old VM, so a failed build leaves it usable
    remove
    rm -f "${disk}"
    mv -f "${base}.new" "${base}"
    mv -f "${dir}/revision.new" "${dir}/revision"
}

# The login and SSH access are passed to systemd as credentials when the VM
# starts. They are never part of the image or of the disk's build.
credential() { printf 'io.systemd.credential.binary:%s=%s' "$1" "$(base64 -w0)"; }

create() {
    [[ -f "${base}" ]] || die "no disk yet: run 'just vm-new'"
    [[ -f "${disk}" ]] || qemu-img create -q -f qcow2 -b "${base}" -F qcow2 "${disk}"
    [[ -f "${key}" ]] || ssh-keygen -q -t ed25519 -N '' -C bluecosm-test-vm -f "${key}"
    local unit wants
    # systemd's own ssh.authorized_keys.root credential does nothing on the first
    # boot, because /root points into /var, which is still empty then
    unit=$(credential systemd.extra-unit.test-setup.service <<UNIT
[Unit]
Description=Create the test login and allow SSH (test VM only)
After=systemd-tmpfiles-setup.service
Before=sshd.service cosmic-greeter.service
[Service]
Type=oneshot
RemainAfterExit=yes
ExecStart=/bin/sh -c 'id test || useradd -m -G wheel test; echo test:test | chpasswd'
ExecStart=/bin/sh -c 'install -d -m 700 /var/roothome/.ssh && echo "$(<"${key}.pub")" > /var/roothome/.ssh/authorized_keys && restorecon -R /var/roothome/.ssh'
UNIT
    )
    wants=$(credential systemd.unit-dropin.multi-user.target <<'UNIT'
[Unit]
Wants=sshd.service test-setup.service
UNIT
    )
    virt-install --name "${name}" --memory "${memory}" --vcpus "${cpus}" \
        --metadata description="Built from: $(<"${dir}/revision")" \
        --cpu host-passthrough --osinfo detect=on,require=off --import \
        --boot uefi --disk "${disk},bus=virtio" --graphics spice --video virtio \
        --network "passt,model=virtio,portForward0.proto=tcp,portForward0.address=127.0.0.1,portForward0.range0.start=${port},portForward0.range0.to=22" \
        --sysinfo "smbios,oemStrings.entry0=${unit},oemStrings.entry1=${wants}" \
        --noautoconsole
}

start() {
    if ! exists; then
        create
    elif ! running; then
        virsh start "${name}"
    fi
    local deadline=$((SECONDS + 120))
    until in_vm true 2>/dev/null; do
        ((SECONDS < deadline)) || die "the VM didn't answer over SSH within 2 minutes"
        sleep 2
    done
    echo "VM is up. Built from: $(<"${dir}/revision")"
}

screenshot() {
    local out
    out=$(realpath -m "${1:-${dir}/screenshot.png}")
    virsh screenshot "${name}" "${out}" >/dev/null
    echo "${out}"
}

# Type text on the VM's keyboard (US layout; lower case, digits, space, - . /)
type_text() {
    local text=$1 char code i
    for ((i = 0; i < ${#text}; i++)); do
        char=${text:i:1}
        case "${char}" in
            [a-z]) code="KEY_${char^^}" ;;
            [0-9]) code="KEY_${char}" ;;
            ' ') code=KEY_SPACE ;;
            '-') code=KEY_MINUS ;;
            '.') code=KEY_DOT ;;
            '/') code=KEY_SLASH ;;
            *) die "can't type '${char}'" ;;
        esac
        virsh send-key "${name}" "${code}" >/dev/null
    done
}

# Click at a position given in screenshot pixels
click() {
    local x=$1 y=$2 size width height shot down
    shot=$(screenshot "${dir}/.click.png")
    size=$(python3 -c 'import struct,sys; print(*struct.unpack(">II", open(sys.argv[1],"rb").read(24)[16:]))' "${shot}")
    rm -f "${shot}"
    read -r width height <<<"${size}"
    x=$((x * 32767 / width)) y=$((y * 32767 / height))
    virsh qemu-monitor-command "${name}" "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"abs\",\"data\":{\"axis\":\"x\",\"value\":${x}}},{\"type\":\"abs\",\"data\":{\"axis\":\"y\",\"value\":${y}}}]}}" >/dev/null
    for down in true false; do
        sleep 0.1
        virsh qemu-monitor-command "${name}" "{\"execute\":\"input-send-event\",\"arguments\":{\"events\":[{\"type\":\"btn\",\"data\":{\"button\":\"left\",\"down\":${down}}}]}}" >/dev/null
    done
}

usage() {
    cat <<'USAGE'
tools/vm.sh COMMAND
  new                build the worktree into a fresh VM and start it (replaces the old VM)
  reset              undo everything done in the VM and start it as first built
  start | stop       start the VM and wait for it, or shut it down
  test               run tests/vm.sh inside the VM
  screenshot [FILE]  save the screen as a PNG (default: output/vm/screenshot.png)
  type TEXT          type on the VM's keyboard
  key KEY...         press keys together, for example: key KEY_LEFTMETA KEY_T
  click X Y          click at a position in the screenshot
  ssh [COMMAND]      run a command in the VM as root, or open a shell
  show               open the VM's screen in a window (login: test / test)
  status             show the VM's state and what it was built from
  remove             delete the VM and its disk
USAGE
}

command=${1:-}
shift || true
case "${command}" in
    # Not joined with &&, which would make bash carry on after an error in make_disk
    new)
        make_disk
        start
        ;;
    reset)
        [[ -f "${base}" ]] || die "no disk yet: run 'just vm-new'"
        remove
        rm -f "${disk}"
        start
        ;;
    start) start ;;
    stop) virsh shutdown "${name}" ;;
    test) in_vm bash -s <tests/vm.sh ;;
    screenshot) screenshot "$@" ;;
    type) type_text "$1" ;;
    key) virsh send-key "${name}" "$@" >/dev/null ;;
    click) click "$1" "$2" ;;
    ssh) in_vm "$@" ;;
    show)
        start
        setsid -f virt-manager --connect "${LIBVIRT_DEFAULT_URI}" \
            --show-domain-console "${name}" >/dev/null 2>&1
        ;;
    status)
        virsh domstate "${name}"
        echo "Built from: $(<"${dir}/revision")"
        ;;
    remove)
        remove
        rm -rf "${dir}"
        ;;
    *) usage ;;
esac
