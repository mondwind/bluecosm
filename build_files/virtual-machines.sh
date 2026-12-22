#!/usr/bin/env bash
# Virtual machines: QEMU, libvirt and Virtual Machine Manager. All of it is switched
# off until someone turns it on in the Bluecosm app. The preset in
# system_files/usr/lib/systemd/system-preset keeps Fedora from switching it on.
set -ouex pipefail

# edk2-ovmf: UEFI firmware. swtpm-tools: a virtual TPM, which Windows 11 asks for.
# virtiofsd: folders shared with a virtual machine
dnf5 install -y libvirt-daemon-kvm libvirt-daemon-config-network libvirt-client \
    virt-manager virt-install edk2-ovmf swtpm-tools virtiofsd

# An update of the image doesn't bring new folders in /var to an installed system, so
# list the ones these packages need. systemd creates what is missing at each start.
rpm -qa 'libvirt*' 'swtpm*' \
    --qf '[%{FILEMODES:octal} %{FILEUSERNAME} %{FILEGROUPNAME} %{FILENAMES}\n]' |
    awk '$1 ~ /^0?4[0-7]{4}$/ && $4 ~ /^\/var\/(lib|log|cache)\// {
        print "d", $4, substr($1, length($1) - 3), $2, $3, "-" }' |
    sort -u > /usr/lib/tmpfiles.d/bluecosm-virtual-machines.conf

# Not libvirt's usual 192.168.122.x: when Bluecosm itself runs in a virtual machine,
# its own network card is on that one, and libvirt then refuses to start the network.
sed -i 's/192\.168\.122\./192.168.150./g' /etc/libvirt/qemu/networks/default.xml

# As Bluefin does: these packages can bring a newer SELinux policy, which undoes the
# change that lets home folders be in /var/home
sed -i 's|^/var/home[[:space:]]\+/home$|/home /var/home|' \
    /etc/selinux/targeted/contexts/files/file_contexts.subs_dist
