use glib::translate::IntoGlib;
use gtk::{gdk, gio, glib, prelude::*};
use std::io;
use std::process::Command;
use std::time::Duration;
use std::{cell::RefCell, rc::Rc};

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
        ("Отчёт для поддержки", "support"),
    ] {
        let button = gtk::Button::with_label(title);
        actions.append(&button);
        button.set_action_name(Some("win.read"));
        button.set_action_target_value(Some(&command.to_variant()));
    }
    let copy = gtk::Button::from_icon_name("edit-copy-symbolic");
    copy.set_tooltip_text(Some("Копировать журнал"));
    let save = gtk::Button::from_icon_name("document-save-symbolic");
    save.set_tooltip_text(Some("Сохранить журнал"));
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
    let status_for_read = status.clone();
    let buffer_for_read = buffer.clone();
    read.connect_activate(move |action, arg| {
        let Some(command @ ("boot" | "health" | "support")) = arg.and_then(glib::Variant::str)
        else {
            return;
        };
        let command = command.to_owned();
        action.set_enabled(false);
        status_for_read.set_text("Проверка выполняется…");
        let (send, receive) = std::sync::mpsc::sync_channel(1);
        std::thread::spawn(move || {
            let result = std::env::current_exe()
                .and_then(|executable| Command::new(executable).arg(command).output());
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
                    status.set_text(if output.status.success() {
                        "Готово"
                    } else {
                        "Проверка завершилась с ошибкой"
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
        let dialog = gtk::FileChooserNative::builder()
            .title("Сохранить журнал")
            .transient_for(&window)
            .modal(true)
            .action(gtk::FileChooserAction::Save)
            .accept_label("Сохранить")
            .build();
        dialog.set_current_name("systemcare.txt");
        let text = save_buffer.text(&save_buffer.start_iter(), &save_buffer.end_iter(), true);
        let status = save_status.clone();
        let owner = Rc::downgrade(&dialog_owner);
        dialog.connect_response(move |dialog, response| {
            if response == gtk::ResponseType::Accept {
                let result = dialog
                    .file()
                    .and_then(|file| file.path())
                    .ok_or_else(|| io::Error::other("Выберите локальный файл."))
                    .and_then(|path| std::fs::write(path, text.as_bytes()));
                match result {
                    Ok(()) => status.set_text("Журнал сохранён"),
                    Err(error) => status.set_text(&format!("Не удалось сохранить журнал: {error}")),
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
            read.activate(Some(&"support".to_variant()));
            for _ in 0..50 {
                if read.is_enabled() {
                    break;
                }
                glib::timeout_future(Duration::from_millis(80)).await;
            }
            assert!(buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), true)
                .contains("Отчёт для поддержки"));
            copy.emit_clicked();
            let copied = clipboard.read_text_future().await.expect("clipboard");
            assert!(copied.is_some_and(|text| text.contains("Отчёт для поддержки")));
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
            let export_path = std::env::temp_dir()
                .join(format!("systemcare-export-test-{}.txt", std::process::id()));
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
            assert_eq!(status.text(), "Журнал сохранён");
            assert_eq!(
                std::fs::read_to_string(&export_path).expect("read exported journal"),
                buffer
                    .text(&buffer.start_iter(), &buffer.end_iter(), true)
                    .as_str()
            );
            std::fs::remove_file(export_path).expect("remove export test file");
            println!("WAYLAND_FILE_CHOOSER_PASS cancel reopen export");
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
