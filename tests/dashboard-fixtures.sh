#!/bin/sh
set -eu
export PATH="/build:$PATH"
export XDG_STATE_HOME XDG_CONFIG_HOME
XDG_STATE_HOME=$(mktemp -d)
XDG_CONFIG_HOME=$(mktemp -d)
sh /tests/cleanup-fixtures.sh
systemcare cleanup --preview --json systemcare-test-leaf >/tmp/cleanup.json
grep -q '"estimated_bytes": 12288' /tmp/cleanup.json
if systemcare cleanup --preview systemcare-test-base >/tmp/unsafe-plan 2>&1; then exit 1; fi
grep -q systemcare-test-leaf /tmp/unsafe-plan
dpkg -s systemcare-test-leaf | grep -qx 'Status: install ok installed'

test ! -e /usr/sbin/smartctl
cat >/usr/sbin/smartctl <<'SMART'
#!/bin/sh
if [ "$1" = --scan ]; then
    if [ "${2:-}" = -j ]; then
        printf '{"devices":[{"name":"/dev/test-nvme","type":"nvme"}]}\n'
    fi
    exit 0
fi
printf '{"serial_number":"private-test-serial","model_name":"test-nvme","nvme_smart_health_information_log":{"media_errors":%s}}\n' "$(cat /tmp/fixture-counter)"
SMART
chmod 755 /usr/sbin/smartctl
echo 3 >/tmp/fixture-counter
systemcare health --record --json >/tmp/health-before.json
echo 6 >/tmp/fixture-counter
systemcare health --record --json >/tmp/health-after.json
grep -Fq '"recorded": true' /tmp/health-before.json
grep -Fq '"delta": 3' /tmp/health-after.json
if grep -Fq private-test-serial /tmp/health-after.json; then exit 1; fi
systemcare trends --json >/tmp/trends.json
grep -Fq '"current": 6' /tmp/trends.json
grep -Fq '"change_previous": 3' /tmp/trends.json
grep -Fq '"points": 2' /tmp/trends.json
if grep -Fq private-test-serial /tmp/trends.json; then exit 1; fi

test ! -e /usr/bin/notify-send
cat >/usr/bin/notify-send <<'NOTIFY'
#!/bin/sh
printf '%s\n' "$*" >>/tmp/sent-notifications
NOTIFY
chmod 755 /usr/bin/notify-send
export DBUS_SESSION_BUS_ADDRESS=unix:path=/tmp/mock-bus
systemcare reports --notifications on | grep -qx on
run_report() {
    code=0
    systemcare full --save --scheduled >/tmp/full-report || code=$?
    test "$code" -eq 1 || test "$code" -eq 3
}
run_report
test -s /tmp/sent-notifications
notification=$(cat /tmp/sent-notifications)
run_report
test "$notification" = "$(cat /tmp/sent-notifications)"
systemcare reports --history --json >/tmp/history.json
test "$(grep -Fc '"origin": "scheduled"' /tmp/history.json)" -eq 2
id=$(systemcare reports --ids | head -1)
systemcare reports "$id" >/tmp/read-report
if grep -Fq '@systemcare:' /tmp/read-report; then exit 1; fi
systemcare support --json >/tmp/support.json
if grep -Eq 'boot_errors|private-test-serial|XDG_STATE_HOME' /tmp/support.json; then exit 1; fi
systemcare config set health.media_errors 10 | grep -Fq 'health.media_errors = 10'
: >/tmp/sent-notifications
echo 12 >/tmp/fixture-counter
systemcare health --record --scheduled --json >/tmp/health-alert.json
grep -Fq '"code": "disk.media_errors"' /tmp/health-alert.json
test "$(grep -Fc '"code": "disk.media_errors"' /tmp/health-alert.json)" -eq 2
if grep -Fq private-test-serial /tmp/health-alert.json; then exit 1; fi
test "$(wc -l < /tmp/sent-notifications)" -eq 1
systemcare health --record --scheduled --json >/tmp/health-alert-repeat.json
test "$(wc -l < /tmp/sent-notifications)" -eq 1
systemcare config set health.media_errors 11 | grep -Fq 'health.media_errors = 11'
systemcare health --record --scheduled --json >/tmp/health-alert-rearmed.json
test "$(wc -l < /tmp/sent-notifications)" -eq 2
systemcare reports --notifications off | grep -qx off
units="$XDG_CONFIG_HOME/systemd/user"
mkdir -p "$units"
printf '# Created by SystemCareAssistant\n[Service]\nExecStart=:"/build/systemcare" full --save\n' >"$units/systemcare-daily-0900.service"
printf '# Created by SystemCareAssistant\n[Service]\nExecStart=:"/build/systemcare" health --record --json\n' >"$units/systemcare-health-daily-0915.service"
printf '# Unrelated service\n[Service]\nExecStart=:"/build/systemcare" full --save\n' >"$units/systemcare-daily-0800.service"
systemcare schedule --systemd upgrade | grep -Fq '2.'
grep -Fq 'full --save --scheduled' "$units/systemcare-daily-0900.service"
grep -Fq 'health --record --scheduled --json' "$units/systemcare-health-daily-0915.service"
grep -q 'full --save$' "$units/systemcare-daily-0800.service"
systemcare schedule --systemd upgrade | grep -Fq '0.'
printf 'DASHBOARD_FIXTURES_PASS\n'
