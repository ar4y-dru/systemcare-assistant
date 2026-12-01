use super::{dependency, system_tool};
use std::fs;
use std::io;
use std::process::Command;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Complete,
    Findings,
    Unavailable,
}

pub type Check = io::Result<Outcome>;

pub fn integrity(package: Option<&str>) -> Check {
    let Some((name, flags)) = [
        ("dpkg", &["--verify"][..]),
        ("rpm", &["-Va", "--noscripts"][..]),
        ("pacman", &["-Qkk"][..]),
        (
            "apk",
            &["--no-network", "audit", "--system", "--check-permissions"][..],
        ),
    ]
    .into_iter()
    .find(|(name, _)| match *name {
        "dpkg" => std::path::Path::new("/var/lib/dpkg/status").is_file(),
        "rpm" => {
            system_tool("rpm").is_some()
                && (std::path::Path::new("/var/lib/rpm").exists()
                    || std::path::Path::new("/usr/lib/sysimage/rpm").exists())
        }
        "pacman" => std::path::Path::new("/var/lib/pacman/local").is_dir(),
        _ => std::path::Path::new("/lib/apk/db/installed").is_file(),
    }) else {
        println!("База установленных пакетов не распознана.");
        return Ok(Outcome::Unavailable);
    };
    let Some(tool) = system_tool(name) else {
        println!("Утилита {name} недоступна.");
        return Ok(Outcome::Unavailable);
    };
    let mut command = Command::new(&tool);
    command.env("LC_ALL", "C").args(flags);
    if let Some(package) = package {
        if name == "apk" {
            println!("APK проверяет установленные пакеты общим аудитом.");
            return Ok(Outcome::Unavailable);
        }
        if package.is_empty()
            || package.starts_with('-')
            || !package
                .bytes()
                .all(|ch| ch.is_ascii_alphanumeric() || b"+.-_:".contains(&ch))
        {
            return Err(io::Error::other("Некорректное имя пакета."));
        }
        if name == "rpm" {
            command = Command::new(&tool);
            command.env("LC_ALL", "C").args(["-V", "--noscripts"]);
        }
        let query = match name {
            "dpkg" => ("dpkg-query", &["-W", "-f=${db:Status-Status}"][..]),
            "rpm" => ("rpm", &["-q"][..]),
            _ => ("pacman", &["-Q"][..]),
        };
        let installed = Command::new(
            system_tool(query.0).ok_or_else(|| io::Error::other("Запрос пакетов недоступен."))?,
        )
        .args(query.1)
        .arg("--")
        .arg(package)
        .output()?;
        if !installed.status.success() || (name == "dpkg" && installed.stdout != b"installed") {
            println!("Пакет {package} не установлен или его сведения недоступны.");
            return Ok(Outcome::Unavailable);
        }
        command.arg("--").arg(package);
    }

    println!("Источник проверки: {name}. Используются сведения об установленных пакетах.");
    let output = command.output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let findings: Vec<_> = stdout
        .lines()
        .filter(|line| !line.trim().is_empty())
        .filter(|line| name != "pacman" || !line.ends_with(", 0 altered files"))
        .filter(|line| name != "apk" || !matches!(line.trim(), "m dev/shm/" | "m sys/" | "m proc/"))
        .collect();
    let is_config =
        |line: &&str| matches!(name, "dpkg" | "rpm") && line.split_whitespace().nth(1) == Some("c");
    let (configs, files): (Vec<_>, Vec<_>) = findings.iter().copied().partition(is_config);
    for (heading, records) in [("Файлы пакетов", files), ("Файлы конфигурации", configs)]
    {
        if records.is_empty() {
            continue;
        }
        println!("\n{heading}: {}", records.len());
        for line in records.iter().take(80) {
            println!("{line}");
        }
        if records.len() > 80 {
            println!("Показаны первые 80 из {} записей.", records.len());
        }
    }
    for line in stderr.lines().take(30) {
        eprintln!("{line}");
    }
    if !output.status.success() && (findings.is_empty() || output.status.code() != Some(1)) {
        return Err(io::Error::other(format!(
            "Проверка не завершилась ({})",
            output.status
        )));
    }
    if stderr
        .lines()
        .any(|line| line.contains("Permission denied") || line.trim_start().starts_with("error:"))
    {
        println!("Часть данных недоступна. Итог проверки неполный.");
        return Ok(Outcome::Unavailable);
    }
    if findings.is_empty() {
        println!("В доступных сведениях отклонений не найдено.");
        Ok(Outcome::Complete)
    } else {
        println!("Записей об отклонениях: {}. Среди них могут быть локальные настройки или файлы, исключённые из образа.", findings.len());
        Ok(Outcome::Findings)
    }
}

fn mount_path(field: &str) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStringExt;
    let mut decoded = Vec::with_capacity(field.len());
    let mut rest = field.as_bytes();
    while let [first, tail @ ..] = rest {
        if let [b'\\', a @ b'0'..=b'3', b @ b'0'..=b'7', c @ b'0'..=b'7', suffix @ ..] = rest {
            decoded.push((a - b'0') * 64 + (b - b'0') * 8 + (c - b'0'));
            rest = suffix;
        } else {
            decoded.push(*first);
            rest = tail;
        }
    }
    std::ffi::OsString::from_vec(decoded).into()
}

fn mount_at<'a>(line: &'a str, path: &std::path::Path) -> Option<(&'a str, &'a str, &'a str)> {
    let (mount, details) = line.split_once(" - ")?;
    let mut fields = mount.split_whitespace();
    if mount_path(fields.nth(4)?) != path {
        return None;
    }
    let options = fields.next()?;
    let mut details = details.split_whitespace();
    let kind = details.next()?;
    Some((kind, options, details.nth(1)?))
}

pub fn filesystem_at(target: &std::path::Path, scrub: bool, install: bool) -> Check {
    let path = target.canonicalize()?;
    let mount_info = fs::read_to_string("/proc/self/mountinfo")?;
    let Some((kind, options, super_options)) = mount_info
        .lines()
        .filter_map(|line| mount_at(line, &path))
        .last()
    else {
        println!(
            "{} не является отдельной точкой монтирования.",
            path.display()
        );
        return Ok(Outcome::Unavailable);
    };
    if path == std::path::Path::new("/") {
        println!("Корневая файловая система: {kind} ({options}).");
    } else {
        println!("Файловая система {}: {kind} ({options}).", path.display());
    }
    if !scrub {
        let Some(df) = system_tool("df") else {
            println!("Для просмотра свободного места нужна утилита df.");
            return Ok(Outcome::Unavailable);
        };
        if !Command::new(df)
            .args(["-Pk", "--"])
            .arg(&path)
            .status()?
            .success()
        {
            return Err(io::Error::other(
                "Не удалось прочитать данные о свободном месте.",
            ));
        }
        println!("Проверены тип, параметры монтирования и свободное место. Проверка структуры запускается отдельно через filesystem --scrub.");
        return Ok(Outcome::Complete);
    }

    let (tool, package, args): (_, _, &[_]) = match kind {
        "btrfs"
            if [options, super_options]
                .iter()
                .all(|flags| flags.split(',').any(|flag| flag == "ro")) =>
        {
            ("btrfs", "btrfs-progs", &["scrub", "start", "-B", "-r"])
        }
        "btrfs" => {
            println!("Для проверки Btrfs в режиме без изменений нужен том, смонтированный только для чтения.");
            return Ok(Outcome::Unavailable);
        }
        "xfs" => {
            let package = match super::release_value("ID").as_deref() {
                Some("fedora") => "xfsprogs-xfs_scrub",
                Some("alpine") => "xfsprogs-extra",
                _ => "xfsprogs",
            };
            ("xfs_scrub", package, &["-n", "-k"])
        }
        "ext2" | "ext3" | "ext4" => {
            println!("Для проверки структуры ext нужно размонтировать раздел и запустить диагностику из среды восстановления.");
            return Ok(Outcome::Unavailable);
        }
        _ => {
            println!("Проверка структуры {kind} в текущей конфигурации недоступна.");
            return Ok(Outcome::Unavailable);
        }
    };
    let Some(tool) = dependency(tool, package, "filesystem --scrub", install)? else {
        return Ok(Outcome::Unavailable);
    };
    println!("Запускается проверка без исправления ошибок.");
    let output = Command::new(tool)
        .env("LC_ALL", "C")
        .args(args)
        .arg(&path)
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    eprint!("{stderr}");
    if kind == "xfs" && stderr.contains("Kernel metadata scrubbing facility is not available") {
        println!("Загруженное ядро не поддерживает онлайн-проверку метаданных XFS.");
        return Ok(Outcome::Unavailable);
    }
    let status = output.status;
    if status.success() {
        Ok(Outcome::Complete)
    } else if status.code().is_some_and(|code| {
        if kind == "xfs" {
            code > 0 && code <= 3
        } else {
            code == 3
        }
    }) {
        println!("Утилита обнаружила замечания. Проверьте её вывод.");
        Ok(Outcome::Findings)
    } else {
        Err(io::Error::other(format!("Проверка структуры завершилась с кодом {status}. Проверьте сообщения утилиты и права доступа.")))
    }
}

pub fn ext_offline(target: &std::path::Path, install: bool) -> Check {
    use std::os::unix::fs::{FileTypeExt, MetadataExt};
    use std::path::Path;
    let device = target.canonicalize()?;
    let meta = device.metadata()?;
    if !device.starts_with("/dev") || !meta.file_type().is_block_device() {
        return Err(io::Error::other("Укажите блочное устройство в /dev."));
    }
    let dev = meta.rdev();
    let major = ((dev >> 8) & 0xfff) | ((dev >> 32) & 0xfffff000);
    let minor = (dev & 0xff) | ((dev >> 12) & 0xffffff00);
    let id = format!("{major}:{minor}");
    let in_use = || -> io::Result<bool> {
        if fs::read_to_string("/proc/self/mountinfo")?
            .lines()
            .any(|line| line.split_whitespace().nth(2) == Some(&id))
        {
            return Ok(true);
        }
        Ok(fs::read_to_string("/proc/swaps")?
            .lines()
            .skip(1)
            .any(|line| {
                line.split_whitespace()
                    .next()
                    .and_then(|path| Path::new(path).metadata().ok())
                    .is_some_and(|meta| meta.file_type().is_block_device() && meta.rdev() == dev)
            }))
    };
    if in_use()? {
        println!(
            "Устройство {} смонтировано или используется для подкачки. Офлайн-проверка пропущена.",
            device.display()
        );
        return Ok(Outcome::Unavailable);
    }
    let blkid = system_tool("blkid")
        .ok_or_else(|| io::Error::other("Для определения типа тома нужна утилита blkid."))?;
    let output = Command::new(blkid)
        .args(["-p", "-o", "value", "-s", "TYPE", "--"])
        .arg(&device)
        .output()?;
    let kind = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() || !matches!(kind.trim(), "ext2" | "ext3" | "ext4") {
        println!("Тип ext2/ext3/ext4 не подтверждён. Проверьте устройство и права на чтение.");
        return Ok(Outcome::Unavailable);
    }
    let Some(tool) = dependency(
        "e2fsck",
        "e2fsprogs",
        "filesystem --device DEVICE --scrub",
        install,
    )?
    else {
        return Ok(Outcome::Unavailable);
    };
    if in_use()? || device.metadata()?.rdev() != dev {
        println!("Устройство изменилось или сейчас используется. Проверка пропущена.");
        return Ok(Outcome::Unavailable);
    }
    println!(
        "Офлайн-проверка {} на {} без исправлений.",
        kind.trim(),
        device.display()
    );
    let status = Command::new(tool)
        .args(["-f", "-n"])
        .arg(&device)
        .status()?;
    match status.code() {
        Some(0) => Ok(Outcome::Complete),
        Some(4) => {
            println!("Файловая система содержит неисправленные ошибки.");
            Ok(Outcome::Findings)
        }
        _ => Err(io::Error::other(format!(
            "e2fsck не завершил проверку ({status})."
        ))),
    }
}

fn memory_headroom() -> Option<u64> {
    use std::path::{Component, Path};
    let groups = fs::read_to_string("/proc/self/cgroup").ok()?;
    let path = groups.lines().find_map(|line| line.strip_prefix("0::"))?;
    let root = Path::new("/sys/fs/cgroup");
    let mut group = root.to_owned();
    let mut headroom = None;
    let groups = std::iter::once(Component::RootDir).chain(
        Path::new(path)
            .components()
            .filter(|part| matches!(part, Component::Normal(_))),
    );
    for part in groups {
        if let Component::Normal(name) = part {
            group.push(name);
        }
        let limit = fs::read_to_string(group.join("memory.max"))
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok());
        let used = fs::read_to_string(group.join("memory.current"))
            .ok()
            .and_then(|value| value.trim().parse::<u64>().ok());
        if let (Some(limit), Some(used)) = (limit, used) {
            let remaining = limit.saturating_sub(used);
            headroom = Some(headroom.map_or(remaining, |minimum: u64| minimum.min(remaining)));
        }
    }
    headroom
}

pub fn memory(install: bool) -> Check {
    const MIB: u64 = 1024 * 1024;
    let mut available = fs::read_to_string("/proc/meminfo")?
        .lines()
        .find_map(|line| {
            line.strip_prefix("MemAvailable:")?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .ok_or_else(|| io::Error::other("Не удалось определить объём доступной памяти."))?
        / 1024;
    if let Some(headroom) = memory_headroom() {
        available = available.min(headroom / MIB);
    }
    let lock_limit = fs::read_to_string("/proc/self/limits")
        .ok()
        .and_then(|limits| {
            limits.lines().find_map(|line| {
                line.strip_prefix("Max locked memory")?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        })
        .map(|bytes| bytes / MIB)
        .filter(|limit| *limit >= 8);
    let size = (available / 8).min(64).min(lock_limit.unwrap_or(64));
    if size < 8 {
        println!("Недостаточно свободной памяти для теста.");
        return Ok(Outcome::Unavailable);
    }
    let Some(tool) = dependency("memtester", "memtester", "memory", install)? else {
        return Ok(Outcome::Unavailable);
    };
    println!("Проверка выделяемой памяти: {size} МиБ, один проход.");
    let output = Command::new(tool)
        .args([format!("{size}M"), "1".into()])
        .output()?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    for line in stdout.split(['\r', '\n']).filter(|line| {
        let line = line.trim();
        !line.is_empty() && !line.contains('\u{8}')
    }) {
        println!("{line}");
    }
    eprint!("{stderr}");
    let code = output
        .status
        .code()
        .ok_or_else(|| io::Error::other("Тест памяти прерван."))?;
    if code & 6 != 0 {
        return Ok(Outcome::Findings);
    }
    if code != 0 {
        return Err(io::Error::other(format!(
            "Тест памяти не завершён (код {code})."
        )));
    }
    if !stdout.contains("mlock ...locked.") {
        println!("Область памяти не удалось закрепить в ОЗУ. Результат ограничен выделенной областью и может включать подкачку.");
        return Ok(Outcome::Unavailable);
    }
    Ok(Outcome::Complete)
}

pub fn full() -> Check {
    println!(
        "Система: {}",
        super::release_value("PRETTY_NAME").unwrap_or_else(|| "Linux".into())
    );
    let checks: [(&str, fn() -> Check); 7] = [
        ("Целостность пакетов", || integrity(None)),
        ("Файловая система", || {
            filesystem_at(std::path::Path::new("/"), false, false)
        }),
        ("Оперативная память", || memory(false)),
        ("Батарея", || {
            super::battery_status().map(|found| {
                if found {
                    Outcome::Complete
                } else {
                    Outcome::Unavailable
                }
            })
        }),
        ("События ядра", || {
            super::events("24").map(|()| Outcome::Complete)
        }),
        ("Обновления ядра", || {
            super::kernel::check().map(|()| Outcome::Complete)
        }),
        ("SMART накопителей", || {
            super::smart(false).map(|()| Outcome::Complete)
        }),
    ];
    let mut findings = false;
    let mut incomplete = false;
    let mut summary = Vec::new();
    for (label, check) in checks {
        println!("\n=== {label} ===");
        let result = match check() {
            Ok(Outcome::Complete) => "выполнено",
            Ok(Outcome::Findings) => {
                findings = true;
                "есть замечания"
            }
            Ok(Outcome::Unavailable) => {
                incomplete = true;
                "недоступно или выполнено частично"
            }
            Err(error) => {
                println!("{error}");
                incomplete = true;
                "этап не завершён"
            }
        };
        summary.push((label, result));
    }
    println!("\n=== Итоги ===");
    for (label, result) in &summary {
        println!("{label}: {result}");
    }
    if std::env::var_os("SYSTEMCARE_RECORD_STAGES").is_some() {
        let issues = summary
            .iter()
            .filter_map(|(label, result)| {
                matches!(*result, "есть замечания" | "этап не завершён")
                    .then_some(format!("{label}: {result}"))
            })
            .collect::<Vec<_>>();
        println!("@systemcare:stages:{}", serde_json::json!(issues));
    }
    Ok(if findings {
        Outcome::Findings
    } else if incomplete {
        Outcome::Unavailable
    } else {
        Outcome::Complete
    })
}
