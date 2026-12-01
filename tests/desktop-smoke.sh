#!/bin/sh
set -eu

export XDG_RUNTIME_DIR
XDG_RUNTIME_DIR=$(mktemp -d)
export XDG_SESSION_TYPE=x11
export DISPLAY=:99 XAUTHORITY="$XDG_RUNTIME_DIR/Xauthority"
touch "$XAUTHORITY"
xauth add "$DISPLAY" MIT-MAGIC-COOKIE-1 "$(mcookie)"
Xvfb "$DISPLAY" -screen 0 1440x900x24 -dpi "${DPI:-96}" -nolisten tcp -auth "$XAUTHORITY" &
for attempt in $(seq 1 10); do
  if xdpyinfo >/dev/null 2>&1; then break; fi
  sleep 1
done
xdpyinfo >/dev/null
case "$1" in
  gnome-x11)
    export DBUS_SYSTEM_BUS_ADDRESS="$DBUS_SESSION_BUS_ADDRESS"
    export XDG_CURRENT_DESKTOP=GNOME LIBGL_ALWAYS_SOFTWARE=1
    gnome-shell --x11 --replace >/tmp/desktop.log 2>&1 &
    manager=gnome-shell
    shell=gnome-shell
    ;;
  plasma)
    export XDG_CURRENT_DESKTOP=KDE QT_QUICK_BACKEND=software
    kwriteconfig5 --file startkderc --group General --key systemdBoot false
    startplasma-x11 >/tmp/desktop.log 2>&1 &
    manager=kwin_x11
    shell=plasmashell
    ;;
  xfce)
    export XDG_CURRENT_DESKTOP=XFCE
    xfce4-session >/tmp/desktop.log 2>&1 &
    manager=xfwm4
    shell=xfdesktop
    ;;
  *) exit 2 ;;
esac

ready=false
for attempt in $(seq 1 30); do
  if pgrep -x "$manager" >/dev/null && pgrep -x "$shell" >/dev/null &&
    xprop -root _NET_SUPPORTING_WM_CHECK | grep -q 'window id'; then
    ready=true
    break
  fi
  sleep 1
done
if ! "$ready"; then cat /tmp/desktop.log; exit 1; fi

exec sh /tests/desktop-client.sh "$1"
