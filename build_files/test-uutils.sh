#!/usr/bin/env bash
# Hardened compatibility & regression test suite for uutils-coreutils and sudo-rs.
# Modeled on Ubuntu 25.10/26.04 rust-coreutils regressions + Fedora SELinux needs.
set -ouex pipefail

work=$(mktemp -d)
trap 'rm -rf "${work}"' EXIT

### 1. Inventory & GNU preservation boundary
# GNU coreutils' commands all lead to uutils, except cp, mv and rm; rust.sh says why.
rpm -qa 'coreutils*' | xargs rpm -ql | grep -E '^/usr/s?bin/' | grep -vE '/(coreutils|cp|mv|rm)$' | while read -r file; do
    [[ "$(readlink "${file}")" == "uu_${file##*/}" && -x "${file}" ]] || {
        echo "FAIL: ${file} is not a relative symlink to uu_${file##*/}"
        exit 1
    }
done
[[ ! -e /usr/bin/coreutils ]]
# shellcheck disable=SC2010
ls --version | grep -q uutils
for name in cp mv rm; do
    "${name}" --version | grep -q 'GNU coreutils'
done

### 2. Real-world Ubuntu 25.10 / 26.04 regression matrix
# date: -r <file> broke Ubuntu unattended-upgrades; check epoch, math, ns, ISO/RFC.
[[ "$(date -u -d @0 +%Y-%m-%d)" == "1970-01-01" ]]
[[ "$(date -u -d '2026-01-01 +1 day' +%Y-%m-%d)" == "2026-01-02" ]]
touch -d '2026-01-02T03:04:05Z' "${work}/ref"
[[ "$(date -u -r "${work}/ref" +%Y-%m-%dT%H:%M:%SZ)" == "2026-01-02T03:04:05Z" ]]
date +%N | grep -qE '^[0-9]{9}$'
date -u --iso-8601=seconds | grep -qE '^[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}\+00:00$'
date -u --rfc-3339=seconds | grep -qE '^[0-9]{4}-[0-9]{2}-[0-9]{2} [0-9]{2}:[0-9]{2}:[0-9]{2}\+00:00$'

# install & stat
install -d "${work}/dir"
printf 'hello\n' > "${work}/src"
install -Dm0755 "${work}/src" "${work}/sub/exe"
install -Dm0644 "${work}/src" "${work}/sub/txt"
[[ "$(stat -c '%a %U %G %s' "${work}/sub/exe")" == "755 root root 6" ]]
[[ "$(stat -c '%a' "${work}/sub/txt")" == "644" ]]
ln -sf "${work}/sub/txt" "${work}/sym"
[[ "$(stat -L -c '%s' "${work}/sym")" == "6" ]]
stat -f -c '%T' "${work}" | grep -q .

# ln / readlink / realpath
ln -sr "${work}/sub/txt" "${work}/relsym"
[[ "$(readlink "${work}/relsym")" == "sub/txt" ]]
[[ "$(readlink -f "${work}/relsym")" == "${work}/sub/txt" ]]
ln -sf "${work}/does-not-exist" "${work}/broken"
if readlink -e "${work}/broken" >/dev/null 2>&1; then
    echo "FAIL: readlink -e succeeded on broken symlink"
    exit 1
fi
[[ "$(realpath -m "${work}/a/../b")" == "${work}/b" ]]
[[ "$(realpath --relative-to="${work}" "${work}/sub/txt")" == "sub/txt" ]]

# mktemp
tmpf=$(mktemp -p "${work}" -t bluecosm.XXXXXX)
test -f "${tmpf}"
tmpd=$(mktemp -d -p "${work}" -t bluecosm-d.XXXXXX)
test -d "${tmpd}"
tmpu=$(mktemp -u -p "${work}" -t bluecosm-u.XXXXXX)
test ! -e "${tmpu}"

# sort / uniq / cut / tr / wc / head / tail / tee / paste / comm (UTF-8 aware)
[[ "$(LC_ALL=C.UTF-8 printf '1.10\n1.2\n1.1\n' | sort -V | paste -sd,)" == "1.1,1.2,1.10" ]]
[[ "$(printf 'b\na\nb\n' | sort -u | paste -sd,)" == "a,b" ]]
[[ "$(printf 'b\0a\0' | sort -z | tr '\0' ',')" == "a,b," ]]
[[ "$(printf 'a\na\nb\n' | uniq -c | awk '{print $1":"$2}' | paste -sd,)" == "2:a,1:b" ]]
[[ "$(printf '1\n2\n3\n' | head -n -1 | paste -sd,)" == "1,2" ]]
[[ "$(printf '1\n2\n3\n' | tail -n +2 | paste -sd,)" == "2,3" ]]
[[ "$(printf 'one:two:three\n' | cut -d: -f2)" == "two" ]]
[[ "$(printf 'a\nb\nc\n' | wc -l | tr -d ' ')" == "3" ]]
printf 'ok\n' | tee "${work}/teed" > /dev/null
[[ "$(cat "${work}/teed")" == "ok" ]]
[[ "$(comm -12 <(printf 'a\nb\n') <(printf 'b\nc\n'))" == "b" ]]

# Checksums & base64
printf 'bluecosm\n' > "${work}/data"
sha256sum "${work}/data" > "${work}/data.sha256"
sha256sum -c "${work}/data.sha256"
sha512sum "${work}/data" | awk '{print $1}' | grep -qE '^[0-9a-f]{128}$'
b2sum "${work}/data" | awk '{print $1}' | grep -qE '^[0-9a-f]{128}$'
[[ "$(printf 'bluecosm' | base64 | base64 -d)" == "bluecosm" ]]
printf 'tampered\n' > "${work}/data"
if sha256sum -c "${work}/data.sha256" >/dev/null 2>&1; then
    echo "FAIL: sha256sum -c accepted a tampered file"
    exit 1
fi

# Process & format utilities
rc=0
timeout 1 sleep 10 || rc=$?
[[ "${rc}" -eq 124 ]]
[[ "$(stdbuf -oL echo works)" == "works" ]]
[[ "$(env -i PATH=/usr/bin printenv PATH)" == "/usr/bin" ]]
[[ "$(numfmt --from=iec 6G)" == "6442450944" ]]
[[ "$(seq -w 1 10 | paste -sd,)" == "01,02,03,04,05,06,07,08,09,10" ]]
[[ "$(dirname /usr/bin/ls)" == "/usr/bin" ]]
[[ "$(basename /usr/bin/ls)" == "ls" ]]
[[ "$(printf '%q' 'a b')" == 'a\ b' ]]

# File & permission operations
chmod 0640 "${work}/src"
chmod u+x,go-w "${work}/src"
[[ "$(stat -c '%a' "${work}/src")" == "740" ]]
truncate -s 4096 "${work}/trunc"
[[ "$(stat -c '%s' "${work}/trunc")" == "4096" ]]
dd if=/dev/zero of="${work}/zeros" bs=1024 count=4 status=none
[[ "$(stat -c '%s' "${work}/zeros")" == "4096" ]]
split -b 1024 "${work}/zeros" "${work}/chunk-"
[[ "$(find "${work}" -maxdepth 1 -name 'chunk-*' | wc -l | tr -d ' ')" == "4" ]]
[[ "$(du -sb "${work}/zeros" | awk '{print $1}')" == "4096" ]]
df -P / | tail -n1 | grep -q ' /$'

# Negative / error exit codes
for bad_cmd in \
    "ls ${work}/missing" \
    "cat ${work}/missing" \
    "stat ${work}/missing" \
    "chmod 644 ${work}/missing"
do
    # shellcheck disable=SC2086
    if ${bad_cmd} >/dev/null 2>&1; then
        echo "FAIL: expected non-zero exit for: ${bad_cmd}"
        exit 1
    fi
done

### 3. Fedora SELinux-aware coreutils checks
ls -Z / > /dev/null
stat -c '%C' / | grep -q .
mkdir -Z "${work}/selinux-dir"
test -d "${work}/selinux-dir"
chcon --help > /dev/null

### 4. sudo-rs / su-rs / visudo-rs verification
sudo --version | grep -q sudo-rs
[[ "$(stat -c '%a %U' /usr/bin/sudo)" == "4755 root" ]]
[[ "$(stat -c '%a %U' /usr/bin/su)" == "4755 root" ]]
su --version 2>&1 | grep -q su-rs
sudoedit --version | grep -q sudo-rs
visudo -c
test -x /usr/bin/run0
# Only a warning, because PAM can behave differently in a build container
[[ "$(sudo -n id -u)" == 0 ]] || echo "WARNING: sudo didn't run in the build container"

echo "uutils-coreutils and sudo-rs verification passed."
