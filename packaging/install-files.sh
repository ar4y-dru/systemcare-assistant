#!/bin/sh
set -eu

root=$1
app_id=io.github.ar4y_dru.SystemCareAssistant
install -Dm755 systemcare "$root/usr/bin/systemcare"
install -Dm644 "$app_id.desktop" "$root/usr/share/applications/$app_id.desktop"
install -Dm644 "$app_id.svg" "$root/usr/share/icons/hicolor/scalable/apps/$app_id.svg"
install -Dm644 LICENSE "$root/usr/share/licenses/systemcare/LICENSE"
install -Dm644 LICENSE "$root/usr/share/doc/systemcare/copyright"
