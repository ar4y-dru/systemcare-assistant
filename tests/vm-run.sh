#!/bin/sh
set -eu
work=$(mktemp -d)
cd "$work"
install -m755 /build/systemcare /guest/usr/local/bin/systemcare
install -m755 /tests/vm-guest.sh /guest/usr/local/bin/systemcare-vm-test
if [ "${VM_MODE:-}" = release ]; then
  install -m755 /tests/cleanup-fixtures.sh /guest/usr/local/bin/systemcare-vm-cleanup-fixtures
  install -m755 /tests/vm-cleanup-smoke.sh /guest/usr/local/bin/systemcare-vm-cleanup-smoke
  touch /guest/etc/systemcare-test-cleanup
fi
cat >/guest/etc/systemd/system/systemcare-vm-tests.service <<'UNIT'
[Unit]
Description=SystemCareAssistant isolated virtual disk tests
After=dbus.service cron.service systemd-user-sessions.service
Wants=cron.service
[Service]
Type=simple
ExecStart=/usr/local/bin/systemcare-vm-test
StandardOutput=journal+console
StandardError=journal+console
TimeoutStartSec=300
[Install]
WantedBy=multi-user.target
UNIT
mkdir -p /guest/etc/systemd/system/multi-user.target.wants
ln -s ../systemcare-vm-tests.service /guest/etc/systemd/system/multi-user.target.wants/systemcare-vm-tests.service
kernel=$(find /guest/boot -name 'vmlinuz-*' | head -1)
initrd=$(find /guest/boot -name 'initrd.img-*' | head -1)
if [ -s /guest/boot/systemcare-kernel ]; then
  kernel=/guest/boot/systemcare-kernel
  initrd=/guest/boot/systemcare-initrd
  touch /guest/etc/systemcare-require-xfs
fi
if [ "${VM_MODE:-}" = kernels ] || [ "${VM_MODE:-}" = grub ]; then
  releases=$(find /guest/boot -maxdepth 1 -type f -name 'vmlinuz-*' -printf '%f\n' | sed 's/^vmlinuz-//' | sort -V)
  old_release=$(printf '%s\n' "$releases" | head -n 1)
  backup_release=$(printf '%s\n' "$releases" | tail -n 2 | head -n 1)
  newest_release=$(printf '%s\n' "$releases" | tail -n 1)
  test -n "$old_release"
  test -n "$backup_release"
  test -n "$newest_release"
  printf '%s\n%s\n%s\n' "$old_release" "$backup_release" "$newest_release" >/guest/etc/systemcare-test-kernel-versions
  kernel=/guest/boot/vmlinuz-$newest_release
  initrd=/guest/boot/initrd.img-$newest_release
  touch /guest/etc/systemcare-test-kernels
  if [ "${VM_MODE:-}" = grub ]; then touch /guest/etc/systemcare-test-grub; fi
elif [ "${VM_MODE:-}" = ext ]; then
  touch /guest/etc/systemcare-test-ext
fi
test -s "$kernel"
test -s "$initrd"
grep -E 'CONFIG_(XFS_ONLINE_SCRUB|BTRFS_FS)=' /guest/boot/config-* || true
truncate -s 3G root.img
truncate -s 512M xfs.img btrfs.img
truncate -s 128M ext.img
root=/dev/vda
if [ "${VM_MODE:-}" = grub ]; then
  truncate -s 6G root.img
  printf 'label: dos\nstart=2048, type=83, bootable\n' | sfdisk --quiet root.img
  blocks=$(( ($(stat -c %s root.img) - 1048576) / 4096 ))
  mkfs.ext4 -q -F -b 4096 -d /guest -E offset=1048576 root.img "$blocks"
  root=/dev/vda1
else
  mkfs.ext4 -q -F -d /guest root.img
fi
btrfs_throttle=
if [ "${VM_MODE:-}" = ext ]; then btrfs_throttle=,bps_rd=2097152; fi
boot_vm() {
  file=$3
  timeout 480 qemu-system-x86_64 -machine accel=tcg -cpu max -smp 2 -m 1024 \
    -kernel "$1" -initrd "$2" \
    -append "root=$root rw noresume console=ttyS0 systemd.show_status=false quiet" \
    -drive file=root.img,format=raw,if=virtio \
    -drive file=xfs.img,format=raw,if=virtio \
    -drive "file=btrfs.img,format=raw,if=virtio$btrfs_throttle" \
    -drive file=ext.img,format=raw,if=virtio \
    -nic none -nographic -no-reboot >"$file" 2>&1 || { tail -150 "$file"; return 1; }
  tail -150 "$file"
}
boot_vm "$kernel" "$initrd" vm.log
if [ "${VM_MODE:-}" = grub ]; then
  grep -q SYSTEMCARE_KERNEL_REMOVAL_PASS vm.log
  grep -q SYSTEMCARE_BOOT_DIAGNOSTICS_PASS vm.log
  timeout 480 qemu-system-x86_64 -machine accel=tcg -cpu max -smp 2 -m 1024 \
    -drive file=root.img,format=raw,if=virtio -boot order=c \
    -nic none -nographic -no-reboot >reboot.log 2>&1 || { tail -150 reboot.log; exit 1; }
  tail -150 reboot.log
  grep -q SYSTEMCARE_GRUB_REBOOT_PASS reboot.log
elif [ "${VM_MODE:-}" = kernels ]; then
  grep -q SYSTEMCARE_KERNEL_REMOVAL_PASS vm.log
  boot_vm "/guest/boot/vmlinuz-$backup_release" "/guest/boot/initrd.img-$backup_release" reboot.log
  grep -q SYSTEMCARE_KERNEL_REBOOT_PASS reboot.log
else
  grep -q SYSTEMCARE_VM_TESTS_PASS vm.log
fi
