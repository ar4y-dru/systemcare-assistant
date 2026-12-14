#!/bin/sh
set -eu
work=$(mktemp -d)
cd "$work"
install -d -m 755 /guest/build /guest/tests /guest/usr/local/bin
install -m755 /build/systemcare /guest/build/systemcare
install -m755 /tests/hyprland-vm-test.sh /guest/usr/local/bin/systemcare-hyprland-vm-test
install -m755 /tests/desktop-client.sh /guest/tests/desktop-client.sh
mkdir -p /guest/out
chmod 755 /guest/out
cat >/guest/etc/systemd/system/systemcare-hyprland-tests.service <<'UNIT'
[Unit]
Description=SystemCareAssistant Hyprland VM smoke test
After=dbus.service

[Service]
Type=simple
ExecStart=/usr/local/bin/systemcare-hyprland-vm-test
StandardOutput=journal+console
StandardError=journal+console
TimeoutStartSec=240

[Install]
WantedBy=multi-user.target
UNIT
mkdir -p /guest/etc/systemd/system/multi-user.target.wants
ln -sf ../systemcare-hyprland-tests.service /guest/etc/systemd/system/multi-user.target.wants/systemcare-hyprland-tests.service
test -s /guest/boot/vmlinuz-linux
test -s /guest/boot/initramfs-linux.img
truncate -s 3G root.img
mkfs.ext4 -q -F -d /guest root.img
qemu-system-x86_64 -machine accel=tcg -cpu max -smp 2 -m 2048 \
  -kernel /guest/boot/vmlinuz-linux -initrd /guest/boot/initramfs-linux.img \
  -append "root=/dev/vda rw noresume console=ttyS0 systemd.show_status=false quiet" \
  -drive file=root.img,format=raw,if=virtio \
  -vga std -nic none -nographic -no-reboot >vm.log 2>&1 &
qemu_pid=$!
for attempt in $(seq 1 300); do
  grep -q SYSTEMCARE_HYPRLAND_PASS vm.log && break
  kill -0 "$qemu_pid" 2>/dev/null || break
  sleep 1
done
kill "$qemu_pid" 2>/dev/null || true
wait "$qemu_pid" 2>/dev/null || true
tail -180 vm.log
grep -q SYSTEMCARE_HYPRLAND_PASS vm.log