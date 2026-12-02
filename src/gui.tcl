package require Tk
encoding system utf-8
wm title . "SystemCareAssistant"
wm withdraw .
set scale [expr {max(1.0, [tk scaling] * 0.75)}]
set screenWidth [expr {max(1, [winfo screenwidth .] - 48)}]
set screenHeight [expr {max(1, [winfo screenheight .] - 80)}]
set width [expr {min($screenWidth, round(980 * $scale))}]
set height [expr {min($screenHeight, round(610 * $scale))}]
wm geometry . ${width}x${height}
set family "DejaVu Sans"
foreach preferred {Inter {Noto Sans} Lato} {
    if {[lsearch -exact [font families] $preferred] >= 0} {
        set family $preferred
        break
    }
}
font configure TkDefaultFont -family $family -size 10
font create TitleFont -family $family -size 24 -weight bold
font create BrandFont -family $family -size 17 -weight bold
font create SectionFont -family $family -size 11 -weight bold
font create ReportFont -family "DejaVu Sans Mono" -size 10
# Keep controls usable when the compositor gives the window very few logical pixels.
font create CompactFont -family $family -size -14
font create CompactReportFont -family "DejaVu Sans Mono" -size -13
ttk::style theme use clam

proc cornerInset {row height radius} {
    set distance [expr {max(0, $radius - min($row, $height - 1 - $row) - 0.5)}]
    return [expr {round($radius - sqrt($radius * $radius - $distance * $distance))}]
}

proc buttonImage {name radius fill {outline ""}} {
    set size [expr {2 * $radius + 1}]
    image create photo $name -width $size -height $size
    for {set y 0} {$y < $size} {incr y} {
        set edge [cornerInset $y $size $radius]
        if {$outline eq ""} {
            $name put $fill -to $edge $y [expr {$size - $edge}] [expr {$y + 1}]
        } else {
            $name put $outline -to $edge $y [expr {$size - $edge}] [expr {$y + 1}]
            if {$y > 1 && $y < $size - 2} {
                set inner [expr {2 + [cornerInset [expr {$y - 2}] [expr {$size - 4}] [expr {$radius - 2}]]}]
                $name put $fill -to $inner $y [expr {$size - $inner}] [expr {$y + 1}]
            }
        }
    }
    return $name
}

proc roundedSurface {name radius base hover pressed disabled ring} {
    set image [buttonImage ${name}Normal $radius $base]
    set over [buttonImage ${name}Over $radius $hover]
    set down [buttonImage ${name}Down $radius $pressed]
    set off [buttonImage ${name}Off $radius $disabled]
    set focus [buttonImage ${name}Focus $radius $base $ring]
    set focusOver [buttonImage ${name}FocusOver $radius $hover $ring]
    set focusDown [buttonImage ${name}FocusDown $radius $pressed $ring]
    ttk::style element create $name.surface image \
        [list $image disabled $off {pressed focus} $focusDown pressed $down \
            {active focus} $focusOver focus $focus active $over] \
        -border $radius -padding 0 -sticky news
}

proc roundedButton {name base hover pressed disabled ring text muted {radius 0}} {
    if {$radius == 0} {set radius [expr {round(11 * $::scale)}]}
    roundedSurface $name $radius $base $hover $pressed $disabled $ring
    ttk::style layout $name.TButton [list $name.surface -sticky news -children {
        Button.padding -sticky news -children {Button.label -sticky news}
    }]
    ttk::style configure $name.TButton -padding {14 11} -foreground $text -anchor w
    ttk::style map $name.TButton -foreground [list disabled $muted]
}

roundedButton Primary "#b9defe" "#d2ebff" "#92c6f5" "#789ebb" "#ffffff" "#102a4a" "#203b56"
roundedButton Nav "#244c78" "#2f608f" "#183e67" "#234469" "#a6d7ff" "#f2f8ff" "#a4bad2"
roundedButton Quiet "#edf3fa" "#dceafb" "#ccddf3" "#edf3fa" "#4779b0" "#244a73" "#677d95"
ttk::style configure Quiet.TButton -padding {14 8} -anchor center -background "#ffffff"
ttk::style map Quiet.TButton -background {{ } #ffffff}
roundedSurface CompactMenu 7 "#244c78" "#2f608f" "#183e67" "#d6e2ef" "#a6d7ff"
ttk::style layout Compact.TMenubutton {
    CompactMenu.surface -sticky news -children {
        Menubutton.padding -sticky news -children {
            Menubutton.indicator -side right -sticky e
            Menubutton.label -side left -sticky news
        }
    }
}
ttk::style configure Compact.TMenubutton -padding {6 4} -font CompactFont -width 0 \
    -background "#ffffff" -foreground "#ffffff" -arrowcolor "#ffffff"
ttk::style map Compact.TMenubutton -background {{ } #ffffff} \
    -foreground {disabled #425971} -arrowcolor {disabled #425971}
roundedButton Compact "#edf3fa" "#dceafb" "#ccddf3" "#edf3fa" "#4779b0" "#244a73" "#677d95" 7
ttk::style configure Compact.TButton -padding {7 4} -font CompactFont -width 0 \
    -background "#ffffff" -anchor center
ttk::style map Compact.TButton -background {{ } #ffffff}
ttk::style configure Vertical.TScrollbar -background "#d6e2ef" -troughcolor "#f5f8fc" \
    -bordercolor "#f5f8fc" -arrowcolor "#52739a" -width 10

proc navColor {fraction} {
    return [format "#%02x%02x%02x" \
        [expr {round(30 - 15 * $fraction)}] \
        [expr {round(76 - 48 * $fraction)}] \
        [expr {round(124 - 76 * $fraction)}]]
}

proc matchButtonSurround {} {
    set height [winfo height .nav.back]
    if {$height < 2} {return}
    foreach id {check battery smart events kernel cleanup terminal} {
        set button .nav.$id
        set center [expr {[winfo y $button] + [winfo height $button] / 2.0}]
        set fraction [expr {max(0, min(1, $center / ($height - 1)))}]
        set style [$button cget -style]
        set surround [navColor $fraction]
        ttk::style configure $style -background $surround
        ttk::style map $style -background [list {} $surround]
    }
}

proc paintNav {widget width height} {
    if {$width < 2 || $height < 2} {return}
    $widget delete gradient
    set radius [expr {min(18, $width / 2, $height / 2)}]
    for {set y 0} {$y < $height} {incr y} {
        set fraction [expr {double($y) / ($height - 1)}]
        set color [navColor $fraction]
        set inset [cornerInset $y $height $radius]
        $widget create line $inset $y [expr {$width - $inset}] $y -fill $color -tags gradient
    }
    $widget lower gradient
    after idle matchButtonSurround
}

. configure -background "#eef3f9"
frame .nav -background "#eef3f9"
frame .body -background "#eef3f9"
set windowLayout ""
set searchVisible 0
pack .nav -side left -fill y -padx {12 0} -pady 12
pack .body -side left -fill both -expand 1

canvas .nav.back -background "#eef3f9" -highlightthickness 0 -borderwidth 0
place .nav.back -relwidth 1 -relheight 1
bind .nav.back <Configure> {paintNav %W %w %h}
.nav.back create text 24 22 -text "SystemCare\nAssistant" -anchor nw -font BrandFont -fill "#ffffff"
frame .nav.space -height [expr {round(96 * $scale)}] -width 1 -background "#eef3f9"
pack .nav.space -anchor e
lower .nav.back

canvas .body.card -background "#eef3f9" -highlightthickness 0 -borderwidth 0
proc paintCard {} {
    set card .body.card
    set width [winfo width $card]
    set height [winfo height $card]
    if {$width < 36 || $height < 36} {return}
    set x [expr {$width - 1}]
    set y [expr {$height - 1}]
    $card delete all
    $card create polygon 0 18 0 0 18 0 [expr {$x - 18}] 0 $x 0 $x 18 \
        $x [expr {$y - 18}] $x $y [expr {$x - 18}] $y 18 $y 0 $y 0 [expr {$y - 18}] \
        -smooth 1 -splinesteps 16 -fill "#ffffff"
}
bind .body.card <Configure> {paintCard}
proc placeCard {} {
    if {$::windowLayout eq "compact"} {return}
    set top [expr {[winfo y .body.bar] - 8}]
    set bottom [expr {[winfo y .body.report] + [winfo height .body.report] + 8}]
    place .body.card -x 24 -y $top -relwidth 1 -width -48 -height [expr {max(1, $bottom - $top)}]
    lower .body.card
}

label .body.title -text "Диагностика системы" -font TitleFont -anchor w \
    -background "#eef3f9" -foreground "#152d46"
label .body.intro -text "Выберите проверку. Результат появится в журнале этого окна." \
    -anchor w -background "#eef3f9" -foreground "#425971"
pack .body.title -fill x -padx 24 -pady {20 4}
pack .body.intro -fill x -padx 24 -pady {0 18}

frame .body.bar -background "#ffffff"
label .body.bar.label -text "Журнал сеанса" -background "#ffffff" \
    -foreground "#152d46" -font SectionFont
ttk::button .body.bar.copy -style Quiet.TButton -text "Копировать" -command {
    copyJournal
}
pack .body.bar.label -side left -padx 14
pack .body.bar.copy -side right -padx 8 -pady 4
ttk::button .body.bar.more -style Quiet.TButton -text "Проверки" -command openChecks
pack .body.bar.more -side right -pady 4
ttk::menubutton .body.bar.actions -style Compact.TMenubutton -text "Проверки" \
    -menu .body.bar.actions.menu -takefocus 1
ttk::button .body.bar.export -style Compact.TButton -text "Экспорт…" -command exportReport
pack .body.bar -fill x -padx 38

frame .body.tools -background "#ffffff"
ttk::entry .body.tools.query -width 19
ttk::button .body.tools.find -style Quiet.TButton -text "Найти" -command findNext
ttk::style configure Journal.TCheckbutton -background "#ffffff" -foreground "#152d46"
ttk::style configure Compact.Journal.TCheckbutton -font CompactFont -padding 0
ttk::checkbutton .body.tools.filter -style Journal.TCheckbutton -text "Замечания" -variable reportFilter -command filterReport
ttk::button .body.tools.save -style Quiet.TButton -text "Экспорт…" -command exportReport
set toolsLayout ""
proc layoutTools {width} {
    global toolsLayout
    set requested 34
    foreach widget {query find filter save} {
        incr requested [winfo reqwidth .body.tools.$widget]
    }
    set layout [expr {$width < $requested ? "compact" : "wide"}]
    if {$::windowLayout eq "compact"} {set layout minimal}
    if {$toolsLayout eq $layout} {return}
    set toolsLayout $layout
    foreach widget {query find filter save} {grid forget .body.tools.$widget}
    foreach column {0 1 2 3} {grid columnconfigure .body.tools $column -weight 0}
    grid columnconfigure .body.tools 0 -weight 1
    grid .body.tools.query -row 0 -column 0 -sticky ew -padx {4 2}
    grid .body.tools.find -row 0 -column 1 -padx {4 2}
    if {$layout eq "minimal"} {
        grid .body.tools.filter -row 1 -column 0 -columnspan 2 -sticky w -padx {4 2}
    } elseif {$layout eq "compact"} {
        grid .body.tools.filter -row 1 -column 0 -sticky w -padx {4 2} -pady {4 0}
        grid .body.tools.save -row 1 -column 1 -sticky e -padx {4 8} -pady {4 0}
    } else {
        grid .body.tools.filter -row 0 -column 2 -padx {4 2}
        grid .body.tools.save -row 0 -column 3 -padx {4 8}
    }
}
layoutTools $width
bind .body.tools <Configure> {layoutTools %w}
pack .body.tools -fill x -padx 38 -pady {0 6}
bind .body.tools.query <Return> {findNext; break}
bind . <Control-f> {focusSearch; break}
set reportFilter 0


frame .body.report -background "#ffffff"
text .body.report.text -font ReportFont -background "#ffffff" \
    -foreground "#152d46" -relief flat -padx 14 -pady 12 -wrap word \
    -highlightthickness 0 -borderwidth 0 -width 42 -height 8 -state disabled -yscrollcommand {.body.report.scroll set}
ttk::scrollbar .body.report.scroll -orient vertical -command {.body.report.text yview}
pack .body.report.scroll -side right -fill y
pack .body.report.text -side left -fill both -expand 1

set status "Готово к запуску"
frame .body.footer -background "#eef3f9"
label .body.footer.status -textvariable status -anchor w -width 1 -justify left \
    -background "#eef3f9" -foreground "#425971"
ttk::style configure Footer.Quiet.TButton -background "#eef3f9"
ttk::style map Footer.Quiet.TButton -background {{ } #eef3f9}
ttk::style map Footer.Compact.TButton -background {{ } #eef3f9}
ttk::button .body.footer.stop -style Footer.Quiet.TButton -text "Отменить" -command cancelJob
.body.footer.stop state disabled
grid columnconfigure .body.footer 0 -weight 1
grid .body.footer.status -row 0 -column 0 -sticky ew
grid .body.footer.stop -row 0 -column 1 -padx {8 0}
bind .body.footer <Configure> {layoutFooter %w}
pack .body.footer -side bottom -fill x -padx 24 -pady 8
pack .body.report -fill both -expand 1 -padx 38
bind .body <Configure> {
    set available [expr {max(1, %w - 48)}]
    .body.title configure -wraplength $available -justify left
    .body.intro configure -wraplength $available -justify left
}

set basicChecks {
    check   {Быстрая проверка} check
    battery {Батарея и питание} battery
    smart   {SMART накопителей} smart
    events  {События ядра} {events 24}
    kernel  {Обновления ядра} kernel
}
set advancedChecks {
    full {Полная диагностика с отчётом} {full --save}
    integrity {Целостность пакетов} integrity
    filesystem {Файловая система и место} filesystem
    memory {Тест оперативной памяти} memory
    health {История замеров батареи и дисков} {health --record}
    boot {Загрузка и системные службы} boot
}
set controls {}
foreach {id caption argspec} $basicChecks {
    set style Nav.TButton
    if {$id eq "check"} {set style Primary.TButton}
    ttk::button .nav.$id -text $caption -style $id.$style -command [list launch $argspec]
    pack .nav.$id -fill x -padx 24 -pady {0 8}
    lappend controls .nav.$id
}
ttk::button .nav.cleanup -style cleanup.Nav.TButton -text "Очистка пакетов" -command openCleanup
pack .nav.cleanup -fill x -padx 24 -pady {0 8}
lappend controls .nav.cleanup
ttk::button .nav.terminal -style terminal.Nav.TButton -text "Команды терминала" -command showHelp
pack .nav.terminal -side bottom -fill x -padx 24 -pady 18
lappend controls .nav.terminal .body.bar.more .body.bar.actions

proc layoutFooter {width} {
    set stop .body.footer.stop
    set reserved 0
    if {$::windowLayout eq "compact" && [$stop instate disabled]} {
        if {[focus] eq $stop} {focus .body.report.text}
        grid remove $stop
    } else {
        grid $stop -row 0 -column 1 -padx {8 0}
        set reserved [expr {[winfo reqwidth $stop] + 8}]
    }
    if {$width > 1} {
        .body.footer.status configure -wraplength [expr {max(1, $width - $reserved)}]
    }
}

proc setStopEnabled {enabled} {
    .body.footer.stop state [expr {$enabled ? "!disabled" : "disabled"}]
    layoutFooter [winfo width .body.footer]
}

proc refreshTools {} {
    if {$::windowLayout ne "compact"} {
        pack .body.tools -before .body.report -fill x -padx 38 -pady {0 6}
    } elseif {$::searchVisible} {
        pack .body.tools -before .body.report -fill x -padx 6 -pady {0 4}
    } else {
        if {[string match .body.tools.* [focus]]} {focus .body.report.text}
        pack forget .body.tools
    }
}

proc focusSearch {} {
    if {$::windowLayout eq "compact" && !$::searchVisible} {
        set ::searchVisible 1
        refreshTools
    }
    focus .body.tools.query
    .body.tools.query selection range 0 end
}

proc layoutWindow {width height} {
    global windowLayout wideMinWidth wideMinHeight
    set layout [expr {$width >= $wideMinWidth && $height >= $wideMinHeight ? "wide" : "compact"}]
    if {$layout eq $windowLayout} {return}
    set focused [focus]
    set windowLayout $layout
    if {$layout eq "compact"} {
        pack forget .nav .body.title .body.intro .body.bar.label .body.bar.copy .body.bar.more
        place forget .body.card
        pack .body.bar.actions -side left
        pack .body.bar.export -side right
        pack configure .body.bar -padx 6 -pady 6
        pack configure .body.report -padx 6
        pack configure .body.footer -padx 6 -pady 5
        .body.report.text configure -font CompactReportFont -padx 8 -pady 6
        .body.footer.status configure -font CompactFont
        .body.footer.stop configure -style Footer.Compact.TButton
        .body.tools.query configure -font CompactFont -width 10
        .body.tools.find configure -style Compact.TButton
        .body.tools.filter configure -style Compact.Journal.TCheckbutton
        if {[string match .nav.* $focused] || $focused in {.body.bar.copy .body.bar.more .body.tools.save}} {
            focus .body.bar.actions
        }
    } else {
        pack forget .body.bar.actions .body.bar.export
        pack .nav -before .body -side left -fill y -padx {12 0} -pady 12
        pack .body.title -before .body.bar -fill x -padx 24 -pady {20 4}
        pack .body.intro -before .body.bar -fill x -padx 24 -pady {0 18}
        pack .body.bar.label -side left -padx 14
        pack .body.bar.copy -side right -padx 8 -pady 4
        pack .body.bar.more -side right -pady 4
        pack configure .body.bar -padx 38 -pady 0
        pack configure .body.report -padx 38
        pack configure .body.footer -padx 24 -pady 8
        .body.report.text configure -font ReportFont -padx 14 -pady 12
        .body.footer.status configure -font TkDefaultFont
        .body.footer.stop configure -style Footer.Quiet.TButton
        .body.tools.query configure -font TkDefaultFont -width 19
        .body.tools.find configure -style Quiet.TButton
        .body.tools.filter configure -style Journal.TCheckbutton
        if {$focused eq ".body.bar.actions"} {focus .body.bar.more}
        if {$focused eq ".body.bar.export"} {focus .body.tools.save}
        after idle placeCard
    }
    refreshTools
    layoutTools [winfo width .body.tools]
    layoutFooter [winfo width .body.footer]
}

proc buildCompactMenu {} {
    global basicChecks advancedChecks
    set menu .body.bar.actions.menu
    menu $menu -tearoff 0 -font CompactFont
    foreach section {other maintenance journal} {
        menu $menu.$section -tearoff 0 -font CompactFont
    }
    foreach {id caption argspec} [concat $basicChecks $advancedChecks] {
        set section [expr {$id in {check full} ? $menu : "$menu.other"}]
        $section add command -label $caption -command [list launch $argspec]
    }
    $menu add cascade -label "Другие проверки" -menu $menu.other
    $menu add cascade -label "Обслуживание" -menu $menu.maintenance
    $menu add cascade -label "Журнал" -menu $menu.journal
    foreach {caption command} {
        {Проверка структуры файловой системы} openScrub
        {Очистка пакетов} openCleanup
        {Расписание фоновых проверок} openSchedule
        {Команды терминала} showHelp
    } {
        $menu.maintenance add command -label $caption -command $command
    }
    $menu.journal add checkbutton -label "Поиск и фильтр" -variable searchVisible -command refreshTools
    $menu.journal add command -label "Копировать" -command copyJournal
    $menu.journal add command -label "История проверок" -command openReports
    $menu.journal add command -label "Отчёт для поддержки" -command openSupport
}

proc appendReport {value} {
    set report .body.report.text
    $report configure -state normal
    set start [$report index end-1c]
    $report insert end $value
    if {$::reportFilter} {filterFrom $start}
    $report see end
    $report configure -state disabled
}

proc filterFrom {start} {
    set report .body.report.text
    set line [$report index "$start linestart"]
    $report tag remove hidden $line end
    while {[$report compare $line < end-1c]} {
        set next [$report index "$line +1 line"]
        set value [$report get $line $next]
        if {![regexp -nocase {ошиб|замечани|предупреж|недоступ|отклонени|несовпад|пропущ|не удалось|отмен|warning|error|fail|missing|denied|mismatch|^[?SM5DLUGTP.]{8,9} } $value]} {
            $report tag add hidden $line $next
        }
        set line $next
    }
}

proc filterReport {} {
    set report .body.report.text
    $report tag configure hidden -elide 1
    if {$::reportFilter} {filterFrom 1.0} else {$report tag remove hidden 1.0 end}
}

proc findNext {} {
    set report .body.report.text
    set query [.body.tools.query get]
    if {$query eq ""} {return}
    set last [$report tag ranges hit]
    set from 1.0
    if {[llength $last]} {set from [lindex $last 1]}
    set result [$report search -nocase -count length -- $query $from end]
    if {$result eq "" && $from ne "1.0"} {set result [$report search -nocase -count length -- $query 1.0 $from]}
    $report tag remove hit 1.0 end
    if {$result eq ""} {
        bell
        return
    }
    $report tag configure hit -background "#c4e4fc" -foreground "#102a4a"
    $report tag add hit $result "$result + $length chars"
    $report see $result
}

proc saveText {path content} {
    set file [open $path w]
    try {
        fconfigure $file -encoding utf-8
        puts -nonewline $file $content
    } finally {
        close $file
    }
}

proc saveJournal {path} {
    saveText $path [.body.report.text get 1.0 end-1c]
}

proc copyJournal {} {
    clipboard clear
    clipboard append [.body.report.text get 1.0 end-1c]
}

proc exportReport {} {
    global status
    set path [tk_getSaveFile -parent . -title "Экспорт журнала" -initialfile systemcare.log \
        -defaultextension .log -filetypes {{{Текстовый журнал} {.log .txt}} {{Все файлы} *}}]
    if {$path eq ""} {return}
    if {[catch {saveJournal $path} error]} {
        set status "Не удалось сохранить журнал."
        tk_messageBox -parent . -title "Экспорт журнала" -type ok -icon error -message $status -detail $error
    } else {
        set status "Журнал сохранён."
    }
}

proc openChecks {} {
    if {[winfo exists .checks]} {raise .checks; return}
    toplevel .checks
    wm title .checks "Расширенные проверки"
    wm transient .checks .
    .checks configure -background "#eef3f9"
    label .checks.title -text "Расширенные проверки" -font SectionFont \
        -anchor w -background "#eef3f9" -foreground "#152d46"
    pack .checks.title -fill x -padx 20 -pady {16 10}
    foreach {id caption command} $::advancedChecks {
        set style Quiet.TButton
        if {$id eq "full"} {set style Primary.TButton}
        ttk::button .checks.$id -style $style -text $caption -command [list launchCheck $command]
        pack .checks.$id -fill x -padx 20 -pady {0 7}
    }
    ttk::button .checks.scrub -style Quiet.TButton -text "Проверка структуры файловой системы" -command {
        destroy .checks
        openScrub
    }
    pack .checks.scrub -fill x -padx 20 -pady {0 7}
    ttk::button .checks.reports -style Quiet.TButton -text "История проверок" -command {
        destroy .checks
        openReports
    }
    pack .checks.reports -fill x -padx 20 -pady {0 7}
    ttk::button .checks.schedule -style Quiet.TButton -text "Расписание фоновых проверок" -command {
        destroy .checks
        openSchedule
    }
    pack .checks.schedule -fill x -padx 20 -pady {0 7}
    ttk::button .checks.support -style Quiet.TButton -text "Отчёт для поддержки" -command {
        destroy .checks
        openSupport
    }
    pack .checks.support -fill x -padx 20 -pady {0 7}
    ttk::button .checks.close -style Quiet.TButton -text "Закрыть" -command {destroy .checks}
    pack .checks.close -anchor e -padx 20 -pady {0 14}
}

proc openScrub {} {
    if {[winfo exists .scrub]} {raise .scrub; return}
    toplevel .scrub
    wm title .scrub "Проверка файловой системы"
    wm transient .scrub .
    .scrub configure -background "#eef3f9"
    ttk::combobox .scrub.mode -state readonly -values {{Точка монтирования} {Размонтированный том ext}}
    .scrub.mode current 0
    pack .scrub.mode -fill x -padx 20 -pady {16 0}
    label .scrub.caption -text "Путь" -anchor w -background "#eef3f9"
    pack .scrub.caption -fill x -padx 20 -pady {16 5}
    ttk::entry .scrub.mount -width 46
    .scrub.mount insert 0 /
    pack .scrub.mount -fill x -padx 20 -pady {0 10}
    ttk::button .scrub.start -style Quiet.TButton -text "Запустить проверку" -command {
        set mount [.scrub.mount get]
        if {![string match /* $mount]} {
            .scrub.caption configure -text "Укажите абсолютный путь, начиная с /."
            return
        }
        set option [expr {[.scrub.mode current] == 1 ? "--device" : "--mount"}]
        destroy .scrub
        launch [list filesystem $option $mount --scrub]
    }
    pack .scrub.start -anchor e -padx 20 -pady {0 14}
}

proc openSchedule {} {
    global scheduleMessage
    if {[winfo exists .schedule]} {raise .schedule; return}
    toplevel .schedule
    wm title .schedule "Расписание фоновых проверок"
    wm transient .schedule .
    .schedule configure -background "#eef3f9"
    set scheduleMessage ""
    label .schedule.title -text "Расписание полной диагностики" -font SectionFont -anchor w \
        -background "#eef3f9" -foreground "#152d46"
    pack .schedule.title -fill x -padx 20 -pady {16 8}
    frame .schedule.form -background "#eef3f9"
    set fields {
        backend "Планировщик" {Авто systemd cron}
        frequency "Повтор" {Ежедневно Еженедельно Ежемесячно}
        day "День" {}
        time "Время" {}
    }
    set row 0
    foreach {id caption values} $fields {
        label .schedule.form.label$id -text $caption -anchor w -background "#eef3f9"
        if {[llength $values]} {
            ttk::combobox .schedule.form.$id -state readonly -values $values -width 18
            .schedule.form.$id current 0
        } else {
            ttk::entry .schedule.form.$id -width 20
        }
        grid .schedule.form.label$id -row $row -column 0 -sticky w -padx {0 12} -pady 3
        grid .schedule.form.$id -row $row -column 1 -sticky ew -pady 3
        incr row
    }
    .schedule.form.time insert 0 "09:00"
    grid columnconfigure .schedule.form 1 -weight 1
    pack .schedule.form -fill x -padx 20
    bind .schedule.form.frequency <<ComboboxSelected>> {scheduleDay}
    bind .schedule.form.backend <<ComboboxSelected>> {refreshSchedule}
    scheduleDay
    listbox .schedule.jobs -height 5 -width 46 -exportselection 0 -background "#ffffff" \
        -foreground "#152d46" -selectbackground "#cae6ff" -selectforeground "#152d46"
    pack .schedule.jobs -fill both -expand 1 -padx 20 -pady {12 4}
    message .schedule.message -textvariable scheduleMessage -width 450 -anchor w \
        -background "#eef3f9" -foreground "#425971"
    pack .schedule.message -fill x -padx 20 -pady {4 8}
    frame .schedule.actions -background "#eef3f9"
    foreach {id caption command} {
        add "Добавить" addSchedule
        remove "Удалить выбранное" removeSchedule
        upgrade "Обновить старые" upgradeSchedule
        close "Закрыть" {destroy .schedule}
    } {
        ttk::button .schedule.actions.$id -style Quiet.TButton -text $caption -command $command
        pack .schedule.actions.$id -side left -padx {0 6}
    }
    pack .schedule.actions -fill x -padx 20 -pady {0 14}
    refreshSchedule
}

proc scheduleDay {} {
    set field .schedule.form.day
    $field state !disabled
    $field delete 0 end
    switch [.schedule.form.frequency current] {
        1 {$field insert 0 "mon"}
        2 {$field insert 0 "1"}
        default {$field state disabled}
    }
}

proc scheduleExec {args} {
    global env
    set backend [.schedule.form.backend get]
    set option {}
    if {$backend ne "Авто"} {set option [list --$backend]}
    exec $env(SYSTEMCARE_EXECUTABLE) schedule {*}$option {*}$args 2>@1
}

proc upgradeSchedule {} {
    global scheduleMessage
    catch {scheduleExec upgrade} message
    set scheduleMessage $message
}

proc refreshSchedule {} {
    global scheduleMessage
    .schedule.jobs delete 0 end
    if {[catch {scheduleExec list} message]} {
        set scheduleMessage $message
        return
    }
    set count 0
    foreach line [split $message "\n"] {
        if {[string first "\t" $line] >= 0} {
            .schedule.jobs insert end [string map {"\t" "  ·  "} $line]
            incr count
        }
    }
    set scheduleMessage [lindex [split $message "\n"] 0]
    if {$count == 0} {append scheduleMessage "\nНет сохранённых задач."}
}

proc addSchedule {} {
    global scheduleMessage
    set frequency [lindex {daily weekly monthly} [.schedule.form.frequency current]]
    set args [list $frequency]
    if {$frequency ne "daily"} {
        set day [.schedule.form.day get]
        if {($frequency eq "weekly" && ![regexp {^(mon|tue|wed|thu|fri|sat|sun)$} $day]) ||
            ($frequency eq "monthly" && ![regexp {^[0-9]{1,2}$} $day])} {
            set scheduleMessage "Введите день недели mon–sun или число месяца."
            return
        }
        lappend args $day
    }
    set time [.schedule.form.time get]
    if {![regexp {^[0-9]{2}:[0-9]{2}$} $time]} {
        set scheduleMessage "Введите время в формате ЧЧ:ММ."
        return
    }
    lappend args $time
    if {[catch {scheduleExec add {*}$args} message]} {
        set scheduleMessage $message
        return
    }
    refreshSchedule
    set scheduleMessage $message
}

proc removeSchedule {} {
    global scheduleMessage
    set selection [.schedule.jobs curselection]
    if {![llength $selection]} {
        set scheduleMessage "Сначала выберите задачу."
        return
    }
    set id [lindex [.schedule.jobs get [lindex $selection 0]] 0]
    if {[catch {scheduleExec remove $id} message]} {
        set scheduleMessage $message
        return
    }
    refreshSchedule
    set scheduleMessage $message
}

proc openReports {} {
    global env reportIds archiveMessage notifyReports
    if {[winfo exists .archive]} {raise .archive; return}
    toplevel .archive
    wm title .archive "История проверок"
    wm transient .archive .
    frame .archive.panel -background "#eef3f9"
    pack .archive.panel -fill both -expand 1
    set captions {}
    set reportIds {}
    set archiveMessage "Выберите запуск, чтобы открыть отчёт."
    set states [dict create complete Завершена findings {Есть замечания} partial {Выполнена частично} \
        cancelled Отменена error Ошибка unknown {Статус неизвестен}]
    if {[catch {exec $env(SYSTEMCARE_EXECUTABLE) reports --history --rows} output]} {
        set archiveMessage $output
    } else {
        foreach row [split $output "\n"] {
            lassign [split $row "\t"] id state origin
            if {![regexp {^([0-9]{1,15})-[0-9]+$} $id -> millis] || ![dict exists $states $state]} {continue}
            if {[scan $millis %lld millis] != 1} {continue}
            lappend reportIds $id
            set date [clock format [expr {$millis / 1000}] -format "%d.%m.%Y %H:%M:%S"]
            set caption "$date  ·  [dict get $states $state]"
            if {$origin eq "scheduled"} {append caption "  ·  По расписанию"}
            lappend captions $caption
        }
        if {![llength $captions]} {set archiveMessage "Сохранённых отчётов пока нет."}
    }
    label .archive.panel.caption -textvariable archiveMessage -anchor w -justify left -wraplength 530 \
        -background "#eef3f9" -foreground "#425971"
    pack .archive.panel.caption -fill x -padx 20 -pady {16 8}
    ttk::combobox .archive.panel.options -state readonly -width 48 -values $captions
    pack .archive.panel.options -fill x -padx 20 -pady {0 12}
    set notifyReports 0
    if {![catch {exec $env(SYSTEMCARE_EXECUTABLE) reports --notifications status} setting]} {
        set notifyReports [expr {$setting eq "on"}]
    }
    ttk::checkbutton .archive.panel.notify -text "Уведомлять о новых проблемах фоновых проверок" \
        -variable notifyReports -command updateReportNotifications
    pack .archive.panel.notify -anchor w -padx 20 -pady {0 10}
    ttk::button .archive.panel.show -style Quiet.TButton -text "Открыть отчёт" -command {
        set id [lindex $reportIds [.archive.panel.options current]]
        destroy .archive
        launch [list reports $id]
    }
    ttk::button .archive.panel.close -style Quiet.TButton -text "Закрыть" -command {destroy .archive}
    pack .archive.panel.show .archive.panel.close -side left -padx 20 -pady {0 14}
    if {[llength $captions]} {
        .archive.panel.options current 0
    } else {
        .archive.panel.options state disabled
        .archive.panel.show state disabled
    }
}

proc updateReportNotifications {} {
    global env notifyReports archiveMessage
    set setting [expr {$notifyReports ? "on" : "off"}]
    set failed [catch {exec $env(SYSTEMCARE_EXECUTABLE) reports --notifications $setting 2>@1} result]
    if {$failed} {
        set notifyReports [expr {!$notifyReports}]
        set archiveMessage $result
    } else {
        set note [string trim [join [lrange [split $result "\n"] 0 end-1] "\n"]]
        set archiveMessage [expr {$note eq "" ? "Настройка уведомлений сохранена." : $note}]
    }
}

proc openSupport {} {
    global supportErrors supportServices
    if {[winfo exists .support]} {raise .support; return}
    if {[winfo exists .supportPreview]} {raise .supportPreview; return}
    set supportErrors 0
    set supportServices 0
    toplevel .support
    wm title .support "Отчёт для поддержки"
    wm transient .support .
    .support configure -background "#eef3f9"
    label .support.title -font SectionFont -text "Что включить в отчёт" -anchor w \
        -background "#eef3f9" -foreground "#152d46"
    pack .support.title -fill x -padx 22 -pady {16 8}
    label .support.summary -text "Версия приложения, дистрибутив, ядро и итог последней проверки." \
        -anchor w -justify left -wraplength 360 -background "#eef3f9" -foreground "#425971"
    pack .support.summary -fill x -padx 22 -pady {0 8}
    ttk::checkbutton .support.services -text "Сбойные службы" -variable supportServices
    ttk::checkbutton .support.errors -text "Ошибки загрузки (могут содержать имена и пути)" -variable supportErrors
    pack .support.services .support.errors -anchor w -padx 22 -pady {0 6}
    ttk::button .support.preview -style Primary.TButton -text "Открыть предпросмотр" -command {
        set args {support}
        if {$supportServices} {lappend args --failed-services}
        if {$supportErrors} {lappend args --boot-errors}
        destroy .support
        openSupportPreview $args
    }
    pack .support.preview -anchor e -padx 22 -pady {4 16}
}

proc openSupportPreview {arguments} {
    global env supportMessage supportChannel
    set supportMessage "Подготавливаю отчёт…"
    toplevel .supportPreview
    wm title .supportPreview "Предпросмотр отчёта для поддержки"
    wm transient .supportPreview .
    .supportPreview configure -background "#eef3f9"
    frame .supportPreview.report -background "#ffffff"
    text .supportPreview.report.value -state disabled -wrap word -font ReportFont -width 62 -height 15 \
        -relief flat -padx 12 -pady 10 -yscrollcommand {.supportPreview.report.scroll set}
    ttk::scrollbar .supportPreview.report.scroll -command {.supportPreview.report.value yview}
    pack .supportPreview.report.scroll -side right -fill y
    pack .supportPreview.report.value -side left -fill both -expand 1
    pack .supportPreview.report -fill both -expand 1 -padx 20 -pady {16 6}
    label .supportPreview.message -textvariable supportMessage -anchor w -wraplength 480 -justify left \
        -background "#eef3f9" -foreground "#425971"
    pack .supportPreview.message -fill x -padx 20 -pady {0 6}
    ttk::button .supportPreview.save -style Primary.TButton -text "Сохранить отчёт…" -command exportSupport
    .supportPreview.save state disabled
    ttk::button .supportPreview.close -style Quiet.TButton -text "Закрыть" -command {destroy .supportPreview}
    pack .supportPreview.close .supportPreview.save -side right -padx {0 10} -pady {0 14}
    if {[catch {open [list | $env(SYSTEMCARE_EXECUTABLE) {*}$arguments 2>@1] r} channel]} {
        set supportMessage $channel
        return
    }
    set supportChannel $channel
    fconfigure $channel -encoding utf-8 -blocking 0
    fileevent $channel readable [list readSupport $channel]
}

proc readSupport {channel} {
    global supportChannel supportMessage
    set chunk [read $channel]
    set current [expr {$channel eq $supportChannel && [winfo exists .supportPreview]}]
    if {$current} {
        .supportPreview.report.value configure -state normal
        .supportPreview.report.value insert end $chunk
        .supportPreview.report.value configure -state disabled
    }
    if {![eof $channel]} {return}
    fileevent $channel readable {}
    fconfigure $channel -blocking 1
    set failed [catch {close $channel} error]
    if {!$current} {return}
    set supportMessage [expr {$failed ? $error : ""}]
    if {!$failed} {.supportPreview.save state !disabled}
}

proc exportSupport {} {
    global supportMessage
    set path [tk_getSaveFile -parent .supportPreview -title "Сохранить отчёт" \
        -initialfile systemcare-support.txt -defaultextension .txt]
    if {$path eq ""} {return}
    if {[catch {saveText $path [.supportPreview.report.value get 1.0 end-1c]} error]} {
        set supportMessage "Не удалось сохранить отчёт: $error"
    } else {
        set supportMessage "Отчёт сохранён."
    }
}

proc launchCheck {arguments} {
    destroy .checks
    launch $arguments
}

proc openCleanup {} {
    global env cleanupStatus cleanupChannel cleanupPlan
    if {[winfo exists .cleanup]} {raise .cleanup; return}
    toplevel .cleanup
    wm title .cleanup "Очистка пакетов"
    wm transient .cleanup .
    wm minsize .cleanup 420 280
    .cleanup configure -background "#eef3f9"
    label .cleanup.title -text "Выберите пакеты для удаления" -font SectionFont \
        -anchor w -background "#eef3f9" -foreground "#152d46"
    pack .cleanup.title -fill x -padx 22 -pady {18 8}
    frame .cleanup.list -background "#ffffff"
    listbox .cleanup.list.items -selectmode extended -exportselection 0 -height 9 -width 60 \
        -background "#ffffff" -foreground "#152d46" -selectbackground "#cae6ff" \
        -selectforeground "#152d46" -yscrollcommand {.cleanup.list.scroll set}
    ttk::scrollbar .cleanup.list.scroll -command {.cleanup.list.items yview}
    pack .cleanup.list.scroll -side right -fill y
    pack .cleanup.list.items -side left -expand 1 -fill both
    pack .cleanup.list -expand 1 -fill both -padx 22
    set cleanupStatus "Читаю список пакетного менеджера…"
    set cleanupPlan {}
    message .cleanup.status -textvariable cleanupStatus -width 520 -anchor w \
        -background "#eef3f9" -foreground "#425971"
    pack .cleanup.status -fill x -padx 22 -pady 8
    frame .cleanup.actions -background "#eef3f9"
    ttk::button .cleanup.actions.preview -style Primary.TButton -text "План удаления" -command previewCleanup
    ttk::button .cleanup.actions.copy -style Quiet.TButton -text "Копировать" \
        -command copyCleanupCommand
    ttk::button .cleanup.actions.terminal -style Quiet.TButton -text "В терминал" \
        -command runCleanupTerminal
    ttk::button .cleanup.actions.close -style Quiet.TButton -text "Закрыть" -command {destroy .cleanup}
    pack .cleanup.actions.preview .cleanup.actions.copy .cleanup.actions.terminal -side left -padx {0 6}
    pack .cleanup.actions.close -side right
    pack .cleanup.actions -fill x -padx 22 -pady {0 16}
    bind .cleanup.list.items <<ListboxSelect>> {cleanupSelectionChanged}
    updateCleanupButtons
    if {[catch {open [list | $env(SYSTEMCARE_EXECUTABLE) cleanup --candidates 2>@1] r} channel]} {
        set cleanupStatus $channel
        return
    }
    fconfigure $channel -encoding utf-8 -blocking 0
    set cleanupChannel $channel
    fileevent $channel readable [list loadCleanup $channel .cleanup.list.items]
}

proc loadCleanup {channel list} {
    global cleanupStatus cleanupChannel
    while {[gets $channel line] >= 0} {
        if {$channel ne $cleanupChannel || ![winfo exists $list]} {continue}
        if {[regexp {^([^\t]+)\t([.]?[A-Za-z0-9][A-Za-z0-9+._:=\-]*)$} $line -> kind name]} {
            $list insert end "$name  ·  $kind"
        } elseif {$line ne ""} {
            set cleanupStatus $line
        }
    }
    if {![eof $channel]} {return}
    fileevent $channel readable {}
    fconfigure $channel -blocking 1
    catch {close $channel}
    if {$channel eq $cleanupChannel && [winfo exists $list] && $cleanupStatus eq "Читаю список пакетного менеджера…"} {
        if {[$list size]} {
            set cleanupStatus "Выберите пакеты. Список будет повторно проверен перед подтверждением в терминале."
        } else {
            set cleanupStatus "Кандидатов на очистку нет."
        }
    }
}

proc cleanupTerminal {} {
    foreach {name flag} {
        x-terminal-emulator -e  gnome-terminal --  kgx --
        konsole -e  xfce4-terminal --execute  mate-terminal -x
        kitty --  alacritty -e  foot --  xterm -e
    } {
        set executable [auto_execok $name]
        if {[llength $executable]} {return [list {*}$executable $flag]}
    }
    return {}
}

proc updateCleanupButtons {} {
    global cleanupPlan
    set selection [.cleanup.list.items curselection]
    set verified [expr {[llength $selection] && $cleanupPlan eq [cleanupCommand]}]
    .cleanup.actions.preview state [expr {[llength $selection] ? "!disabled" : "disabled"}]
    .cleanup.actions.copy state [expr {$verified ? "!disabled" : "disabled"}]
    .cleanup.actions.terminal state [expr {$verified &&
        [llength [cleanupTerminal]] ? "!disabled" : "disabled"}]
}

proc cleanupSelectionChanged {} {
    global cleanupPlan cleanupStatus
    set cleanupPlan {}
    if {[winfo exists .cleanup.details]} {destroy .cleanup.details}
    set cleanupStatus "Проверьте состав и объём выбранных пакетов."
    updateCleanupButtons
}

proc previewCleanup {} {
    global cleanupStatus cleanupPlan
    set selected [cleanupCommand]
    set cleanupPlan {}
    updateCleanupButtons
    if {[catch {open [list | {*}[lreplace $selected 2 2 --preview] 2>@1] r} channel]} {
        set cleanupStatus $channel
        return
    }
    set cleanupStatus "Проверяю выбранные пакеты…"
    fconfigure $channel -encoding utf-8 -blocking 0
    fileevent $channel readable [list readCleanupPreview $channel $selected {}]
}

proc readCleanupPreview {channel selected captured} {
    global cleanupStatus cleanupPlan
    append captured [read $channel]
    if {![eof $channel]} {
        fileevent $channel readable [list readCleanupPreview $channel $selected $captured]
        return
    }
    fileevent $channel readable {}
    fconfigure $channel -blocking 1
    set failed [catch {close $channel} error]
    if {![winfo exists .cleanup] || $selected ne [cleanupCommand]} {return}
    if {!$failed} {set cleanupPlan $selected}
    set captured [string trim $captured]
    if {!$failed} {
        if {[winfo exists .cleanup.details]} {destroy .cleanup.details}
        frame .cleanup.details -background "#eef3f9"
        listbox .cleanup.details.lines -height 4 -background "#ffffff" -foreground "#152d46" \
            -exportselection 0 -yscrollcommand {.cleanup.details.scroll set}
        ttk::scrollbar .cleanup.details.scroll -command {.cleanup.details.lines yview}
        pack .cleanup.details.scroll -side right -fill y
        pack .cleanup.details.lines -side left -fill both -expand 1
        set lines [split $captured "\n"]
        .cleanup.details.lines insert end {*}[lrange $lines 0 end-1]
        pack .cleanup.details -before .cleanup.status -fill x -padx 22 -pady {8 0}
        set captured [lindex $lines end]
    }
    set cleanupStatus [expr {$captured eq "" ? $error : $captured}]
    updateCleanupButtons
}

proc cleanupCommand {} {
    global env
    set list .cleanup.list.items
    set args {}
    foreach index [$list curselection] {
        lappend args [lindex [$list get $index] 0]
    }
    return [list $env(SYSTEMCARE_EXECUTABLE) cleanup --remove {*}$args]
}
proc copyCleanupCommand {} {
    global cleanupStatus
    set parts {}
    foreach word [cleanupCommand] {
        lappend parts "'[string map [list ' {'\''}] $word]'"
    }
    clipboard clear
    clipboard append [join $parts]
    set cleanupStatus "Команда скопирована. Выполните её в терминале и проверьте план удаления."
}

proc runCleanupTerminal {} {
    global cleanupStatus
    if {[catch {exec {*}[cleanupTerminal] {*}[cleanupCommand] &} message]} {
        set cleanupStatus $message
    }
}

proc showHelp {} {launch {--help}}

set activeJob {}
set activeGroup {}
set activePartial {}
set activeDependency {}
set cancelled 0

proc locateTool {name} {
    foreach dir {/usr/bin /usr/sbin /bin /sbin} {
        if {[file executable $dir/$name] && [file isfile $dir/$name]} {return $dir/$name}
    }
    return ""
}

proc launch {arguments} {
    global env
    appendReport "\n$ systemcare [join $arguments]\n"
    startJob [list $env(SYSTEMCARE_EXECUTABLE) {*}$arguments] check $arguments
}

proc startJob {command mode arguments} {
    global status controls activeJob activeGroup activePartial activeDependency cancelled
    if {$activeJob ne ""} {return}
    set wrapper {}
    set activeGroup {}
    if {$mode ne "install" && [locateTool setsid] ne "" && [locateTool kill] ne ""} {
        set wrapper [list [locateTool setsid]]
    }
    if {[catch {open [list | {*}$wrapper [locateTool env] SYSTEMCARE_GUI_JOB=1 {*}$command 2>@1] r} channel]} {
        set status "Не удалось запустить операцию"
        appendReport "$channel\n"
        return
    }
    set activeJob $channel
    if {[llength $wrapper]} {set activeGroup [lindex [pid $channel] 0]}
    set activePartial {}
    set activeDependency {}
    set cancelled 0
    set status [expr {$mode eq "install" ? "Устанавливается пакет…" : "Выполняется проверка…"}]
    foreach control $controls {$control state disabled}
    if {$activeGroup ne ""} {setStopEnabled 1}
    fconfigure $channel -encoding utf-8 -blocking 0
    fileevent $channel readable [list readReport $channel $mode $arguments]
}

proc cancelJob {} {
    global activeJob activeGroup cancelled status
    if {$activeJob eq "" || $activeGroup eq "" || $cancelled} {return}
    if {[catch {exec [locateTool kill] -TERM -- -$activeGroup} message]} {
        set status "Не удалось остановить проверку"
        appendReport "$message\n"
        return
    }
    set cancelled 1
    set status "Остановка проверки…"
    setStopEnabled 0
    after 2000 [list killRemaining $activeJob $activeGroup]
}

proc killRemaining {job group} {
    global activeJob activeGroup cancelled
    if {$cancelled && $job eq $activeJob && $group eq $activeGroup} {
        catch {exec [locateTool kill] -KILL -- -$group}
    }
}

proc readReport {channel mode arguments} {
    global status controls env activeJob activeGroup activePartial activeDependency cancelled
    while {[gets $channel line] >= 0} {
        if {[regexp {^@systemcare:partial:([0-9]+-[0-9]+)$} $line -> id]} {
            set activePartial $id
        } elseif {[regexp {^@systemcare:dependency:([a-z0-9_]+)$} $line -> tool]} {
            set activeDependency $tool
        } else {
            if {!$cancelled && $mode eq "check" && [lindex $arguments 0] eq "full" &&
                [regexp {^=== (.+) ===$} $line -> stage]} {
                set status $stage
            }
            appendReport "$line\n"
        }
    }
    if {![eof $channel]} {return}
    fileevent $channel readable {}
    fconfigure $channel -blocking 1
    set failed [catch {close $channel} message options]
    set activeJob {}
    if {$cancelled && $activeGroup ne ""} {
        catch {exec [locateTool kill] -KILL -- -$activeGroup}
    }
    set activeGroup {}
    setStopEnabled 0
    foreach control $controls {$control state !disabled}
    if {$cancelled} {
        set status "Проверка отменена"
        if {$activePartial ne ""} {
            catch {exec $env(SYSTEMCARE_EXECUTABLE) reports --finish-cancelled $activePartial 2>@1} saved
            appendReport "$saved\n"
        }
    } elseif {$mode eq "install"} {
        if {$failed} {
            set errorCode [dict get $options -errorcode]
            if {[lindex $errorCode 0] eq "CHILDSTATUS" && [lindex $errorCode 2] eq "126"} {
                set status "Установка отменена при запросе прав."
            } else {
                set status "Установка не завершилась. Подробности в журнале."
            }
        } else {
            launch $arguments
        }
    } elseif {$failed} {
        set status "Проверка завершилась с замечаниями. Подробности в журнале."
        if {$activeDependency ne ""} {offerDependency $activeDependency $arguments}
    } else {
        set status "Готово"
        if {$activeDependency ne ""} {offerDependency $activeDependency $arguments}
    }
}

proc offerDependency {tool arguments} {
    global env status
    set operation [lindex $arguments 0]
    set allowed [dict create smart {smartctl} health {smartctl} memory {memtester} filesystem {btrfs xfs_scrub e2fsck}]
    if {![dict exists $allowed $operation] || $tool ni [dict get $allowed $operation]} {return}
    if {[catch {exec $env(SYSTEMCARE_EXECUTABLE) dependency-plan $tool} plan]} {
        appendReport "$plan\n"
        return
    }
    if {$plan eq ""} {return}
    set command [split $plan "\n"]
    if {[llength $command] < 3 || ![file isfile [lindex $command 0]]} {return}
    set auth {}
    set uid unknown
    catch {set uid [exec [locateTool id] -u]}
    if {$uid ne "0"} {
        set pkexec [locateTool pkexec]
        if {$pkexec eq ""} {
            set status "Для установки из окна нужен агент polkit. Команда есть в журнале."
            return
        }
        set auth [list $pkexec --disable-internal-agent]
    }
    set package [lindex $command end]
    set reply [tk_messageBox -parent . -title "Установить зависимость" -type yesno -default no \
        -message "Установить пакет $package и повторить проверку?" \
        -detail "Понадобятся права администратора.\n[join $command { }]" -icon question]
    if {$reply ne "yes"} {
        set status "Установка отменена"
        return
    }
    appendReport "\nУстановка $package\n"
    startJob [list {*}$auth {*}$command] install $arguments
}

proc closeApplication {} {
    global activeJob activeGroup status
    if {$activeJob ne "" && $activeGroup eq ""} {
        set status "Дождитесь завершения текущей операции."
        return
    }
    if {$activeJob ne ""} {
        cancelJob
        after 100 closeApplication
        return
    }
    destroy .
}
wm protocol . WM_DELETE_WINDOW closeApplication

bind .body.bar <Configure> {after idle placeCard}
bind .body.report <Configure> {after idle placeCard}

buildCompactMenu
appendReport "Выберите проверку. Результат и замечания появятся здесь.\n"
# Measure the wide layout before wrapping labels or hiding the sidebar.
update idletasks
set titleWidth [font measure TitleFont [.body.title cget -text]]
set wideBodyWidth [expr {max([winfo reqwidth .body.bar] + 76, $titleWidth + 52)}]
set wideMinWidth [expr {max(round(760 * $scale), [winfo reqwidth .nav] + 12 + $wideBodyWidth)}]
set wideMinHeight [expr {max(round(470 * $scale), [winfo reqheight .nav] + 24)}]
set compactMinWidth [expr {max(190, [winfo reqwidth .body.bar.actions] + [winfo reqwidth .body.bar.export] + 20)}]
wm minsize . [expr {min($screenWidth, $compactMinWidth)}] [expr {min($screenHeight, 210)}]
bind . <Configure> {if {"%W" eq "."} {layoutWindow %w %h}}
layoutWindow $width $height
wm deiconify .
focus [expr {$windowLayout eq "compact" ? ".body.bar.actions" : ".nav.check"}]




















