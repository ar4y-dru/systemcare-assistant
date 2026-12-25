use crate::config::{self, ReportsConfig};
use crate::result::{DiagnosticReport, Severity, Status, STREAM_MARKER};
use serde::Serialize;
use serde_json::{json, Value};
use std::env;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

const METADATA: &str = "@systemcare:report:";
const STAGES: &str = "@systemcare:stages:";
const PROGRESS: &str = "@systemcare:progress:";
const METADATA_TAIL_LIMIT: u64 = 256 * 1024;

#[derive(Debug, Serialize)]
struct RetentionResult {
    scanned: usize,
    kept: usize,
    removed: Vec<String>,
}

fn report_timestamp(id: &str) -> Option<u64> {
    id.split_once('-')?.0.parse().ok()
}

fn prune_reports(
    dir: &Path,
    now_unix_ms: u64,
    settings: &ReportsConfig,
    dry_run: bool,
) -> io::Result<RetentionResult> {
    let reports = ids(dir)?;
    let scanned = reports.len();
    let max_age_ms = u64::from(settings.retention_days) * 24 * 60 * 60 * 1_000;
    let mut kept = 0;
    let mut removed = Vec::new();
    for (position, id) in reports.into_iter().enumerate() {
        let within_count = settings.max_reports == 0 || position < settings.max_reports;
        let within_age = settings.retention_days == 0
            || report_timestamp(&id)
                .is_none_or(|started| now_unix_ms.saturating_sub(started) <= max_age_ms);
        if within_count && within_age {
            kept += 1;
            continue;
        }
        if !dry_run {
            fs::remove_file(dir.join(format!("{id}.txt")))?;
        }
        removed.push(id);
    }
    Ok(RetentionResult {
        scanned,
        kept,
        removed,
    })
}

fn prune_after_save(dir: &Path) -> io::Result<()> {
    let settings = config::load()?.reports;
    if !settings.auto_prune {
        return Ok(());
    }
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0);
    prune_reports(dir, now, &settings, false)?;
    Ok(())
}

pub(crate) fn state_directory() -> io::Result<PathBuf> {
    let base = env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/state")))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            io::Error::other("Укажите абсолютный XDG_STATE_HOME или HOME для сохранения отчётов.")
        })?;
    Ok(base.join("systemcare"))
}

fn directory() -> io::Result<PathBuf> {
    Ok(state_directory()?.join("reports"))
}

pub fn record_full(scheduled: bool) -> io::Result<ExitCode> {
    let dir = directory()?;
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?;
    let id = format!("{}-{}", timestamp.as_millis(), std::process::id());
    let partial = dir.join(format!("{id}.partial"));
    let mut report = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&partial)?;
    if env::var_os("SYSTEMCARE_GUI_JOB").is_some() {
        println!("@systemcare:partial:{id}");
        io::stdout().flush()?;
    }
    let (input, output) = UnixStream::pair()?;
    let stdout: OwnedFd = output.try_clone()?.into();
    let stderr: OwnedFd = output.into();
    let show_progress =
        env::var_os("SYSTEMCARE_GUI_JOB").is_some() || env::var_os("SYSTEMCARE_PROGRESS").is_some();
    let mut child_command = Command::new(env::current_exe()?);
    child_command
        .arg("full")
        .env_remove("SYSTEMCARE_GUI_JOB")
        .env("SYSTEMCARE_RECORD_STAGES", "1")
        .env("SYSTEMCARE_REPORT_ID", &id)
        .stdin(Stdio::null())
        .stdout(Stdio::from(stdout))
        .stderr(Stdio::from(stderr));
    if show_progress {
        child_command.env("SYSTEMCARE_PROGRESS", "1");
    } else {
        child_command.env_remove("SYSTEMCARE_PROGRESS");
    }
    let mut child = child_command.spawn()?;
    // Command keeps configured stdio handles alive; release them so the child
    // owns the only write end and the reader below can observe EOF.
    drop(child_command);
    let mut console = io::stdout().lock();
    let mut reader = BufReader::new(input);
    let mut chunk = Vec::new();
    let mut write_error = None;
    let mut issues = Vec::new();
    let mut structured_report: Option<DiagnosticReport> = None;
    while reader.read_until(b'\n', &mut chunk)? != 0 {
        if chunk.starts_with(PROGRESS.as_bytes()) {
            let _ = console.write_all(&chunk);
            let _ = console.flush();
            chunk.clear();
            continue;
        }
        if let Some(data) = chunk.strip_prefix(STREAM_MARKER.as_bytes()) {
            if let Ok(report) = serde_json::from_slice::<DiagnosticReport>(data) {
                structured_report = Some(report);
            }
            chunk.clear();
            continue;
        }
        if let Some(data) = chunk.strip_prefix(STAGES.as_bytes()) {
            if let Ok(stages) = serde_json::from_slice::<Vec<String>>(data) {
                issues = stages;
                chunk.clear();
                continue;
            }
        }
        if write_error.is_none() {
            if let Err(error) = report.write_all(&chunk) {
                write_error = Some(error);
            }
        }
        // A closed console should not stop an explicitly requested report.
        let _ = console.write_all(&chunk);
        let _ = console.flush();
        chunk.clear();
    }
    let status = child.wait()?;
    if let Some(error) = write_error {
        return Err(error);
    }
    writeln!(report, "\nКод завершения: {status}")?;
    let result = structured_report
        .as_ref()
        .map(|report| report.status.as_str())
        .unwrap_or(match status.code() {
            Some(0) => "complete",
            Some(1) if !issues.is_empty() => "findings",
            Some(3) => "partial",
            _ => "error",
        });
    if let Some(report) = &structured_report {
        issues = report
            .checks
            .iter()
            .filter(|check| {
                matches!(
                    check.status,
                    Status::Findings | Status::Partial | Status::Error
                ) || check
                    .findings
                    .iter()
                    .any(|finding| finding.severity == Severity::Error)
            })
            .flat_map(|check| {
                check
                    .findings
                    .iter()
                    .map(|finding| format!("{}: {}", finding.code, finding.message))
            })
            .collect();
    }
    if result == "error" && issues.is_empty() {
        issues.push("Диагностика завершилась с ошибкой.".into());
    }
    let mut metadata = json!({
        "origin": if scheduled { "scheduled" } else { "manual" },
        "status": result, "exit_code": status.code(), "issues": issues
    });
    if let Some(report) = &structured_report {
        metadata["diagnostic_report"] = json!(report);
    }
    writeln!(report, "{METADATA}{metadata}")?;
    report.sync_all()?;
    let finished = dir.join(format!("{id}.txt"));
    fs::hard_link(&partial, &finished)?;
    fs::remove_file(partial)?;
    let _ = writeln!(console, "Отчёт сохранён: {}", finished.display());
    if scheduled && notifications_enabled().unwrap_or(false) {
        let previous = ids(&dir)?
            .into_iter()
            .filter(|other| *other < id)
            .find_map(|other| {
                read_metadata(&dir, &other)
                    .ok()
                    .filter(|data| data["origin"] == "scheduled")
            });
        let prior = previous.as_ref().and_then(|data| data["issues"].as_array());
        let new = issues
            .iter()
            .filter(|issue| {
                !prior.is_some_and(|old| old.iter().any(|entry| entry.as_str() == Some(issue)))
            })
            .cloned()
            .collect::<Vec<_>>();
        if !new.is_empty() {
            let _ = notify(
                "Фоновая диагностика SystemCare",
                &format!("{}\nОтчёт {}", new.join("\n"), id),
            );
        }
    }
    if let Err(error) = prune_after_save(&dir) {
        eprintln!("Не удалось применить политику хранения отчётов: {error}");
    }
    Ok(ExitCode::from(
        status
            .code()
            .and_then(|code| u8::try_from(code).ok())
            .unwrap_or(1),
    ))
}

fn report_id(value: &str) -> bool {
    let Some((time, pid)) = value.split_once('-') else {
        return false;
    };
    !time.is_empty()
        && !pid.is_empty()
        && time
            .bytes()
            .chain(pid.bytes())
            .all(|byte| byte.is_ascii_digit())
}

fn ids(dir: &Path) -> io::Result<Vec<String>> {
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        let name = entry.file_name();
        if let Some(id) = Path::new(&name)
            .file_stem()
            .and_then(|stem| stem.to_str())
            .filter(|id| {
                Path::new(&name).extension().is_some_and(|ext| ext == "txt") && report_id(id)
            })
        {
            ids.push(id.to_owned());
        }
    }
    ids.sort_unstable_by(|a, b| b.cmp(a));
    Ok(ids)
}

pub fn list(plain: bool) -> io::Result<()> {
    let dir = directory()?;
    let ids = ids(&dir)?;
    if plain {
        for id in ids {
            println!("{id}");
        }
        return Ok(());
    }
    println!("Папка отчётов: {}", dir.display());
    if ids.is_empty() {
        println!("Сохранённых отчётов пока нет.");
    } else {
        for id in ids {
            println!("{id}");
        }
        println!("Для просмотра используйте systemcare reports ID.");
    }
    Ok(())
}

pub fn show(id: &str) -> io::Result<()> {
    if !report_id(id) {
        return Err(io::Error::other(
            "Неверный идентификатор отчёта. Используйте systemcare reports.",
        ));
    }
    let file = open_report(&directory()?, id)?;
    let mut reader = BufReader::new(file);
    let mut chunk = Vec::new();
    let mut output = io::stdout().lock();
    while reader.read_until(b'\n', &mut chunk)? != 0 {
        if !chunk.starts_with(METADATA.as_bytes()) {
            output.write_all(&chunk)?;
        }
        chunk.clear();
    }
    Ok(())
}

fn open_report(dir: &Path, id: &str) -> io::Result<fs::File> {
    let path = dir.join(format!("{id}.txt"));
    // O_NOFOLLOW rejects symlinks; O_NONBLOCK prevents blocking on a substituted FIFO.
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(0o400000 | 0o4000)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Отчёт должен быть обычным файлом."));
    }
    Ok(file)
}

fn read_metadata(dir: &Path, id: &str) -> io::Result<Value> {
    let mut file = open_report(dir, id)?;
    let len = file.metadata()?.len();
    let read_len = len.min(METADATA_TAIL_LIMIT);
    file.seek(SeekFrom::Start(len.saturating_sub(read_len)))?;
    let mut tail = Vec::new();
    file.take(read_len).read_to_end(&mut tail)?;
    let tail = String::from_utf8_lossy(&tail);
    for line in tail.lines().rev() {
        if let Some(raw) = line.strip_prefix(METADATA) {
            if let Ok(data) = serde_json::from_str::<Value>(raw) {
                return Ok(data);
            }
        }
        let status = match line {
            "Проверка отменена. Отчёт частичный." => "cancelled",
            "Код завершения: exit status: 0" => "complete",
            "Код завершения: exit status: 1" => "findings",
            "Код завершения: exit status: 3" => "partial",
            other if other.starts_with("Код завершения: ") => "error",
            _ => continue,
        };
        return Ok(json!({"origin": "unknown", "status": status}));
    }
    Ok(json!({"origin": "unknown", "status": "unknown"}))
}

pub(crate) fn last_status() -> io::Result<Value> {
    let dir = directory()?;
    let Some(id) = ids(&dir)?.into_iter().next() else {
        return Ok(Value::Null);
    };
    let data = read_metadata(&dir, &id)?;
    Ok(json!({
        "status": data["status"], "issues": data["issues"],
        "started_unix_ms": id.split_once('-').and_then(|(time, _)| time.parse::<u64>().ok())
    }))
}
pub(crate) fn latest_diagnostic_report() -> io::Result<Option<Value>> {
    let dir = directory()?;
    let Some(id) = ids(&dir)?.into_iter().next() else {
        return Ok(None);
    };
    let data = read_metadata(&dir, &id)?;
    let report = &data["diagnostic_report"];
    if report.is_null() {
        return Ok(None);
    }
    Ok(Some(json!({"id": id, "report": report})))
}

const PRUNE_USAGE: &str = "systemcare reports --prune [--dry-run] [--json]";

pub fn prune(args: &[&str]) -> io::Result<()> {
    let mut dry_run = false;
    let mut json_format = false;
    for arg in args {
        match *arg {
            "--dry-run" => dry_run = true,
            "--json" => json_format = true,
            "--help" | "-h" => {
                println!("{PRUNE_USAGE}");
                return Ok(());
            }
            _ => return Err(io::Error::other(PRUNE_USAGE)),
        }
    }
    let settings = config::load()?.reports;
    let dir = directory()?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0);
    let result = prune_reports(&dir, now, &settings, dry_run)?;
    if json_format {
        return crate::write_json(&json!({
            "schema_version": 1,
            "dry_run": dry_run,
            "scanned": result.scanned,
            "kept": result.kept,
            "removed": result.removed,
        }));
    }
    if dry_run {
        println!(
            "Будет удалено отчётов: {}; останется: {}.",
            result.removed.len(),
            result.kept
        );
    } else {
        println!(
            "Удалено отчётов: {}; осталось: {}.",
            result.removed.len(),
            result.kept
        );
    }
    for id in result.removed {
        println!("{id}");
    }
    Ok(())
}

pub(crate) fn status_label(status: &str) -> &str {
    match status {
        "complete" => "завершена",
        "findings" => "есть замечания",
        "partial" => "выполнена частично",
        "cancelled" => "отменена",
        "error" => "ошибка",
        _ => "статус неизвестен",
    }
}

pub fn history(rows: bool, json_format: bool) -> io::Result<()> {
    let dir = directory()?;
    let reports = ids(&dir)?
        .into_iter()
        .map(|id| {
            let mut data = read_metadata(&dir, &id)
                .unwrap_or_else(|_| json!({"origin": "unknown", "status": "unknown"}));
            let started = id
                .split_once('-')
                .and_then(|(time, _)| time.parse::<u64>().ok());
            if !data.is_object() {
                data = json!({"origin": "unknown", "status": "unknown"});
            }
            data["id"] = json!(id);
            data["started_unix_ms"] = json!(started);
            data["path"] = json!(dir.join(format!("{id}.txt")).to_string_lossy());
            data
        })
        .collect::<Vec<_>>();
    if json_format {
        return crate::write_json(&json!({"schema_version": 1, "reports": reports}));
    }
    if reports.is_empty() && !rows {
        println!("Сохранённых отчётов пока нет.");
    }
    for report in reports {
        let field = |key: &str| report[key].as_str().unwrap_or("unknown");
        if rows {
            println!("{}\t{}\t{}", field("id"), field("status"), field("origin"));
        } else {
            let date = report["started_unix_ms"]
                .as_i64()
                .and_then(chrono::DateTime::from_timestamp_millis)
                .map(|date| date.format("%Y-%m-%d %H:%M:%S UTC").to_string());
            let origin = if field("origin") == "scheduled" {
                "  ·  По расписанию"
            } else {
                ""
            };
            println!(
                "{}  ·  {}{origin}  ·  {}",
                date.as_deref().unwrap_or_else(|| field("id")),
                status_label(field("status")),
                field("path")
            );
        }
    }
    Ok(())
}

pub(crate) fn notifications_enabled() -> io::Result<bool> {
    let enabled = state_directory()?.join("notifications");
    match fs::symlink_metadata(enabled) {
        Ok(meta) => Ok(meta.is_file()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub fn notifications(args: &[&str]) -> io::Result<()> {
    let dir = state_directory()?;
    let path = dir.join("notifications");
    match args {
        ["on"] => {
            DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .mode(0o600)
                .open(path)
            {
                Ok(_) => (),
                Err(error)
                    if error.kind() == io::ErrorKind::AlreadyExists && notifications_enabled()? => {
                }
                Err(error) => return Err(error),
            }
            if crate::system_tool("notify-send").is_none() {
                eprintln!("Для показа уведомлений установите notify-send (обычно пакет libnotify-bin или libnotify).");
            }
        }
        ["off"] => match fs::remove_file(path) {
            Ok(()) => (),
            Err(error) if error.kind() == io::ErrorKind::NotFound => (),
            Err(error) => return Err(error),
        },
        [] | ["status"] => (),
        _ => {
            return Err(io::Error::other(
                "systemcare reports --notifications [on|off|status]",
            ))
        }
    }
    println!(
        "{}",
        if notifications_enabled()? {
            "on"
        } else {
            "off"
        }
    );
    Ok(())
}

pub(crate) fn notify(title: &str, message: &str) -> io::Result<()> {
    let tool = crate::system_tool("notify-send")
        .ok_or_else(|| io::Error::other("notify-send недоступен."))?;
    let mut command = Command::new(tool);
    if env::var_os("DBUS_SESSION_BUS_ADDRESS").is_none() {
        let uid = fs::metadata("/proc/self")?;
        use std::os::unix::fs::MetadataExt;
        let bus = format!("/run/user/{}/bus", uid.uid());
        if !Path::new(&bus).exists() {
            return Ok(());
        }
        command.env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={bus}"));
    }
    command
        .args(["--app-name=SystemCare", "--", title, message])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()?;
    Ok(())
}

pub fn finish_cancelled(id: &str) -> io::Result<()> {
    if !report_id(id) {
        return Err(io::Error::other(
            "Неверный идентификатор частичного отчёта.",
        ));
    }
    let dir = directory()?;
    let partial = dir.join(format!("{id}.partial"));
    let mut file = OpenOptions::new()
        .append(true)
        .custom_flags(0o400000 | 0o4000)
        .open(&partial)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other(
            "Частичный отчёт должен быть обычным файлом.",
        ));
    }
    writeln!(file, "\nПроверка отменена. Отчёт частичный.")?;
    let metadata = json!({"origin": "manual", "status": "cancelled"});
    writeln!(file, "{METADATA}{metadata}")?;
    file.sync_all()?;
    fs::hard_link(&partial, dir.join(format!("{id}.txt")))?;
    fs::remove_file(partial)?;
    println!("Частичный отчёт сохранён.");
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::result::{CheckResult, Evidence, Finding};

    fn fixture(name: &str) -> (PathBuf, PathBuf) {
        let root = env::temp_dir().join(format!(
            "systemcare-reports-{name}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let reports = root.join("reports");
        fs::create_dir_all(&reports).unwrap();
        (root, reports)
    }

    #[test]
    fn metadata_tail_preserves_structured_diagnostic_report() {
        let (root, reports) = fixture("structured");
        let id = "1700000000000-42";
        let finding = Finding::new(
            "sample.findings",
            Severity::Warning,
            "sample",
            "Найдено расхождение.",
        )
        .with_recommendation("Проверьте подробности.");
        let check = CheckResult {
            id: "sample".into(),
            label: "Пример".into(),
            status: Status::Findings,
            exit_code: Some(1),
            duration_ms: 7,
            findings: vec![finding],
            evidence: Some(Evidence {
                stdout: "подробный вывод".into(),
                stderr: String::new(),
                truncated: false,
            }),
        };
        let diagnostic =
            DiagnosticReport::new(id.into(), "full", 1_700_000_000_000, 25, vec![check]);
        let metadata = json!({
            "origin": "manual",
            "status": "partial",
            "diagnostic_report": diagnostic,
        });
        let padding = "x".repeat(16 * 1024);
        fs::write(
            reports.join(format!("{id}.txt")),
            format!("{padding}\n{METADATA}{metadata}\n"),
        )
        .unwrap();

        let loaded = read_metadata(&reports, id).unwrap();
        assert_eq!(loaded["status"], "partial");
        assert_eq!(loaded["diagnostic_report"]["schema_version"], 1);
        assert_eq!(loaded["diagnostic_report"]["profile"], "full");
        assert_eq!(loaded["diagnostic_report"]["status"], "findings");
        assert_eq!(loaded["diagnostic_report"]["summary"]["findings"], 1);
        assert_eq!(loaded["diagnostic_report"]["checks"][0]["id"], "sample");
        assert_eq!(
            loaded["diagnostic_report"]["checks"][0]["findings"][0]["code"],
            "sample.findings"
        );
        assert_eq!(
            loaded["diagnostic_report"]["checks"][0]["findings"][0]["message"],
            "Найдено расхождение."
        );
        assert_eq!(
            loaded["diagnostic_report"]["checks"][0]["findings"][0]["recommendation"],
            "Проверьте подробности."
        );
        assert_eq!(
            loaded["diagnostic_report"]["checks"][0]["evidence"]["stdout"],
            "подробный вывод"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn retention_applies_age_and_count_limits_without_touching_dry_run() {
        let (root, reports) = fixture("retention");
        let now = 1_700_000_000_000u64;
        let day = 24 * 60 * 60 * 1_000u64;
        let ids = [
            format!("{}-1", now - day),
            format!("{}-2", now - 2 * day),
            format!("{}-3", now - 3 * day),
            format!("{}-4", now - 31 * day),
            format!("{}-5", now - 40 * day),
        ];
        for id in &ids {
            fs::write(reports.join(format!("{id}.txt")), "fixture").unwrap();
        }
        let settings = ReportsConfig {
            retention_days: 30,
            max_reports: 2,
            auto_prune: false,
        };

        let preview = prune_reports(&reports, now, &settings, true).unwrap();
        assert_eq!(preview.scanned, 5);
        assert_eq!(preview.kept, 2);
        assert_eq!(preview.removed, ids[2..].to_vec());
        assert!(ids
            .iter()
            .all(|id| reports.join(format!("{id}.txt")).exists()));

        let applied = prune_reports(&reports, now, &settings, false).unwrap();
        assert_eq!(applied.removed, preview.removed);
        assert!(reports.join(format!("{}.txt", ids[0])).exists());
        assert!(reports.join(format!("{}.txt", ids[1])).exists());
        assert!(ids[2..]
            .iter()
            .all(|id| !reports.join(format!("{id}.txt")).exists()));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn zero_limits_disable_retention() {
        let (root, reports) = fixture("retention-disabled");
        let id = "1-1";
        fs::write(reports.join(format!("{id}.txt")), "fixture").unwrap();
        let settings = ReportsConfig {
            retention_days: 0,
            max_reports: 0,
            auto_prune: false,
        };
        let result = prune_reports(&reports, u64::MAX, &settings, false).unwrap();
        assert_eq!(result.kept, 1);
        assert!(result.removed.is_empty());
        assert!(reports.join(format!("{id}.txt")).exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn legacy_reports_without_metadata_are_still_classified() {
        let (root, reports) = fixture("legacy");
        let id = "1700000000000-43";
        fs::write(
            reports.join(format!("{id}.txt")),
            "Проверка завершена.\nКод завершения: exit status: 3\n",
        )
        .unwrap();

        let loaded = read_metadata(&reports, id).unwrap();
        assert_eq!(loaded["origin"], "unknown");
        assert_eq!(loaded["status"], "partial");
        fs::remove_dir_all(root).unwrap();
    }
}
