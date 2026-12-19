#!/bin/sh
set -eu
cp /build/systemcare /tmp/systemcare
chmod 755 /tmp/systemcare
/tmp/systemcare --help | grep -q 'smart --install'
/tmp/systemcare battery
if [ "${XDG_SESSION_TYPE:-x11}" = wayland ]; then
  if message=$(env -u DISPLAY /tmp/systemcare gui 2>&1); then
    echo "GUI unexpectedly started without XWayland"
    exit 1
  fi
  printf '%s\n' "$message" | grep -q XWayland
fi
/tmp/systemcare gui >/tmp/gui.log 2>&1 &
active=false
for _ in $(seq 1 15); do
  window=$(xdotool search --onlyvisible --name '^SystemCareAssistant$' | head -n 1)
  if [ -n "$window" ]; then
    active=true
    break
  fi
  sleep 1
done
if ! "$active"; then cat /tmp/gui.log; exit 1; fi

wish /dev/stdin <<'TCL'
proc assert {condition message} {
    if {!$condition} {error $message}
}
proc eventually {condition description} {
    for {set i 0} {$i < 120} {incr i} {
        if {[uplevel 1 $condition]} {return}
        after 50
    }
    error "Timed out: $description"
}
proc exercise {} {
    wm withdraw .
    set app ""
    foreach name [winfo interps] {
        if {![catch {send $name {wm title .}} title] && $title eq "SystemCareAssistant"} {
            set app $name
            break
        }
    }
    assert [expr {$app ne ""}] "Tk application did not respond"
    set dimensions [open /tmp/systemcare-minimum w]
    puts $dimensions [send $app {wm minsize .}]
    close $dimensions
    set label [send $app {.body.title cget -text}]
    assert [expr {$label eq "Диагностика системы"}] "Incorrect Cyrillic text"
    foreach {button command} {
        battery {battery} check {check} smart {smart} events {events 24} kernel {kernel} terminal {--help}
    } {
        send $app [list .nav.$button invoke]
        for {set i 0} {$i < 100} {incr i} {
            if {![send $app {.nav.check instate disabled}]} break
            after 50
        }
        assert [expr {$i < 100}] "Command timed out: $command"
        set report [send $app {.body.report.text get 1.0 end}]
        assert [expr {[string first "\$ systemcare $command" $report] >= 0}] "Missing output: $command"
    }
    send $app {.body.bar.more invoke; .checks.diagnose invoke}
    eventually {send $app {expr {[winfo viewable .diagnose] && [llength [.diagnose.profile cget -values]] == 4}}} "diagnostic profile dialog"
    assert [expr {[send $app {.diagnose.profile current}] == 0}] "Wrong default diagnostic profile"
    set diagnoseProfiles [send $app {
        set labels [.diagnose.profile cget -values]
        set ids {}
        for {set i 0} {$i < [llength $labels]} {incr i} {
            .diagnose.profile current $i
            lappend ids [lindex $::diagnoseProfiles [expr {$i * 2 + 1}]]
        }
        set ids
    }]
    assert [expr {
        [lindex $diagnoseProfiles 0] eq "Быстрая диагностика" &&
        [lindex $diagnoseProfiles 1] eq "Накопители и файловые системы" &&
        [lindex $diagnoseProfiles 2] eq "Загрузка и ядро" &&
        [lindex $diagnoseProfiles 3] eq "Полная диагностика"
    }] "Wrong diagnostic profile labels: $diagnoseProfiles"
    send $app {.diagnose.profile current 0; .diagnose.start invoke}
    for {set i 0} {$i < 300} {incr i} {
        if {![send $app {.body.bar.more instate disabled}]} break
        after 50
    }
    assert [expr {$i < 300}] "Structured diagnostics timed out"
    set report [send $app {.body.report.text get 1.0 end}]
    set status [send $app {set status}]
    assert [expr {[string first "Итог: есть замечания" $report] >= 0 || [string first "Итог: выполнено" $report] >= 0 || [string first "Итог: выполнено частично" $report] >= 0 || [string first "Итог: ошибка" $report] >= 0}] "Missing structured diagnostic summary"
    assert [expr {[string first "Структурированная диагностика:" $report] >= 0}] "Missing structured diagnostic title"
    assert [expr {[string first "Проверок:" $report] >= 0}] "Missing structured diagnostic counts"
    assert [expr {$status in {"Диагностика завершена." "Диагностика завершена с замечаниями." "Диагностика выполнена частично."}}] "Unexpected structured diagnostic status: $status"
    send $app {.body.bar.more invoke; .checks.diagnose invoke}
    eventually {send $app {expr {[winfo viewable .diagnose]}}} "diagnostic profile dialog"
    send $app {.diagnose.profile current 1; .diagnose.start invoke}
    for {set i 0} {$i < 300} {incr i} {
        if {![send $app {.body.bar.more instate disabled}]} break
        after 50
    }
    assert [expr {$i < 300}] "Storage diagnostic profile timed out"
    set report [send $app {.body.report.text get 1.0 end}]
    assert [expr {[string first "Структурированная диагностика: Накопители и файловые системы" $report] >= 0}] "Selected diagnostic profile was not passed to CLI"
    if {[info exists ::env(DIAGNOSTICS_FIXTURES)]} {
        send $app {.body.bar.more invoke; .checks.filesystem invoke}
        for {set i 0} {$i < 200} {incr i} {
            if {![send $app {.body.bar.more instate disabled}]} break
            after 50
        }
        set files [send $app {.body.report.text get 1.0 end}]
        assert [expr {[string first "Корневая файловая система:" $files] >= 0}] "Missing filesystem report"
        send $app {.body.bar.more invoke; .checks.full invoke}
        for {set i 0} {$i < 400} {incr i} {
            if {![send $app {.body.bar.more instate disabled}]} break
            after 50
        }
        set saved [send $app {.body.report.text get 1.0 end}]
        assert [expr {[string first "Отчёт сохранён:" $saved] >= 0}] "Full report was not saved"
        send $app {.body.bar.more invoke; .checks.reports invoke}
        assert [expr {[send $app {.archive.panel.options current}] >= 0}] "Report archive is empty"
        send $app {.archive.panel.show invoke}
        for {set i 0} {$i < 200} {incr i} {
            if {![send $app {.body.bar.more instate disabled}]} break
            after 50
        }
        set history [send $app {.body.report.text get 1.0 end}]
        assert [expr {[string first "Код завершения:" $history] >= 0}] "Saved report was not opened"
        send $app {appendReport "private-test-journal-entry"; .body.bar.more invoke; .checks.support invoke}
        assert [expr {[send $app {set supportErrors}] == 0}] "Sensitive logs are selected by default"
        send $app {.support.preview invoke}
        for {set i 0} {$i < 200} {incr i} {
            if {[send $app {.supportPreview.save instate !disabled}]} break
            after 50
        }
        assert [expr {[send $app {.supportPreview.save instate !disabled}]}] "Support preview did not finish"
        set bundle [send $app {.supportPreview.report.value get 1.0 end-1c}]
        assert [expr {[string first {"kind": "systemcare.support_bundle"} $bundle] >= 0}] "Structured support bundle was not opened"
        assert [expr {[string first {"latest_diagnostic_report"} $bundle] >= 0}] "Latest structured diagnostic report is missing"
        assert [expr {[string first {"boot_errors"} $bundle] < 0}] "Unexpected boot logs in support preview"
        assert [expr {[string first "private-test-journal-entry" $bundle] < 0}] "Support preview contains unrelated journal data"
        send $app {
            file delete -force /tmp/systemcare-support-export.json
            rename tk_getSaveFile originalGetSaveFile
            proc tk_getSaveFile {args} {return /tmp/systemcare-support-export.json}
            .supportPreview.save invoke
            rename tk_getSaveFile {}
            rename originalGetSaveFile tk_getSaveFile
            destroy .supportPreview
        }
        set exported [open /tmp/systemcare-support-export.json r]
        fconfigure $exported -encoding utf-8
        set content [read $exported]
        close $exported
        assert [expr {[string first {"kind": "systemcare.support_bundle"} $content] >= 0}] "Exported support bundle is not structured JSON"
        assert [expr {[string first {"boot_errors"} $content] < 0}] "Exported bundle includes unselected boot logs"
        assert [expr {[string first "private-test-journal-entry" $content] < 0}] "Exported bundle leaks journal data"
        file stat /tmp/systemcare-support-export.json metadata
        assert [expr {($metadata(mode) & 077) == 0}] "Support bundle is accessible to other users"
    }
    if {[info exists ::env(SCHEDULE_FIXTURES)]} {
        send $app {.body.bar.more invoke; .checks.schedule invoke}
        send $app {
            .schedule.form.backend current 2
            event generate .schedule.form.backend <<ComboboxSelected>>
            .schedule.form.time delete 0 end
            .schedule.form.time insert 0 "11:23"
            .schedule.actions.add invoke
        }
        set jobs [send $app {.schedule.jobs get 0 end}]
        set status [send $app {set scheduleMessage}]
        assert [expr {[string first "daily-1123" $jobs] >= 0}] "GUI could not add schedule: $status"
        send $app {.schedule.jobs selection set 0; .schedule.actions.remove invoke}
        assert [expr {[send $app {.schedule.jobs size}] == 0}] "GUI could not remove schedule"
        send $app {destroy .schedule}
        send $app {.body.bar.more invoke; .checks.scrub invoke; .scrub.start invoke}
        for {set i 0} {$i < 200} {incr i} {
            if {![send $app {.body.bar.more instate disabled}]} break
            after 50
        }
        set report [send $app {.body.report.text get 1.0 end}]
        assert [expr {[string first {filesystem --mount / --scrub} $report] >= 0}] "GUI scrub action did not launch"
    }
    if {[info exists ::env(JOURNAL_FIXTURES)]} {
        send $app {
            renderJournalEntry {battery} "marker: unique journal entry\nСостояние в норме.\n" 0 0 check
            renderJournalEntry {kernel} "Warning: isolated note\n" 0 0 check
            .body.tools.query insert 0 "unique journal"
            .body.tools.find invoke
        }
        assert [expr {[llength [send $app {.body.report.text tag ranges hit}]] >= 1}] "Search failed"
        send $app {.body.tools.filter invoke}
        assert [expr {[send $app {
            set normal [dict get [lindex $::journalEntries end-1] id]
            set remark [dict get [lindex $::journalEntries end] id]
            expr {[.body.report.text tag cget hidden$normal -elide] == 1 &&
                  [.body.report.text tag cget hidden$remark -elide] == 0}
        }}]] "Filter did not hide normal entries"
        send $app {saveJournal /tmp/systemcare-gui-export.txt; setReportFilter all}
        set exported [open /tmp/systemcare-gui-export.txt r]
        set value [read $exported]
        close $exported
        assert [expr {[string first {unique journal entry} $value] >= 0}] "Export failed"
        send $app {launch {full --save}}
        for {set i 0} {$i < 200} {incr i} {
            set fileId [send $app {set activePartial}]
            if {$fileId ne ""} break
            after 10
        }
        assert [expr {$fileId ne ""}] "Partial report ID missing"
        send $app {.body.footer.stop invoke}
        for {set i 0} {$i < 200} {incr i} {
            if {![send $app {.body.footer.stop instate !disabled}]} {
                set status [send $app {set status}]
                if {$status eq "Проверка отменена"} {break}
            }
            after 20
        }
        assert [expr {$i < 200}] "Cancellation did not finish"
        set value [send $app {.body.report.text get 1.0 end}]
        assert [expr {[string first "Частичный отчёт сохранён." $value] >= 0}] "Partial report was not finalized"
        send $app {.body.bar.more invoke; .checks.reports invoke}
        set statuses [send $app {.archive.panel.options cget -values}]
        assert [expr {[string first "Отменена" $statuses] >= 0}] "History missed cancellation status"
        send $app {destroy .archive}
    }
    send $app {.nav.cleanup invoke}
    for {set i 0} {$i < 100} {incr i} {
        if {[send $app {set cleanupStatus}] ne "Читаю список пакетного менеджера…"} break
        after 50
    }
    assert [expr {$i < 100}] "Cleanup preview timed out"
    assert [send $app {.cleanup.actions.copy instate disabled}] "Nothing was selected yet"
    if {[info exists ::env(CLEANUP_FIXTURES)]} {
        set rows [send $app {.cleanup.list.items get 0 end}]
        assert [expr {[llength $rows] == 2}] "Wrong candidate count: $rows"
        assert [expr {[string first "systemcare-test-keep" $rows] < 0}] "Manual package was offered"
        send $app {
            .cleanup.list.items selection set 1
            event generate .cleanup.list.items <<ListboxSelect>>
            .cleanup.actions.preview invoke
        }
        for {set attempt 0} {$attempt < 60} {incr attempt} {
            if {[send $app {.cleanup.actions.copy instate !disabled}]} break
            after 100
        }
        assert [send $app {.cleanup.actions.copy instate !disabled}] "Cleanup preview failed"
        set kib [string trim [exec dpkg-query -W {-f=${Installed-Size}} systemcare-test-leaf]]
        set expected [expr {$kib eq "" ? "Общий объём неизвестен" : "$kib"}]
        if {$kib ne ""} {set expected "[expr {$kib * 1024}] байт"}
        assert [expr {[string first $expected [send $app {set cleanupStatus}]] >= 0}] "Cleanup size was not shown"
        if {[info exists ::env(CLEANUP_SCREENSHOT)]} {
            set cleanupWindow [send $app {winfo id .cleanup}]
            exec import -window $cleanupWindow /out/cleanup-gnome.png
        }
        send $app {.cleanup.actions.copy invoke}
        set cleanup [clipboard get]
        assert [expr {[string first "systemcare-test-leaf" $cleanup] >= 0}] "Wrong cleanup command: $cleanup"
        assert [expr {[string first "systemcare-test-base" $cleanup] < 0}] "Unselected package in command"
    }
    send $app {destroy .cleanup}
    send $app {.body.bar.copy invoke}
    set copied [clipboard get]
    assert [expr {[string first "Загруженное ядро:" $report] >= 0}] "Missing running kernel version: $report"
    assert [expr {[string first {smart --install} $copied] >= 0}] "Clipboard missing CLI help"
    send $app {
        .body.report.text configure -state normal
        .body.report.text delete 1.0 end
        .body.report.text configure -state disabled
        .nav.check invoke
    }
    for {set i 0} {$i < 100} {incr i} {
        if {![send $app {.nav.check instate disabled}]} break
        after 50
    }
    set report [send $app {.body.report.text get 1.0 end}]
    assert [expr {[string first "Система:" $report] >= 0}] "Missing diagnostic result"
    set status [send $app {set status}]
    assert [expr {[string first "Готово" $status] >= 0 || [string first "замечаниями" $status] >= 0}] "Unexpected completion status: $status"
}
if {[catch {exercise} message]} {puts stderr $message; exit 1}
puts "GUI commands, Cyrillic and clipboard: PASS"
exit 0
TCL
sleep 1
import -window "$window" "/out/$1${SCREEN_SUFFIX:-}.png"
if [ "${XDG_SESSION_TYPE:-x11}" = x11 ]; then
read -r min_width min_height </tmp/systemcare-minimum
xdotool windowsize --sync "$window" "$min_width" "$min_height"
[ "$(xdotool getwindowgeometry --shell "$window" | sed -n 's/^WIDTH=//p')" -eq "$min_width" ]
[ "$(xdotool getwindowgeometry --shell "$window" | sed -n 's/^HEIGHT=//p')" -eq "$min_height" ]
sleep 1
import -window "$window" "/out/$1${SCREEN_SUFFIX:-}-compact.png"
fi
test ! -s /tmp/gui.log || { cat /tmp/gui.log; exit 1; }
if [ "$1" = sway ]; then
  wish /dev/stdin <<'TCL' &
wm title . "SystemCare tiling test"
label .label -text "Second tiled window"
pack .label
TCL
  timeout 10 xdotool search --sync --onlyvisible --name '^SystemCare tiling test$' >/dev/null
  swaymsg -t get_tree | python3 -c '
import json
import sys

def tiled(node):
    yield node
    for child in node.get("nodes", []):
        yield from tiled(child)

windows = {node.get("name"): node for node in tiled(json.load(sys.stdin))}
app = windows["SystemCareAssistant"]
other = windows["SystemCare tiling test"]
assert app["shell"] == "xwayland"
assert 0 < app["rect"]["width"] < 1400
assert other["rect"]["width"] > 0
print("Sway: both windows are tiled")
'
  sleep 1
  import -window "$window" "/out/sway-tiled.png"
fi
echo "$1: window and CLI: PASS"
