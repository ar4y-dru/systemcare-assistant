# Run with the private wish runtime from the existing Hyprland session.
encoding system utf-8
source $env(SYSTEMCARE_GUI_SOURCE)
rename tk_messageBox originalMessageBox
proc tk_messageBox {args} {return no}

proc assert {condition message} {
    if {!$condition} {error $message}
}
proc pause {milliseconds} {
    after $milliseconds {set ::tick 1}
    vwait ::tick
}
proc waitJob {} {
    for {set attempt 0} {$attempt < 1800} {incr attempt} {
        if {$::activeJob eq ""} {return}
        pause 100
    }
    error "GUI operation timed out"
}
proc capture {name} {
    if {[info exists ::env(SYSTEMCARE_SCREENSHOTS)]} {
        exec grim [file join $::env(SYSTEMCARE_TEST_DIRECTORY) $name]
    }
}
proc exercise {} {
    # Allow the driver to float this test window before requesting exact sizes.
    if {[info exists ::env(SYSTEMCARE_GUI_READY_DELAY)]} {
        pause $::env(SYSTEMCARE_GUI_READY_DELAY)
    } else {
        pause 800
    }
    puts "TK_WINDOW geometry=[wm geometry .] scaling=[tk scaling] screen=[winfo screenwidth .]x[winfo screenheight .]"
    set ::status "Проверка завершилась с замечаниями. Подробности в журнале."
    pause 300
    capture tk-before.png
    if {[info exists ::env(SYSTEMCARE_BASELINE)]} {
        puts "TK_BASELINE export=[winfo width .body.tools.save]/[winfo reqwidth .body.tools.save] status=[winfo width .body.footer.status]x[winfo height .body.footer.status]"
        return
    }
    assert [expr {[.body.title cget -text] eq "Диагностика системы"}] "Cyrillic title"
    foreach arguments {{battery} {check} {kernel} {filesystem} {full --save}} {
        launch $arguments
        waitJob
    }
    set report [.body.report.text get 1.0 end-1c]
    assert [expr {[string first "Отчёт сохранён:" $report] >= 0}] "Saved full report missing"
    openReports
    assert [expr {[.archive.panel.options current] >= 0}] "Report history empty"
    destroy .archive
    renderJournalEntry {battery} "marker: unique journal entry\nСостояние в норме.\n" 0 0 check
    renderJournalEntry {kernel} "Warning: isolated note\n" 0 0 check
    .body.tools.query insert 0 "unique journal"
    .body.tools.find invoke
    assert [expr {[llength [.body.report.text tag ranges hit]] >= 1}] "Search failed"
    .body.tools.filter invoke
    set normal [dict get [lindex $::journalEntries end-1] id]
    set remark [dict get [lindex $::journalEntries end] id]
    assert [expr {[.body.report.text tag cget hidden$normal -elide] == 1 &&
        [.body.report.text tag cget hidden$remark -elide] == 0}] "Filter failed"
    setReportFilter all
    saveJournal [file join $::env(SYSTEMCARE_TEST_DIRECTORY) tk-export.txt]
    .body.bar.copy invoke
    assert [expr {[string first "unique journal entry" [clipboard get]] >= 0}] "Clipboard failed"
    launch {full --save}
    for {set attempt 0} {$attempt < 100} {incr attempt} {
        if {$::activePartial ne ""} {break}
        pause 20
    }
    assert [expr {$::activePartial ne ""}] "Cancellation report ID missing"
    cancelJob
    waitJob
    assert [expr {$::status eq "Проверка отменена"}] "Cancellation failed"
    puts "TK_FUNCTIONS_PASS"
    # Exercise both requested sizes in a floating rule. At high DPI either may use the compact layout.
    foreach dimensions {{760 470} {980 610}} {
        lassign $dimensions width height
        wm geometry . ${width}x${height}
        set ::status "Проверка завершилась с замечаниями. Подробности в журнале."
        pause 500
        assert [expr {[winfo width .] == $width && [winfo height .] == $height}] "Compositor did not apply requested test geometry"
        if {$::windowLayout eq "compact"} {
            set widgets {.body.bar.actions .body.bar.export}
            assert [expr {![winfo ismapped .nav]}] "Sidebar must not take space in the compact layout"
        } else {
            set widgets {.body.tools.find .body.tools.filter .body.tools.save .body.footer.stop}
        }
        foreach widget $widgets {
            assert [winfo viewable $widget] "Unmapped control: $widget"
            assert [expr {[winfo width $widget] >= [winfo reqwidth $widget]}] "Clipped control: $widget"
            assert [expr {[winfo x $widget] + [winfo width $widget] <= [winfo width [winfo parent $widget]]}] "Control outside parent: $widget"
        }
        assert [expr {[winfo height .body.footer.status] >= [winfo reqheight .body.footer.status]}] "Clipped footer"
        capture tk-${width}x${height}.png
        puts "TK_LAYOUT_PASS geometry=[wm geometry .] mode=$::toolsLayout"
    }
}
proc runTests {} {
    if {[catch {exercise} message options]} {
        puts stderr [dict get $options -errorinfo]
        catch {cancelJob}
        exit 1
    }
    puts "ARCH_TK_GUI_PASS"
    destroy .
}
after 100 runTests
