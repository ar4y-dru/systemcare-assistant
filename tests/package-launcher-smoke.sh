#!/bin/sh
# Run as a regular user inside an isolated X11 session with the package installed.
set -eu
test "$(id -u)" -ne 0

app_id=io.github.ar4y_dru.SystemCareAssistant
entry=/usr/share/applications/$app_id.desktop
icon=/usr/share/icons/hicolor/scalable/apps/$app_id.svg
test -r "$icon"
desktop-file-validate "$entry"
test "$(sha256sum </usr/bin/systemcare)" = "$1  -"

gtk-launch "$app_id"
timeout 20 xdotool search --sync --onlyvisible --name '^SystemCareAssistant$'
printf 'PACKAGE_LAUNCHER_PASS\n'
