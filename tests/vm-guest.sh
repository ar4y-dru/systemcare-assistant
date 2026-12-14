#!/bin/sh
set -eu
trap 'code=$?; echo "SYSTEMCARE_VM_EXIT=$code"; systemctl poweroff --no-block || true' EXIT
echo "Guest kernel: $(uname -r)"
if [ -e /etc/systemcare-test-kernels ]; then
  {
    IFS= read -r old_release
    IFS= read -r backup_release
    IFS= read -r newest_release
  } </etc/systemcare-test-kernel-versions
  test -n "$old_release"
  test -n "$backup_release"
  test -n "$newest_release"
  old=linux-image-$old_release
  backup=linux-image-$backup_release
  newest=linux-image-$newest_release
  if [ -e /var/tmp/systemcare-kernel-removed ]; then
    test "$(uname -r)" = "$backup_release"
    dpkg-query -s "$backup" | grep -qx 'Status: install ok installed'
    dpkg-query -s "$newest" | grep -qx 'Status: install ok installed'
    if dpkg-query -s "$old" 2>/dev/null | grep -qx 'Status: install ok installed'; then exit 1; fi
    if [ -e /etc/systemcare-test-grub ]; then
      grep -q "BOOT_IMAGE=/boot/vmlinuz-$backup_release" /proc/cmdline
      echo SYSTEMCARE_GRUB_REBOOT_PASS
    fi
    echo SYSTEMCARE_KERNEL_REBOOT_PASS
    exit 0
  fi
  test "$(uname -r)" = "$newest_release"
  if [ -e /etc/systemcare-test-grub ]; then
    cat >/etc/default/grub <<'GRUB'
GRUB_DEFAULT=saved
GRUB_TIMEOUT=1
GRUB_TERMINAL=serial
GRUB_SERIAL_COMMAND="serial --speed=115200"
GRUB_CMDLINE_LINUX="console=ttyS0 noresume systemd.show_status=false quiet"
GRUB_DISABLE_OS_PROBER=true
GRUB
    grub-install --target=i386-pc /dev/vda
    update-grub
    grep -Fq "$old_release" /boot/grub/grub.cfg
    systemd-run --unit=systemcare-test-failed.service --wait /bin/false || true
    logger -p user.err -- 'systemcare isolated boot error fixture'
    journalctl --sync
    for attempt in $(seq 1 20); do
      systemcare boot --json >/tmp/systemcare-boot.json
      if grep -q '"timing": {' /tmp/systemcare-boot.json && grep -q 'Startup finished' /tmp/systemcare-boot.json; then break; fi
      sleep 1
    done
    python3 - <<'PYBOOT'
import json
with open("/tmp/systemcare-boot.json") as file:
    boot = json.load(file)
assert boot["timing"]["status"] == "available", boot
assert "systemcare-test-failed.service" in boot["failed_services"]["text"], boot
assert "systemcare isolated boot error fixture" in boot["boot_errors"]["text"], boot
PYBOOT
    echo SYSTEMCARE_BOOT_DIAGNOSTICS_PASS
  fi
  systemcare cleanup --candidates >/tmp/kernel-candidates
  cat /tmp/kernel-candidates
  grep -F "$old" /tmp/kernel-candidates
  if grep -F -e "$backup" -e "$newest" /tmp/kernel-candidates; then exit 1; fi
  python3 - "$old" <<'PY'
import errno
import os
import pty
import select
import sys
import time

pid, descriptor = pty.fork()
if pid == 0:
    os.execlp("systemcare", "systemcare", "cleanup", "--remove", sys.argv[1])

buffer = b""
replies = [(b"yes", "Введите «да»".encode()), (b"y", b"Do you want to continue?")]
deadline = time.monotonic() + 135
while True:
    seconds = deadline - time.monotonic()
    if seconds <= 0 or not select.select([descriptor], [], [], seconds)[0]:
        os.kill(pid, 15)
        raise SystemExit("Timed out waiting for kernel removal")
    try:
        chunk = os.read(descriptor, 4096)
    except OSError as error:
        if error.errno == errno.EIO:
            break
        raise
    if not chunk:
        break
    sys.stdout.buffer.write(chunk)
    sys.stdout.buffer.flush()
    buffer = (buffer + chunk)[-4096:]
    if replies and replies[0][1] in buffer:
        os.write(descriptor, replies.pop(0)[0] + b"\n")
        buffer = b""
_, status = os.waitpid(pid, 0)
raise SystemExit(os.waitstatus_to_exitcode(status))
PY
  if dpkg-query -s "$old" 2>/dev/null | grep -qx 'Status: install ok installed'; then exit 1; fi
  test -s "/boot/vmlinuz-$backup_release"
  test -s "/boot/initrd.img-$backup_release"
  if [ -e /etc/systemcare-test-grub ]; then
    if grep -F "$old_release" /boot/grub/grub.cfg; then exit 1; fi
    uuid=$(findmnt --noheadings --output UUID /)
    grub-reboot "gnulinux-advanced-$uuid>gnulinux-$backup_release-advanced-$uuid"
  fi
  touch /var/tmp/systemcare-kernel-removed
  echo SYSTEMCARE_KERNEL_REMOVAL_PASS
  exit 0
fi
if [ -e /etc/systemcare-test-ext ]; then
  test -b /dev/vdd
  mkfs.ext4 -q /dev/vdd
  mkdir -p /mnt/ext-test
  mount /dev/vdd /mnt/ext-test
  printf 'ext4 payload\n' >/mnt/ext-test/payload
  code=0
  systemcare filesystem --device /dev/vdd --scrub || code=$?
  test "$code" -eq 3
  grep -qx 'ext4 payload' /mnt/ext-test/payload
  umount /mnt/ext-test
  checksum=$(sha256sum /dev/vdd)
  systemcare filesystem --device /dev/vdd --scrub
  test "$(sha256sum /dev/vdd)" = "$checksum"
  echo SYSTEMCARE_EXT4_SCRUB_PASS

  test -b /dev/vdc
  mkfs.btrfs -q /dev/vdc
  mkdir -p /mnt/cancel-test
  mount /dev/vdc /mnt/cancel-test
  dd if=/dev/zero of=/mnt/cancel-test/payload bs=1M count=48 status=none
  umount /mnt/cancel-test
  mount -o ro /dev/vdc /mnt/cancel-test
  setsid systemcare filesystem --mount /mnt/cancel-test --scrub >/tmp/scrub-cancel.log 2>&1 &
  scrub=$!
  for attempt in $(seq 1 40); do
    if btrfs scrub status /mnt/cancel-test | grep -Eq 'Status:[[:space:]]+running'; then break; fi
    sleep 0.2
  done
  btrfs scrub status /mnt/cancel-test | grep -Eq 'Status:[[:space:]]+running'
  kill -TERM "-$scrub"
  wait "$scrub" || true
  for attempt in $(seq 1 20); do
    if ! btrfs scrub status /mnt/cancel-test | grep -Eq 'Status:[[:space:]]+running'; then break; fi
    sleep 0.2
  done
  btrfs scrub status /mnt/cancel-test
  if btrfs scrub status /mnt/cancel-test | grep -Eq 'Status:[[:space:]]+running'; then exit 1; fi
  echo SYSTEMCARE_BTRFS_CANCEL_PASS
  echo SYSTEMCARE_VM_TESTS_PASS
  exit 0
fi

test -b /dev/vdb && test -b /dev/vdc
mkdir -p "/mnt/test xfs" "/mnt/test btrfs"
if [ -e /etc/systemcare-test-cleanup ]; then
  /usr/local/bin/systemcare-vm-cleanup-smoke
fi
mkfs.xfs -q /dev/vdb
mkfs.btrfs -q /dev/vdc
mount /dev/vdb "/mnt/test xfs"
mount /dev/vdc "/mnt/test btrfs"
printf 'xfs payload\n' >"/mnt/test xfs/payload"
printf 'btrfs payload\n' >"/mnt/test btrfs/payload"
sync
code=0
systemcare filesystem --mount "/mnt/test xfs" --scrub || code=$?
if [ "$code" -eq 0 ]; then
  echo SYSTEMCARE_XFS_SCRUB_PASS
else
  test "$code" -eq 3 && test ! -e /etc/systemcare-require-xfs
  echo SYSTEMCARE_XFS_SCRUB_UNAVAILABLE
fi
grep -qx 'xfs payload' "/mnt/test xfs/payload"
code=0
systemcare filesystem --mount "/mnt/test btrfs" --scrub || code=$?
test "$code" -eq 3
umount "/mnt/test btrfs"
mount -o ro /dev/vdc "/mnt/test btrfs"
systemcare filesystem --mount "/mnt/test btrfs" --scrub
grep -qx 'btrfs payload' "/mnt/test btrfs/payload"
echo SYSTEMCARE_BTRFS_SCRUB_PASS

set -x
uid=$(id -u tester)
loginctl enable-linger tester
systemctl start "user@$uid.service"
systemctl status "user@$uid.service" --no-pager
as_user() {
  runuser -u tester -- env HOME=/home/tester XDG_RUNTIME_DIR="/run/user/$uid" \
    DBUS_SESSION_BUS_ADDRESS="unix:path=/run/user/$uid/bus" "$@"
}
mkdir -p "/home/tester/report cron" "/home/tester/report systemd"
chown tester:tester "/home/tester/report cron" "/home/tester/report systemd"
install -m755 /usr/local/bin/systemcare '/home/tester/assistant copy'
printf '# user task kept\n' | as_user crontab -
time=$(date -d '+100 seconds' +%H:%M)
id="daily-$(printf '%s' "$time" | tr -d :)"
as_user env "XDG_STATE_HOME=/home/tester/report systemd" '/home/tester/assistant copy' schedule --systemd add daily "$time"
as_user env "XDG_STATE_HOME=/home/tester/report cron" '/home/tester/assistant copy' schedule --cron add daily "$time"
as_user systemcare schedule --systemd list | grep -F "$id"
as_user systemcare schedule --cron list | grep -F "$id"
as_user systemctl --user is-active "systemcare-$id.timer"
as_user systemcare schedule --systemd add weekly mon 07:41
as_user systemcare schedule --systemd list | grep -F weekly-mon-0741
as_user systemcare schedule --systemd remove weekly-mon-0741
as_user systemcare schedule --cron add monthly 31 06:17
as_user systemcare schedule --cron list | grep -F monthly-31-0617
as_user systemcare schedule --cron remove monthly-31-0617
as_user systemcare schedule --cron add monthly last 06:18
as_user systemcare schedule --cron list | grep -F monthly-last-0618
as_user systemcare schedule --cron remove monthly-last-0618
set +x
echo "Waiting for both scheduled jobs at $time"
for attempt in $(seq 1 145); do
  if find "/home/tester/report systemd" -name '*.txt' | grep -q . &&
     find "/home/tester/report cron" -name '*.txt' | grep -q .; then
    break
  fi
  sleep 1
done
for state in "/home/tester/report systemd" "/home/tester/report cron"; do
  report=$(find "$state" -name '*.txt' | head -1)
  test -n "$report"
  grep -F '=== Итоги ===' "$report"
done
as_user systemcare schedule --systemd remove "$id"
as_user systemcare schedule --cron remove "$id"
test "$(as_user crontab -l)" = '# user task kept'
echo SYSTEMCARE_VM_TESTS_PASS
