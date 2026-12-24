use super::{dependency, privilege, progress, system_tool};
use crate::result::{CheckResult, DiagnosticReport, Finding, Severity, Status, STREAM_MARKER};
use std::fs;
use std::io;
use std::process::{Command, ExitStatus};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Complete,
    Findings,
    Unavailable,
}

pub type Check = io::Result<Outcome>;

fn print_integrity_records(heading: &str, records: &[&str]) {
    const LIMIT: usize = 80;
    if records.is_empty() {
        return;
    }
    println!("\n{heading}: {}", records.len());
    for line in records.iter().take(LIMIT) {
        println!("{line}");
    }
    if records.len() > LIMIT {
        println!("Показаны первые {LIMIT} из {} записей.", records.len());
    }
}

fn integrity_path(line: &str) -> &str {
    line.find('/').map_or(line, |index| &line[index..])
}

fn print_integrity_category(heading: &str, description: &str, records: &[&str]) {
    const LIMIT: usize = 80;
    if records.is_empty() {
        return;
    }
    println!("\n{heading}: {}", records.len());
    for line in records.iter().take(LIMIT) {
        println!("  {description} — {}", integrity_path(line));
    }
    if records.len() > LIMIT {
        println!("Показаны первые {LIMIT} из {} записей.", records.len());
    }
}

#[derive(Default)]
struct PacmanIntegrity<'a> {
    backups: Vec<&'a str>,
    altered: Vec<&'a str>,
    unverified: Vec<&'a str>,
}

impl<'a> PacmanIntegrity<'a> {
    fn parse(stdout: &'a str) -> Self {
        let mut report = Self::default();
        // In the C locale pacman sends backup notices and package totals to stdout,
        // but sends warnings and errors to stderr.
        for line in stdout
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
        {
            if line.starts_with("backup file: ") {
                report.backups.push(line);
            } else {
                match pacman_altered_files(line) {
                    Some(0) => {}
                    Some(_) => report.altered.push(line),
                    // Includes "no mtree file": pacman reports it even on exit 0.
                    None => report.unverified.push(line),
                }
            }
        }
        report
    }

    fn outcome(&self, status: ExitStatus, stderr: &str) -> Check {
        let incomplete = !self.unverified.is_empty()
            || stderr.lines().map(str::trim).any(|line| {
                line.starts_with("error:")
                    || line.starts_with("warning: path too long:")
                    || line.starts_with("warning: file type not recognized:")
                    || line.ends_with("(Permission denied)")
                    || line.ends_with("(Operation not permitted)")
                    || line.ends_with("(failed to calculate SHA256 checksum)")
                    || line.ends_with("(SHA256 checksum information not available)")
            });
        match status.code() {
            Some(0 | 1) if incomplete => Ok(Outcome::Unavailable),
            Some(0 | 1) if !self.altered.is_empty() => Ok(Outcome::Findings),
            Some(0) if stderr.lines().any(pacman_has_integrity_warning) => Ok(Outcome::Findings),
            Some(0) => Ok(Outcome::Complete),
            // Exit 1 is a finding only if backed by a package summary.
            _ => Err(io::Error::other(format!(
                "Проверка не завершилась ({status})"
            ))),
        }
    }
}

fn pacman_has_integrity_warning(line: &str) -> bool {
    let line = line.trim();
    // A missing repository database doesn't affect this local installed-package check.
    if line.is_empty() {
        return false;
    }
    if line.starts_with("warning: database file for '")
        && line.ends_with("' does not exist (use '-Sy' to download)")
    {
        return false;
    }
    true
}

fn pacman_altered_files(line: &str) -> Option<u64> {
    let (_, summary) = line.split_once(": ")?;
    let (total, altered) = summary.split_once(", ")?;
    let (total, total_label) = total.split_once(' ')?;
    let (altered, altered_label) = altered.split_once(' ')?;
    if !matches!(total_label, "total file" | "total files")
        || !matches!(altered_label, "altered file" | "altered files")
    {
        return None;
    }
    total.parse::<u64>().ok()?;
    altered.parse().ok()
}

fn check_pacman(stdout: &str, stderr: &str, status: ExitStatus) -> Check {
    let report = PacmanIntegrity::parse(stdout);
    print_integrity_records("Пакеты с расхождениями", &report.altered);
    print_integrity_records(
        "Записи об изменениях конфигурации (справочно)",
        &report.backups,
    );
    print_integrity_records("Проверка не подтверждена", &report.unverified);
    let mut diagnostics = stderr.lines().filter(|line| !line.trim().is_empty());
    for line in diagnostics.by_ref().take(30) {
        eprintln!("{line}");
    }
    if diagnostics.next().is_some() {
        eprintln!("Показаны первые 30 сообщений pacman.");
    }
    let outcome = report.outcome(status, stderr)?;
    match outcome {
        Outcome::Complete => println!("Отклонений в файлах пакетов не найдено."),
        Outcome::Findings => println!("Pacman сообщил о расхождениях или предупреждениях."),
        Outcome::Unavailable => println!("Часть данных недоступна. Итог проверки неполный."),
    }
    Ok(outcome)
}

fn integrity_needs_elevation(stdout: &[u8], stderr: &[u8]) -> bool {
    if privilege::permission_denied(stdout, stderr) {
        return true;
    }
    let text = format!(
        "{}\n{}",
        String::from_utf8_lossy(stdout),
        String::from_utf8_lossy(stderr)
    )
    .to_ascii_lowercase();
    [
        "failed to calculate sha256 checksum",
        "sha256 checksum information not available",
        "failed to calculate sha256",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum IntegrityCategory {
    ContentChanged,
    Missing,
    MetadataChanged,
    Config,
    Unverified,
}

fn integrity_category(line: &str, kind: &str) -> Option<IntegrityCategory> {
    let line = line.trim();
    if line.is_empty() {
        return None;
    }
    if kind == "dpkg" {
        let mut fields = line.split_whitespace();
        let result = fields.next()?;
        if result == "missing" {
            let config = fields.clone().next() == Some("c");
            if line.ends_with("(Permission denied)") || line.ends_with("(Operation not permitted)")
            {
                return Some(IntegrityCategory::Unverified);
            }
            return Some(if config {
                IntegrityCategory::Config
            } else {
                IntegrityCategory::Missing
            });
        }
        if result.len() != 9 {
            return None;
        }
        let mut flags = ['.'; 9];
        for (slot, ch) in flags.iter_mut().zip(result.chars()) {
            *slot = ch;
        }
        if flags.iter().all(|flag| matches!(flag, '?' | '.')) {
            return Some(IntegrityCategory::Unverified);
        }
        let config = fields.next() == Some("c");
        if config {
            return Some(IntegrityCategory::Config);
        }
        if flags[0] == 'S' || flags[2] == '5' || flags[2] == 'U' {
            return Some(IntegrityCategory::ContentChanged);
        }
        if flags.iter().any(|flag| !matches!(flag, '?' | '.')) {
            return Some(IntegrityCategory::MetadataChanged);
        }
        return Some(IntegrityCategory::Unverified);
    }
    if kind == "rpm" {
        let mut fields = line.split_whitespace();
        let flags = fields.next()?;
        if flags == "missing" {
            let lower = line.to_ascii_lowercase();
            if lower.contains("permission denied") || lower.contains("operation not permitted") {
                return Some(IntegrityCategory::Unverified);
            }
            return Some(IntegrityCategory::Missing);
        }
        if flags.len() < 9 {
            return None;
        }
        let config = fields.clone().next() == Some("c");
        if config {
            return Some(IntegrityCategory::Config);
        }
        let mut values = ['.'; 9];
        for (slot, ch) in values.iter_mut().zip(flags.chars()) {
            *slot = ch;
        }
        if values.iter().all(|flag| matches!(flag, '?' | '.')) {
            return Some(IntegrityCategory::Unverified);
        }
        if values[0] == 'S' || values[2] == '5' || values[2] == 'U' {
            return Some(IntegrityCategory::ContentChanged);
        }
        if values.iter().any(|flag| !matches!(flag, '?' | '.')) {
            return Some(IntegrityCategory::MetadataChanged);
        }
        return Some(IntegrityCategory::Unverified);
    }
    None
}

#[cfg(test)]
fn dpkg_unverified(line: &str) -> bool {
    integrity_category(line, "dpkg") == Some(IntegrityCategory::Unverified)
}

pub fn integrity(package: Option<&str>) -> Check {
    progress::report(4, "Целостность пакетов · подготовка");
    let Some((name, flags)) = [
        ("dpkg", &["--verify-format=rpm", "--verify"][..]),
        ("rpm", &["-Va", "--noscripts"][..]),
        ("pacman", &["-Qkk", "--color", "never"][..]),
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
    let replay_program = command.get_program().to_owned();
    let replay_args = command
        .get_args()
        .map(std::ffi::OsStr::to_owned)
        .collect::<Vec<_>>();
    progress::report(24, "Целостность пакетов · чтение базы и файлов");
    let mut output = command.output()?;
    if integrity_needs_elevation(&output.stdout, &output.stderr) && privilege::can_prompt() {
        progress::report(48, "Целостность пакетов · запрос прав администратора");
        output = privilege::run_privileged(std::path::Path::new(&replay_program), &replay_args)?;
    }
    progress::report(82, "Целостность пакетов · анализ результата");
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    if name == "pacman" {
        return check_pacman(&stdout, &stderr, output.status);
    }
    let mut unverified = Vec::new();
    let mut content = Vec::new();
    let mut missing = Vec::new();
    let mut metadata = Vec::new();
    let mut configs = Vec::new();
    let mut other = Vec::new();
    for line in stdout.lines().filter(|line| !line.trim().is_empty()) {
        if name == "apk" && matches!(line.trim(), "m dev/shm/" | "m sys/" | "m proc/") {
            continue;
        }
        match integrity_category(line, name) {
            Some(IntegrityCategory::Unverified) => unverified.push(line),
            Some(IntegrityCategory::ContentChanged) => content.push(line),
            Some(IntegrityCategory::Missing) => missing.push(line),
            Some(IntegrityCategory::MetadataChanged) => metadata.push(line),
            Some(IntegrityCategory::Config) => configs.push(line),
            None => other.push(line),
        }
    }
    for (heading, description, records) in [
        (
            "Изменено содержимое или хеш файлов",
            "содержимое изменено",
            content.as_slice(),
        ),
        ("Файлы отсутствуют", "файл отсутствует", missing.as_slice()),
        (
            "Изменены права, владелец, группа или тип",
            "изменены метаданные",
            metadata.as_slice(),
        ),
        (
            "Локально изменённые файлы конфигурации (справочно)",
            "локально изменён файл конфигурации",
            configs.as_slice(),
        ),
        ("Прочие записи проверки", "прочая запись", other.as_slice()),
    ] {
        print_integrity_category(heading, description, records);
    }
    let unavailable: Vec<_> = unverified
        .iter()
        .map(|line| {
            line.split_once(char::is_whitespace)
                .map_or(*line, |(_, details)| details.trim_start())
        })
        .collect();
    print_integrity_category(
        "Проверка не выполнена",
        "проверка не выполнена",
        &unavailable,
    );
    for line in stderr.lines().take(30) {
        eprintln!("{line}");
    }
    let findings = !content.is_empty()
        || !missing.is_empty()
        || !metadata.is_empty()
        || !configs.is_empty()
        || !other.is_empty();
    if !output.status.success()
        && ((!findings && unverified.is_empty()) || output.status.code() != Some(1))
    {
        return Err(io::Error::other(format!(
            "Проверка не завершилась ({})",
            output.status
        )));
    }
    if !unverified.is_empty()
        || stderr.lines().any(|line| {
            line.contains("Permission denied") || line.trim_start().starts_with("error:")
        })
    {
        println!("Часть данных недоступна. Итог проверки неполный.");
        return Ok(Outcome::Unavailable);
    }
    if !findings {
        println!("В доступных сведениях отклонений не найдено.");
        Ok(Outcome::Complete)
    } else {
        println!(
            "Записей об отклонениях: {} (содержимое: {}, отсутствуют: {}, метаданные: {}, конфигурация: {}, прочие: {}).",
            content.len() + missing.len() + metadata.len() + configs.len() + other.len(),
            content.len(),
            missing.len(),
            metadata.len(),
            configs.len(),
            other.len()
        );
        Ok(Outcome::Findings)
    }
}

#[cfg(test)]
#[test]
fn dpkg_distinguishes_unverified_paths_from_findings() {
    for line in [
        "missing     /var/lib/private/entry (Permission denied)",
        "missing   c /etc/private.conf (Operation not permitted)",
        "????????? c /etc/sudoers",
    ] {
        assert!(dpkg_unverified(line), "{line}");
    }
    for line in [
        "missing   c /etc/really-missing.conf",
        "missing     /opt/manual (example)",
        "??S??????   /usr/share/applications/example.desktop",
        "??5??????   /usr/bin/changed",
        "?M???????   /usr/bin/wrong-type",
    ] {
        assert!(!dpkg_unverified(line), "{line}");
    }
}

#[cfg(test)]
mod integrity_tests {
    use super::*;

    #[test]
    fn categories_cover_dpkg_and_rpm_records() {
        assert_eq!(
            integrity_category("??5??????   /usr/bin/changed", "dpkg"),
            Some(IntegrityCategory::ContentChanged)
        );
        assert_eq!(
            integrity_category("missing     /opt/manual", "dpkg"),
            Some(IntegrityCategory::Missing)
        );
        assert_eq!(
            integrity_category("?M???????   /usr/bin/wrong-type", "dpkg"),
            Some(IntegrityCategory::MetadataChanged)
        );
        assert_eq!(
            integrity_category("??5?????? c /etc/changed.conf", "dpkg"),
            Some(IntegrityCategory::Config)
        );
        assert_eq!(
            integrity_category("missing   c /etc/private.conf (Permission denied)", "dpkg"),
            Some(IntegrityCategory::Unverified)
        );
        assert_eq!(
            integrity_category("S.5....T.  c /etc/changed.conf", "rpm"),
            Some(IntegrityCategory::Config)
        );
        assert_eq!(
            integrity_category("S.5....T.    /usr/bin/changed", "rpm"),
            Some(IntegrityCategory::ContentChanged)
        );
        assert_eq!(
            integrity_category("missing     /usr/lib/missing", "rpm"),
            Some(IntegrityCategory::Missing)
        );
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
    progress::report(3, "Файловая система · анализ точки монтирования");
    let path = target.canonicalize()?;
    let mount_info = fs::read_to_string("/proc/self/mountinfo")?;
    let Some((kind, options, super_options)) = mount_info
        .lines()
        .filter_map(|line| mount_at(line, &path))
        .next_back()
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
        println!(
            "Проверены только метаданные точки монтирования и свободное место. Структура файловой системы не проверялась; для неё нужна отдельная проверка filesystem --scrub (для некоторых ФС — офлайн из среды восстановления)."
        );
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
    progress::report(42, &format!("Файловая система · проверка {kind}"));
    let command_args = args
        .iter()
        .map(std::ffi::OsString::from)
        .chain(std::iter::once(path.as_os_str().to_owned()))
        .collect::<Vec<_>>();
    let result =
        privilege::run_with_permission_fallback(&tool, &command_args, "Проверка файловой системы")?;
    let output = result.output;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    print!("{stdout}");
    eprint!("{stderr}");
    if result.elevated {
        println!("Проверка файловой системы выполнена с правами администратора.");
    }
    progress::report(88, "Файловая система · анализ результата");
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
    progress::report(3, "Файловая система · проверка блочного устройства");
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
    progress::report(45, "Файловая система · запуск e2fsck");
    let args = [
        std::ffi::OsString::from("-f"),
        std::ffi::OsString::from("-n"),
        device.as_os_str().to_owned(),
    ];
    let result = privilege::run_with_permission_fallback(&tool, &args, "Офлайн-проверка ext")?;
    print!("{}", String::from_utf8_lossy(&result.output.stdout));
    eprint!("{}", String::from_utf8_lossy(&result.output.stderr));
    if result.elevated {
        println!("e2fsck выполнен с правами администратора.");
    }
    progress::report(90, "Файловая система · анализ e2fsck");
    let status = result.output.status;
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
    progress::report(5, "Оперативная память · подготовка теста");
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
    println!(
        "Короткий smoke-тест memtester: {size} МиБ, один проход. Это проверка доступной выделяемой области, а не полная аппаратная диагностика ОЗУ."
    );
    println!(
        "Для полной проверки памяти используйте memtest86+ с загрузочного носителя и несколько проходов."
    );
    progress::report(35, &format!("Оперативная память · {size} МиБ"));
    let output = Command::new(tool)
        .args([format!("{size}M"), "1".into()])
        .output()?;
    progress::report(92, "Оперативная память · анализ результата");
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
        println!("Область памяти не удалось закрепить в ОЗУ (mlock/RLIMIT_MEMLOCK). Результат ограничен выделенной областью и может включать подкачку.");
        return Ok(Outcome::Unavailable);
    }
    Ok(Outcome::Complete)
}

fn structured_check(
    id: &'static str,
    label: &'static str,
    duration_ms: u64,
    result: &Check,
) -> CheckResult {
    let (status, findings) = match result {
        Ok(Outcome::Complete) => (Status::Complete, Vec::new()),
        Ok(Outcome::Findings) => (
            Status::Findings,
            vec![Finding::new(
                format!("{id}.findings"),
                Severity::Warning,
                id,
                "Проверка обнаружила замечания. Подробности доступны в выводе этапа.",
            )
            .with_recommendation("Изучите подробности этапа и выполните рекомендации диагностики.")],
        ),
        Ok(Outcome::Unavailable) => (
            Status::Partial,
            vec![Finding::new(
                format!("{id}.partial"),
                Severity::Warning,
                id,
                "Часть данных недоступна, результат проверки неполный.",
            )
            .with_recommendation(
                "Проверьте права доступа, оборудование и установленные зависимости, затем повторите проверку.",
            )],
        ),
        Err(error) => {
            println!("Ошибка этапа: {error}");
            (
                Status::Error,
                vec![Finding::new(
                    format!("{id}.failed"),
                    Severity::Error,
                    id,
                    format!("Этап не завершён: {error}"),
                )
                .with_recommendation(
                    "Просмотрите сообщение об ошибке и повторите диагностику после устранения причины.",
                )],
            )
        }
    };
    CheckResult {
        id: id.to_owned(),
        label: label.to_owned(),
        status,
        exit_code: None,
        duration_ms,
        findings,
        evidence: None,
    }
}

pub fn full() -> Check {
    let started_at = Instant::now();
    let started_unix_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0);
    progress::report(1, "Полная диагностика · подготовка");
    println!(
        "Система: {}",
        super::release_value("PRETTY_NAME").unwrap_or_else(|| "Linux".into())
    );
    type CheckEntry = (&'static str, &'static str, fn() -> Check);
    let checks: [CheckEntry; 7] = [
        ("integrity", "Целостность пакетов", || {
            integrity(None)
        }),
        ("filesystem", "Файловая система", || {
            filesystem_at(std::path::Path::new("/"), false, false)
        }),
        ("memory", "Оперативная память", || {
            memory(false)
        }),
        ("battery", "Батарея", || {
            super::battery_status().map(|found| {
                if found {
                    Outcome::Complete
                } else {
                    Outcome::Unavailable
                }
            })
        }),
        ("events", "События ядра", || {
            super::events("24").map(|()| Outcome::Complete)
        }),
        ("kernel", "Обновления ядра", || {
            super::kernel::check().map(|()| Outcome::Complete)
        }),
        ("smart", "SMART накопителей", || {
            super::smart(false)
        }),
    ];
    let mut findings = false;
    let mut incomplete = false;
    let mut summary = Vec::new();
    let mut structured_checks = Vec::with_capacity(checks.len());
    let total = checks.len();
    for (index, (id, label, check)) in checks.into_iter().enumerate() {
        let start = (5 + index * 90 / total) as u8;
        let end = (5 + (index + 1) * 90 / total) as u8;
        progress::report(start, &format!("Полная диагностика · {label}"));
        println!("\n=== {label} ===");
        let check_started = Instant::now();
        let check_result = progress::with_span(start, end, check);
        let duration_ms = check_started.elapsed().as_millis() as u64;
        let result = match &check_result {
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
                "ошибка этапа"
            }
        };
        structured_checks.push(structured_check(id, label, duration_ms, &check_result));
        summary.push((label, result));
        progress::report(end, &format!("{label} · этап обработан"));
    }
    progress::report(96, "Полная диагностика · итоги");
    println!("\n=== Итоги ===");
    for (label, result) in &summary {
        println!("{label}: {result}");
    }
    if let Some(id) = std::env::var("SYSTEMCARE_REPORT_ID")
        .ok()
        .filter(|value| !value.is_empty())
    {
        let report = DiagnosticReport::new(
            id,
            "full",
            started_unix_ms,
            started_at.elapsed().as_millis() as u64,
            structured_checks,
        );
        let encoded = serde_json::to_string(&report).map_err(io::Error::other)?;
        println!("{STREAM_MARKER}{encoded}");
    }
    if std::env::var_os("SYSTEMCARE_RECORD_STAGES").is_some() {
        let issues = summary
            .iter()
            .filter_map(|(label, result)| {
                matches!(
                    *result,
                    "есть замечания" | "недоступно или выполнено частично" | "ошибка этапа"
                )
                .then_some(format!("{label}: {result}"))
            })
            .collect::<Vec<_>>();
        println!("@systemcare:stages:{}", serde_json::json!(issues));
    }
    progress::report(100, "Полная диагностика завершена");
    Ok(if findings {
        Outcome::Findings
    } else if incomplete {
        Outcome::Unavailable
    } else {
        Outcome::Complete
    })
}

#[cfg(test)]
mod pacman_integrity_tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    const CLEAN: &str = "fixture: 1 total file, 0 altered files\n";
    const BACKUP: &str = concat!(
        "backup file: fixture: /etc/fixture.conf (Modification time mismatch)\n",
        "backup file: fixture: /etc/fixture.conf (Size mismatch)\n",
        "backup file: fixture: /etc/fixture.conf (SHA256 checksum mismatch)\n",
        "fixture: 14 total files, 0 altered files\n",
    );
    const ALTERED: &str = "payload: 30 total files, 1 altered file\n";
    const WARNING: &str = "warning: payload: /usr/share/payload (Permissions mismatch)\n";

    fn exited(code: i32) -> ExitStatus {
        ExitStatus::from_raw(code << 8)
    }

    #[test]
    fn structured_check_preserves_error_status_and_detail() {
        let result = Err(io::Error::other("boom"));
        let check = structured_check("sample", "Пример", 1, &result);
        assert_eq!(check.status, Status::Error);
        assert!(check.findings[0].message.contains("boom"));
    }

    #[test]
    fn protected_or_unreadable_integrity_data_requests_elevation() {
        assert!(integrity_needs_elevation(
            b"",
            b"error: failed to calculate SHA256 checksum for /etc/shadow"
        ));
        assert!(integrity_needs_elevation(
            b"",
            b"warning: /dev/nvme0: Permission denied"
        ));
        assert!(!integrity_needs_elevation(
            b"package: 1 altered file (SHA256 checksum mismatch)\n",
            b""
        ));
    }

    #[test]
    fn clean_package_totals_are_not_printed_or_counted() {
        let report = PacmanIntegrity::parse(CLEAN);
        assert!(report.backups.is_empty());
        assert!(report.altered.is_empty());
        assert!(report.unverified.is_empty());
        assert_eq!(report.outcome(exited(0), "").unwrap(), Outcome::Complete);
    }

    #[test]
    fn backup_notices_are_informational() {
        let report = PacmanIntegrity::parse(BACKUP);
        assert_eq!(report.backups.len(), 3);
        assert!(report.altered.is_empty());
        assert_eq!(report.outcome(exited(0), "").unwrap(), Outcome::Complete);
    }

    #[test]
    fn backup_notices_do_not_mask_altered_packages() {
        let plural = "another: 2 total files, 2 altered files";
        let stdout = format!("{BACKUP}{ALTERED}{plural}\n");
        let report = PacmanIntegrity::parse(&stdout);
        assert_eq!(report.backups.len(), 3);
        assert_eq!(report.altered, [ALTERED.trim_end(), plural]);
        assert_eq!(
            report.outcome(exited(1), WARNING).unwrap(),
            Outcome::Findings
        );
    }

    #[test]
    fn successful_exit_with_warning_is_not_clean() {
        let report = PacmanIntegrity::parse(CLEAN);
        assert_eq!(
            report.outcome(exited(0), WARNING).unwrap(),
            Outcome::Findings
        );
    }

    #[test]
    fn missing_sync_database_does_not_change_local_check_result() {
        let report = PacmanIntegrity::parse(BACKUP);
        let stderr = "warning: database file for 'core' does not exist (use '-Sy' to download)\n";
        assert_eq!(
            report.outcome(exited(0), stderr).unwrap(),
            Outcome::Complete
        );
    }

    #[test]
    fn unreadable_data_is_incomplete_even_with_altered_files() {
        let report = PacmanIntegrity::parse(ALTERED);
        for diagnostic in [
            "warning: payload: /usr/share/payload (Permission denied)",
            "warning: payload: /usr/share/payload (failed to calculate SHA256 checksum)",
            "warning: payload: /usr/share/payload (SHA256 checksum information not available)",
            "error: failed to initialize alpm library",
        ] {
            assert_eq!(
                report.outcome(exited(1), diagnostic).unwrap(),
                Outcome::Unavailable,
                "{diagnostic}"
            );
        }
    }

    #[test]
    fn missing_metadata_or_unknown_output_is_incomplete() {
        for line in ["fixture: no mtree file", "unknown log, 0 altered files"] {
            let report = PacmanIntegrity::parse(line);
            assert_eq!(report.unverified, [line]);
            assert_eq!(report.outcome(exited(0), "").unwrap(), Outcome::Unavailable);
        }
    }

    #[test]
    fn unexplained_nonzero_exit_or_signal_is_an_error() {
        let report = PacmanIntegrity::parse(BACKUP);
        assert!(report.outcome(exited(1), "").is_err());
        let report = PacmanIntegrity::parse(ALTERED);
        assert!(report.outcome(exited(2), WARNING).is_err());
        assert!(report.outcome(ExitStatus::from_raw(15), WARNING).is_err());
    }
}
