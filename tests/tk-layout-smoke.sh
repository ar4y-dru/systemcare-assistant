#!/bin/sh
# Run on an isolated X11/XWayland test display with Xauthority (Tk send).
set -eu
binary=$(realpath "$1")
output=$(realpath "$2")
mode=${3:-resize}
case "$mode" in resize|tiled) ;; *) echo "Expected resize or tiled" >&2; exit 2 ;; esac
test -x "$binary"
test -d "$output"
utf8=${SYSTEMCARE_UTF8_LOCALE:-C.utf8}
test "$(LC_ALL="$utf8" locale charmap)" = UTF-8
driver=$(dirname "$(realpath "$0")")/tk-layout-smoke.tcl
run=$(mktemp -d "$output/tk-layout.XXXXXX")

app=
trap 'if [ -n "$app" ]; then kill "$app" 2>/dev/null || :; wait "$app" 2>/dev/null || :; fi' EXIT
trap 'exit 1' INT TERM HUP
for locale in C "$utf8"; do
    directory=$run/$locale
    mkdir -p "$directory/state" "$directory/config"
    LC_ALL="$locale" LANG="$locale" SYSTEMCARE_TK_TEST_SESSION="$directory" \
        XDG_STATE_HOME="$directory/state" XDG_CONFIG_HOME="$directory/config" \
        timeout --kill-after=3 55 "$binary" gui >"$directory/gui.log" 2>&1 &
    app=$!
    if ! timeout 45 wish -encoding utf-8 "$driver" "$directory" "$locale" "$mode"; then
        cat "$directory/gui.log" >&2
        exit 1
    fi
    wait "$app"
    app=
    test ! -s "$directory/gui.log" || { cat "$directory/gui.log" >&2; exit 1; }
done
printf 'TK_LAYOUT_SMOKE_PASS artifacts=%s\n' "$run"
