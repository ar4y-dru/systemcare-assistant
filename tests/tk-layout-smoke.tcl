wm withdraw .
tk appname SystemCareTkLayoutTest
fconfigure stdout -encoding utf-8 -buffering line
fconfigure stderr -encoding utf-8

proc require {condition message} {
    if {!$condition} {error $message}
}

proc eventually {condition description} {
    for {set i 0} {$i < 120} {incr i} {
        if {[uplevel 1 $condition]} {return}
        after 50
    }
    error "Timed out: $description"
}

proc findApp {directory} {
    foreach name [winfo interps] {
        if {![catch {send $name {list [wm title .] $::env(SYSTEMCARE_TK_TEST_SESSION)}} session] &&
            $session eq [list SystemCareAssistant $directory]} {return $name}
    }
    return ""
}

proc resize {app width height layout} {
    send $app [list wm geometry . ${width}x${height}]
    eventually {expr {[send $app {list [winfo width .] [winfo height .] $::windowLayout}] eq
        [list $width $height $layout]}} "resize to ${width}x${height} ($layout)"
}

proc visible {app widgets} {
    send $app [list apply {{widgets} {
        update idletasks
        foreach widget $widgets {
            set width [winfo width $widget]
            set height [winfo height $widget]
            set parent [winfo parent $widget]
            set class [winfo class $widget]
            if {![winfo viewable $widget] || $width <= 1 || $height <= 1 ||
                [winfo x $widget] < 0 || [winfo y $widget] < 0 ||
                [winfo x $widget] + $width > [winfo width $parent] ||
                [winfo y $widget] + $height > [winfo height $parent] ||
                ($height < [winfo reqheight $widget] && $class ni {Text TEntry}) ||
                ($class in {TButton TMenubutton TCheckbutton} && $width < [winfo reqwidth $widget])} {
                error "Clipped $widget at [wm geometry .]: [winfo geometry $widget], request=[winfo reqwidth $widget]x[winfo reqheight $widget], parent=[winfo width $parent]x[winfo height $parent]"
            }
        }
    }} $widgets]
}

proc compact {app} {
    require [send $app {expr {$::windowLayout eq "compact" && ![winfo ismapped .nav]}}] "Sidebar still mapped"
    visible $app {.body.bar.actions .body.bar.export .body.report.text .body.report.scroll .body.footer.status}
    require [send $app {expr {[winfo width .body.report.text] >= 150 && [winfo height .body.report.text] >= 90}}] "No usable journal viewport"
}

proc capture {app directory name} {
    if {[info exists ::env(SYSTEMCARE_TK_CAPTURE)]} {
        # Geometry can settle before the application handles X11 expose events.
        after 250
        exec {*}$::env(SYSTEMCARE_TK_CAPTURE) -window [send $app {winfo id .}] [file join $directory $name]
    }
}

proc export {app directory} {
    set path [file join $directory journal.log]
    set dialog .__tk_filedialog
    foreach action {cancel save} {
        # Let the previous modal callback unwind before reopening the chooser.
        send $app {after 0 {.body.bar.export invoke}}
        after 150
        eventually {send $app {expr {[winfo exists .__tk_filedialog] && [winfo viewable .__tk_filedialog]}}} "export dialog"
        set button $dialog.contents.f2.[expr {$action eq "save" ? "ok" : "cancel"}]
        visible $app [list $button]
        if {$action eq "save"} {
            set entry $dialog.contents.f2.ent
            send $app [list $entry delete 0 end]
            send $app [list $entry insert 0 $path]
        }
        send $app [list $button invoke]
        eventually {send $app {expr {![winfo exists .__tk_filedialog] || ![winfo ismapped .__tk_filedialog]}}} "closing export dialog"
        if {$action eq "cancel"} {require [expr {![file exists $path]}] "Cancel wrote a file"}
    }
    set file [open $path rb]
    set bytes [read $file]
    close $file
    set journal [send $app {.body.report.text get 1.0 end-1c}]
    require [expr {$bytes ne "" && $bytes eq [encoding convertto utf-8 $journal]}] "Export differs from journal"
}

proc exercise {directory locale mode} {
    eventually {expr {[set app [findApp $directory]] ne ""}} "application on authenticated display"
    eventually {send $app {winfo viewable .}} "main window"
    require [expr {[send $app {set ::env(LC_ALL)}] eq $locale}] "Launcher changed LC_ALL"
    require [expr {[send $app {.body.title cget -text}] eq "Диагностика системы"}] "Cyrillic title"
    require [expr {[send $app {.body.bar.actions cget -text}] eq "Проверки"}] "Cyrillic menu label"
    require [expr {[send $app {.body.bar.export cget -text}] eq "Экспорт…"}] "Cyrillic export label"
    require [send $app {expr {[winfo manager .body.progress] eq ""}}] "Progress bar managed while idle"

    if {$mode eq "resize"} {
        resize $app 227 303 compact
    } else {
        eventually {send $app {expr {[winfo width .] <= 280 && [winfo height .] >= 250}}} "tile next to a second window"
    }
    send $app {openChecks; update idletasks}
    eventually {send $app {expr {[winfo viewable .checks] && [winfo height .checks.list] > 200}}} "advanced checks dialog"
    require [send $app {
        expr {[winfo width .checks.row_full] > 100 &&
              [winfo width .checks.full] == [winfo width .checks.row_full] &&
              [.checks.full cget -style] eq "CheckListPrimary.TButton" &&
              [.checks.diagnose cget -style] eq "CheckList.TButton"}
    }] "Advanced checks rows are detached from their flat list"
    send $app {.checks.diagnose invoke; update idletasks}
    eventually {send $app {winfo viewable .diagnose}} "diagnostic profile dialog"
    visible $app {.diagnose.title .diagnose.summary .diagnose.profile .diagnose.start .diagnose.close}
    require [send $app {expr {[llength [.diagnose.profile cget -values]] == 4 && [.diagnose.profile current] == 0}}] "Diagnostic profile selector is incomplete"
    send $app {destroy .diagnose}
    send $app {set ::status "Проверка завершилась с замечаниями. Подробности в журнале."}
    send $app {
        handleProgressLine "@systemcare:progress:37:SMART /dev/nvme0"
        update idletasks
    }
    visible $app {.body.progress .body.progress.label .body.progress.bar}
    require [send $app {
        expr {$::progressValue == 37 &&
              [string first {SMART /dev/nvme0} $::progressStage] >= 0 &&
              [string first {@systemcare:progress:} [.body.report.text get 1.0 end]] < 0}
    }] "Progress marker was not rendered as a progress bar"
    send $app {failProgress "Требуются права администратора"; update idletasks}
    require [expr {[send $app {.body.progress.bar cget -style}] eq "Drive.Error.Progress.Horizontal.TProgressbar"}] "Failed check is not visually distinct"
    require [expr {[send $app {set ::progressValue}] == 100}] "Failed check must show completed percentage"
    send $app {hideProgress $::progressHideToken}
    compact $app
    puts "TK_COMPACT_PASS locale=$locale geometry=[send $app {wm geometry .}] screen=[send $app {list [winfo screenwidth .] [winfo screenheight .]}]"
    capture $app $directory compact.png
    send $app {
        .body.bar.actions state {active focus}
        .body.bar.export state active
    }
    capture $app $directory compact-hover.png
    send $app {
        .body.bar.actions state {!active !focus}
        .body.bar.export state !active
    }

    send $app {event generate .body.bar.actions <<Invoke>>}
    eventually {send $app {winfo viewable .body.bar.actions.menu}} "menu posted from compact window"
    send $app {.body.bar.actions.menu postcascade Обслуживание}
    eventually {send $app {winfo viewable .body.bar.actions.menu.maintenance}} "submenu posted"
    send $app {
        tk::MenuUnpost .body.bar.actions.menu
        .body.bar.actions.menu.maintenance invoke "Команды терминала"
    }
    eventually {send $app {expr {$::activeJob eq "" && [string first {systemcare --help} [.body.report.text get 1.0 end]] >= 0}}} "command from menu"
    require [send $app {expr {[string first {сведения о батарее} [.body.report.text get 1.0 end]] >= 0}}] "CLI output missing or misdecoded"
    require [send $app {expr {[hasPrivilegeIssue {Permission denied}] && [hasPrivilegeIssue {No authentication agent found}] && ![hasPrivilegeIssue {clean output}]}}] "Privilege failures are not recognized for user-facing status"
    require [send $app {
        set output [join [list \
            "Итог диагностики: есть замечания" \
            "Проверок: 3; выполнено: 2; с замечаниями: 1; частично: 0; ошибок: 0." \
            {[disk_missing] Накопитель не найден.} \
            "  Рекомендация: Проверьте подключение накопителя."] "\n"]
        set summary [journalSummary {diagnose quick} $output 1 check]
        expr {[string first "Итог: есть замечания" $summary] >= 0 &&
              [string first "Проверок: 3" $summary] >= 0 &&
              [string first "disk_missing: Накопитель не найден." $summary] >= 0 &&
              [string first "Рекомендация:" $summary] < 0}
    }] "Structured diagnostic summary lost findings"
    require [send $app {
        set storageOutput [join [list \
            "Итог диагностики: есть замечания" \
            {[integrity.findings] Целостность пакетов нарушена.} \
            {[filesystem.findings] Обнаружены замечания файловой системы.} \
            {[smart.failure] SMART сообщает о критическом состоянии.}] "\n"]
        set storageActions [diagnosticActions {diagnose storage} $storageOutput]
        set kernelOutput {[kernel.updates_available] доступны обновления ядра}
        set integrityActions [diagnosticActions {diagnose storage} \
            {[integrity.findings] Целостность пакетов нарушена.}]
        set filesystemActions [diagnosticActions {diagnose storage} \
            {[filesystem.partial] Часть данных файловой системы недоступна.}]
        set absentBattery {[battery.unavailable] Батарея в системе не обнаружена.}
        set absentBatteryActions [diagnosticActions {diagnose quick} $absentBattery]
        set absentBatterySummary [journalSummary {diagnose quick} \
            "Итог диагностики: выполнено\n$absentBattery" 0 check]
        expr {[llength $storageActions] == 3 &&
              [lindex [lindex $storageActions 0] 1] eq "scrub" &&
              [lindex [lindex $storageActions 1] 1] eq "health" &&
              [lindex [lindex $storageActions 2] 1] eq "support" &&
              [llength $integrityActions] == 1 &&
              [lindex [lindex $integrityActions 0] 1] eq "support" &&
              [llength $filesystemActions] == 2 &&
              [lindex [lindex $filesystemActions 0] 1] eq "diagnose:storage" &&
              [lindex [lindex $filesystemActions 1] 1] eq "support" &&
              [llength $absentBatteryActions] == 0 &&
              [string first "Замечания:" $absentBatterySummary] < 0 &&
              [llength [diagnosticActions {diagnose boot} $kernelOutput]] == 0 &&
              [string first "вручную" [diagnosticGuidance $kernelOutput]] >= 0}
    }] "Safe diagnostic actions were not mapped correctly"
    set actionOutput [join [list \
        "Итог диагностики: есть замечания" \
        {[boot.failed_services] Обнаружены сбойные службы.}] "\n"]
    send $app [list renderJournalEntry [list diagnose boot] $actionOutput 1 1 check]
    set actionSequence [expr {[send $app {set ::journalEntrySeq}]}]
    require [send $app [format {expr {
        [string first "Безопасные действия:" [.body.report.text get 1.0 end]] >= 0 &&
        [llength [.body.report.text tag ranges action%s_0]] == 2 &&
        [string first "Открыть отчёт о загрузке" [.body.report.text get 1.0 end]] >= 0
    }} $actionSequence]] "Safe actions were not rendered as journal links"
    set firstEntry [send $app {dict get [lindex $::journalEntries end] id}]
    set firstSequence [string range $firstEntry 5 end]
    require [send $app [format {expr {[.body.report.text tag cget tech%s -elide] == 1}} $firstSequence]] "Technical details are expanded by default"
    require [send $app [format {expr {[.body.report.text tag cget toggleClosed%s -elide] == 0}} $firstSequence]] "Collapsed toggle is hidden"
    send $app [list toggleJournalTech $firstSequence]
    require [send $app [format {expr {[.body.report.text tag cget tech%s -elide] == 0}} $firstSequence]] "Technical details did not expand"
    send $app [list toggleJournalTech $firstSequence]
    send $app {
        renderJournalEntry {battery} "Состояние в норме.\n" 0 0 check
        renderJournalEntry {kernel} "маркер поиска\nWarning: fixture\n" 0 0 check
        .body.bar.actions.menu.journal invoke "Поиск и фильтр"
        .body.tools.query insert 0 "маркер поиска"
        .body.tools.find invoke
        setReportFilter remarks
    }
    visible $app {.body.tools.query .body.tools.find .body.tools.filter}
    compact $app
    set hitCount [send $app {llength [.body.report.text tag ranges hit]}]
    if {$hitCount < 1} {
        error "Search did not find the fixture: query=[send $app {.body.tools.query get}] text=[send $app {.body.report.text get 1.0 end}]"
    }
    require [send $app {
        set entries $::journalEntries
        set normal [dict get [lindex $entries end-1] id]
        set remark [dict get [lindex $entries end] id]
        expr {[.body.report.text tag cget hidden$normal -elide] == 1 &&
              [.body.report.text tag cget hidden$remark -elide] == 0}
    }] "Remarks filter did not hide only normal entries"
    send $app {.body.tools.filter invoke}
    require [send $app {
        set normal [dict get [lindex $::journalEntries end-1] id]
        expr {[.body.report.text tag cget hidden$normal -elide] == 0}
    }] "Minimal remarks filter cannot be reset"
    send $app {.body.bar.actions.menu.journal invoke "Поиск и фильтр"}
    export $app $directory

    if {$mode eq "resize"} {
        resize $app 512 384 compact
        compact $app
        lassign [send $app {list [winfo screenwidth .] [winfo screenheight .] $::wideMinWidth $::wideMinHeight}] sw sh ww wh
        set ww [expr {max($ww, 980)}]
        set wh [expr {max($wh, 610)}]
        if {$ww <= $sw && $wh <= $sh} {
            resize $app $ww $wh wide
            visible $app {.nav.check .nav.terminal .body.title .body.bar.more .body.bar.copy .body.tools.save .body.report.text .body.footer.status .body.footer.stop}
            capture $app $directory wide.png
            resize $app $ww 303 compact
            compact $app
            puts "TK_WIDE_TRANSITION_PASS locale=$locale geometry=${ww}x${wh}"
        }
        resize $app 227 303 compact
        compact $app
        require [send $app {expr {[.body.tools.query get] eq "маркер поиска" && ![winfo ismapped .body.tools]}}] "Search state lost after resize"
    }
    puts "TK_MENU_SEARCH_EXPORT_PASS locale=$locale"
    send -async $app {closeApplication}
}

if {[catch {exercise {*}$argv} message options]} {
    puts stderr [dict get $options -errorinfo]
    exit 1
}
exit 0
