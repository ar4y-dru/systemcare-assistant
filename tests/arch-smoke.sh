#!/bin/sh
# Read-only system checks; application state and logs stay in the supplied directory.
set -eu
binary=$(realpath "$1")
output=$(realpath "$2")
test -x "$binary"
test -d "$output"
test "$(id -u)" -ne 0
export XDG_STATE_HOME="$output/state"
export XDG_CONFIG_HOME="$output/config"
mkdir -p "$XDG_STATE_HOME" "$XDG_CONFIG_HOME"
pacman -Q >"$output/packages-before.txt"
: >"$output/results.tsv"

check() {
    label=$1
    allowed=$2
    shift 2
    code=0
    timeout 180 "$binary" "$@" >"$output/$label.txt" 2>"$output/$label.stderr" || code=$?
    printf '%s\t%s\n' "$label" "$code" >>"$output/results.tsv"
    case ",$allowed," in
        *",$code,"*) ;;
        *) cat "$output/$label.stderr" >&2; exit 1 ;;
    esac
}

check help 0 --help
check battery 0 battery
check quick 0,3 check
check health 0 health --json
check diagnose 0,1,3 diagnose quick --json
check diagnose-output 0,1,3 diagnose quick --json --include-output
check diagnose-human 0,1,3 diagnose quick
check boot 0 boot --json
check support 0 support --json
check support-errors 0 support --json --failed-services --boot-errors
check support-export 0 support export --output "$output/support-bundle.json" --all
check support-export-exists 1 support export --output "$output/support-bundle.json" --all
check support-export-force 0 support export --output "$output/support-bundle.json" --all --force
check support-export-stdout 0 support export --output - --all
check filesystem 0,1,3 filesystem
check integrity 0,1,3 integrity bash
check kernel 0,1 kernel
check candidates 0 cleanup --candidates
check full 0,1,3 full --save
check support-export-report 0 support export --output "$output/support-report-bundle.json"
check config 0 config show --json
check config-set 0 config set reports.max_reports 25
check prune 0 reports --prune --dry-run --json
check history 0 reports --history --json
check ids 0 reports --ids
report_id=$(head -n 1 "$output/ids.txt")
test -n "$report_id"
check saved-report 0 reports "$report_id"
check notifications 0 reports --notifications status
check dependency-memory 0 dependency-plan memtester
check dependency-smart 0 dependency-plan smartctl
check schedule-list 0 schedule --systemd list
check invalid-option 2 --invalid
check invalid-cleanup 1 cleanup --preview --json --invalid

python3 - "$output" <<'PY'
import json
import pathlib
import sys

out = pathlib.Path(sys.argv[1])
load = lambda name: json.loads((out / (name + ".txt")).read_text())
config = load("config")
assert config["schema_version"] == 1
assert config["reports"]["retention_days"] == 90
assert config["reports"]["max_reports"] == 200
assert load("prune")["dry_run"] is True
assert "devices" in load("health")
assert "failed_services" in load("boot")
diagnose = load("diagnose")
assert diagnose["schema_version"] == 1
assert diagnose["kind"] == "systemcare.diagnostic_report"
assert diagnose["profile"] == "quick"
assert [check["id"] for check in diagnose["checks"]] == ["battery", "events"]
assert all("evidence" not in check for check in diagnose["checks"])
diagnose_output = load("diagnose-output")
assert all("stdout" in check["evidence"] for check in diagnose_output["checks"])
assert "Итог диагностики:" in (out / "diagnose-human.txt").read_text()
support = load("support")
assert "last_diagnostics" in support
assert "boot_errors" not in support
assert "boot_errors" in load("support-errors")
support_export = json.loads((out / "support-bundle.json").read_text())
assert support_export["schema_version"] == 1
assert support_export["kind"] == "systemcare.support_bundle"
assert {"last_diagnostics", "failed_services", "boot_errors"} <= set(support_export["sections"])
assert support_export["redaction"]["version"] == 1
assert isinstance(support_export["redaction"]["replacements"], int)
support_report = json.loads((out / "support-report-bundle.json").read_text())
assert "latest_diagnostic_report" in support_report["sections"]
support_export_stdout = load("support-export-stdout")
assert support_export_stdout["kind"] == "systemcare.support_bundle"
history = load("history")["reports"]
assert len(history) == 1, history
saved = history[0]["diagnostic_report"]
assert saved["schema_version"] == 1
assert saved["kind"] == "systemcare.diagnostic_report"
assert saved["profile"] == "full"
assert [check["id"] for check in saved["checks"]] == [
    "integrity", "filesystem", "memory", "battery", "events", "kernel", "smart"
]
assert "@systemcare:" not in (out / "saved-report.txt").read_text()
assert "=== Итоги ===" in (out / "saved-report.txt").read_text()
PY

pacman -Q >"$output/packages-after.txt"
python3 - "$output/packages-before.txt" "$output/packages-after.txt" <<'PY'
import pathlib
import sys
assert pathlib.Path(sys.argv[1]).read_bytes() == pathlib.Path(sys.argv[2]).read_bytes()
PY
cat "$output/results.tsv"
printf 'ARCH_CLI_SMOKE_PASS\n'
