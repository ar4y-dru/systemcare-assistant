use glib::translate::IntoGlib;
use gtk::{gdk, gio, glib, prelude::*};
use std::io;
use std::process::Command;
use std::time::Duration;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[derive(Debug, Eq, PartialEq)]
struct SafeAction {
    label: &'static str,
    command: String,
}

fn valid_finding_identifier(value: &str) -> bool {
    let mut chars = value.chars();
    matches!(chars.next(), Some('a'..='z'))
        && chars.all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '_'
        })
}

fn valid_finding_code(code: &str) -> bool {
    code.split('.').count() >= 2 && code.split('.').all(valid_finding_identifier)
}

fn diagnostic_finding_codes(output: &str) -> Vec<String> {
    let mut codes = Vec::new();
    for raw in output.lines() {
        let Some(rest) = raw.trim().strip_prefix('[') else {
            continue;
        };
        let Some((code, _message)) = rest.split_once(']') else {
            continue;
        };
        if valid_finding_code(code) && !codes.iter().any(|existing| existing == code) {
            codes.push(code.to_owned());
        }
    }
    codes
}

fn absent_battery_reported(output: &str) -> bool {
    output.lines().any(|raw| {
        let line = raw.trim();
        line.starts_with("[battery.unavailable]")
            && (line.contains("Батарея в системе не обнаружена")
                || line.contains("Батарея не обнаружена"))
    })
}

fn push_safe_action(actions: &mut Vec<SafeAction>, label: &'static str, command: String) {
    if !actions.iter().any(|action| action.command == command) {
        actions.push(SafeAction { label, command });
    }
}

fn diagnostic_actions(output: &str, profile: &str) -> Vec<SafeAction> {
    let profile = if matches!(profile, "quick" | "storage" | "boot" | "full") {
        profile
    } else {
        "quick"
    };
    let mut actions = Vec::new();
    let mut needs_retry = false;
    let mut needs_support = false;
    for code in diagnostic_finding_codes(output) {
        if code == "battery.unavailable" && absent_battery_reported(output) {
            continue;
        }
        let (check, suffix) = code.split_once('.').unwrap_or((code.as_str(), ""));
        match check {
            "integrity" => {
                // Целостность пакетов не исправляется очисткой пакетов.
            }
            "filesystem" if suffix == "findings" => {
                push_safe_action(&mut actions, "Проверить структуру ФС", "scrub".to_owned())
            }
            "battery" | "smart" => {
                push_safe_action(&mut actions, "Открыть батарею и диски", "health".to_owned())
            }
            "boot" | "events" => {
                push_safe_action(&mut actions, "Открыть отчёт о загрузке", "boot".to_owned())
            }
            "kernel" if code == "kernel.updates_available" => {
                // Обновления ядра не устанавливаются из GUI автоматически.
            }
            _ => needs_retry = true,
        }
        let incomplete = matches!(
            suffix,
            "unavailable" | "partial" | "failed" | "start_failed" | "invalid_output"
        ) || suffix.ends_with("_unavailable");
        if incomplete {
            needs_retry = true;
        }
        if code != "kernel.updates_available" {
            needs_support = true;
        }
    }
    if needs_retry {
        push_safe_action(
            &mut actions,
            "Повторить диагностику",
            format!("diagnose:{profile}"),
        );
    }
    if needs_support {
        push_safe_action(
            &mut actions,
            "Собрать пакет для поддержки",
            "support".to_owned(),
        );
    }
    actions
}

fn diagnostic_guidance(output: &str) -> String {
    let codes = diagnostic_finding_codes(output);
    let mut notes = Vec::new();
    if codes.iter().any(|code| code == "kernel.updates_available") {
        notes.push(
            "Обновления ядра устанавливайте штатным способом вручную: SystemCare не устанавливает их автоматически.",
        );
    }
    if codes.iter().any(|code| code == "smart.failure") {
        notes.push("Сначала сохраните резервную копию данных: SystemCare не изменяет накопители.");
    }
    notes.join(" ")
}

pub fn run() -> io::Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none_or(|value| value.is_empty()) {
        return Err(io::Error::other("Сеанс Wayland недоступен."));
    }
    gdk::set_allowed_backends("wayland");
    let app = gtk::Application::builder()
        .application_id("org.systemcare.Assistant")
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    app.connect_activate(window);
    let code = app.run_with_args::<&str>(&[]);
    if code != glib::ExitCode::SUCCESS {
        return Err(io::Error::other("Не удалось открыть окно Wayland."));
    }
    Ok(())
}

fn window(app: &gtk::Application) {
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title("SystemCare · Wayland")
        .default_width(760)
        .default_height(490)
        .build();
    let header = gtk::HeaderBar::new();
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    for (title, command) in [
        ("Загрузка", "boot"),
        ("Батарея и диски", "health"),
        ("Безопасный пакет", "support"),
    ] {
        let button = gtk::Button::with_label(title);
        actions.append(&button);
        button.set_action_name(Some("win.read"));
        button.set_action_target_value(Some(&command.to_variant()));
    }
    let diagnose_profiles = ["Быстрая", "Накопители", "Загрузка", "Полная"];
    let diagnose_commands = ["quick", "storage", "boot", "full"];
    let diagnose_profile = gtk::DropDown::from_strings(&diagnose_profiles);
    diagnose_profile.set_tooltip_text(Some("Профиль структурированной диагностики"));
    actions.append(&diagnose_profile);
    let diagnose = gtk::Button::with_label("Диагностика");
    diagnose.set_action_name(Some("win.read"));
    diagnose.set_action_target_value(Some(&"diagnose:quick".to_variant()));
    diagnose_profile.connect_selected_notify({
        let diagnose = diagnose.clone();
        move |profile| {
            let index = profile.selected() as usize;
            if let Some(command) = diagnose_commands.get(index) {
                diagnose.set_action_target_value(Some(&format!("diagnose:{command}").to_variant()));
            }
        }
    });
    actions.append(&diagnose);
    let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy.set_tooltip_text(Some("Копировать журнал или пакет"));
    let save = gtk::Button::from_icon_name("document-save-symbolic");
    save.set_tooltip_text(Some("Сохранить журнал или безопасный пакет"));
    header.pack_end(&copy);
    header.pack_end(&save);
    window.set_titlebar(Some(&header));
    let body = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_start(18)
        .margin_end(18)
        .margin_top(14)
        .margin_bottom(14)
        .build();
    body.append(&actions);
    let journal = gtk::TextView::builder()
        .editable(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .top_margin(10)
        .left_margin(10)
        .right_margin(10)
        .build();
    let buffer = journal.buffer();
    buffer.set_text("Выберите проверку в верхней панели.");
    body.append(
        &gtk::ScrolledWindow::builder()
            .vexpand(true)
            .has_frame(true)
            .child(&journal)
            .build(),
    );
    let safe_panel = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(5)
        .visible(false)
        .build();
    let safe_title = gtk::Label::builder()
        .xalign(0.0)
        .label("Безопасные следующие шаги")
        .build();
    let safe_guidance = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .label("")
        .visible(false)
        .build();
    let safe_actions = gtk::FlowBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .column_spacing(6)
        .row_spacing(6)
        .max_children_per_line(3)
        .build();
    safe_panel.append(&safe_title);
    safe_panel.append(&safe_guidance);
    safe_panel.append(&safe_actions);
    body.append(&safe_panel);
    let status = gtk::Label::builder().xalign(0.0).label("Готово").build();
    body.append(&status);
    window.set_child(Some(&body));
    let read = gio::SimpleAction::new("read", Some(glib::VariantTy::STRING));
    let support_mode = Rc::new(Cell::new(false));
    let support_mode_for_read = support_mode.clone();
    let status_for_read = status.clone();
    let buffer_for_read = buffer.clone();
    let safe_panel_for_read = safe_panel.clone();
    let safe_guidance_for_read = safe_guidance.clone();
    let safe_actions_for_read = safe_actions.clone();
    read.connect_activate(move |action, arg| {
        let Some(command) = arg.and_then(glib::Variant::str) else {
            return;
        };
        let (command, diagnose_profile) = if let Some(profile) = command.strip_prefix("diagnose:") {
            if !matches!(profile, "quick" | "storage" | "boot" | "full") {
                return;
            }
            ("diagnose", Some(profile.to_owned()))
        } else if matches!(command, "boot" | "health" | "support" | "cleanup" | "scrub") {
            (command, None)
        } else {
            return;
        };
        let command = command.to_owned();
        let diagnostic_profile = diagnose_profile.clone();
        let is_support = command == "support";
        let is_diagnose = diagnose_profile.is_some();
        let is_cleanup = command == "cleanup";
        let is_scrub = command == "scrub";
        support_mode_for_read.set(is_support);
        while let Some(child) = safe_actions_for_read.first_child() {
            safe_actions_for_read.remove(&child);
        }
        safe_guidance_for_read.set_text("");
        safe_guidance_for_read.set_visible(false);
        safe_panel_for_read.set_visible(false);
        action.set_enabled(false);
        status_for_read.set_text(if is_diagnose {
            "Диагностика выполняется…"
        } else if is_cleanup {
            "Получаю безопасный список кандидатов…"
        } else if is_scrub {
            "Проверяю структуру без исправления…"
        } else {
            "Проверка выполняется…"
        });
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let result = std::env::current_exe().and_then(|executable| {
                let mut process = Command::new(executable);
                if is_support {
                    process.args(["support", "export", "--output", "-"]);
                } else if let Some(profile) = diagnose_profile {
                    process.args(["diagnose", &profile]);
                } else if is_cleanup {
                    process.args(["cleanup", "--candidates"]);
                } else if is_scrub {
                    process.args(["filesystem", "--mount", "/", "--scrub"]);
                } else {
                    process.arg(&command);
                }
                process.output()
            });
            let _ = send.send(result);
        });
        let action = action.clone();
        let buffer = buffer_for_read.clone();
        let status = status_for_read.clone();
        let safe_panel = safe_panel_for_read.clone();
        let safe_guidance = safe_guidance_for_read.clone();
        let safe_actions = safe_actions_for_read.clone();
        glib::timeout_add_local(Duration::from_millis(80), move || {
            use std::sync::mpsc::TryRecvError;
            let result = match receive.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(TryRecvError::Disconnected) => Err(io::Error::other("Проверка прервана.")),
            };
            match result {
                Ok(output) => {
                    let mut text = String::from_utf8_lossy(&output.stdout).into_owned();
                    text.push_str(&String::from_utf8_lossy(&output.stderr));
                    buffer.set_text(&text);
                    if is_diagnose {
                        let profile = diagnostic_profile.as_deref().unwrap_or("quick");
                        let guidance = diagnostic_guidance(&text);
                        safe_guidance.set_text(&guidance);
                        safe_guidance.set_visible(!guidance.is_empty());
                        for safe_action in diagnostic_actions(&text, profile) {
                            let button = gtk::Button::with_label(safe_action.label);
                            button.set_action_name(Some("win.read"));
                            button.set_action_target_value(Some(&safe_action.command.to_variant()));
                            button.set_tooltip_text(Some(
                                "Безопасный сценарий без автоматического изменения системы",
                            ));
                            let child = gtk::FlowBoxChild::new();
                            child.set_child(Some(&button));
                            safe_actions.insert(&child, -1);
                        }
                        safe_panel.set_visible(
                            !safe_actions.first_child().is_none() || !guidance.is_empty(),
                        );
                    }
                    status.set_text(match output.status.code() {
                        Some(0) if is_support => {
                            "Пакет поддержки готов — проверьте перед отправкой"
                        }
                        Some(0) if is_diagnose => "Диагностика завершена",
                        Some(0) if is_cleanup => {
                            "Кандидаты очистки показаны; удаление не выполнялось"
                        }
                        Some(0) if is_scrub => "Проверка структуры завершена без исправлений",
                        Some(0) => "Готово",
                        Some(1) if is_diagnose => "Диагностика завершена с замечаниями",
                        Some(3) if is_diagnose => "Диагностика выполнена частично",
                        Some(1) if is_scrub => "Проверка структуры обнаружила замечания",
                        Some(3) if is_scrub => "Проверка структуры выполнена частично",
                        Some(1) if !is_support => "Проверка завершилась с замечаниями",
                        _ => "Проверка завершилась с ошибкой",
                    });
                }
                Err(error) => status.set_text(&error.to_string()),
            }
            action.set_enabled(true);
            glib::ControlFlow::Break
        });
    });
    window.add_action(&read);
    let clipboard = gtk::prelude::WidgetExt::display(&window).clipboard();
    let copy_buffer = buffer.clone();
    let copy_clipboard = clipboard.clone();
    copy.connect_clicked(move |_| {
        copy_clipboard.set_text(&copy_buffer.text(
            &copy_buffer.start_iter(),
            &copy_buffer.end_iter(),
            true,
        ));
    });
    let parent = window.downgrade();
    let save_buffer = buffer.clone();
    let save_status = status.clone();
    let save_support_mode = support_mode.clone();
    // Native dialogs need an owner until response; they are not GTK toplevel widgets.
    let save_dialog = Rc::new(RefCell::new(None::<gtk::FileChooserNative>));
    let dialog_owner = save_dialog.clone();
    save.connect_clicked(move |_| {
        if let Some(dialog) = dialog_owner.borrow().as_ref() {
            dialog.show();
            return;
        }
        let Some(window) = parent.upgrade() else {
            return;
        };
        let is_support = save_support_mode.get();
        let dialog = gtk::FileChooserNative::builder()
            .title(if is_support {
                "Сохранить безопасный пакет"
            } else {
                "Сохранить журнал"
            })
            .transient_for(&window)
            .modal(true)
            .action(gtk::FileChooserAction::Save)
            .accept_label("Сохранить")
            .build();
        dialog.set_current_name(if is_support {
            "systemcare-support.json"
        } else {
            "systemcare.txt"
        });
        let text = save_buffer.text(&save_buffer.start_iter(), &save_buffer.end_iter(), true);
        let status = save_status.clone();
        let owner = Rc::downgrade(&dialog_owner);
        dialog.connect_response(move |dialog, response| {
            if response == gtk::ResponseType::Accept {
                let result = dialog
                    .file()
                    .and_then(|file| file.path())
                    .ok_or_else(|| io::Error::other("Выберите локальный файл."))
                    .and_then(|path| {
                        if is_support {
                            export_support_bundle(&path)?;
                            Ok("Безопасный пакет сохранён (JSON, права 0600)".to_owned())
                        } else {
                            std::fs::write(path, text.as_bytes())?;
                            Ok("Журнал сохранён".to_owned())
                        }
                    });
                match result {
                    Ok(message) => status.set_text(&message),
                    Err(error) => status.set_text(&format!("Не удалось сохранить данные: {error}")),
                }
            }
            dialog.destroy();
            if let Some(owner) = owner.upgrade() {
                owner.borrow_mut().take();
            }
        });
        *dialog_owner.borrow_mut() = Some(dialog.clone());
        dialog.show();
    });
    window.present();
    if std::env::var_os("SYSTEMCARE_WAYLAND_TEST").is_some() {
        let app = app.clone();
        glib::MainContext::default().spawn_local(async move {
            read.activate(Some(&"diagnose:quick".to_variant()));
            for _ in 0..50 {
                if read.is_enabled() {
                    break;
                }
                glib::timeout_future(Duration::from_millis(80)).await;
            }
            assert!(read.is_enabled(), "structured diagnostics timed out");
            let diagnostic_text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
            assert!(
                diagnostic_text.contains("Итог диагностики:"),
                "structured diagnostic summary is missing"
            );
            assert!(
                matches!(
                    status.text().as_str(),
                    "Диагностика завершена"
                        | "Диагностика завершена с замечаниями"
                        | "Диагностика выполнена частично"
                ),
                "unexpected diagnostic status: {}",
                status.text()
            );
            read.activate(Some(&"support".to_variant()));
            for _ in 0..50 {
                if read.is_enabled() {
                    break;
                }
                glib::timeout_future(Duration::from_millis(80)).await;
            }
            assert!(read.is_enabled(), "support export timed out");
            assert!(buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .contains("\"kind\": \"systemcare.support_bundle\""));
            assert_eq!(
                status.text(),
                "Пакет поддержки готов — проверьте перед отправкой"
            );
            copy.emit_clicked();
            let copied = clipboard.read_text_future().await.expect("clipboard");
            assert!(
                copied.is_some_and(|text| text.contains("\"kind\": \"systemcare.support_bundle\""))
            );
            let dialog = gtk::MessageDialog::builder()
                .transient_for(&window)
                .modal(true)
                .text("Проверка диалога")
                .buttons(gtk::ButtonsType::Ok)
                .build();
            dialog.present();
            glib::timeout_future(Duration::from_millis(180)).await;
            assert!(dialog.is_mapped());
            dialog.close();
            save.emit_clicked();
            glib::timeout_future(Duration::from_millis(300)).await;
            let chooser = save_dialog
                .borrow()
                .as_ref()
                .expect("save dialog owner")
                .clone();
            assert!(chooser.is_visible());
            chooser.emit_by_name::<()>("response", &[&gtk::ResponseType::Cancel.into_glib()]);
            assert!(save_dialog.borrow().is_none());
            let export_path = std::env::temp_dir().join(format!(
                "systemcare-support-test-{}.json",
                std::process::id()
            ));
            let reservation = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&export_path)
                .expect("reserve export test file");
            drop(reservation);
            save.emit_clicked();
            glib::timeout_future(Duration::from_millis(300)).await;
            let chooser = save_dialog
                .borrow()
                .as_ref()
                .expect("reopened save dialog")
                .clone();
            assert!(chooser.is_visible());
            chooser
                .set_file(&gio::File::for_path(&export_path))
                .expect("select export file");
            glib::timeout_future(Duration::from_millis(300)).await;
            chooser.emit_by_name::<()>("response", &[&gtk::ResponseType::Accept.into_glib()]);
            assert!(save_dialog.borrow().is_none());
            assert_eq!(
                status.text(),
                "Безопасный пакет сохранён (JSON, права 0600)"
            );
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&export_path)
                    .expect("support export metadata")
                    .permissions()
                    .mode()
                    & 0o777,
                0o600
            );
            assert!(std::fs::read_to_string(&export_path)
                .expect("read exported support bundle")
                .contains("\"kind\": \"systemcare.support_bundle\""));
            std::fs::remove_file(&export_path).expect("remove support export test file");
            read.activate(Some(&"boot".to_variant()));
            for _ in 0..50 {
                if read.is_enabled() {
                    break;
                }
                glib::timeout_future(Duration::from_millis(80)).await;
            }
            assert!(read.is_enabled(), "boot timed out");
            let journal_path = std::env::temp_dir().join(format!(
                "systemcare-journal-test-{}.txt",
                std::process::id()
            ));
            let reservation = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&journal_path)
                .expect("reserve journal test file");
            drop(reservation);
            save.emit_clicked();
            glib::timeout_future(Duration::from_millis(300)).await;
            let chooser = save_dialog
                .borrow()
                .as_ref()
                .expect("journal save dialog owner")
                .clone();
            chooser
                .set_file(&gio::File::for_path(&journal_path))
                .expect("select journal file");
            glib::timeout_future(Duration::from_millis(300)).await;
            chooser.emit_by_name::<()>("response", &[&gtk::ResponseType::Accept.into_glib()]);
            assert!(save_dialog.borrow().is_none());
            assert_eq!(status.text(), "Журнал сохранён");
            assert_eq!(
                std::fs::read_to_string(&journal_path).expect("read exported journal"),
                buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .as_str()
            );
            std::fs::remove_file(&journal_path).expect("remove journal test file");
            println!("WAYLAND_FILE_CHOOSER_PASS cancel reopen support journal export");
            println!(
                "WAYLAND_PASS scale={} size={}x{}",
                window.scale_factor(),
                window.width(),
                window.height()
            );
            app.quit();
        });
    }
}

fn export_support_bundle(path: &std::path::Path) -> io::Result<()> {
    let executable = std::env::current_exe()?;
    let output = Command::new(executable)
        .args(["support", "export", "--output"])
        .arg(path)
        .arg("--force")
        .output()?;
    if output.status.success() {
        return Ok(());
    }
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    Err(io::Error::other(if detail.is_empty() {
        "Команда support export завершилась с ошибкой.".to_owned()
    } else {
        detail
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_storage_findings_to_safe_scenarios() {
        let output = "Итог диагностики: есть замечания\n\
            [integrity.findings] Целостность пакетов нарушена.\n\
            [filesystem.findings] Обнаружены замечания файловой системы.\n\
            [smart.failure] SMART сообщает о критическом состоянии.";
        let actions = diagnostic_actions(output, "storage");
        assert_eq!(
            actions
                .iter()
                .map(|action| action.command.as_str())
                .collect::<Vec<_>>(),
            ["scrub", "health", "support"]
        );
        assert!(diagnostic_guidance(output).contains("резервную копию"));
    }

    #[test]
    fn kernel_updates_are_manual_only() {
        let output = "[kernel.updates_available] Доступны обновления ядра.";
        assert!(diagnostic_actions(output, "boot").is_empty());
        assert!(diagnostic_guidance(output).contains("вручную"));
    }

    #[test]
    fn unavailable_health_check_offers_retry_and_support() {
        let output = "[battery.unavailable] Батарея недоступна.";
        let actions = diagnostic_actions(output, "quick");
        assert_eq!(
            actions
                .iter()
                .map(|action| action.command.as_str())
                .collect::<Vec<_>>(),
            ["health", "diagnose:quick", "support"]
        );
    }

    #[test]
    fn absent_battery_is_informational_without_actions() {
        let output = "[battery.unavailable] Батарея в системе не обнаружена.";
        assert!(diagnostic_actions(output, "quick").is_empty());
    }

    #[test]
    fn partial_filesystem_and_integrity_do_not_offer_mutating_actions() {
        let filesystem = "[filesystem.partial] Часть данных файловой системы недоступна.";
        assert_eq!(
            diagnostic_actions(filesystem, "storage")
                .iter()
                .map(|action| action.command.as_str())
                .collect::<Vec<_>>(),
            ["diagnose:storage", "support"]
        );
        let integrity = "[integrity.findings] Целостность пакетов нарушена.";
        assert_eq!(
            diagnostic_actions(integrity, "storage")
                .iter()
                .map(|action| action.command.as_str())
                .collect::<Vec<_>>(),
            ["support"]
        );
    }
}
