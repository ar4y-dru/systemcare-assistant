#!/bin/sh
set -eu
export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_SESSION_TYPE=wayland LIBGL_ALWAYS_SOFTWARE=1
case "$1" in
  gnome-wayland)
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
    export XDG_CURRENT_DESKTOP=GNOME
    gnome-shell --wayland --headless --virtual-monitor 1440x900 --wayland-display systemcare-wayland >/tmp/compositor.log 2>&1 &
    export WAYLAND_DISPLAY=systemcare-wayland
    ;;
  sway|hyprland)
    export WLR_BACKENDS=headless WLR_RENDERER=pixman WLR_LIBINPUT_NO_DEVICES=1
    cat >/tmp/sway.conf <<'SWAY'
xwayland enable
output HEADLESS-1 mode 1440x900
exec sh -c 'printf "%s\n" "$DISPLAY" "$WAYLAND_DISPLAY" "$SWAYSOCK" >/tmp/sway-environment'
SWAY
    if [ "${NATIVE_SCALE:-1}" = 2 ]; then printf 'output HEADLESS-1 scale 2\n' >>/tmp/sway.conf; fi
    sway -c /tmp/sway.conf >/tmp/sway.log 2>&1 &
    for attempt in $(seq 1 15); do
      [ ! -s /tmp/sway-environment ] || break
      sleep 1
    done
    if [ ! -s /tmp/sway-environment ]; then cat /tmp/sway.log; exit 1; fi
    DISPLAY=$(sed -n '1p' /tmp/sway-environment)
    WAYLAND_DISPLAY=$(sed -n '2p' /tmp/sway-environment)
    SWAYSOCK=$(sed -n '3p' /tmp/sway-environment)
    export DISPLAY WAYLAND_DISPLAY SWAYSOCK
    if [ "$1" = hyprland ]; then
      cat >/tmp/hyprland.lua <<'HYPR'
hl.config({debug = {enable_stdout_logs = true, disable_logs = false}, xwayland = {enabled = true}})
hl.monitor({output = "", mode = "preferred", position = "auto", scale = 1})
hl.on("hyprland.start", function()
  hl.exec_cmd([[sh -c 'printf "%s\n" "$DISPLAY" "$WAYLAND_DISPLAY" "$HYPRLAND_INSTANCE_SIGNATURE" >/tmp/hypr-environment']])
end)
HYPR
      env -u DISPLAY Hyprland --config /tmp/hyprland.lua >/tmp/compositor.log 2>&1 &

      compositor_pid=$!
      for attempt in $(seq 1 15); do
        kill -0 "$compositor_pid" 2>/dev/null || break
        [ ! -s /tmp/hypr-environment ] || break
        sleep 1
      done
      if [ ! -s /tmp/hypr-environment ]; then tail -80 /tmp/compositor.log; for log in "$XDG_RUNTIME_DIR"/hypr/*/hyprland.log; do [ ! -f "$log" ] || tail -40 "$log"; done; exit 1; fi
      DISPLAY=$(sed -n '1p' /tmp/hypr-environment)
      WAYLAND_DISPLAY=$(sed -n '2p' /tmp/hypr-environment)
      HYPRLAND_INSTANCE_SIGNATURE=$(sed -n '3p' /tmp/hypr-environment)
      export HYPRLAND_INSTANCE_SIGNATURE
    fi
    ;;
  *) exit 2 ;;
esac

for attempt in $(seq 1 15); do
  [ ! -S "$XDG_RUNTIME_DIR/$WAYLAND_DISPLAY" ] || break
  sleep 1
done
if ! wayland-info >/tmp/protocols.log; then cat /tmp/compositor.log; exit 1; fi
grep -q wl_compositor /tmp/protocols.log
if [ "${NATIVE_WAYLAND:-0}" = 1 ]; then
  env -u DISPLAY -u XAUTHORITY GTK_A11Y=none SYSTEMCARE_WAYLAND_TEST=1 \
    timeout 20 /build/systemcare gui --wayland >/tmp/native-wayland.log 2>&1 || {
      cat /tmp/native-wayland.log
      exit 1
    }
  cat /tmp/native-wayland.log
  grep -q "WAYLAND_PASS scale=${NATIVE_SCALE:-1} " /tmp/native-wayland.log
  exit 0
fi

if [ "$1" = gnome-wayland ]; then
  DISPLAY=$(sed -n 's/.*Using public X11 display \(:[0-9]*\).*/\1/p' /tmp/compositor.log | head -n 1)
  for authority in "$XDG_RUNTIME_DIR"/.mutter-Xwaylandauth.*; do
    [ ! -f "$authority" ] || export XAUTHORITY="$authority"
  done
  export DISPLAY
fi
if ! timeout 5 xdpyinfo >/dev/null; then
  cat /tmp/compositor.log 2>/dev/null || cat /tmp/sway.log
  exit 1
fi
printf '%s Wayland socket %s, XWayland display %s\n' "$1" "$WAYLAND_DISPLAY" "$DISPLAY"
exec sh /tests/desktop-client.sh "$1"
