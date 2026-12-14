#!/bin/sh
set -eu
if [ "$(id -u)" -eq 0 ]; then
  install -d -o tester -g tester -m 700 /run/user/1000
  seatd -g seat >/tmp/seatd.log 2>&1 &
  for attempt in $(seq 1 20); do
    [ -S /run/seatd.sock ] && break
    sleep 1
  done
  test -S /run/seatd.sock
  exec runuser -u tester -- env HOME=/home/tester XDG_RUNTIME_DIR=/run/user/1000 \
    dbus-run-session -- "$0"
fi
trap 'code=$?; echo "SYSTEMCARE_HYPRLAND_EXIT=$code"; systemctl poweroff --no-block || true' EXIT
export XDG_SESSION_TYPE=wayland XDG_CURRENT_DESKTOP=Hyprland
export LIBGL_ALWAYS_SOFTWARE=1 HYPRLAND_NO_CRASHREPORTER=1 HYPRLAND_NO_SD_NOTIFY=1
cat >/tmp/hyprland.lua <<'HYPR'
hl.config({debug = {enable_stdout_logs = true, disable_logs = false}, xwayland = {enabled = true}})
hl.monitor({output = "", mode = "preferred", position = "auto", scale = 1})
hl.on("hyprland.start", function()
  hl.exec_cmd([[sh -c 'printf "%s\n" "$DISPLAY" "$WAYLAND_DISPLAY" "$HYPRLAND_INSTANCE_SIGNATURE" >/tmp/hypr-environment']])
end)
HYPR
start-hyprland -- --config /tmp/hyprland.lua >/tmp/hyprland.log 2>&1 &
for attempt in $(seq 1 30); do
  [ ! -s /tmp/hypr-environment ] || break
  sleep 1
done
if [ ! -s /tmp/hypr-environment ]; then
  tail -180 /tmp/hyprland.log
  for log in "$XDG_RUNTIME_DIR"/hypr/*/hyprland.log; do [ ! -f "$log" ] || tail -80 "$log"; done
  exit 1
fi
DISPLAY=$(sed -n '1p' /tmp/hypr-environment)
WAYLAND_DISPLAY=$(sed -n '2p' /tmp/hypr-environment)
HYPRLAND_INSTANCE_SIGNATURE=$(sed -n '3p' /tmp/hypr-environment)
export DISPLAY WAYLAND_DISPLAY HYPRLAND_INSTANCE_SIGNATURE
for attempt in $(seq 1 30); do
  [ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] || break
  sleep 1
done
wayland-info >/tmp/protocols.log
grep -q wl_compositor /tmp/protocols.log
grep -q zwp_linux_dmabuf_v1 /tmp/protocols.log
timeout 10 xdpyinfo >/dev/null
sh /tests/desktop-client.sh hyprland
echo SYSTEMCARE_HYPRLAND_PASS