use glib::translate::IntoGlib;
use gtk::{gdk, gio, glib, prelude::*};
use std::io;
use std::process::Command;
use std::time::Duration;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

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
    let status = gtk::Label::builder().xalign(0.0).label("Готово").build();
    body.append(&status);
    window.set_child(Some(&body));
    let read = gio::SimpleAction::new("read", Some(glib::VariantTy::STRING));
    let support_mode = Rc::new(Cell::new(false));
    let support_mode_for_read = support_mode.clone();
    let status_for_read = status.clone();
    let buffer_for_read = buffer.clone();
    read.connect_activate(move |action, arg| {
        let Some(command) = arg.and_then(glib::Variant::str) else {
            return;
        };
        let (command, diagnose_profile) = if let Some(profile) = command.strip_prefix("diagnose:") {
            if !matches!(profile, "quick" | "storage" | "boot" | "full") {
                return;
            }
            ("diagnose", Some(profile.to_owned()))
        } else if matches!(command, "boot" | "health" | "support") {
            (command, None)
        } else {
            return;
        };
        let command = command.to_owned();
        let is_support = command == "support";
        let is_diagnose = diagnose_profile.is_some();
        support_mode_for_read.set(is_support);
        action.set_enabled(false);
        status_for_read.set_text(if is_diagnose {
            "Диагностика выполняется…"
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
                    status.set_text(match output.status.code() {
                        Some(0) if is_support => {
                            "Пакет поддержки готов — проверьте перед отправкой"
                        }
                        Some(0) if is_diagnose => "Диагностика завершена",
                        Some(0) => "Готово",
                        Some(1) if is_diagnose => "Диагностика завершена с замечаниями",
                        Some(3) if is_diagnose => "Диагностика выполнена частично",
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
