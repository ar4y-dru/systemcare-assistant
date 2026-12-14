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

wayland_error=$(env -u WAYLAND_DISPLAY /usr/bin/systemcare gui --wayland 2>&1 || true)
printf '%s\n' "$wayland_error" | grep -Fq 'Сеанс Wayland недоступен.'
if printf '%s\n' "$wayland_error" | grep -Fq 'не содержит нативный Wayland-интерфейс.'; then
    exit 1
fi
gtk-launch "$app_id"
timeout 20 xdotool search --sync --onlyvisible --name '^SystemCareAssistant$'
printf 'PACKAGE_LAUNCHER_PASS\n'
