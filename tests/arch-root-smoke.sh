#!/bin/bash
# Authorized setup and non-destructive privileged tests on the disposable Arch VM.
set -euo pipefail
test "$(id -u)" = 0
directory=$(realpath "${1:?test directory required}")
test -x "$directory/systemcare"
umask 077
mkdir -p "$directory/root"
output="$directory/root"
export XDG_STATE_HOME="$output/state" XDG_CONFIG_HOME="$output/config"
run_checks() {
    pacman -Q >"$output/packages-before.txt" || return
    pacman -Syu --needed --noconfirm tk gtk4 memtester libnotify cronie btrfs-progs || return
    pacman -Q >"$output/packages-after.txt" || return
    : >"$output/results.tsv"
    for check in memory smart full scrub; do
        case "$check" in
            memory) arguments=(memory) ;;
            smart) arguments=(smart) ;;
            full) arguments=(full --save) ;;
            scrub) arguments=(filesystem --mount / --scrub) ;;
        esac
        check_code=0
        timeout 240 "$directory/systemcare" "${arguments[@]}" >"$output/$check.txt" 2>&1 || check_code=$?
        printf '%s\t%s\n' "$check" "$check_code" | tee -a "$output/results.tsv"
        case "$check_code" in 0|1|3) ;; *) cat "$output/$check.txt"; return 1 ;; esac
    done
    printf 'ARCH_ROOT_SMOKE_DONE\n'
}
code=0
run_checks > >(tee "$output/setup.log") 2>&1 || code=$?
printf '%s\n' "$code" >"$output/exit-code.txt"
chown -R ar4y:ar4y "$output"
exit "$code"
