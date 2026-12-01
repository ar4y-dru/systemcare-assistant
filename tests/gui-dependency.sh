#!/bin/sh
set -eu
if [ "${GUI_POLKIT_FIXTURE:-0}" != 1 ]; then
  test "$(id -u)" = 0
  if [ "${GUI_FAIL_FIXTURE:-0}" = 0 ]; then apt-get update -qq; fi
else
  test "$(id -u)" != 0
fi
export DISPLAY=:99
export XAUTHORITY=/tmp/test-Xauthority
export XDG_STATE_HOME=/tmp/state
mkdir -p /tmp/.X11-unix
if [ "$(id -u)" = 0 ]; then chmod 1777 /tmp/.X11-unix; fi
touch "$XAUTHORITY"
xauth add "$DISPLAY" MIT-MAGIC-COOKIE-1 "$(mcookie)"
Xvfb "$DISPLAY" -screen 0 1280x800x24 -nolisten tcp -auth "$XAUTHORITY" &
cp /build/systemcare /tmp/systemcare
chmod 755 /tmp/systemcare
for attempt in $(seq 1 20); do
  if xdpyinfo >/dev/null 2>&1; then break; fi
  sleep 1
done
/tmp/systemcare gui >/tmp/gui.log 2>&1 &
timeout 15 xdotool search --sync --onlyvisible --name '^SystemCareAssistant$' >/dev/null
wish /dev/stdin <<'TCL'
proc waitFor {app source count} {
    for {set i 0} {$i < $count} {incr i} {
        if {[send $app $source]} {return}
        after 25
    }
    error "Wait failed: $source [send $app {set status}]"
}
proc verify {} {
    wm withdraw .
    set app ""
    foreach name [winfo interps] {
        if {![catch {send $name {wm title .}} title] && $title eq "SystemCareAssistant"} {set app $name; break}
    }
    if {$app eq ""} {error "Tk process unavailable"}
    send $app {
        set testAnswer no
        rename tk_messageBox normal_messageBox
        proc tk_messageBox {args} {
            if {[string first "memtester" $args] < 0} {error "Wrong install prompt"}
            return $::testAnswer
        }
        launch {memory}
    }
    waitFor $app {expr {$status eq "Установка отменена"}} 240
    if {[send $app {locateTool memtester}] ne ""} {error "Dependency installed after denial"}
    send $app {set testAnswer yes; launch {memory}}
    if {[info exists ::env(GUI_FAIL_FIXTURE)]} {
        waitFor $app {expr {$activeJob eq "" && [string first "Установка не завершилась" $status] == 0}} 480
        if {[send $app {locateTool memtester}] ne ""} {error "Package unexpectedly installed"}
        puts "GUI_REPOSITORY_ERROR_PASS"
        return
    }
    waitFor $app {expr {$activeJob eq "" && [locateTool memtester] ne ""}} 2400
    set result [send $app {.body.report.text get 1.0 end}]
    if {[string first "Проверка выделяемой памяти:" $result] < 0 || [string first "Done." $result] < 0} {
        error "Original operation did not resume: $result"
    }
    send $app {launch {memory}}
    waitFor $app {expr {$activeJob ne "" && ![catch {exec /usr/bin/pgrep -x memtester}]}} 600
    set pid [send $app {exec /usr/bin/pgrep -x memtester}]
    send $app {.body.footer.stop invoke}
    waitFor $app {expr {$activeJob eq "" && $status eq "Проверка отменена"}} 600
    foreach id [split $pid] {
        if {[file exists /proc/$id/status]} {
            set file [open /proc/$id/status]
            set procinfo [read $file]
            close $file
            if {![regexp {State:\s+Z} $procinfo]} {error "memtester still running"}
        }
    }
}
if {[catch {verify} message]} {puts stderr $message; exit 1}
puts "GUI_INSTALL_AND_CANCEL_PASS"
exit 0
TCL
test ! -s /tmp/gui.log || cat /tmp/gui.log
