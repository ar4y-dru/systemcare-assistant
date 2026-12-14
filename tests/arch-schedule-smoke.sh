#!/bin/bash
# Only creates/removes uniquely named application jobs in the current user's scheduler.
set -euo pipefail
test "$(id -u)" -ne 0
directory=$(realpath "${1:?test directory required}")
binary="$directory/systemcare"
export XDG_RUNTIME_DIR=/run/user/1000
export DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus
export XDG_STATE_HOME="$directory/scheduled-state"
unset XDG_CONFIG_HOME
mkdir -p "$XDG_STATE_HOME"
time=$(date -d '+2 minutes' +%H:%M)
id="daily-${time/:/}"
config="$HOME/.config/systemd/user"
test ! -e "$config/systemcare-$id.timer"
test ! -e "$config/systemcare-$id.service"
added=0
cleanup() {
    if test "$added" = 1; then "$binary" schedule --systemd remove "$id"; fi
    systemctl --user reset-failed "systemcare-$id.service" 2>/dev/null || true
}
trap cleanup EXIT
"$binary" schedule --systemd add daily "$time"
added=1
systemctl --user is-active "systemcare-$id.timer"
"$binary" schedule --systemd list | grep "$id"
printf 'SYSTEMD_TIMER_WAIT %s\n' "$time"
for attempt in $(seq 1 160); do
    count=$("$binary" reports --ids | wc -l)
    if test "$count" -gt 0 && test "$(systemctl --user show -p ActiveState --value "systemcare-$id.service")" = inactive; then break; fi
    sleep 1
done
test "$count" -gt 0
"$binary" reports --history --json >"$directory/schedule-history.json"
python3 - "$directory/schedule-history.json" <<'PY'
import json, sys
reports = json.load(open(sys.argv[1]))['reports']
assert any(r['origin'] == 'scheduled' for r in reports), reports
PY
systemctl --user show "systemcare-$id.service" -p Result -p ExecMainStatus
cleanup
added=0
printf 'ARCH_SYSTEMD_SCHEDULE_PASS\n'

# Cron edit round-trip; daemon execution is a separate test.
cron_id=monthly-31-0321
if "$binary" schedule --cron list | grep -q "$cron_id"; then exit 1; fi
crontab -l >"$directory/crontab-before.txt" 2>/dev/null || true
"$binary" schedule --cron add monthly 31 03:21
"$binary" schedule --cron list | grep "$cron_id"
"$binary" schedule --cron remove "$cron_id"
last_id=monthly-last-0321
if "$binary" schedule --cron list | grep -q "$last_id"; then exit 1; fi
"$binary" schedule --cron add monthly last 03:21
"$binary" schedule --cron list | grep "$last_id"
"$binary" schedule --cron remove "$last_id"
crontab -l >"$directory/crontab-after.txt" 2>/dev/null || true
cmp "$directory/crontab-before.txt" "$directory/crontab-after.txt"
printf 'ARCH_CRON_EDIT_PASS\n'
