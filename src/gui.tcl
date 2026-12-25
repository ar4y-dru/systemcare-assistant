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
font create JournalTitleFont -family $family -size 11 -weight bold
font create JournalBodyFont -family $family -size 10
font create JournalTechFont -family "DejaVu Sans Mono" -size 9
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
ttk::style configure CheckList.TButton -padding {15 11} -anchor w -borderwidth 0 \
    -relief flat -background "#ffffff" -foreground "#17324d"
ttk::style map CheckList.TButton \
    -background [list active "#edf6ff" pressed "#e1efff" disabled "#ffffff"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure CheckListPrimary.TButton -padding {15 11} -anchor w -borderwidth 0 \
    -relief flat -background "#f2f8ff" -foreground "#14558c" -font SectionFont
ttk::style map CheckListPrimary.TButton \
    -background [list active "#e4f2ff" pressed "#d7eaff" disabled "#f2f8ff"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure JournalTool.TButton -padding {8 4} -background "#f4f7fb" \
    -foreground "#21486d" -borderwidth 0 -relief flat
ttk::style map JournalTool.TButton \
    -background [list active "#e6f1fc" pressed "#d7e8f9" disabled "#f4f7fb"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure JournalFilter.TButton -padding {7 4} -background "#f4f7fb" \
    -foreground "#36536f" -borderwidth 0 -relief flat
ttk::style map JournalFilter.TButton \
    -background [list active "#e6f1fc" pressed "#d7e8f9" disabled "#f4f7fb"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure Current.JournalFilter.TButton -padding {7 4} -background "#dcecff" \
    -foreground "#0d4d80" -borderwidth 0 -relief flat
ttk::style map Current.JournalFilter.TButton \
    -background [list active "#d1e6ff" pressed "#c3dcf8"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure Compact.JournalTool.TButton -padding {5 3} -font CompactFont \
    -background "#f4f7fb" -foreground "#21486d" -borderwidth 0 -relief flat
ttk::style map Compact.JournalTool.TButton \
    -background [list active "#e6f1fc" pressed "#d7e8f9" disabled "#f4f7fb"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure Compact.JournalFilter.TButton -padding {4 3} -font CompactFont \
    -background "#f4f7fb" -foreground "#36536f" -borderwidth 0 -relief flat
ttk::style map Compact.JournalFilter.TButton \
    -background [list active "#e6f1fc" pressed "#d7e8f9" disabled "#f4f7fb"] \
    -foreground [list disabled "#8294a6"]
ttk::style configure Compact.Current.JournalFilter.TButton -padding {4 3} -font CompactFont \
    -background "#dcecff" -foreground "#0d4d80" -borderwidth 0 -relief flat
ttk::style map Compact.Current.JournalFilter.TButton \
    -background [list active "#d1e6ff" pressed "#c3dcf8"] \
    -foreground [list disabled "#8294a6"]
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
set progressStage "Подготовка"
set progressValue 0
set progressHideToken 0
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
ttk::button .body.tools.find -style JournalTool.TButton -text "Найти" -command findNext
frame .body.tools.filters -background "#ffffff"
ttk::button .body.tools.filters.all -style Current.JournalFilter.TButton -text "Все" \
    -command {setReportFilter all}
ttk::button .body.tools.filters.errors -style JournalFilter.TButton -text "Ошибки" \
    -command {setReportFilter errors}
ttk::button .body.tools.filter -style JournalFilter.TButton -text "Замечания" \
    -command toggleRemarksFilter
ttk::button .body.tools.copy -style JournalTool.TButton -text "Копировать описание" \
    -command copyDescription
ttk::button .body.tools.save -style JournalTool.TButton -text "Экспорт…" -command exportReport
set toolsLayout ""
proc journalToolWidgets {} {
    return {query find filters filter copy save}
}
proc layoutTools {width} {
    global toolsLayout
    set requested 34
    foreach widget [journalToolWidgets] {
        incr requested [winfo reqwidth .body.tools.$widget]
    }
    set layout [expr {$width >= 560 && $width >= $requested ? "wide" : "compact"}]
    if {$::windowLayout eq "compact"} {set layout minimal}
    if {$toolsLayout eq $layout} {return}
    set toolsLayout $layout
    foreach widget [journalToolWidgets] {grid forget .body.tools.$widget}
    foreach child {all errors} {grid forget .body.tools.filters.$child}
    foreach column {0 1 2 3 4 5 6} {grid columnconfigure .body.tools $column -weight 0}
    grid columnconfigure .body.tools 0 -weight 1
    grid .body.tools.query -row 0 -column 0 -sticky ew -padx {4 2}
    grid .body.tools.find -row 0 -column 1 -padx {4 2}
    if {$layout eq "minimal"} {
        # В узком окне оставляем только основной фильтр, чтобы не обрезать поиск.
        grid .body.tools.filter -row 1 -column 0 -columnspan 2 -sticky ew -padx {4 2} -pady {4 0}
    } elseif {$layout eq "compact"} {
        grid .body.tools.filters -row 1 -column 0 -sticky w -padx {4 2} -pady {4 0}
        grid .body.tools.filter -row 1 -column 1 -padx {2 2} -pady {4 0}
        grid .body.tools.copy -row 1 -column 2 -sticky e -padx {4 2} -pady {4 0}
        grid .body.tools.save -row 1 -column 3 -sticky e -padx {4 2} -pady {4 0}
    } else {
        grid .body.tools.filters -row 0 -column 2 -padx {8 2}
        grid .body.tools.filter -row 0 -column 3 -padx {2 2}
        grid .body.tools.copy -row 0 -column 4 -padx {4 2}
        grid .body.tools.save -row 0 -column 5 -padx {4 8}
    }
    grid .body.tools.filters.all -row 0 -column 0 -sticky w
    grid .body.tools.filters.errors -row 0 -column 1 -sticky w -padx {2 0}
}
layoutTools $width
bind .body.tools <Configure> {layoutTools %w}
pack .body.tools -fill x -padx 38 -pady {0 6}
bind .body.tools.query <Return> {findNext; break}
bind . <Control-f> {focusSearch; break}
set reportFilter "all"

proc showProgress {percent stage} {
    incr ::progressHideToken
    set token $::progressHideToken
    if {$percent < 0} {set percent 0}
    if {$percent > 100} {set percent 100}
    set ::progressValue $percent
    set ::progressStage [format "%s · %d%%" $stage $percent]
    .body.progress.bar configure -style Drive.Progress.Horizontal.TProgressbar
    if {[winfo manager .body.progress] eq ""} {
        pack .body.progress -before .body.report -fill x
    }
    if {$::windowLayout eq "compact"} {
        if {[winfo manager .body.progress] ne ""} {
            pack configure .body.progress -padx 6 -pady {0 4}
        }
    } else {
        if {[winfo manager .body.progress] ne ""} {
            pack configure .body.progress -padx 38 -pady {0 6}
        }
    }
    return $token
}

proc hideProgress {token} {
    if {$token != $::progressHideToken} {return}
    pack forget .body.progress
}

proc finishProgress {text} {
    set token [showProgress 100 $text]
    .body.progress.bar configure -style Drive.Done.Progress.Horizontal.TProgressbar
    after 1600 [list hideProgress $token]
}

proc failProgress {text} {
    set token [showProgress 100 $text]
    .body.progress.bar configure -style Drive.Error.Progress.Horizontal.TProgressbar
    after 2400 [list hideProgress $token]
}

proc abortProgress {text} {
    set token [showProgress 0 $text]
    .body.progress.bar configure -style Drive.Aborted.Progress.Horizontal.TProgressbar
    after 1600 [list hideProgress $token]
}


frame .body.report -background "#ffffff"
text .body.report.text -font ReportFont -background "#ffffff" \
    -foreground "#152d46" -relief flat -padx 14 -pady 12 -wrap word \
    -highlightthickness 0 -borderwidth 0 -width 42 -height 8 -state disabled -yscrollcommand {.body.report.scroll set}
ttk::scrollbar .body.report.scroll -orient vertical -command {.body.report.text yview}
pack .body.report.scroll -side right -fill y
pack .body.report.text -side left -fill both -expand 1

ttk::style configure Drive.Progress.Horizontal.TProgressbar -thickness 12     -background "#3f8fd8" -troughcolor "#e6eef7" -bordercolor "#d3dfeb"     -lightcolor "#8bc3f5" -darkcolor "#2b6da9"
ttk::style configure Drive.Done.Progress.Horizontal.TProgressbar -thickness 12     -background "#2f9e63" -troughcolor "#e6f4eb" -bordercolor "#c9e6d4"     -lightcolor "#7fd2a1" -darkcolor "#217449"
ttk::style configure Drive.Error.Progress.Horizontal.TProgressbar -thickness 12     -background "#c74f4f" -troughcolor "#f8e8e8" -bordercolor "#e8caca"     -lightcolor "#e99090" -darkcolor "#943737"
ttk::style configure Drive.Aborted.Progress.Horizontal.TProgressbar -thickness 12     -background "#7b8794" -troughcolor "#eef1f4" -bordercolor "#d8dee5"     -lightcolor "#b0bac5" -darkcolor "#59636e"
frame .body.progress -background "#eef3f9"
label .body.progress.label -textvariable progressStage -anchor w -width 1     -background "#eef3f9" -foreground "#284a68"
ttk::progressbar .body.progress.bar -style Drive.Progress.Horizontal.TProgressbar     -orient horizontal -mode determinate -maximum 100 -variable progressValue
grid columnconfigure .body.progress 0 -weight 1
grid .body.progress.label -row 0 -column 0 -sticky ew -pady {0 4}
grid .body.progress.bar -row 1 -column 0 -sticky ew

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
set diagnoseProfiles {
    quick {Быстрая диагностика}
    storage {Накопители и файловые системы}
    boot {Загрузка и ядро}
    full {Полная диагностика}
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
        if {[winfo manager .body.progress] ne ""} {
            pack configure .body.progress -padx 6 -pady {0 4}
        }
        pack configure .body.footer -padx 6 -pady 5
        .body.report.text configure -font CompactReportFont -padx 8 -pady 6
        .body.footer.status configure -font CompactFont
        .body.footer.stop configure -style Footer.Compact.TButton
        .body.tools.query configure -font CompactFont -width 10
        .body.tools.find configure -style Compact.JournalTool.TButton
        .body.tools.copy configure -style Compact.JournalTool.TButton
        .body.tools.save configure -style Compact.JournalTool.TButton
        setReportFilter $::reportFilter
        if {[string match .nav.* $focused] || $focused in {.body.bar.copy .body.bar.more .body.tools.copy .body.tools.save}} {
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
        if {[winfo manager .body.progress] ne ""} {
            pack configure .body.progress -padx 38 -pady {0 6}
        }
        pack configure .body.footer -padx 24 -pady 8
        .body.report.text configure -font ReportFont -padx 14 -pady 12
        .body.footer.status configure -font TkDefaultFont
        .body.footer.stop configure -style Footer.Quiet.TButton
        .body.tools.query configure -font TkDefaultFont -width 19
        .body.tools.find configure -style JournalTool.TButton
        .body.tools.copy configure -style JournalTool.TButton
        .body.tools.save configure -style JournalTool.TButton
        setReportFilter $::reportFilter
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
        {Структурированная диагностика} openDiagnose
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

set journalEntries {}
set journalEntrySeq 0
set journalDescriptions [dict create]
set activeOutput ""
set activeCommand {}
set activeMode check

proc appendReport {value} {
    set report .body.report.text
    $report configure -state normal
    $report insert end $value
    $report see end
    $report configure -state disabled
}

proc filterFrom {start} {
    applyJournalFilter
}

proc filterReport {} {
    applyJournalFilter
}

proc journalToolStyle {kind active} {
    set compact [expr {$::windowLayout eq "compact"}]
    if {$kind eq "filter"} {
        if {$active} {
            return [expr {$compact ? "Compact.Current.JournalFilter.TButton" : "Current.JournalFilter.TButton"}]
        }
        return [expr {$compact ? "Compact.JournalFilter.TButton" : "JournalFilter.TButton"}]
    }
    return [expr {$compact ? "Compact.JournalTool.TButton" : "JournalTool.TButton"}]
}

proc toggleRemarksFilter {} {
    global reportFilter
    setReportFilter [expr {$reportFilter eq "remarks" ? "all" : "remarks"}]
}

proc setReportFilter {mode} {
    global reportFilter
    if {$mode ni {all remarks errors}} {set mode all}
    set reportFilter $mode
    if {[winfo exists .body.tools.filters.all]} {
        .body.tools.filters.all configure -style [journalToolStyle filter [expr {$mode eq "all"}]]
        .body.tools.filter configure -style [journalToolStyle filter [expr {$mode eq "remarks"}]]
        .body.tools.filters.errors configure -style [journalToolStyle filter [expr {$mode eq "errors"}]]
    }
    applyJournalFilter
}

proc applyJournalFilter {} {
    global reportFilter journalEntries
    if {![winfo exists .body.report.text]} {return}
    set report .body.report.text
    foreach entry $journalEntries {
        set id [dict get $entry id]
        set severity [dict get $entry severity]
        set range [$report tag ranges $id]
        if {[llength $range] < 2} {continue}
        set show [expr {
            $reportFilter eq "all" ||
            ($reportFilter eq "remarks" && $severity in {warning error}) ||
            ($reportFilter eq "errors" && $severity eq "error")
        }]
        set hidden hidden$id
        $report tag configure $hidden -elide [expr {$show ? 0 : 1}]
        if {$show} {
            $report tag remove $hidden {*}$range
        } else {
            $report tag add $hidden {*}$range
        }
    }
}

proc journalOperationTitle {arguments mode output} {
    if {$mode eq "install"} {return "Установка зависимости"}
    set operation [lindex $arguments 0]
    if {$operation eq "diagnose"} {
        return "Структурированная диагностика: [diagnoseProfileLabel [lindex $arguments 1]]"
    }
    if {$operation eq "smart"} {
        set devices {}
        foreach line [split $output "\n"] {
            if {[regexp {^SMART (/dev/\S+)} $line -> device] && $device ni $devices} {
                lappend devices $device
            }
        }
        if {[llength $devices] == 1} {return "SMART [lindex $devices 0]"}
        if {[llength $devices] > 1} {return "SMART накопителей ([llength $devices])"}
    }
    switch -- $operation {
        check {return "Быстрая проверка"}
        battery {return "Батарея и питание"}
        smart {return "SMART накопителей"}
        events {return "События ядра"}
        kernel {return "Обновления ядра"}
        full {return "Полная диагностика"}
        integrity {return "Целостность пакетов"}
        filesystem {return "Файловая система"}
        memory {return "Тест оперативной памяти"}
        health {return "История замеров батареи и дисков"}
        boot {return "Загрузка и системные службы"}
        support {return "Отчёт для поддержки"}
        --help {return "Команды терминала"}
        default {return "SystemCare"}
    }
}

proc journalUsefulLines {output} {
    set lines {}
    foreach raw [split $output "\n"] {
        set line [string trim $raw]
        if {$line eq "" || [string match @systemcare:* $line]} {continue}
        set first [string index $line 0]
        if {$first eq "\{" || $first eq "\}" || $first eq "\[" || $first eq "\]" || $first eq "\""} {continue}
        if {[string length $line] > 220} {set line "[string range $line 0 216]…"}
        lappend lines $line
    }
    return $lines
}

proc hasPrivilegeIssue {output} {
    set lower [string tolower $output]
    foreach marker { "нет прав" "недостаточно прав" "permission denied" "operation not permitted" "not authorized" "authentication agent" "запрос прав администратора" } {
        if {[string first $marker $lower] >= 0} {return 1}
    }
    return 0
}

proc journalSmartSummary {output} {
    if {[string first "Не найден агент подтверждения polkit" $output] >= 0} {
        return "SMART требует прав администратора, но агент подтверждения polkit не найден. Запустите агент или выполните команду через sudo."
    }
    if {[string first "Запрос прав администратора отклонён" $output] >= 0} {
        return "Пользователь отменил запрос прав администратора. SMART не проверен."
    }
    set messages {}
    foreach {all message} [regexp -all -inline { "string"[ \t]*:[ \t]*"([^"]*)"} $output] {
        if {$message eq ""} {continue}
        if {[string first "Permission denied" $message] >= 0} {
            set message "Нет прав доступа к устройству."
        } elseif {[string first "Operation not permitted" $message] >= 0} {
            set message "Операция с устройством запрещена системой."
        } elseif {[string first "failed" $message] >= 0 && [string first "open device" $message] >= 0} {
            set message "Не удалось открыть устройство."
        }
        if {$message ni $messages} {lappend messages $message}
    }
    if {[llength $messages]} {return [join [lrange $messages 0 2] "\n"]}
    return "SMART не смог прочитать данные накопителя. Подробности доступны ниже."
}

proc absentBatteryLine {line} {
    if {[string first {[battery.unavailable]} $line] != 0} {return 0}
    return [expr {[string first "Батарея в системе не обнаружена" $line] >= 0 ||
                  [string first "Батарея не обнаружена" $line] >= 0}]
}

proc absentBatteryReported {output} {
    foreach raw [split $output "\n"] {
        if {[absentBatteryLine [string trim $raw]]} {return 1}
    }
    return 0
}

proc journalSummary {arguments output exitStatus mode} {
    if {$mode eq "cancel"} {return "Операция отменена пользователем. Неполный результат сохранён в журнале."}
    set operation [lindex $arguments 0]
    set lines [journalUsefulLines $output]
    switch -- $operation {
        diagnose {
            set result "Диагностика завершена."
            set counts ""
            set findings {}
            foreach raw [split $output "\n"] {
                set line [string trim $raw]
                if {[regexp {^Итог диагностики: (.+)$} $line -> value]} {
                    set result "Итог: $value"
                }
                if {[string match "Проверок:*" $line]} {set counts $line}
                if {[regexp {^\[([^]]+)\] (.+)$} $line -> code message]} {
                    if {[absentBatteryLine $line]} {continue}
                    set detail [string trim $message]
                    if {$detail ne "" && [llength $findings] < 3} {
                        lappend findings "$code: $detail"
                    }
                }
            }
            if {$counts ne ""} {append result "\n$counts"}
            if {[llength $findings]} {append result "\nЗамечания:\n[join $findings "\n"]"}
            return $result
        }
        smart {return [journalSmartSummary $output]}
        full {
            set index [lsearch -exact $lines "=== Итоги ==="]
            if {$index >= 0} {
                set findings {}
                foreach line [lrange $lines [expr {$index + 1}] end] {
                    if {[string first ": выполнено" $line] < 0} {lappend findings $line}
                }
                if {[llength $findings]} {
                    return "Есть этапы, требующие внимания:\n[join [lrange $findings 0 4] "\n"]"
                }
                return "Все этапы полной диагностики завершены без замечаний."
            }
        }
        integrity {
            foreach line $lines {
                if {[string first "Записей об отклонениях" $line] >= 0 ||
                    [string first "отклонений не найдено" $line] >= 0 ||
                    [string first "Часть данных недоступна" $line] >= 0} {
                    return $line
                }
            }
        }
        filesystem {
            foreach line $lines {
                if {[string first "Корневая файловая система" $line] >= 0 ||
                    [string first "Файловая система" $line] >= 0 ||
                    [string first "Свободно" $line] >= 0} {
                    return $line
                }
            }
        }
        health {
            set saved [expr {[string first "Замер сохранён." $output] >= 0}]
            set devices 0
            foreach line $lines {
                if {[regexp {^=== .+ ===$} $line]} {incr devices}
            }
            if {$saved && $devices} {return "Замер сохранён. Устройств в выборке: $devices."}
            if {$saved} {return "Замер сохранён."}
        }
        events {
            if {$exitStatus == 0 && [llength $lines]} {
                return "Предупреждения и ошибки ядра за период выведены. Подробности — в технических данных."
            }
        }
        --help {return "Справочник команд и параметров SystemCare открыт ниже."}
    }
    if {![llength $lines]} {return "Операция завершена без вывода."}
    if {[expr {$exitStatus != 0}]} {return [lindex $lines end]}
    return [join [lrange $lines [expr {max(0, [llength $lines] - 3)}] end] "\n"]
}

proc diagnosticFindingCodes {output} {
    set codes {}
    foreach raw [split $output "\n"] {
        set line [string trim $raw]
        if {[regexp {^\[([^]]+)\]} $line -> code] &&
            [regexp {^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_]*)+$} $code] &&
            $code ni $codes} {
            lappend codes $code
        }
    }
    return $codes
}

proc appendDiagnosticAction {actionsVar label command} {
    upvar 1 $actionsVar actions
    foreach action $actions {
        if {[lindex $action 1] eq $command} {return}
    }
    lappend actions [list $label $command]
}

proc diagnosticActions {arguments output} {
    set profile [lindex $arguments 1]
    if {$profile ni {quick storage boot full}} {set profile quick}
    set actions {}
    set needsRetry 0
    set needsSupport 0
    foreach code [diagnosticFindingCodes $output] {
        if {$code eq "battery.unavailable" && [absentBatteryReported $output]} {continue}
        set parts [split $code .]
        set check [lindex $parts 0]
        set suffix [join [lrange $parts 1 end] .]
        switch -- $check {
            integrity {
                # Целостность пакетов не исправляется очисткой пакетов.
            }
            filesystem {
                if {$suffix eq "findings"} {
                    appendDiagnosticAction actions "Проверить структуру ФС" scrub
                }
            }
            battery -
            smart {
                appendDiagnosticAction actions "Открыть батарею и диски" health
            }
            boot -
            events {
                appendDiagnosticAction actions "Открыть отчёт о загрузке" boot
            }
            kernel {
                # Обновления ядра не устанавливаются из диагностики автоматически.
                if {$code ne "kernel.updates_available"} {set needsRetry 1}
            }
            default {set needsRetry 1}
        }
        if {$suffix in {unavailable partial failed start_failed invalid_output} ||
            [string match *_unavailable $suffix]} {
            set needsRetry 1
        }
        if {$code ne "kernel.updates_available"} {set needsSupport 1}
    }
    if {$needsRetry} {
        appendDiagnosticAction actions "Повторить диагностику" "diagnose:$profile"
    }
    if {$needsSupport} {
        appendDiagnosticAction actions "Собрать пакет для поддержки" support
    }
    return $actions
}

proc diagnosticGuidance {output} {
    set notes {}
    foreach code [diagnosticFindingCodes $output] {
        if {$code eq "kernel.updates_available"} {
            lappend notes "Обновления ядра устанавливайте штатным способом вручную: SystemCare не устанавливает их автоматически."
        } elseif {$code eq "smart.failure"} {
            lappend notes "Сначала сохраните резервную копию данных: SystemCare не изменяет накопители."
        }
    }
    return [join [lsort -unique $notes] " "]
}

proc runJournalAction {command} {
    global activeJob status
    if {$activeJob ne ""} {
        set status "Дождитесь завершения текущей операции."
        return
    }
    if {$command eq "cleanup"} {
        openCleanup
    } elseif {$command eq "scrub"} {
        openScrub
    } elseif {$command eq "health"} {
        launch {health}
    } elseif {$command eq "boot"} {
        launch {boot}
    } elseif {$command eq "support"} {
        openSupport
    } elseif {[string match "diagnose:*" $command]} {
        set profile [string range $command 9 end]
        if {$profile ni {quick storage boot full}} {return}
        launch [list diagnose $profile]
    } else {
        set status "Безопасный сценарий недоступен."
    }
}

proc journalSeverity {output exitStatus mode} {
    if {$mode eq "cancel"} {return warning}
    if {[string first "Итог диагностики:" $output] >= 0} {
        if {$exitStatus == 0} {return ok}
        if {$exitStatus in {1 3}} {return warning}
        return error
    }
    if {$exitStatus == 3} {return warning}
    if {$exitStatus != 0} {return error}
    set cleanPattern {не найдено|не обнаружено|отклонений нет|замечаний нет}
    if {[regexp -nocase {ошиб|замечани|предупрежд|warning|error|недоступ|пропущ|неполн|отклонени|не удалось} $output] &&
        ![regexp -nocase $cleanPattern $output]} {
        return warning
    }
    return ok
}

proc journalBadge {severity} {
    switch -- $severity {
        error {return "✕ Ошибка"}
        warning {return "⚠ Требует внимания"}
        default {return "✓ Готово"}
    }
}

proc renderJournalEntry {arguments output exitStatus failed {mode check}} {
    global journalEntries journalEntrySeq journalDescriptions reportFilter
    set report .body.report.text
    if {[$report get 1.0 end-1c] eq ""} {
        set journalEntries {}
        set journalEntrySeq 0
        set journalDescriptions [dict create]
    }
    incr journalEntrySeq
    set id entry$journalEntrySeq
    set techTag tech$journalEntrySeq
    set toggleTag toggle$journalEntrySeq
    set toggleOpenTag toggleOpen$journalEntrySeq
    set toggleClosedTag toggleClosed$journalEntrySeq
    set severity [journalSeverity $output $exitStatus $mode]
    if {$failed && $severity eq "ok"} {set severity error}
    set title [journalOperationTitle $arguments $mode $output]
    set summary [journalSummary $arguments $output $exitStatus $mode]
    if {$summary eq ""} {set summary "Операция завершена."}
    set actions [diagnosticActions $arguments $output]
    set guidance [diagnosticGuidance $output]
    set description "$title\n$summary"
    if {[llength $actions]} {
        set actionLabels {}
        foreach action $actions {lappend actionLabels [lindex $action 0]}
        append description "\nБезопасные действия: [join $actionLabels { · }]"
    }
    if {$guidance ne ""} {append description "\n$guidance"}
    if {$exitStatus != 0} {append description "\nКод выхода: $exitStatus"}

    $report configure -state normal
    if {[$report index end-1c] ne "1.0"} {$report insert end "\n"}
    set entryStart [$report index end-1c]
    $report insert end "$title  ·  " [list $id head$id]
    $report insert end "[journalBadge $severity]\n" [list $id badge$id severity_$severity]
    $report insert end "$summary\n" [list $id body$id severity_$severity]
    set actionTags {}
    if {[llength $actions]} {
        $report insert end "Безопасные действия:  " [list $id body$id]
        set actionNumber 0
        foreach action $actions {
            if {$actionNumber > 0} {$report insert end "  ·  " [list $id body$id]}
            lassign $action label command
            set actionTag action${journalEntrySeq}_$actionNumber
            lappend actionTags [list $actionTag $command]
            $report insert end $label [list $id $actionTag]
            incr actionNumber
        }
        $report insert end "\n" [list $id body$id]
    }
    if {$guidance ne ""} {
        $report insert end "  $guidance\n" [list $id meta$id]
    }
    if {$exitStatus != 0} {
        $report insert end "Код выхода: $exitStatus\n" [list $id meta$id]
    }
    $report insert end "\n  ▸ Показать технические данные\n" \
        [list $id $toggleTag $toggleClosedTag]
    $report insert end "  ▴ Скрыть технические данные\n" \
        [list $id $toggleTag $toggleOpenTag]
    set technical "  $ systemcare [join $arguments { }]\n  Код выхода: $exitStatus\n  Технические данные:\n"
    if {[string trim $output] eq ""} {
        append technical "  Вывод отсутствует."
    } else {
        foreach line [split [string trimright $output "\n"] "\n"] {
            append technical "  $line\n"
        }
    }
    $report insert end $technical [list $id $techTag]
    set entryEnd [$report index end-1c]
    $report tag configure head$id -font JournalTitleFont -foreground "#163651" -spacing1 10
    $report tag configure badge$id -font JournalTitleFont
    $report tag configure body$id -font JournalBodyFont -foreground "#294a65" -lmargin1 2 -lmargin2 2
    $report tag configure meta$id -font JournalBodyFont -foreground "#6a7e91" -lmargin1 2
    $report tag configure severity_ok -foreground "#1d6c49"
    $report tag configure severity_warning -foreground "#8a5a00"
    $report tag configure severity_error -foreground "#9b2c2c"
    $report tag configure $toggleTag -foreground "#17649b" -underline 1 -lmargin1 2
    $report tag configure $toggleOpenTag -elide 1
    $report tag configure $toggleClosedTag -elide 0
    foreach actionInfo $actionTags {
        lassign $actionInfo actionTag command
        $report tag configure $actionTag -foreground "#17649b" -underline 1
        $report tag bind $actionTag <Button-1> [list runJournalAction $command]
        $report tag raise $actionTag
    }
    $report tag configure $techTag -font JournalTechFont -foreground "#52677d" -background "#f7f9fc" \
        -lmargin1 16 -lmargin2 16 -spacing1 4 -spacing3 4 -elide 1
    $report tag bind $toggleTag <Button-1> [list toggleJournalTech $journalEntrySeq]
    $report tag raise $toggleTag
    $report configure -state disabled
    lappend journalEntries [dict create id $id severity $severity start $entryStart end $entryEnd]
    dict set journalDescriptions $id $description
    applyJournalFilter
    $report see end
}

proc toggleJournalTech {sequence} {
    set report .body.report.text
    set techTag tech$sequence
    set toggleOpenTag toggleOpen$sequence
    set toggleClosedTag toggleClosed$sequence
    set open [expr {![$report tag cget $techTag -elide]}]
    $report configure -state normal
    $report tag configure $techTag -elide [expr {$open ? 1 : 0}]
    $report tag configure $toggleOpenTag -elide [expr {$open ? 1 : 0}]
    $report tag configure $toggleClosedTag -elide [expr {$open ? 0 : 1}]
    $report configure -state disabled
    set range [$report tag ranges $techTag]
    if {[llength $range] >= 2 && !$open} {$report see [lindex $range 0]}
}

proc journalIndexHidden {index} {
    set report .body.report.text
    foreach tag [$report tag names $index] {
        if {[string match hidden* $tag] || ([string match tech* $tag] && [$report tag cget $tag -elide])} {
            return 1
        }
    }
    return 0
}

proc findNext {} {
    set report .body.report.text
    set query [.body.tools.query get]
    if {$query eq ""} {return}
    set last [$report tag ranges hit]
    set from 1.0
    if {[llength $last]} {set from [lindex $last 1]}
    set result ""
    set length 0
    set searchFrom $from
    for {set attempt 0} {$attempt < 500} {incr attempt} {
        set found [$report search -nocase -count length -- $query $searchFrom end]
        if {$found eq ""} {break}
        if {![journalIndexHidden $found]} {
            set result $found
            break
        }
        set searchFrom "$found + [expr {max(1, $length)}] chars"
    }
    if {$result eq "" && $from ne "1.0"} {
        set searchFrom 1.0
        for {set attempt 0} {$attempt < 500} {incr attempt} {
            set found [$report search -nocase -count length -- $query $searchFrom $from]
            if {$found eq ""} {break}
            if {![journalIndexHidden $found]} {
                set result $found
                break
            }
            set searchFrom "$found + [expr {max(1, $length)}] chars"
        }
    }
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

proc currentJournalEntry {} {
    set report .body.report.text
    foreach index [list insert "insert -1c"] {
        if {[$report compare $index < 1.0]} {continue}
        foreach tag [$report tag names $index] {
            if {[regexp {^entry[0-9]+$} $tag]} {return $tag}
        }
    }
    return ""
}

proc copyDescription {} {
    global journalDescriptions status
    set report .body.report.text
    set selection [$report tag ranges sel]
    if {[llength $selection] >= 2} {
        set value [$report get [lindex $selection 0] [lindex $selection 1]]
    } else {
        set entry [currentJournalEntry]
        set value [expr {$entry ne "" && [dict exists $journalDescriptions $entry] ? [dict get $journalDescriptions $entry] : ""}]
        if {$value eq ""} {
            set value [$report get 1.0 end-1c]
        }
    }
    clipboard clear
    clipboard append [string trim $value]
    set status "Описание скопировано."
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

proc checkListRow {id caption command primary} {
    frame .checks.row_$id -background "#ffffff"
    set style [expr {$primary ? "CheckListPrimary.TButton" : "CheckList.TButton"}]
    ttk::button .checks.$id -style $style -text $caption -command $command
    pack .checks.$id -in .checks.row_$id -fill x -expand 1
    return .checks.$id
}

proc openChecks {} {
    if {[winfo exists .checks]} {raise .checks; return}
    toplevel .checks
    wm title .checks "Расширенные проверки"
    wm transient .checks .
    .checks configure -background "#eef3f9"
    wm resizable .checks 0 0
    label .checks.title -text "Расширенные проверки" -font SectionFont \
        -anchor w -background "#eef3f9" -foreground "#152d46"
    pack .checks.title -fill x -padx 20 -pady {16 10}
    frame .checks.list -background "#ffffff" -highlightthickness 1 \
        -highlightbackground "#d4e0ec" -highlightcolor "#d4e0ec"
    pack .checks.list -fill x -padx 20 -pady {0 12}
    foreach {id caption command} $::advancedChecks {
        set primary [expr {$id eq "full"}]
        checkListRow $id $caption [list launch $command] $primary
        pack .checks.row_$id -in .checks.list -fill x
    }
    checkListRow diagnose "Структурированная диагностика" {
        destroy .checks
        openDiagnose
    } 0
    pack .checks.row_diagnose -in .checks.list -fill x
    checkListRow scrub "Проверка структуры файловой системы" {
        destroy .checks
        openScrub
    } 0
    pack .checks.row_scrub -in .checks.list -fill x
    checkListRow reports "История проверок" {
        destroy .checks
        openReports
    } 0
    pack .checks.row_reports -in .checks.list -fill x
    checkListRow schedule "Расписание фоновых проверок" {
        destroy .checks
        openSchedule
    } 0
    pack .checks.row_schedule -in .checks.list -fill x
    checkListRow support "Отчёт для поддержки" {
        destroy .checks
        openSupport
    } 0
    pack .checks.row_support -in .checks.list -fill x
    ttk::button .checks.close -style JournalTool.TButton -text "Закрыть" -command {destroy .checks}
    pack .checks.close -anchor e -padx 20 -pady {0 14}
}

proc diagnoseProfileLabel {profile} {
    global diagnoseProfiles
    foreach {id label} $diagnoseProfiles {
        if {$id eq $profile} {return $label}
    }
    return "Диагностика"
}

proc openDiagnose {} {
    global diagnoseProfiles
    if {[winfo exists .diagnose]} {raise .diagnose; return}
    toplevel .diagnose
    wm title .diagnose "Структурированная диагностика"
    wm transient .diagnose .
    .diagnose configure -background "#eef3f9"
    wm resizable .diagnose 0 0
    label .diagnose.title -text "Выберите профиль диагностики" -font SectionFont \
        -anchor w -background "#eef3f9" -foreground "#152d46"
    pack .diagnose.title -fill x -padx 22 -pady {16 8}
    label .diagnose.summary -text "Отчёт покажет состояние выбранных подсистем, замечания и рекомендации. Полная диагностика может запросить права администратора." \
        -anchor w -justify left -wraplength 390 -background "#eef3f9" -foreground "#425971"
    pack .diagnose.summary -fill x -padx 22 -pady {0 10}
    set labels {}
    foreach {id label} $diagnoseProfiles {lappend labels $label}
    ttk::combobox .diagnose.profile -state readonly -values $labels -width 42
    .diagnose.profile current 0
    pack .diagnose.profile -fill x -padx 22 -pady {0 12}
    ttk::button .diagnose.start -style Primary.TButton -text "Запустить диагностику" -command {
        set ids {}
        foreach {id label} $::diagnoseProfiles {lappend ids $id}
        set profile [lindex $ids [.diagnose.profile current]]
        destroy .diagnose
        launch [list diagnose $profile]
    }
    ttk::button .diagnose.close -style Quiet.TButton -text "Закрыть" -command {destroy .diagnose}
    pack .diagnose.close .diagnose.start -side right -padx {0 10} -pady {0 16}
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
    wm title .support "Безопасный пакет для поддержки"
    wm transient .support .
    .support configure -background "#eef3f9"
    label .support.title -font SectionFont -text "Что включить в отчёт" -anchor w \
        -background "#eef3f9" -foreground "#152d46"
    pack .support.title -fill x -padx 22 -pady {16 8}
    label .support.summary -text "Версия приложения, окружение, итог последней диагностики и сохранённый структурированный отчёт. Чувствительные данные автоматически редактируются, но результат необходимо просмотреть перед публикацией." \
        -anchor w -justify left -wraplength 390 -background "#eef3f9" -foreground "#425971"
    pack .support.summary -fill x -padx 22 -pady {0 8}
    ttk::checkbutton .support.services -text "Сбойные службы (имена и состояния)" -variable supportServices
    ttk::checkbutton .support.errors -text "Ошибки загрузки (могут содержать пути и другие данные)" -variable supportErrors
    pack .support.services .support.errors -anchor w -padx 22 -pady {0 6}
    ttk::button .support.preview -style Primary.TButton -text "Собрать безопасный пакет" -command {
        set flags {}
        if {$supportServices} {lappend flags --failed-services}
        if {$supportErrors} {lappend flags --boot-errors}
        destroy .support
        openSupportPreview $flags
    }
    pack .support.preview -anchor e -padx 22 -pady {4 16}
}

proc openSupportPreview {flags} {
    global env supportFlags supportMessage supportChannel
    set supportFlags $flags
    set supportMessage "Собираю и редактирую пакет поддержки…"
    toplevel .supportPreview
    wm title .supportPreview "Предпросмотр безопасного пакета"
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
    ttk::button .supportPreview.save -style Primary.TButton -text "Сохранить JSON…" -command exportSupport
    .supportPreview.save state disabled
    ttk::button .supportPreview.close -style Quiet.TButton -text "Закрыть" -command {destroy .supportPreview}
    pack .supportPreview.close .supportPreview.save -side right -padx {0 10} -pady {0 14}
    set arguments [list support export --output - {*}$flags]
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
    set supportMessage [expr {$failed ? $error : "Пакет готов. Просмотрите содержимое перед отправкой."}]
    if {!$failed} {.supportPreview.save state !disabled}
}

proc exportSupport {} {
    global env supportFlags supportMessage
    set path [tk_getSaveFile -parent .supportPreview -title "Сохранить безопасный пакет" \
        -initialfile systemcare-support.json -defaultextension .json \
        -filetypes {{{Пакет поддержки JSON} {.json}} {{Все файлы} *}}]
    if {$path eq ""} {return}
    if {[catch {exec $env(SYSTEMCARE_EXECUTABLE) support export --output $path --force {*}$supportFlags 2>@1} error]} {
        set supportMessage "Не удалось сохранить пакет: $error"
    } else {
        set supportMessage "Безопасный пакет сохранён: $path"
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
    startJob [list $env(SYSTEMCARE_EXECUTABLE) {*}$arguments] check $arguments
}

proc startJob {command mode arguments} {
    global status controls activeJob activeGroup activePartial activeDependency cancelled
    global activeOutput activeCommand activeMode
    if {$activeJob ne ""} {return}
    set wrapper {}
    set activeGroup {}
    set activeOutput ""
    set activeCommand $arguments
    set activeMode $mode
    if {$mode ne "install" && [locateTool setsid] ne "" && [locateTool kill] ne ""} {
        set wrapper [list [locateTool setsid]]
    }
    if {[catch {open [list | {*}$wrapper [locateTool env] SYSTEMCARE_GUI_JOB=1 {*}$command 2>@1] r} channel]} {
        set status "Не удалось запустить операцию"
        renderJournalEntry $arguments $channel 1 1 $mode
        abortProgress "Операция не запущена"
        return
    }
    set activeJob $channel
    if {[llength $wrapper]} {set activeGroup [lindex [pid $channel] 0]}
    set activePartial {}
    set activeDependency {}
    set cancelled 0
    showProgress 1 [expr {$mode eq "install" ? "Установка пакета" : "Запуск проверки"}]
    set status [expr {$mode eq "install" ? "Устанавливается пакет…" : "Выполняется проверка…"}]
    foreach control $controls {$control state disabled}
    if {$activeGroup ne ""} {setStopEnabled 1}
    fconfigure $channel -encoding utf-8 -blocking 0
    fileevent $channel readable [list readReport $channel $mode $arguments]
}

proc jobExitStatus {failed options} {
    if {!$failed} {return 0}
    if {[dict exists $options -errorcode]} {
        set errorCode [dict get $options -errorcode]
        if {[lindex $errorCode 0] eq "CHILDSTATUS"} {
            set value [lindex $errorCode end]
            if {[string is integer -strict $value]} {return $value}
        }
    }
    return 1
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

proc handleProgressLine {line} {
    if {![regexp {^@systemcare:progress:([0-9]{1,3}):(.*)$} $line -> percent stage]} {
        return 0
    }
    if {$percent > 100} {set percent 100}
    showProgress $percent $stage
    set ::status [format "%s · %d%%" $stage $percent]
    return 1
}

proc readReport {channel mode arguments} {
    global status controls env activeJob activeGroup activePartial activeDependency cancelled
    global activeOutput activeCommand activeMode
    while {[gets $channel line] >= 0} {
        if {[regexp {^@systemcare:partial:([0-9]+-[0-9]+)$} $line -> id]} {
            set activePartial $id
        } elseif {[handleProgressLine $line]} {
            if {$cancelled} {set status "Остановка проверки…"}
        } elseif {[regexp {^@systemcare:dependency:([a-z0-9_]+)$} $line -> tool]} {
            set activeDependency $tool
        } else {
            if {!$cancelled && $mode eq "check" && [lindex $arguments 0] eq "full" &&
                [regexp {^=== (.+) ===$} $line -> stage]} {
                set status $stage
            }
            append activeOutput "$line\n"
        }
    }
    if {![eof $channel]} {return}
    fileevent $channel readable {}
    fconfigure $channel -blocking 1
    set failed [catch {close $channel} message options]
    set exitStatus [jobExitStatus $failed $options]
    set output $activeOutput
    set operationArguments $activeCommand
    set operationMode $activeMode
    set partial $activePartial
    set dependency $activeDependency
    set wasCancelled $cancelled

    set activeJob {}
    if {$wasCancelled && $activeGroup ne ""} {
        catch {exec [locateTool kill] -KILL -- -$activeGroup}
    }
    set activeGroup {}
    setStopEnabled 0
    foreach control $controls {$control state !disabled}

    if {$wasCancelled} {
        set status "Проверка отменена"
        if {$partial ne ""} {
            catch {exec $env(SYSTEMCARE_EXECUTABLE) reports --finish-cancelled $partial 2>@1} saved
            if {$saved ne ""} {append output "$saved\n"}
        }
        renderJournalEntry $operationArguments $output $exitStatus 1 cancel
        abortProgress "Проверка отменена"
    } elseif {$operationMode eq "install"} {
        renderJournalEntry $operationArguments $output $exitStatus $failed install
        if {$failed} {
            set errorCode {}
            if {[dict exists $options -errorcode]} {set errorCode [dict get $options -errorcode]}
            if {[lindex $errorCode 0] eq "CHILDSTATUS" && [lindex $errorCode 2] eq "126"} {
                set status "Установка отменена при запросе прав."
            } else {
                set status "Установка не завершилась. Подробности в журнале."
            }
            abortProgress "Установка не завершена"
        } else {
            # После успешной установки повторяем исходную операцию.
            launch $operationArguments
        }
    } else {
        renderJournalEntry $operationArguments $output $exitStatus $failed $operationMode
        set diagnosticResult [expr {$operationMode eq "check" && [lindex $operationArguments 0] eq "diagnose"}]
        set diagnosticExpected [expr {$diagnosticResult && $exitStatus in {1 3}}]
        if {$failed} {
            if {$diagnosticExpected && $exitStatus == 1} {
                set status "Диагностика завершена с замечаниями."
            } elseif {$diagnosticExpected} {
                set status "Диагностика выполнена частично."
            } elseif {[hasPrivilegeIssue $output]} {
                set status "Нужны права администратора. Подробности в журнале."
            } else {
                set status "Проверка завершилась с замечаниями. Подробности в журнале."
            }
            if {$dependency ne ""} {offerDependency $dependency $operationArguments}
        } else {
            set status [expr {$diagnosticResult ? "Диагностика завершена." : "Готово"}]
            if {$dependency ne ""} {offerDependency $dependency $operationArguments}
        }
        if {$failed} {
            if {$diagnosticExpected && $exitStatus == 1} {
                failProgress "Диагностика завершена с замечаниями"
            } elseif {$diagnosticExpected} {
                abortProgress "Диагностика выполнена частично"
            } elseif {[hasPrivilegeIssue $output]} {
                failProgress "Требуются права администратора"
            } else {
                failProgress "Проверка завершена с замечаниями"
            }
        } else {
            finishProgress "Проверка завершена"
        }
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




















