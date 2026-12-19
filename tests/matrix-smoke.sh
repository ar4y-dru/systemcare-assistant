#!/bin/sh
set -eu
export XDG_STATE_HOME XDG_CONFIG_HOME
XDG_STATE_HOME=$(mktemp -d)
XDG_CONFIG_HOME=$(mktemp -d)
/systemcare --help >/tmp/systemcare-help
grep -q 'cleanup --preview' /tmp/systemcare-help
/systemcare reports --history --json >/tmp/systemcare-history.json
grep -Fq '"reports": []' /tmp/systemcare-history.json
/systemcare reports --notifications on >/tmp/notify-mode
grep -xq on /tmp/notify-mode
/systemcare reports --notifications off >/tmp/notify-mode
grep -xq off /tmp/notify-mode
/systemcare config show --json >/tmp/systemcare-config.json
grep -Fq '"retention_days": 90' /tmp/systemcare-config.json
grep -Fq '"max_reports": 200' /tmp/systemcare-config.json
grep -Fq '"media_errors": 1' /tmp/systemcare-config.json
/systemcare config set reports.retention_days 30 >/tmp/systemcare-config-set.txt
grep -Fq 'reports.retention_days = 30' /tmp/systemcare-config-set.txt
/systemcare config set health.disk_temperature_c 65 >/tmp/systemcare-health-config-set.txt
grep -Fq 'health.disk_temperature_c = 65' /tmp/systemcare-health-config-set.txt
if /systemcare config set reports.retention_days invalid >/dev/null 2>&1; then exit 1; fi
/systemcare reports --prune --dry-run --json >/tmp/systemcare-prune.json
grep -Fq '"dry_run": true' /tmp/systemcare-prune.json
diagnose_code=0
/systemcare diagnose quick --json >/tmp/systemcare-diagnose.json || diagnose_code=$?
case "$diagnose_code" in 0|1|3) ;; *) cat /tmp/systemcare-diagnose.json; exit 1 ;; esac
grep -Fq '"schema_version": 1' /tmp/systemcare-diagnose.json
grep -Fq '"kind": "systemcare.diagnostic_report"' /tmp/systemcare-diagnose.json
grep -Fq '"profile": "quick"' /tmp/systemcare-diagnose.json
grep -Fq '"checks": [' /tmp/systemcare-diagnose.json
/systemcare health --json >/tmp/health.json
grep -q '"devices":' /tmp/health.json
/systemcare trends --json >/tmp/trends.json
grep -Fq '"schema_version": 1' /tmp/trends.json
grep -Fq '"devices": []' /tmp/trends.json
if /systemcare trends --limit 0 >/dev/null 2>&1; then exit 1; fi
/systemcare boot --json >/tmp/boot.json
grep -q '"failed_services":' /tmp/boot.json
/systemcare support --json >/tmp/support.json
grep -q '"last_diagnostics":' /tmp/support.json
if grep -q '"boot_errors":' /tmp/support.json; then exit 1; fi
/systemcare support --json --boot-errors >/tmp/support-errors.json
grep -q '"boot_errors":' /tmp/support-errors.json
/systemcare support export --output /tmp/systemcare-support-export.json --failed-services --boot-errors >/tmp/support-export.txt
grep -Fq '"kind": "systemcare.support_bundle"' /tmp/systemcare-support-export.json
grep -Fq '"last_diagnostics":' /tmp/systemcare-support-export.json
grep -Fq '"replacements":' /tmp/systemcare-support-export.json
if /systemcare support export --output /tmp/systemcare-support-export.json >/dev/null 2>&1; then exit 1; fi
/systemcare support export --output /tmp/systemcare-support-export.json --force >/tmp/support-export-force.txt
/systemcare support export --output - >/tmp/systemcare-support-stdout.json
grep -Fq '"kind": "systemcare.support_bundle"' /tmp/systemcare-support-stdout.json
if /systemcare cleanup --preview --json --invalid >/dev/null 2>&1; then exit 1; fi
printf 'CLI_MATRIX_PASS\n'
