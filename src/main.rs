mod battery;
mod cleanup;
mod config;
mod dashboard;
mod diagnostics;
mod kernel;
mod privilege;
mod profiles;
mod progress;
mod redaction;
mod reports;
mod result;
mod schedule;
mod smart;
#[cfg(feature = "wayland")]
mod wayland;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

fn write_json<T: serde::Serialize + ?Sized>(value: &T) -> io::Result<()> {
    let mut output = io::stdout().lock();
    serde_json::to_writer_pretty(&mut output, value)?;
    writeln!(output)
}

const HELP: &str = "SystemCareAssistant
  gui [--wayland]  графическое окно (X11/XWayland или GTK4 Wayland)
  check            батарея и события ядра за 24 ч
  full [--save]    полная диагностика с сохранением по запросу
  reports [ID]     список и просмотр отчётов
  reports --history [--json]
  reports --notifications [on|off|status]
  reports --prune [--dry-run] [--json]  применить политику хранения
  config show [--json] | path | set KEY VALUE | reset  пользовательские настройки
  diagnose [PROFILE] [--json] [--include-output]  структурированная диагностика
  schedule         фоновые проверки и периодические health-замеры
  integrity [PACKAGE]  проверка файлов пакетов
  filesystem [--mount PATH] [--scrub [--install]]  проверка файловой системы
  filesystem --device DEVICE --scrub [--install]   проверка размонтированного ext
  memory [--install]  короткий тест выделяемой памяти
  battery          сведения о батарее
  health [--record [--scheduled]] [--json|--install]  состояние батареи и дисков, сравнение замеров
  trends [--limit N] [--json]  тренды сохранённых замеров батареи и дисков
  boot [--json]    время загрузки, сбойные службы и ошибки
  support [--json] [--failed-services] [--boot-errors]  отчёт для поддержки
  support export [--output PATH] [--all] [--force]  безопасный пакет для поддержки
  support export [--failed-services] [--boot-errors]  выбрать дополнительные разделы
  events [24|48|72]
  kernel           проверить обновления ядра
  cleanup          выбрать пакеты для очистки
  cleanup --preview [--json] PACKAGE...  проверить план и оценить объём
  smart             SMART накопителей
  smart --install   установить smartmontools и запустить проверку";

fn system_tool(name: &str) -> Option<PathBuf> {
    ["/usr/sbin", "/usr/bin", "/sbin", "/bin"]
        .into_iter()
        .map(|dir| Path::new(dir).join(name))
        .find(|path| {
            path.metadata()
                .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

fn release_value(key: &str) -> Option<String> {
    let text = fs::read_to_string("/etc/os-release")
        .or_else(|_| fs::read_to_string("/usr/lib/os-release"))
        .ok()?;
    text.lines().find_map(|line| {
        let (name, value) = line.split_once('=')?;
        (name == key).then(|| value.trim_matches(['"', '\'']).to_owned())
    })
}

fn battery_status() -> io::Result<bool> {
    battery::write_status(Path::new(battery::SYSFS), &mut io::stdout().lock())
}

fn battery() -> io::Result<()> {
    progress::report(8, "Батарея · чтение состояния");
    let result = battery_status().map(|_| ());
    if result.is_ok() {
        progress::report(35, "Батарея прочитана");
    }
    result
}

fn events(hours: &str) -> io::Result<()> {
    progress::report(8, "События ядра · подготовка");
    let tool = system_tool("journalctl")
        .ok_or_else(|| io::Error::other("journalctl недоступен. История загрузок не проверена."))?;
    let since = format!("{hours} hours ago");
    let args = vec![
        std::ffi::OsString::from("--no-pager"),
        std::ffi::OsString::from("--since"),
        std::ffi::OsString::from(since),
        std::ffi::OsString::from("_TRANSPORT=kernel"),
        std::ffi::OsString::from("--priority=warning"),
        std::ffi::OsString::from("--lines=200"),
    ];
    progress::report(22, &format!("События ядра · журнал за {hours} ч"));
    let mut output = Command::new(&tool)
        .env("LC_ALL", "C")
        .args(&args)
        .output()?;
    if !output.status.success()
        && privilege::permission_denied(&output.stdout, &output.stderr)
        && privilege::can_prompt()
    {
        progress::report(82, "События ядра · запрос прав администратора");
        output = privilege::run_privileged(&tool, &args)?;
    }
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    if diagnostics.contains("No journal files were found.") {
        return Err(io::Error::other("Файлы журнала ядра недоступны."));
    }
    if !output.status.success() {
        if privilege::permission_denied(&output.stdout, &output.stderr) {
            return Err(io::Error::other(
                "Журнал ядра защищён от чтения. Предоставьте права через запрос администратора или добавьте пользователя в группу systemd-journal.",
            ));
        }
        return Err(io::Error::other(format!(
            "Не удалось прочитать журнал ядра: {}",
            diagnostics.trim()
        )));
    }
    progress::report(92, "События ядра · вывод результата");
    print!("{}", String::from_utf8_lossy(&output.stdout));
    eprint!("{diagnostics}");
    println!("Показано до 200 доступных предупреждений и ошибок ядра. Охват зависит от прав и сохранённой истории.");
    progress::report(98, "События ядра проверены");
    Ok(())
}

fn install_tool() -> Option<(PathBuf, &'static [&'static str])> {
    // OSTree updates require a separate deployment and restart workflow.
    if Path::new("/run/ostree-booted").exists() {
        return None;
    }
    let id = release_value("ID")?;
    let family = release_value("ID_LIKE").unwrap_or_default();
    for name in std::iter::once(id.as_str()).chain(family.split_whitespace()) {
        let (manager, args): (_, &[_]) = match name {
            "debian" | "ubuntu" => ("apt-get", &["install", "smartmontools"]),
            "fedora" | "rhel" => ("dnf", &["install", "smartmontools"]),
            "suse" | "opensuse" | "opensuse-leap" | "opensuse-tumbleweed" => {
                ("zypper", &["install", "smartmontools"])
            }
            "arch" => ("pacman", &["-S", "--needed", "smartmontools"]),
            "alpine" => ("apk", &["add", "smartmontools"]),
            _ => continue,
        };
        if let Some(path) = system_tool(manager) {
            return Some((path, args));
        }
    }
    None
}

fn dependency(
    tool: &str,
    package: &str,
    operation: &str,
    install: bool,
) -> io::Result<Option<PathBuf>> {
    if let Some(path) = system_tool(tool) {
        return Ok(Some(path));
    }
    if !install && env::var_os("SYSTEMCARE_GUI_JOB").is_some() {
        println!("@systemcare:dependency:{tool}");
    }
    let Some((manager, args)) = install_tool() else {
        println!("Для этой проверки нужна утилита {tool}. Пакет {package} установите штатным способом вашей системы.");
        return Ok(None);
    };
    let args = &args[..args.len() - 1];
    println!(
        "Для {tool} нужен пакет {package}. Команда: {} {} {package}",
        manager.display(),
        args.join(" ")
    );
    if !install {
        println!("Чтобы установить пакет и продолжить, запустите systemcare {operation} --install с правами администратора.");
        return Ok(None);
    }
    let mut command_args: Vec<std::ffi::OsString> = args.iter().map(|arg| (*arg).into()).collect();
    command_args.push(package.into());
    progress::report(25, &format!("Установка {package}"));
    if privilege::is_root() {
        let status = Command::new(&manager).args(&command_args).status()?;
        if !status.success() {
            return Err(io::Error::other("Пакетный менеджер не завершил установку."));
        }
    } else {
        if !privilege::can_prompt() {
            return Err(io::Error::other(format!(
                "Для установки {package} нужны права администратора. Запустите команду через sudo или из графического окна."
            )));
        }
        progress::report(45, &format!("Установка {package} · ожидание подтверждения"));
        let output = privilege::run_privileged(&manager, &command_args)?;
        print!("{}", String::from_utf8_lossy(&output.stdout));
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
        if !output.status.success() {
            return Err(io::Error::other(format!(
                "Пакетный менеджер не завершил установку ({})",
                output.status
            )));
        }
    }
    progress::report(90, "Проверка установленной зависимости");
    system_tool(tool)
        .map(Some)
        .ok_or_else(|| io::Error::other(format!("После установки утилита {tool} не найдена.")))
}

fn dependency_package(tool: &str) -> Option<&'static str> {
    Some(match tool {
        "smartctl" => "smartmontools",
        "memtester" => "memtester",
        "btrfs" => "btrfs-progs",
        "e2fsck" => "e2fsprogs",
        "xfs_scrub" => match release_value("ID").as_deref() {
            Some("fedora") => "xfsprogs-xfs_scrub",
            Some("alpine") => "xfsprogs-extra",
            _ => "xfsprogs",
        },
        _ => return None,
    })
}

fn dependency_plan(tool: &str) -> io::Result<()> {
    let package =
        dependency_package(tool).ok_or_else(|| io::Error::other("Неизвестная зависимость."))?;
    if system_tool(tool).is_some() {
        return Ok(());
    }
    let (manager, args) = install_tool()
        .ok_or_else(|| io::Error::other("Пакетный менеджер установки недоступен."))?;
    let mut components = vec![manager.to_string_lossy().into_owned()];
    if manager.ends_with("apt-get") || manager.ends_with("dnf") {
        components.push("-y".into());
    } else if manager.ends_with("zypper") {
        components.push("--non-interactive".into());
    } else if manager.ends_with("pacman") {
        components.push("--noconfirm".into());
    }
    components.extend(args[..args.len() - 1].iter().map(|arg| (*arg).to_owned()));
    components.push(package.into());
    for arg in components {
        println!("{arg}");
    }
    Ok(())
}

fn diagnostic_exit(result: diagnostics::Check) -> ExitCode {
    match result {
        Ok(diagnostics::Outcome::Complete) => ExitCode::SUCCESS,
        Ok(diagnostics::Outcome::Findings) => ExitCode::FAILURE,
        Ok(diagnostics::Outcome::Unavailable) => ExitCode::from(3),
        Err(error) => {
            eprintln!("{error}");
            ExitCode::from(4)
        }
    }
}
fn smart(install: bool) -> diagnostics::Check {
    progress::report(2, "SMART · подготовка");
    let Some(tool) = dependency("smartctl", "smartmontools", "smart", install)? else {
        println!("SMART недоступен: утилита smartctl не установлена.");
        return Ok(diagnostics::Outcome::Unavailable);
    };
    progress::report(8, "SMART · поиск накопителей");
    let scan = Command::new(&tool).arg("--scan").output()?;
    if !scan.status.success() {
        let detail = String::from_utf8_lossy(&scan.stderr).trim().to_owned();
        return Err(io::Error::other(if detail.is_empty() {
            format!("Не удалось получить список накопителей ({})", scan.status)
        } else {
            format!("Не удалось получить список накопителей: {detail}")
        }));
    }
    let scan = String::from_utf8_lossy(&scan.stdout);
    let devices = scan
        .lines()
        .filter_map(|line| line.split_whitespace().next())
        .filter(|device| device.starts_with("/dev/"))
        .collect::<Vec<_>>();
    if devices.is_empty() {
        println!("SMART не обнаружил накопителей. Результат проверки неполный.");
        return Ok(diagnostics::Outcome::Unavailable);
    }
    let mut incomplete = false;
    let mut failed_health = false;
    for (index, device) in devices.iter().enumerate() {
        let percent = 12 + ((index as u32 * 78) / devices.len() as u32) as u8;
        progress::report(percent, &format!("SMART {device}"));
        println!("SMART {device}");
        let args = vec!["-a".into(), "-j".into(), (*device).into()];
        let result = smart::run(&tool, &args)?;
        print!("{}", String::from_utf8_lossy(&result.output.stdout));
        eprint!("{}", String::from_utf8_lossy(&result.output.stderr));
        if result.elevated {
            println!("Данные {device} прочитаны с правами администратора.");
        }
        let assessment = smart::assess_exit(result.output.status.code());
        let health_failure = smart::reports_health_failure(&result.output.stdout);
        if health_failure {
            failed_health = true;
            if assessment != smart::ExitAssessment::Findings {
                eprintln!("SMART сообщает о критическом состоянии накопителя {device}.");
            }
        }
        if assessment == smart::ExitAssessment::Findings {
            failed_health = true;
            eprintln!(
                "SMART сообщает о критическом состоянии или тревожной истории накопителя {device}."
            );
        } else if assessment == smart::ExitAssessment::Incomplete {
            incomplete = true;
            if privilege::permission_denied(&result.output.stdout, &result.output.stderr) {
                eprintln!(
                    "Недостаточно прав для {device}. Запустите SMART из графического окна или через sudo systemcare smart."
                );
            } else if result
                .output
                .status
                .code()
                .is_some_and(|code| code & 2 != 0)
            {
                eprintln!("Накопитель {device} недоступен или находится в спящем режиме.");
            } else {
                eprintln!(
                    "Код SMART для {device}: {}. Проверьте отчёт.",
                    result.output.status
                );
            }
        }
    }
    if failed_health {
        println!("SMART обнаружил критическое состояние или тревожную историю накопителя.");
        progress::report(100, "SMART завершён с замечаниями");
        return Ok(diagnostics::Outcome::Findings);
    }
    if incomplete {
        println!("Результат SMART неполный или часть накопителей недоступна.");
        progress::report(100, "SMART завершён частично");
        return Ok(diagnostics::Outcome::Unavailable);
    }
    progress::report(100, "SMART завершён");
    Ok(diagnostics::Outcome::Complete)
}

fn gui() -> io::Result<()> {
    if env::var_os("DISPLAY").is_none_or(|display| display.is_empty()) {
        return Err(io::Error::other(
            "Графическому окну нужен X11 или включённый XWayland (DISPLAY). Команды терминала доступны через systemcare --help.",
        ));
    }
    let wish = system_tool("wish").ok_or_else(|| {
        io::Error::other("Для графического окна нужен Tcl/Tk. Установите пакет tk через штатный пакетный менеджер.")
    })?;
    let mut child = Command::new(wish)
        .args(["-encoding", "utf-8", "/dev/stdin"])
        .env("SYSTEMCARE_EXECUTABLE", env::current_exe()?)
        .stdin(Stdio::piped())
        .spawn()?;
    let input = child.stdin.take().expect("stdin configured as a pipe");
    let mut input = input;
    let written = input.write_all(include_bytes!("gui.tcl"));
    drop(input);
    let status = child.wait()?;
    written?;
    if !status.success() {
        return Err(io::Error::other("Не удалось запустить графическое окно."));
    }
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        [] | ["help" | "--help" | "-h"] => {
            println!("{HELP}");
            Ok(())
        }
        ["gui"] => gui(),
        #[cfg(feature = "wayland")]
        ["gui", "--wayland"] => wayland::run(),
        #[cfg(not(feature = "wayland"))]
        ["gui", "--wayland"] => Err(io::Error::other(
            "Эта сборка не содержит нативный Wayland-интерфейс.",
        )),
        ["battery"] => battery(),
        ["health", rest @ ..] => dashboard::health(rest),
        ["trends", rest @ ..] => dashboard::trends(rest),
        ["boot", rest @ ..] => dashboard::boot(rest),
        ["support", rest @ ..] => dashboard::support(rest),
        ["full"] => return diagnostic_exit(diagnostics::full()),
        ["full", "--save"] | ["full", "--save", "--scheduled"] => {
            match reports::record_full(args.len() == 3) {
                Ok(code) => return code,
                Err(error) => {
                    eprintln!("{error}");
                    return ExitCode::from(4);
                }
            }
        }
        ["diagnose", rest @ ..] => return profiles::run(rest),
        ["config", rest @ ..] => config::run(rest),
        ["schedule", "--run-if-due", id] => match schedule::run_if_due(id) {
            Ok(Some(code)) => return code,
            Ok(None) => Ok(()),
            Err(error) => Err(error),
        },
        ["schedule", rest @ ..] => schedule::run(rest),
        ["reports"] => reports::list(false),
        ["reports", "--ids"] => reports::list(true),
        ["reports", "--history"] => reports::history(false, false),
        ["reports", "--history", "--rows"] => reports::history(true, false),
        ["reports", "--history", "--json"] => reports::history(false, true),
        ["reports", "--notifications", args @ ..] => reports::notifications(args),
        ["reports", "--finish-cancelled", id] => reports::finish_cancelled(id),
        ["reports", "--prune", rest @ ..] => reports::prune(rest),
        ["reports", id] => reports::show(id),
        ["integrity"] => return diagnostic_exit(diagnostics::integrity(None)),
        ["integrity", package] => return diagnostic_exit(diagnostics::integrity(Some(package))),
        ["filesystem", "--device", path, "--scrub"] => {
            return diagnostic_exit(diagnostics::ext_offline(Path::new(path), false))
        }
        ["filesystem", "--device", path, "--scrub", "--install"] => {
            return diagnostic_exit(diagnostics::ext_offline(Path::new(path), true))
        }
        ["filesystem", rest @ ..] => {
            let (mount, rest) = match rest {
                ["--mount", path, rest @ ..] => (Path::new(path), rest),
                _ => (Path::new("/"), rest),
            };
            return match rest {
                [] => diagnostic_exit(diagnostics::filesystem_at(mount, false, false)),
                ["--scrub"] => diagnostic_exit(diagnostics::filesystem_at(mount, true, false)),
                ["--scrub", "--install"] => {
                    diagnostic_exit(diagnostics::filesystem_at(mount, true, true))
                }
                _ => {
                    eprintln!("{HELP}");
                    ExitCode::from(2)
                }
            };
        }
        ["dependency-plan", tool] => dependency_plan(tool),
        ["memory"] => return diagnostic_exit(diagnostics::memory(false)),
        ["memory", "--install"] => return diagnostic_exit(diagnostics::memory(true)),
        ["kernel"] => kernel::check(),
        ["cleanup", rest @ ..] => cleanup::run(rest),
        ["events"] => events("24"),
        ["events", hours @ ("24" | "48" | "72")] => events(hours),
        ["smart"] => return diagnostic_exit(smart(false)),
        ["smart", "--install"] => return diagnostic_exit(smart(true)),
        ["check"] => {
            progress::report(3, "Быстрая проверка · подготовка");
            println!(
                "Система: {}",
                release_value("PRETTY_NAME").unwrap_or_else(|| "Linux".into())
            );
            let battery_result = battery();
            progress::report(45, "Быстрая проверка · переход к журналу");
            let events_result = events("24");
            progress::report(98, "Быстрая проверка · итог");
            match (battery_result, events_result) {
                (Ok(()), Ok(())) => Ok(()),
                (battery_result, events_result) => {
                    for error in [battery_result.err(), events_result.err()]
                        .into_iter()
                        .flatten()
                    {
                        eprintln!("Пропущено: {error}");
                    }
                    return ExitCode::from(3);
                }
            }
        }
        _ => {
            eprintln!("{HELP}");
            return ExitCode::from(2);
        }
    };
    if let Err(error) = result {
        eprintln!("{error}");
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diagnostic_execution_error_has_distinct_exit_code() {
        let code = diagnostic_exit(Err(io::Error::other("diagnostic failed")));
        assert_eq!(code, ExitCode::from(4));
    }
}
