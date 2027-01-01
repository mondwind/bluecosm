#!/usr/bin/env bash
# The test VM & fast iteration helper: build, sync, preview, test, and manage
# Bluecosm VMs without sudo. Works on the host and inside a toolbox/distrobox.
# See docs/dev-environment.md.
set -euo pipefail

self=$(realpath "$0")
repo=$(dirname "$(dirname "${self}")")

# KVM, libvirt and podman live on the host, so go there first
if [[ -f /run/.containerenv ]]; then
    settings=()
    for setting in \
        VM_NAME VM_SSH_PORT VM_MEMORY VM_CPUS WORKTREE IMAGE SKIP_BASE_VERIFY \
        WAYLAND_DISPLAY DISPLAY XDG_RUNTIME_DIR DBUS_SESSION_BUS_ADDRESS LANG LC_ALL; do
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
image="localhost/bluecosm:testing"
default_remote_image="${IMAGE:-ghcr.io/mondwind/bluecosm:testing}"
memory="${VM_MEMORY:-4096}"
cpus="${VM_CPUS:-4}"
worktree="${WORKTREE:-${repo}}"

die() {
    echo "vm: $*" >&2
    exit 1
}

exists() { virsh dominfo "${name}" &>/dev/null; }
running() { [[ "$(virsh domstate "${name}" 2>/dev/null)" == running ]]; }

# Read the forwarded SSH port for a given VM name and directory.
port_for() {
    local vm_name=$1 vm_dir=$2 found=""
    if [[ -f "${vm_dir}/port" ]]; then
        found=$(<"${vm_dir}/port")
    fi
    if [[ -z "${found}" ]] && virsh dominfo "${vm_name}" &>/dev/null; then
        found=$(virsh dumpxml "${vm_name}" 2>/dev/null |
            sed -n "s/.*<range start='\([0-9]*\)' to='22'.*/\1/p; s/.*hostfwd=tcp:[^:]*:\([0-9]*\)-:22.*/\1/p" |
            head -n1 || true)
    fi
    if [[ -n "${found}" ]]; then
        echo "${found}"
    elif [[ "${vm_name}" == "bluecosm" ]]; then
        echo 2222
    else
        echo ""
    fi
}

current_port() {
    if [[ -n "${VM_SSH_PORT:-}" ]]; then
        echo "${VM_SSH_PORT}"
        return
    fi
    local p
    p=$(port_for "${name}" "${dir}")
    echo "${p:-2222}"
}

# Set all VM-scoped paths together whenever the target VM changes.
select_vm() {
    name=$1
    dir="${repo}/output/vm"
    [[ "${name}" == bluecosm ]] || dir+="-${name}"
    base="${dir}/base.qcow2" # as built, never booted
    disk="${dir}/disk.qcow2" # what the VM changes, on top of the base
    key="${dir}/id_ed25519"
    port=$(current_port)
}

allocate_free_port() {
    local p=2223 used="" vm_dir existing listeners=""
    for vm_dir in "${repo}"/output/vm "${repo}"/output/vm-*; do
        [[ -d "${vm_dir}" && -f "${vm_dir}/port" ]] || continue
        existing=$(<"${vm_dir}/port")
        used+=" ${existing} "
    done
    listeners=$(ss -ltnH 2>/dev/null | awk '{print $4}' || true)
    while ((p < 2350)); do
        if [[ "${used}" != *" ${p} "* ]] && ! grep -qE ":${p}$" <<<"${listeners}"; then
            echo "${p}"
            return
        fi
        p=$((p + 1))
    done
    die "no free SSH port found between 2223 and 2349"
}

# Atomically reserve and persist an SSH port for a VM directory under flock.
reserve_port() {
    local vm_dir=$1 lock_file="${repo}/output/.port.lock" reserved=""
    mkdir -p "${repo}/output" "${vm_dir}"
    exec 9>"${lock_file}"
    flock -x 9
    if [[ -f "${vm_dir}/port" ]]; then
        reserved=$(<"${vm_dir}/port")
    else
        reserved=$(allocate_free_port)
        printf '%s' "${reserved}" >"${vm_dir}/port"
    fi
    exec 9>&-
    echo "${reserved}"
}

select_vm "${VM_NAME:-bluecosm}"

in_vm() {
    ssh -i "${key}" -p "${port}" -o IdentitiesOnly=yes -o StrictHostKeyChecking=no \
        -o UserKnownHostsFile=/dev/null -o LogLevel=ERROR -o ConnectTimeout=5 -o BatchMode=yes \
        root@127.0.0.1 "$@"
}

# What the worktree looked like when the disk or overlay was built
revision() {
    local wt=${1:-${worktree}} rev
    rev="$(git -C "${wt}" rev-parse --abbrev-ref HEAD) $(git -C "${wt}" rev-parse --short HEAD)"
    [[ -z "$(git -C "${wt}" status --porcelain)" ]] || rev+=" + uncommitted changes"
    echo "${rev}, $(date '+%Y-%m-%d %H:%M')"
}

remove_vm() {
    local target_name=${1:-${name}}
    if virsh dominfo "${target_name}" &>/dev/null; then
        if [[ "$(virsh domstate "${target_name}" 2>/dev/null)" == running ]]; then
            virsh destroy "${target_name}" >/dev/null
        fi
        virsh undefine "${target_name}" --nvram --tpm >/dev/null
    fi
}

remove() {
    remove_vm "${name}"
}

warn_if_behind() {
    local wt=${1:-${worktree}}
    git -C "${wt}" fetch --quiet origin main || echo "vm: couldn't reach GitHub to look for newer changes" >&2
    local behind
    behind=$(git -C "${wt}" rev-list --count HEAD..origin/main 2>/dev/null || echo 0)
    ((behind == 0)) || echo "vm: this branch lacks ${behind} commits that are on GitHub's main" >&2
}

# Return the git tree hash for a path in a worktree if that path has no uncommitted edits.
clean_tree_hash() {
    local wt=$1 path=$2
    if [[ -n "$(git -C "${wt}" status --porcelain -- "${path}" 2>/dev/null)" ]]; then
        return 1
    fi
    git -C "${wt}" ls-tree HEAD -- "${path}" 2>/dev/null | git -C "${wt}" hash-object --stdin
}

# Build a part from the worktree. For compositor, reuse localhost/bluecosm-comp:worktree
# if its clean git tree hash matches output/.comp-tree.
build_part() {
    local part=$1 containerfile=$2 context=$3 wt=${4:-${worktree}} ignore hash="" stamp=""
    stamp="${repo}/output/.${part}-tree"
    if [[ "${part}" == comp ]]; then
        hash=$(clean_tree_hash "${wt}" compositor || true)
        if [[ -n "${hash}" && -f "${stamp}" && "$(<"${stamp}")" == "${hash}" ]] &&
            podman image exists "localhost/bluecosm-${part}:worktree"; then
            echo "vm: reusing cached localhost/bluecosm-${part}:worktree (tree ${hash:0:12})"
            return 0
        fi
    fi
    ignore=$(mktemp)
    printf '%s\n' target output .git >"${ignore}"
    podman build --ignorefile "${ignore}" -f "${wt}/${containerfile}" \
        --tag "localhost/bluecosm-${part}:worktree" "${wt}/${context}"
    rm -f "${ignore}"
    if [[ -n "${hash}" ]]; then
        mkdir -p "${repo}/output"
        printf '%s' "${hash}" >"${stamp}"
    elif [[ -f "${stamp}" && "${part}" == comp ]]; then
        rm -f "${stamp}"
    fi
}

build_local_image() {
    [[ -d "${worktree}" ]] || die "worktree does not exist: ${worktree}"
    local parts=()
    build_part shell shell/Containerfile . "${worktree}"
    parts+=("--build-context=ghcr.io/mondwind/bluecosm-shell:latest=container-image://localhost/bluecosm-shell:worktree")
    build_part comp compositor/Containerfile compositor "${worktree}"
    parts+=("--build-context=ghcr.io/mondwind/bluecosm-comp:latest=container-image://localhost/bluecosm-comp:worktree")
    (
        cd "${worktree}"
        toolbox run -c bluecosm env \
            SKIP_BASE_VERIFY="${SKIP_BASE_VERIFY:-0}" \
            EXTRA_BUILD_ARGS="${parts[*]}" \
            just build
    )
}

make_disk() {
    command -v bcvk >/dev/null || die "bcvk is missing. On the host: sudo dnf install bcvk"
    [[ -d "${worktree}" ]] || die "worktree does not exist: ${worktree}"
    mkdir -p "${dir}"
    revision "${worktree}" >"${dir}/revision.new"
    warn_if_behind "${worktree}"
    local parts=()
    build_part shell shell/Containerfile . "${worktree}"
    parts+=("--build-context=ghcr.io/mondwind/bluecosm-shell:latest=container-image://localhost/bluecosm-shell:worktree")
    build_part comp compositor/Containerfile compositor "${worktree}"
    parts+=("--build-context=ghcr.io/mondwind/bluecosm-comp:latest=container-image://localhost/bluecosm-comp:worktree")
    (
        cd "${worktree}"
        toolbox run -c bluecosm env \
            SKIP_BASE_VERIFY="${SKIP_BASE_VERIFY:-0}" \
            EXTRA_BUILD_ARGS="${parts[*]}" \
            just build
    )
    rm -f "${base}.new"
    bcvk to-disk --format qcow2 --filesystem btrfs --disk-size 30G "${image}" "${base}.new"
    # Only now drop the old VM, so a failed build leaves it usable
    remove
    rm -f "${disk}" "${dir}/overlay"
    mv -f "${base}.new" "${base}"
    mv -f "${dir}/revision.new" "${dir}/revision"
    printf '%s' "${port}" >"${dir}/port"
}

bootstrap_disk() {
    command -v bcvk >/dev/null || die "bcvk is missing. On the host: sudo dnf install bcvk"
    mkdir -p "${dir}"
    echo "vm: pulling ${default_remote_image}..."
    podman pull "${default_remote_image}"
    rm -f "${base}.new"
    bcvk to-disk --format qcow2 --filesystem btrfs --disk-size 30G "${default_remote_image}" "${base}.new"
    remove
    rm -f "${disk}" "${dir}/overlay"
    mv -f "${base}.new" "${base}"
    printf '%s (bootstrapped %s)\n' "${default_remote_image}" "$(date '+%Y-%m-%d %H:%M')" >"${dir}/revision"
    printf '%s' "${port}" >"${dir}/port"
    echo "vm: bootstrapped ${name} from ${default_remote_image}"
}

# The login and SSH access are passed to systemd as credentials when the VM
# starts. They are never part of the image or of the disk's build.
credential() { printf 'io.systemd.credential.binary:%s=%s' "$1" "$(base64 -w0)"; }

create() {
    [[ -f "${base}" ]] || die "no disk yet: run 'just vm-new' or 'just vm-bootstrap'"
    [[ -f "${disk}" ]] || qemu-img create -q -f qcow2 -b "${base}" -F qcow2 "${disk}"
    [[ -f "${key}" ]] || ssh-keygen -q -t ed25519 -N '' -C bluecosm-test-vm -f "${key}"
    printf '%s' "${port}" >"${dir}/port"
    local unit wants rev_desc="unknown"
    [[ -f "${dir}/revision" ]] && rev_desc=$(<"${dir}/revision")
    # systemd's own ssh.authorized_keys.root credential does nothing on the first
    # boot, because /root points into /var, which is still empty then
    unit=$(
        credential systemd.extra-unit.test-setup.service <<UNIT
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
    wants=$(
        credential systemd.unit-dropin.multi-user.target <<'UNIT'
[Unit]
Wants=sshd.service test-setup.service
UNIT
    )
    virt-install --name "${name}" --memory "${memory}" --vcpus "${cpus}" \
        --metadata description="Built from: ${rev_desc}" \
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
    port=$(current_port)
    local deadline=$((SECONDS + 120))
    until in_vm true 2>/dev/null; do
        ((SECONDS < deadline)) || die "the VM didn't answer over SSH within 2 minutes (port ${port})"
        sleep 2
    done
    local rev_desc="unknown"
    [[ -f "${dir}/revision" ]] && rev_desc=$(<"${dir}/revision")
    echo "VM '${name}' is up (SSH port ${port}). Built from: ${rev_desc}"
    if [[ -f "${dir}/overlay" ]]; then
        if in_vm 'findmnt -n -o FSTYPE /usr | grep -qx overlay' 2>/dev/null; then
            echo "Live overlay: $(<"${dir}/overlay")"
        else
            rm -f "${dir}/overlay"
        fi
    fi
}

# Fast incremental Rust build + live bootc usr-overlay deploy over SSH (~5-20s).
sync_vm() {
    local profile=debug wt="${worktree}" cargo_flags=()
    while (($# > 0)); do
        case "$1" in
            --release)
                profile=release
                cargo_flags+=(--release)
                ;;
            --worktree)
                wt=$2
                shift
                ;;
            *) die "unknown sync option: $1" ;;
        esac
        shift
    done
    wt=$(realpath "${wt}")
    [[ -d "${wt}" ]] || die "worktree does not exist: ${wt}"

    echo "vm: compiling workspace (${profile}) in ${wt}..."
    toolbox run -c bluecosm cargo build --manifest-path "${wt}/Cargo.toml" --workspace "${cargo_flags[@]}"

    if [[ ! -f "${base}" ]]; then
        echo "vm: no base disk for '${name}', bootstrapping from ${default_remote_image}..."
        bootstrap_disk
    fi
    start

    local target_dir="${wt}/target/${profile}"
    # Subshell scopes the EXIT trap so staging cleanup runs even on set -e or interrupts.
    (
        stage=$(mktemp -d)
        trap 'rm -rf "${stage}"' EXIT

        install -d "${stage}/usr/bin" "${stage}/usr/libexec/bluecosm/session-bin" \
            "${stage}/usr/share/wayland-sessions" "${stage}/usr/lib/systemd/user" \
            "${stage}/usr/share/bluecosm/session/applications" \
            "${stage}/usr/share/polkit-1/actions" "${stage}/usr/share/polkit-1/rules.d" \
            "${stage}/etc/geoclue/conf.d"

        local bin
        for bin in \
            bluecosm-panel \
            bluecosm-dock \
            bluecosm-lock \
            bluecosm-quick-settings \
            bluecosm-settings \
            bluecosm-display-numbers \
            bluecosm-saver; do
            install -m755 "${target_dir}/${bin}" "${stage}/usr/bin/${bin}"
        done
        install -m755 "${target_dir}/bluecosm-helper" "${stage}/usr/libexec/bluecosm/bluecosm-helper"
        install -m755 "${target_dir}/bluecosm-pam-worker" "${stage}/usr/libexec/bluecosm/bluecosm-pam-worker"
        install -m755 "${target_dir}/bluecosm-auto-login" "${stage}/usr/libexec/bluecosm-auto-login"

        install -m755 "${wt}/shell/system/bluecosm-session.sh" "${stage}/usr/libexec/bluecosm/bluecosm-session"
        install -m755 "${wt}/shell/system/session-panel.sh" "${stage}/usr/libexec/bluecosm/session-bin/cosmic-panel"
        install -m755 "${wt}/shell/system/session-notifications.sh" "${stage}/usr/libexec/bluecosm/session-bin/cosmic-notifications"
        install -m755 "${wt}/shell/system/session-greeter.sh" "${stage}/usr/libexec/bluecosm/session-bin/cosmic-greeter"
        install -m755 "${wt}/shell/system/session-launcher.sh" "${stage}/usr/libexec/bluecosm/session-bin/cosmic-launcher"
        install -m644 "${wt}/shell/system/bluecosm.desktop" "${stage}/usr/share/wayland-sessions/bluecosm.desktop"
        install -m644 -t "${stage}/usr/lib/systemd/user" \
            "${wt}/shell/system/bluecosm-session.target" \
            "${wt}/shell/system/bluecosm-dock.service" \
            "${wt}/shell/system/bluecosm-saver.service"
        install -m644 "${wt}/shell/system/settings.desktop" \
            "${stage}/usr/share/bluecosm/session/applications/com.system76.CosmicSettings.desktop"
        install -m644 -t "${stage}/usr/share/polkit-1/actions" \
            "${wt}/crates/bluecosm-helpers/system/io.github.mondwind.Bluecosm.policy" \
            "${wt}/crates/bluecosm-helpers/system/org.bluecosm.auto-login.policy"
        install -m644 "${wt}/shell/system/time-zone.rules" "${stage}/usr/share/polkit-1/rules.d/bluecosm-time-zone.rules"
        install -m644 "${wt}/shell/system/geoclue.conf" "${stage}/etc/geoclue/conf.d/90-bluecosm.conf"

        if [[ -d "${wt}/system_files" ]]; then
            cp -a "${wt}/system_files/." "${stage}/"
        fi

        echo "vm: ensuring writable /usr overlay via bootc usr-overlay..."
        in_vm 'if ! findmnt -n -o FSTYPE /usr | grep -qx overlay; then bootc usr-overlay; fi'

        echo "vm: syncing binaries & overlays into '${name}'..."
        tar -C "${stage}" -cf - . | in_vm 'tar -C / --no-same-owner -xf -'

        echo "vm: restoring SELinux labels & refreshing session..."
        in_vm 'restorecon -RF /usr/bin/bluecosm-* /usr/libexec/bluecosm /usr/libexec/bluecosm-auto-login 2>/dev/null || true; systemctl daemon-reload && if systemctl list-unit-files cosmic-greeter.service >/dev/null 2>&1; then systemctl restart cosmic-greeter.service; fi'
    )

    local rev_str
    rev_str="$(revision "${wt}") [${profile}]"
    printf '%s\n' "${rev_str}" >"${dir}/overlay"
    echo "vm: synced '${name}' with ${rev_str}"
}

# Fetch a remote PR into a managed detached worktree and auto-select sync vs full build.
pr_vm() {
    local pr_num=${1:-} mode=auto
    [[ "${pr_num}" =~ ^[0-9]+$ ]] || die "usage: tools/vm.sh pr <number> [--full | --sync]"
    shift
    while (($# > 0)); do
        case "$1" in
            --full) mode=full ;;
            --sync) mode=sync ;;
            *) die "unknown pr option: $1" ;;
        esac
        shift
    done

    command -v gh >/dev/null || die "'gh' CLI is required to fetch PR metadata"
    local info files wt_dir needs_full=0
    info=$(gh pr view "${pr_num}" --json number,title,headRefName,headRefOid,files)
    echo "vm: PR #${pr_num}: $(jq -r '.title' <<<"${info}")"

    if [[ "${mode}" == "auto" ]]; then
        files=$(jq -r '.files[].path' <<<"${info}")
        if grep -qE '^(Containerfile|shell/Containerfile|build_files/|compositor/|image-template\.env|Justfile)' <<<"${files}"; then
            needs_full=1
        fi
        if ((needs_full == 1)); then
            mode=full
            echo "vm: PR changes OS/compositor layers → selecting full VM build"
        else
            mode=sync
            echo "vm: PR changes only workspace/overlay files → selecting fast live sync"
        fi
    fi

    mkdir -p "${repo}/output/worktrees"
    wt_dir="${repo}/output/worktrees/pr-${pr_num}"
    git -C "${repo}" fetch origin "+pull/${pr_num}/head:refs/bluecosm-pr/${pr_num}"
    if [[ -d "${wt_dir}" ]]; then
        git -C "${wt_dir}" checkout --detach "refs/bluecosm-pr/${pr_num}"
    else
        git -C "${repo}" worktree add --detach "${wt_dir}" "refs/bluecosm-pr/${pr_num}"
    fi

    select_vm "bluecosm-pr-${pr_num}"
    local created_port_file=0
    if [[ -z "${VM_SSH_PORT:-}" ]]; then
        [[ -f "${dir}/port" ]] || created_port_file=1
        port=$(reserve_port "${dir}")
    fi
    worktree="${wt_dir}"

    if [[ "${mode}" == "full" ]]; then
        if ! make_disk; then
            if ((created_port_file == 1)) && [[ ! -f "${base}" ]]; then
                rm -f "${dir}/port"
            fi
            return 1
        fi
        start
    else
        sync_vm --worktree "${wt_dir}"
    fi
}

# List all Bluecosm libvirt domains and output/vm* directories (including orphans).
list_vms() {
    local as_json=0
    [[ "${1:-}" == "--json" ]] && as_json=1

    declare -A seen=()
    local items=() entry d dname state vm_dir vm_port size_bytes size_human rev ov updated

    while IFS= read -r entry; do
        [[ -n "${entry}" && "${entry}" == bluecosm* ]] || continue
        seen["${entry}"]=1
        vm_dir="${repo}/output/vm"
        [[ "${entry}" == "bluecosm" ]] || vm_dir="${repo}/output/vm-${entry}"
        state=$(virsh domstate "${entry}" 2>/dev/null || echo "unknown")
        vm_port=$(port_for "${entry}" "${vm_dir}")
        size_bytes=0
        size_human="0"
        rev=""
        ov=""
        updated=""
        if [[ -d "${vm_dir}" ]]; then
            size_bytes=$(du -sb "${vm_dir}" 2>/dev/null | awk '{print $1}')
            size_human=$(du -sh "${vm_dir}" 2>/dev/null | awk '{print $1}')
            [[ -f "${vm_dir}/revision" ]] && rev=$(<"${vm_dir}/revision")
            if [[ "${state}" == "running" && -f "${vm_dir}/overlay" ]]; then
                ov=$(<"${vm_dir}/overlay")
            fi
            updated=$(date -r "${vm_dir}" '+%Y-%m-%d %H:%M' 2>/dev/null || true)
        fi
        items+=("$(jq -cn \
            --arg name "${entry}" \
            --arg state "${state}" \
            --arg dir "${vm_dir}" \
            --arg port "${vm_port}" \
            --argjson size_bytes "${size_bytes:-0}" \
            --arg size_human "${size_human}" \
            --arg revision "${rev}" \
            --arg overlay "${ov}" \
            --arg updated_at "${updated}" \
            '{name:$name,state:$state,dir:$dir,port:$port,size_bytes:$size_bytes,size_human:$size_human,revision:$revision,overlay:$overlay,updated_at:$updated_at}')")
    done < <(virsh list --all --name 2>/dev/null || true)

    for d in "${repo}"/output/vm "${repo}"/output/vm-*; do
        [[ -d "${d}" ]] || continue
        dname=$(basename "${d}")
        if [[ "${dname}" == "vm" ]]; then
            entry="bluecosm"
        else
            entry="${dname#vm-}"
        fi
        [[ -z "${seen[${entry}]:-}" ]] || continue
        size_bytes=$(du -sb "${d}" 2>/dev/null | awk '{print $1}')
        size_human=$(du -sh "${d}" 2>/dev/null | awk '{print $1}')
        rev=""
        ov=""
        [[ -f "${d}/revision" ]] && rev=$(<"${d}/revision")
        ov=""
        vm_port=$(port_for "${entry}" "${d}")
        updated=$(date -r "${d}" '+%Y-%m-%d %H:%M' 2>/dev/null || true)
        items+=("$(jq -cn \
            --arg name "${entry}" \
            --arg state "orphan" \
            --arg dir "${d}" \
            --arg port "${vm_port}" \
            --argjson size_bytes "${size_bytes:-0}" \
            --arg size_human "${size_human}" \
            --arg revision "${rev}" \
            --arg overlay "${ov}" \
            --arg updated_at "${updated}" \
            '{name:$name,state:$state,dir:$dir,port:$port,size_bytes:$size_bytes,size_human:$size_human,revision:$revision,overlay:$overlay,updated_at:$updated_at}')")
    done

    local json_arr="[]"
    if ((${#items[@]} > 0)); then
        json_arr=$(printf '%s\n' "${items[@]}" | jq -s 'sort_by(.name)')
    fi

    if ((as_json == 1)); then
        echo "${json_arr}"
        return
    fi

    if [[ "${json_arr}" == "[]" ]]; then
        echo "No Bluecosm VMs found."
        return
    fi

    printf '%-20s %-10s %-6s %-8s %s\n' "NAME" "STATE" "PORT" "SIZE" "REVISION"
    printf '%-20s %-10s %-6s %-8s %s\n' "----" "-----" "----" "----" "--------"
    jq -r '.[] | [.name, .state, (if .port == "" then "-" else .port end), .size_human, (if .overlay != "" then (.revision + " [overlay: " + .overlay + "]") else .revision end)] | @tsv' <<<"${json_arr}" |
        while IFS=$'\t' read -r n s p sz r; do
            printf '%-20s %-10s %-6s %-8s %s\n' "${n}" "${s}" "${p}" "${sz}" "${r}"
        done
}

# Remove stale shut-off VMs, orphaned disk directories, and clean managed PR worktrees.
prune_vms() {
    local all=0 yes=0 force=0
    while (($# > 0)); do
        case "$1" in
            --all) all=1 ;;
            --yes | -y) yes=1 ;;
            --force) force=1 ;;
            *) die "unknown prune option: $1" ;;
        esac
        shift
    done

    local json targets_vm=() targets_dir=() targets_wt=() skipped_wt=() reclaimed=0
    json=$(list_vms --json)

    while IFS=$'\t' read -r n s d sz; do
        [[ -n "${n}" ]] || continue
        if [[ "${s}" != "shut off" && "${s}" != "orphan" ]]; then
            continue
        fi
        if [[ "${n}" == "bluecosm" && "${all}" -eq 0 ]]; then
            continue
        fi
        targets_vm+=("${n}")
        targets_dir+=("${d}")
        reclaimed=$((reclaimed + sz))
    done < <(jq -r '.[] | [.name, .state, .dir, (.size_bytes|tostring)] | @tsv' <<<"${json}")

    local wt
    if [[ -d "${repo}/output/worktrees" ]]; then
        for wt in "${repo}"/output/worktrees/*; do
            [[ -d "${wt}" ]] || continue
            if ((force == 0)) && [[ -n "$(git -C "${wt}" status --porcelain 2>/dev/null || true)" ]]; then
                skipped_wt+=("${wt}")
                continue
            fi
            targets_wt+=("${wt}")
        done
    fi

    for wt in "${skipped_wt[@]}"; do
        echo "vm: preserving dirty worktree (pass --force to discard): ${wt}"
    done

    if ((${#targets_vm[@]} == 0 && ${#targets_wt[@]} == 0)); then
        echo "vm: nothing to prune."
        return
    fi

    echo "vm: will remove:"
    local i
    for ((i = 0; i < ${#targets_vm[@]}; i++)); do
        echo "  VM/disk: ${targets_vm[i]} (${targets_dir[i]})"
    done
    for wt in "${targets_wt[@]}"; do
        echo "  Worktree: ${wt}"
    done
    echo "  Estimated space reclaimed: $((reclaimed / 1024 / 1024)) MiB"

    if ((yes == 0)); then
        if [[ -t 0 ]]; then
            read -rp "Proceed? [y/N] " answer
            [[ "${answer}" == [yY] ]] || {
                echo "vm: cancelled."
                return
            }
        else
            die "refusing to prune non-interactively without --yes"
        fi
    fi

    for ((i = 0; i < ${#targets_vm[@]}; i++)); do
        remove_vm "${targets_vm[i]}"
        rm -rf "${targets_dir[i]}"
    done
    local rm_args=()
    ((force == 1)) && rm_args+=(--force)
    for wt in "${targets_wt[@]}"; do
        git -C "${repo}" worktree remove "${rm_args[@]}" "${wt}"
    done
    echo "vm: prune complete."
}

# Extract and cache a binary from a container image under output/.preview-bin/.
extract_preview_bin() {
    local bin_name=$1 image_ref=$2 container_path=$3 stamp_name=$4
    local cache_dir="${repo}/output/.preview-bin"
    local target="${cache_dir}/${bin_name}"
    local stamp="${cache_dir}/.${bin_name}.id"
    local img_id=""
    img_id=$(podman image inspect --format '{{.Id}}' "${image_ref}" 2>/dev/null || true)
    [[ -n "${img_id}" ]] || return 1

    local expected_stamp="${stamp_name}:${img_id}"
    mkdir -p "${cache_dir}"
    if [[ -x "${target}" && -f "${stamp}" && "$(<"${stamp}")" == "${expected_stamp}" ]]; then
        echo "${target}"
        return 0
    fi

    # Subshell scopes the EXIT trap so cid and tmp are always cleaned up on error or signal.
    (
        cid=""
        tmp="${target}.tmp.$$"
        # shellcheck disable=SC2329 # invoked by trap
        cleanup_extract() {
            rm -f "${tmp}"
            [[ -n "${cid}" ]] && podman rm -f "${cid}" >/dev/null 2>&1 || true
        }
        trap cleanup_extract EXIT
        trap 'cleanup_extract; exit 130' INT
        trap 'cleanup_extract; exit 143' TERM

        cid=$(podman create "${image_ref}" /bin/true 2>/dev/null) || exit 1
        podman cp "${cid}:${container_path}" "${tmp}" 2>/dev/null || exit 1
        chmod 755 "${tmp}"
        mv -f "${tmp}" "${target}"
        printf '%s' "${expected_stamp}" >"${stamp}"
    ) || return 1
    echo "${target}"
}

# Locate or extract Bluecosm's patched cosmic-comp for nested Wayland previews.
ensure_preview_compositor() {
    local bin=""
    if bin=$(extract_preview_bin cosmic-comp "localhost/bluecosm-comp:worktree" /usr/libexec/bluecosm/cosmic-comp comp-worktree); then
        echo "${bin}"
        return 0
    fi
    if bin=$(extract_preview_bin cosmic-comp "localhost/bluecosm:testing" /usr/libexec/bluecosm/cosmic-comp comp-testing); then
        echo "${bin}"
        return 0
    fi
    for candidate in /usr/libexec/bluecosm/cosmic-comp /usr/bin/cosmic-comp; do
        if [[ -x "${candidate}" ]]; then
            echo "${candidate}"
            return 0
        fi
    done
    local remote_comp="ghcr.io/mondwind/bluecosm-comp:latest"
    echo "preview: pulling ${remote_comp} for nested Wayland compositor..." >&2
    if podman pull "${remote_comp}" >/dev/null 2>&1; then
        if bin=$(extract_preview_bin cosmic-comp "${remote_comp}" /usr/libexec/bluecosm/cosmic-comp comp-remote); then
            echo "${bin}"
            return 0
        fi
    fi
    die "could not find cosmic-comp (build localhost/bluecosm-comp:worktree or pull ghcr.io/mondwind/bluecosm-comp:latest)"
}

# Best-effort lookup/extraction of cosmic-bg for wallpaper rendering in nested previews.
ensure_preview_bg() {
    local candidate bin=""
    for candidate in /usr/bin/cosmic-bg /usr/sbin/cosmic-bg; do
        if [[ -x "${candidate}" ]]; then
            echo "${candidate}"
            return 0
        fi
    done
    if bin=$(extract_preview_bin cosmic-bg "localhost/bluecosm:testing" /usr/sbin/cosmic-bg bg-testing); then
        echo "${bin}"
        return 0
    fi
    if bin=$(extract_preview_bin cosmic-bg "localhost/bluecosm:testing" /usr/bin/cosmic-bg bg-testing); then
        echo "${bin}"
        return 0
    fi
    return 1
}

# Best-effort lookup/extraction of cosmic-randr to discover the nested output name.
ensure_preview_randr() {
    local bin=""
    if [[ -x /usr/bin/cosmic-randr ]]; then
        echo "/usr/bin/cosmic-randr"
        return 0
    fi
    if bin=$(extract_preview_bin cosmic-randr "localhost/bluecosm:testing" /usr/bin/cosmic-randr randr-testing); then
        echo "${bin}"
        return 0
    fi
    return 1
}

# Build a lightweight preview XDG_CONFIG_HOME that shares the user's real Bluecosm/COSMIC
# settings while seeding fallback wallpaper & dock favorites when missing on non-COSMIC hosts.
prepare_preview_config() {
    local wt=$1 cfg_dir=$2
    local real_cfg="${XDG_CONFIG_HOME:-${HOME}/.config}"
    mkdir -p "${cfg_dir}/cosmic" "${real_cfg}/bluecosm" "${real_cfg}/cosmic"

    ln -s "${real_cfg}/bluecosm" "${cfg_dir}/bluecosm"
    local item base_name
    for item in dconf fontconfig gtk-3.0 gtk-4.0 user-dirs.dirs; do
        [[ -e "${real_cfg}/${item}" ]] && ln -s "${real_cfg}/${item}" "${cfg_dir}/${item}"
    done

    local need_bg_fallback=1 need_fav_fallback=1
    [[ -f "${real_cfg}/cosmic/com.system76.CosmicBackground/v1/all" ]] && need_bg_fallback=0
    if [[ -s "${real_cfg}/cosmic/com.system76.CosmicAppList/v1/favorites" ]] &&
        grep -q '"' "${real_cfg}/cosmic/com.system76.CosmicAppList/v1/favorites" 2>/dev/null; then
        need_fav_fallback=0
    fi

    for item in "${real_cfg}/cosmic"/*; do
        [[ -e "${item}" ]] || continue
        base_name=$(basename "${item}")
        if ((need_bg_fallback == 1)) && [[ "${base_name}" == "com.system76.CosmicBackground" ]]; then
            continue
        fi
        if ((need_fav_fallback == 1)) && [[ "${base_name}" == "com.system76.CosmicAppList" ]]; then
            continue
        fi
        ln -s "${item}" "${cfg_dir}/cosmic/${base_name}"
    done

    if ((need_bg_fallback == 1)); then
        local wall="${wt}/system_files/usr/share/backgrounds/bluecosm/neon-tokyo.jpg"
        if [[ -f "${wall}" ]]; then
            local bg_dir="${cfg_dir}/cosmic/com.system76.CosmicBackground/v1"
            mkdir -p "${bg_dir}"
            cat >"${bg_dir}/all" <<EOF
(
    output: "all",
    source: Path("${wall}"),
    filter_by_theme: false,
    rotation_frequency: 300,
    filter_method: Lanczos,
    scaling_mode: Zoom,
    sampling_method: Alphanumeric,
)
EOF
            printf 'true\n' >"${bg_dir}/same-on-all"
        fi
    fi

    if ((need_fav_fallback == 1)); then
        local fav_dir="${cfg_dir}/cosmic/com.system76.CosmicAppList/v1"
        mkdir -p "${fav_dir}"
        local favs=() app_dir desktop_file app_id
        for app_dir in \
            "${HOME}/.local/share/flatpak/exports/share/applications" \
            /var/lib/flatpak/exports/share/applications \
            /usr/share/applications; do
            [[ -d "${app_dir}" ]] || continue
            for desktop_file in "${app_dir}"/*.desktop; do
                [[ -f "${desktop_file}" ]] || continue
                grep -qE '^(NoDisplay|Hidden)=true' "${desktop_file}" 2>/dev/null && continue
                grep -q '^Icon=' "${desktop_file}" 2>/dev/null || continue
                app_id=$(basename "${desktop_file}" .desktop)
                favs+=("\"${app_id}\"")
                ((${#favs[@]} >= 6)) && break 2
            done
        done
        if ((${#favs[@]} > 0)); then
            local joined
            joined=$(
                IFS=,
                echo "${favs[*]}"
            )
            printf '[%s]\n' "${joined}" >"${fav_dir}/favorites"
        fi
    fi
}

# Build locale environment entries for Bluecosm UI binaries.
preview_locale_env() {
    local locale=$1
    if [[ -n "${locale}" ]]; then
        case "${locale,,}" in
            qps-ploc | qps_ploc*)
                echo "BLUECOSM_LANG=qps-ploc"
                ;;
            *)
                echo "LANG=${locale}"
                echo "LC_ALL=${locale}"
                ;;
        esac
    fi
}

# Wait for a Bluecosm single-instance unix socket inside a nested preview runtime dir.
wait_for_socket() {
    local sock_path=$1
    local i
    for ((i = 0; i < 80; i++)); do
        [[ -S "${sock_path}" ]] && return 0
        sleep 0.1
    done
    return 1
}

# Discover the first Wayland output name inside the nested compositor.
nested_output_name() {
    local priv=$1 nested_wl=$2 randr_bin="" out=""
    if randr_bin=$(ensure_preview_randr 2>/dev/null); then
        out=$(XDG_RUNTIME_DIR="${priv}" WAYLAND_DISPLAY="${nested_wl}" "${randr_bin}" list 2>/dev/null |
            awk '/^[A-Za-z0-9_.-]+ \(enabled\)/ { print $1; exit }' || true)
    fi
    echo "${out:-X11-0}"
}

# Launch a nested Bluecosm cosmic-comp preview window for shell components (or nested settings).
preview_nested() {
    local target=$1 wt=$2 locale=$3 settings_page=$4
    local host_runtime="${XDG_RUNTIME_DIR:-/run/user/${UID}}"
    local host_wl="${WAYLAND_DISPLAY:-}"
    local host_wl_path=""
    if [[ "${host_wl}" == /* ]]; then
        host_wl_path="${host_wl}"
    elif [[ -n "${host_wl}" ]]; then
        host_wl_path="${host_runtime}/${host_wl}"
    fi
    [[ -n "${host_wl_path}" && -S "${host_wl_path}" ]] ||
        die "nested preview requires a Wayland session (WAYLAND_DISPLAY is unset or missing)"

    local comp_bin bg_bin=""
    comp_bin=$(ensure_preview_compositor)
    bg_bin=$(ensure_preview_bg 2>/dev/null || true)

    local build_bins=()
    case "${target}" in
        desktop) build_bins=(bluecosm-panel bluecosm-dock) ;;
        desktop-settings) build_bins=(bluecosm-panel bluecosm-dock bluecosm-settings) ;;
        panel | hub) build_bins=(bluecosm-panel) ;;
        dock | launcher) build_bins=(bluecosm-dock) ;;
        quick-menu | quick-menu-edit) build_bins=(bluecosm-quick-settings) ;;
        lock) build_bins=(bluecosm-lock) ;;
        display-numbers) build_bins=(bluecosm-display-numbers) ;;
        settings) build_bins=(bluecosm-settings) ;;
        *) die "unknown nested preview target: ${target}" ;;
    esac

    local build_args=(--manifest-path "${wt}/Cargo.toml")
    local bin
    for bin in "${build_bins[@]}"; do
        build_args+=(--bin "${bin}")
    done
    echo "preview: building ${build_bins[*]} in ${wt}..."
    toolbox run -c bluecosm cargo build "${build_args[@]}"

    _preview_priv=$(mktemp -d "${host_runtime}/bluecosm-preview.XXXXXX")
    _preview_cfg_dir=$(mktemp -d "${host_runtime}/bluecosm-preview-cfg.XXXXXX")
    _preview_env_file="${host_runtime}/bluecosm-preview.env"
    _preview_comp_pid=""
    _preview_bg_pid=""
    _preview_child_pids=()
    _preview_cleaned=0

    # shellcheck disable=SC2329 # invoked by trap
    cleanup_preview() {
        ((_preview_cleaned == 0)) || return 0
        _preview_cleaned=1
        local pid
        for pid in "${_preview_child_pids[@]:-}"; do
            [[ -n "${pid}" ]] && kill "${pid}" 2>/dev/null || true
        done
        [[ -n "${_preview_bg_pid:-}" ]] && kill "${_preview_bg_pid}" 2>/dev/null || true
        if [[ -n "${_preview_comp_pid:-}" ]]; then
            kill "${_preview_comp_pid}" 2>/dev/null || true
            wait "${_preview_comp_pid}" 2>/dev/null || true
        fi
        # Ensure any apps launched via preview-send against this private runtime dir also exit.
        if [[ -n "${_preview_priv:-}" ]]; then
            pkill -f "XDG_RUNTIME_DIR=${_preview_priv}" 2>/dev/null || true
        fi
        if [[ -n "${_preview_comp_pid:-}" && -n "${_preview_env_file:-}" ]] &&
            grep -qxF "PREVIEW_COMP_PID=${_preview_comp_pid}" "${_preview_env_file}" 2>/dev/null; then
            rm -f "${_preview_env_file}"
        fi
        [[ -n "${_preview_priv:-}" ]] && rm -rf "${_preview_priv}"
        [[ -n "${_preview_cfg_dir:-}" ]] && rm -rf "${_preview_cfg_dir}"
    }
    trap cleanup_preview EXIT
    trap 'cleanup_preview; exit 130' INT
    trap 'cleanup_preview; exit 143' TERM

    local priv="${_preview_priv}" cfg_dir="${_preview_cfg_dir}" env_file="${_preview_env_file}"

    local sock
    for sock in bus pipewire-0 pulse; do
        [[ -e "${host_runtime}/${sock}" ]] && ln -s "${host_runtime}/${sock}" "${priv}/${sock}"
    done

    prepare_preview_config "${wt}" "${cfg_dir}"

    echo "preview: starting nested cosmic-comp..."
    XDG_RUNTIME_DIR="${priv}" WAYLAND_DISPLAY="${host_wl_path}" XDG_CONFIG_HOME="${cfg_dir}" \
        "${comp_bin}" --no-xwayland >/dev/null 2>&1 &
    _preview_comp_pid=$!

    local nested_wl="" s b i
    for ((i = 0; i < 60; i++)); do
        if ! kill -0 "${_preview_comp_pid}" 2>/dev/null; then
            die "nested cosmic-comp exited unexpectedly"
        fi
        for s in "${priv}"/wayland-*; do
            [[ -S "${s}" ]] || continue
            b=$(basename "${s}")
            [[ "${b}" == *.lock ]] && continue
            nested_wl="${b}"
            break 2
        done
        sleep 0.1
    done
    [[ -n "${nested_wl}" ]] || die "nested cosmic-comp did not create a Wayland socket"

    local data_dirs="${wt}/system_files/usr/share:${HOME}/.local/share/flatpak/exports/share:/var/lib/flatpak/exports/share:/usr/local/share:/usr/share:/run/host/usr/share"

    {
        printf 'PREVIEW_RUNTIME_DIR=%q\n' "${priv}"
        printf 'PREVIEW_WAYLAND_DISPLAY=%q\n' "${nested_wl}"
        printf 'PREVIEW_WORKTREE=%q\n' "${wt}"
        printf 'PREVIEW_CONFIG_HOME=%q\n' "${cfg_dir}"
        printf 'PREVIEW_DATA_DIRS=%q\n' "${data_dirs}"
        printf 'PREVIEW_LOCALE=%q\n' "${locale}"
        printf 'PREVIEW_COMP_PID=%q\n' "${_preview_comp_pid}"
    } >"${env_file}.tmp"
    mv -f "${env_file}.tmp" "${env_file}"

    if [[ -n "${bg_bin}" ]]; then
        XDG_RUNTIME_DIR="${priv}" WAYLAND_DISPLAY="${nested_wl}" XDG_CONFIG_HOME="${cfg_dir}" \
            "${bg_bin}" >/dev/null 2>&1 &
        _preview_bg_pid=$!
    fi

    local common_env=(
        "XDG_RUNTIME_DIR=${priv}"
        "WAYLAND_DISPLAY=${nested_wl}"
        "XDG_CONFIG_HOME=${cfg_dir}"
        "XDG_DATA_DIRS=${data_dirs}"
    )
    [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]] && common_env+=("DBUS_SESSION_BUS_ADDRESS=${DBUS_SESSION_BUS_ADDRESS}")
    local loc_line
    while IFS= read -r loc_line; do
        [[ -n "${loc_line}" ]] && common_env+=("${loc_line}")
    done < <(preview_locale_env "${locale}")

    local target_dir="${wt}/target/debug"
    case "${target}" in
        desktop)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" &
            _preview_child_pids+=($!)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" &
            _preview_child_pids+=($!)
            ;;
        desktop-settings)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" &
            _preview_child_pids+=($!)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" &
            _preview_child_pids+=($!)
            local st_args=()
            [[ -n "${settings_page}" ]] && st_args+=("${settings_page}")
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-settings" "${st_args[@]}" &
            _preview_child_pids+=($!)
            ;;
        panel)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" &
            _preview_child_pids+=($!)
            ;;
        hub)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" &
            _preview_child_pids+=($!)
            if wait_for_socket "${priv}/bluecosm-panel.sock"; then
                sleep 0.4
                toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" hub || true
            fi
            ;;
        dock)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" &
            _preview_child_pids+=($!)
            ;;
        launcher)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" &
            _preview_child_pids+=($!)
            if wait_for_socket "${priv}/bluecosm-dock.sock"; then
                sleep 0.4
                toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" launcher || true
            fi
            ;;
        quick-menu)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-quick-settings" &
            _preview_child_pids+=($!)
            ;;
        quick-menu-edit)
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-quick-settings" edit &
            _preview_child_pids+=($!)
            ;;
        lock)
            toolbox run -c bluecosm env "${common_env[@]}" "XDG_SESSION_ID=bluecosm-preview" \
                "${target_dir}/bluecosm-lock" &
            _preview_child_pids+=($!)
            if wait_for_socket "${priv}/bluecosm-lock.sock"; then
                sleep 0.4
                toolbox run -c bluecosm env "${common_env[@]}" "XDG_SESSION_ID=bluecosm-preview" \
                    "${target_dir}/bluecosm-lock" now || true
            fi
            echo "preview: lock screen active in isolated nested window (close window or Ctrl+C to exit)"
            ;;
        display-numbers)
            local out_name
            out_name=$(nested_output_name "${priv}" "${nested_wl}")
            sleep 0.3
            toolbox run -c bluecosm env "${common_env[@]}" \
                "${target_dir}/bluecosm-display-numbers" "${out_name}=1" &
            _preview_child_pids+=($!)
            ;;
        settings)
            local st_args=()
            [[ -n "${settings_page}" ]] && st_args+=("${settings_page}")
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-settings" "${st_args[@]}" &
            _preview_child_pids+=($!)
            ;;
    esac

    echo "preview: '${target}' running in nested cosmic-comp (${nested_wl}). Close the window or press Ctrl+C to stop."
    wait "${_preview_comp_pid}" || true
    cleanup_preview
    trap - EXIT INT TERM
}

# Send a live action (hub, launcher, quick-menu, quick-menu-edit, settings [page], lock, display-numbers)
# into a currently running nested preview session.
preview_send() {
    local action=${1:-} arg=${2:-}
    [[ -n "${action}" ]] || die "usage: tools/vm.sh preview-send <hub|launcher|quick-menu|quick-menu-edit|settings|lock|display-numbers> [arg]"

    local host_runtime="${XDG_RUNTIME_DIR:-/run/user/${UID}}"
    local env_file="${host_runtime}/bluecosm-preview.env"
    [[ -f "${env_file}" ]] || die "no nested preview is currently running"

    # shellcheck source=/dev/null
    source "${env_file}"
    kill -0 "${PREVIEW_COMP_PID:-0}" 2>/dev/null || die "nested preview is no longer running"

    local target_dir="${PREVIEW_WORKTREE}/target/debug"
    local common_env=(
        "XDG_RUNTIME_DIR=${PREVIEW_RUNTIME_DIR}"
        "WAYLAND_DISPLAY=${PREVIEW_WAYLAND_DISPLAY}"
        "XDG_CONFIG_HOME=${PREVIEW_CONFIG_HOME}"
        "XDG_DATA_DIRS=${PREVIEW_DATA_DIRS}"
    )
    [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]] && common_env+=("DBUS_SESSION_BUS_ADDRESS=${DBUS_SESSION_BUS_ADDRESS}")
    local loc_line
    while IFS= read -r loc_line; do
        [[ -n "${loc_line}" ]] && common_env+=("${loc_line}")
    done < <(preview_locale_env "${PREVIEW_LOCALE:-}")

    ensure_debug_bin() {
        local bin=$1
        if [[ ! -x "${target_dir}/${bin}" ]]; then
            echo "preview: building ${bin}..."
            toolbox run -c bluecosm cargo build --manifest-path "${PREVIEW_WORKTREE}/Cargo.toml" --bin "${bin}"
        fi
    }

    case "${action}" in
        hub)
            ensure_debug_bin bluecosm-panel
            if [[ ! -S "${PREVIEW_RUNTIME_DIR}/bluecosm-panel.sock" ]]; then
                setsid -f toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" </dev/null >/dev/null 2>&1
                wait_for_socket "${PREVIEW_RUNTIME_DIR}/bluecosm-panel.sock" || die "bluecosm-panel did not start"
                sleep 0.4
            fi
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-panel" hub
            echo "preview: toggled Hub"
            ;;
        launcher)
            ensure_debug_bin bluecosm-dock
            if [[ ! -S "${PREVIEW_RUNTIME_DIR}/bluecosm-dock.sock" ]]; then
                setsid -f toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" </dev/null >/dev/null 2>&1
                wait_for_socket "${PREVIEW_RUNTIME_DIR}/bluecosm-dock.sock" || die "bluecosm-dock did not start"
                sleep 0.4
            fi
            toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-dock" launcher
            echo "preview: toggled Launcher"
            ;;
        quick-menu | quick-menu-edit)
            ensure_debug_bin bluecosm-quick-settings
            local q_args=()
            [[ "${action}" == "quick-menu-edit" ]] && q_args+=(edit)
            setsid -f toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-quick-settings" "${q_args[@]}" </dev/null >/dev/null 2>&1
            echo "preview: toggled ${action}"
            ;;
        settings)
            ensure_debug_bin bluecosm-settings
            local s_args=()
            [[ -n "${arg}" ]] && s_args+=("${arg}")
            setsid -f toolbox run -c bluecosm env "${common_env[@]}" "${target_dir}/bluecosm-settings" "${s_args[@]}" </dev/null >/dev/null 2>&1
            echo "preview: opened bluecosm-settings ${arg}"
            ;;
        lock)
            ensure_debug_bin bluecosm-lock
            if [[ ! -S "${PREVIEW_RUNTIME_DIR}/bluecosm-lock.sock" ]]; then
                setsid -f toolbox run -c bluecosm env "${common_env[@]}" "XDG_SESSION_ID=bluecosm-preview" \
                    "${target_dir}/bluecosm-lock" </dev/null >/dev/null 2>&1
                wait_for_socket "${PREVIEW_RUNTIME_DIR}/bluecosm-lock.sock" || die "bluecosm-lock did not start"
                sleep 0.4
            fi
            toolbox run -c bluecosm env "${common_env[@]}" "XDG_SESSION_ID=bluecosm-preview" \
                "${target_dir}/bluecosm-lock" now
            echo "preview: triggered Lock Screen"
            ;;
        display-numbers)
            ensure_debug_bin bluecosm-display-numbers
            local out_name
            out_name=$(nested_output_name "${PREVIEW_RUNTIME_DIR}" "${PREVIEW_WAYLAND_DISPLAY}")
            setsid -f toolbox run -c bluecosm env "${common_env[@]}" \
                "${target_dir}/bluecosm-display-numbers" "${out_name}=1" </dev/null >/dev/null 2>&1
            echo "preview: showed Display Number on ${out_name}"
            ;;
        *) die "unknown preview-send action: ${action}" ;;
    esac
}

# Launch Bluecosm Settings (host or nested) or Shell components (nested cosmic-comp) without a VM.
preview_ui() {
    local target="" mode="auto" wt="${worktree}" locale="" nested=0
    while (($# > 0)); do
        case "$1" in
            --worktree)
                wt=$2
                shift
                ;;
            --locale)
                locale=$2
                shift
                ;;
            --shell)
                mode="shell"
                target=$2
                shift
                ;;
            --settings)
                mode="settings"
                target=$2
                shift
                ;;
            --nested)
                nested=1
                ;;
            --*) die "unknown preview option: $1" ;;
            *)
                if [[ -z "${target}" ]]; then
                    target=$1
                else
                    die "unexpected preview argument: $1"
                fi
                ;;
        esac
        shift
    done
    wt=$(realpath "${wt}")
    [[ -d "${wt}" ]] || die "worktree does not exist: ${wt}"

    if [[ "${mode}" == "auto" ]]; then
        case "${target}" in
            shell:*)
                mode="shell"
                target="${target#shell:}"
                ;;
            settings:*)
                mode="settings"
                target="${target#settings:}"
                ;;
            desktop | desktop-settings | panel | hub | dock | launcher | quick-menu | quick-menu-edit | lock | display-numbers)
                mode="shell"
                ;;
            *)
                mode="settings"
                ;;
        esac
    fi

    if [[ "${mode}" == "shell" ]]; then
        preview_nested "${target}" "${wt}" "${locale}" ""
        return
    fi

    if ((nested == 1)); then
        preview_nested "settings" "${wt}" "${locale}" "${target}"
        return
    fi

    local env_args=()
    [[ -n "${WAYLAND_DISPLAY:-}" ]] && env_args+=("WAYLAND_DISPLAY=${WAYLAND_DISPLAY}")
    [[ -n "${DISPLAY:-}" ]] && env_args+=("DISPLAY=${DISPLAY}")
    [[ -n "${XDG_RUNTIME_DIR:-}" ]] && env_args+=("XDG_RUNTIME_DIR=${XDG_RUNTIME_DIR}")
    [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]] && env_args+=("DBUS_SESSION_BUS_ADDRESS=${DBUS_SESSION_BUS_ADDRESS}")
    local loc_line
    while IFS= read -r loc_line; do
        [[ -n "${loc_line}" ]] && env_args+=("${loc_line}")
    done < <(preview_locale_env "${locale}")

    local run_args=(--manifest-path "${wt}/Cargo.toml" --bin bluecosm-settings)
    if [[ -n "${target}" ]]; then
        run_args+=(-- "${target}")
    fi
    exec toolbox run -c bluecosm env "${env_args[@]}" cargo run "${run_args[@]}"
}

# Gracefully shut down the VM and wait until libvirt confirms it is shut off.
stop_vm() {
    local force=0
    while (($# > 0)); do
        case "$1" in
            --force | -f) force=1 ;;
            *) die "unknown stop option: $1" ;;
        esac
        shift
    done
    if ! exists; then
        rm -f "${dir}/overlay"
        echo "VM '${name}' is already shut off."
        return 0
    fi
    local state=""
    state=$(virsh domstate "${name}") || die "failed to query state for VM '${name}'"
    if [[ "${state}" == "shut off" ]]; then
        rm -f "${dir}/overlay"
        echo "VM '${name}' is already shut off."
        return 0
    fi
    if ((force == 1)); then
        virsh destroy "${name}"
        rm -f "${dir}/overlay"
        echo "VM '${name}' forced off."
        return 0
    fi
    if [[ "${state}" == "paused" ]]; then
        die "VM '${name}' is paused (pass --force to power it off)"
    fi
    if [[ "${state}" != "in shutdown" ]]; then
        virsh shutdown "${name}"
    fi
    local deadline=$((SECONDS + 60))
    while true; do
        state=$(virsh domstate "${name}") || die "failed to query state for VM '${name}'"
        if [[ "${state}" == "shut off" ]]; then
            break
        fi
        if ((SECONDS >= deadline)); then
            echo "vm: '${name}' is still '${state}' after 60s (pass --force to power off)." >&2
            return 1
        fi
        sleep 1
    done
    rm -f "${dir}/overlay"
    echo "VM '${name}' is shut off."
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
tools/vm.sh [--worktree PATH] COMMAND
  new                build the worktree into a fresh VM and start it (replaces the old VM)
  build-local        build the OS container image using local shell/compositor parts
  bootstrap          create a fresh base VM directly from ghcr.io/mondwind/bluecosm:testing
  sync [--release]   incremental Rust build + live bootc usr-overlay deploy into the VM (~5-20s)
  pr NUM [--full|--sync]
                     fetch a GitHub PR into a managed worktree & auto sync or build a VM
  preview [TARGET] [--shell TARGET | --settings PAGE] [--nested] [--locale LOCALE]
                     preview shell components (desktop, panel, hub, dock, launcher,
                     quick-menu, lock, display-numbers) in nested cosmic-comp, or
                     bluecosm-settings pages directly on host (~2s, no VM)
  preview-send ACTION [ARG]
                     trigger hub, launcher, quick-menu, settings, lock, or display-numbers
                     inside a running nested preview window
  list [--json]      list all Bluecosm VMs, overlays, ports, and disk usage
  prune [--all] [--yes] [--force]
                     remove shut-off non-default VMs, orphans, and clean PR worktrees
  reset              undo everything done in the VM and start it as first built
  start | stop [--force]
                     start the VM and wait for it, or shut it down and wait until off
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

# Parse global --worktree flag before command.
while (($# > 0)); do
    case "$1" in
        --worktree)
            worktree=$(realpath "$2")
            shift 2
            ;;
        *) break ;;
    esac
done

command=${1:-}
shift || true
case "${command}" in
    # Not joined with &&, which would make bash carry on after an error in make_disk
    new)
        make_disk
        start
        ;;
    build-local)
        build_local_image
        ;;
    bootstrap)
        bootstrap_disk
        start
        ;;
    sync)
        sync_vm "$@"
        ;;
    pr)
        pr_vm "$@"
        ;;
    preview)
        preview_ui "$@"
        ;;
    preview-send)
        preview_send "$@"
        ;;
    list)
        list_vms "$@"
        ;;
    prune)
        prune_vms "$@"
        ;;
    reset)
        [[ -f "${base}" ]] || die "no disk yet: run 'just vm-new' or 'just vm-bootstrap'"
        remove
        rm -f "${disk}" "${dir}/overlay"
        start
        ;;
    start) start ;;
    stop)
        stop_vm "$@"
        ;;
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
        st=$(virsh domstate "${name}" 2>/dev/null || echo "unknown")
        echo "${st}"
        echo "Built from: $(<"${dir}/revision")"
        if [[ "${st}" == "running" && -f "${dir}/overlay" ]]; then
            if in_vm 'findmnt -n -o FSTYPE /usr | grep -qx overlay' 2>/dev/null; then
                echo "Overlay:    $(<"${dir}/overlay")"
            else
                rm -f "${dir}/overlay"
            fi
        fi
        echo "SSH port:   ${port}"
        ;;
    remove)
        remove
        rm -rf "${dir}"
        ;;
    *) usage ;;
esac
