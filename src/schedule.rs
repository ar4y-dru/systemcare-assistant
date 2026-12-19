use crate::system_tool;
use std::env;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const MARKER: &str = "# Created by SystemCareAssistant\n";
const CRON_MARKER: &str = " # systemcare:";
const USAGE: &str = "systemcare schedule [--systemd|--cron] list | add [health] daily HH:MM | add [health] weekly mon HH:MM | add [health] monthly DAY|last HH:MM | remove ID | upgrade";
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

#[derive(Clone, Copy)]
enum Backend {
    Systemd,
    Cron,
}

impl Backend {
    fn tool(self) -> io::Result<PathBuf> {
        let name = match self {
            Self::Systemd => "systemctl",
            Self::Cron => "crontab",
        };
        system_tool(name).ok_or_else(|| io::Error::other(format!("Утилита {name} недоступна.")))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JobKind {
    Full,
    Health,
}

struct Job {
    kind: JobKind,
    id: String,
    calendar: String,
    cron: String,
    last_day: bool,
}

fn parse_job(parts: &[&str]) -> Option<Job> {
    let (kind, parts) = match parts {
        ["health", rest @ ..] => (JobKind::Health, rest),
        _ => (JobKind::Full, parts),
    };
    let time = parts.last()?;
    let (hour, minute) = time.split_once(':')?;
    if hour.len() != 2
        || minute.len() != 2
        || !hour
            .bytes()
            .chain(minute.bytes())
            .all(|ch| ch.is_ascii_digit())
        || hour.parse::<u8>().ok()? > 23
        || minute.parse::<u8>().ok()? > 59
    {
        return None;
    }
    let (id, date, cron_day, cron_week, last_day) = match parts {
        ["daily", _] => (
            "daily".into(),
            "*-*-*".into(),
            "*".into(),
            "*".into(),
            false,
        ),
        ["weekly", day, _] => {
            let number = DAYS.iter().position(|entry| entry == day)? + 1;
            let name = format!("{}{}", day[..1].to_ascii_uppercase(), &day[1..]);
            (
                format!("weekly-{day}"),
                format!("{name} *-*-*"),
                "*".into(),
                (number % 7).to_string(),
                false,
            )
        }
        ["monthly", "last", _] => (
            "monthly-last".into(),
            "*-*-*".into(),
            "28-31".into(),
            "*".into(),
            true,
        ),
        ["monthly", day, _] => {
            if !day.bytes().all(|ch| ch.is_ascii_digit()) {
                return None;
            }
            let day = day
                .parse::<u8>()
                .ok()
                .filter(|day| (1..=31).contains(day))?;
            (
                format!("monthly-{day}"),
                format!("*-*-{day:02}"),
                day.to_string(),
                "*".into(),
                false,
            )
        }
        _ => return None,
    };
    let task = if kind == JobKind::Health {
        "health-"
    } else {
        ""
    };
    Some(Job {
        kind,
        id: format!("{task}{id}-{hour}{minute}"),
        calendar: format!("{date} {time}:00"),
        cron: format!("{minute} {hour} {cron_day} * {cron_week}"),
        last_day,
    })
}

fn valid_id(id: &str) -> bool {
    let Some((without_time, compact_time)) = id.rsplit_once('-') else {
        return false;
    };
    if compact_time.len() != 4 || !compact_time.bytes().all(|ch| ch.is_ascii_digit()) {
        return false;
    }
    let (task, frequency) = match without_time.strip_prefix("health-") {
        Some(frequency) => (Some("health"), frequency),
        None => (None, without_time),
    };
    let time = format!("{}:{}", &compact_time[..2], &compact_time[2..]);
    let mut parts = Vec::new();
    if let Some(task) = task {
        parts.push(task);
    }
    parts.extend(frequency.split('-'));
    parts.push(time.as_str());
    parse_job(&parts).is_some_and(|job| job.id == id)
}

fn systemd() -> io::Result<Command> {
    let mut command = Command::new(Backend::Systemd.tool()?);
    command.arg("--user");
    Ok(command)
}

fn systemd_ready() -> bool {
    systemd()
        .ok()
        .and_then(|mut command| {
            command
                .arg("show-environment")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .ok()
        })
        .is_some_and(|status| status.success())
}

fn config_dir() -> io::Result<PathBuf> {
    env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
        .map(|path| path.join("systemd/user"))
        .ok_or_else(|| io::Error::other("Не удалось определить папку пользовательских таймеров."))
}

fn path_text(path: &Path) -> io::Result<&str> {
    path.to_str()
        .filter(|value| path.is_absolute() && !value.chars().any(char::is_control))
        .ok_or_else(|| io::Error::other("Некорректный путь к программе или к папке отчётов."))
}

fn unit_quote(value: &str) -> String {
    format!(
        "\"{}\"",
        value
            .replace('\\', "\\\\")
            .replace('"', "\\\"")
            .replace('%', "%%")
    )
}

fn shell_quote(value: &str) -> io::Result<String> {
    if value.contains('%') {
        return Err(io::Error::other(
            "Cron не поддерживается для путей со знаком процента.",
        ));
    }
    Ok(format!("'{}'", value.replace('\'', "'\\''")))
}

fn state_path() -> Option<PathBuf> {
    env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
}

fn unit_paths(dir: &Path, id: &str) -> (PathBuf, PathBuf) {
    (
        dir.join(format!("systemcare-{id}.timer")),
        dir.join(format!("systemcare-{id}.service")),
    )
}

fn write_new(file: &Path, text: &str) -> io::Result<()> {
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(file)?;
    if let Err(error) = output.write_all(text.as_bytes()) {
        let _ = fs::remove_file(file);
        return Err(error);
    }
    Ok(())
}

fn owned(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file())
        && fs::read_to_string(path).is_ok_and(|data| data.starts_with(MARKER))
}

fn job_action(job: &Job) -> &'static str {
    match job.kind {
        JobKind::Full => "full --save --scheduled",
        JobKind::Health => "health --record --scheduled --json",
    }
}

fn systemd_action(job: &Job) -> String {
    if job.last_day {
        format!("schedule --run-if-due {}", job.id)
    } else {
        job_action(job).to_string()
    }
}

fn systemd_service_text(state: &str, executable: &str, action: &str) -> String {
    format!(
        "{MARKER}[Unit]\nDescription=SystemCareAssistant diagnostics\n[Service]\nType=oneshot\nTimeoutStartSec=2h\n{state}ExecStart=:{} {action}\nSuccessExitStatus=1 3\n",
        unit_quote(executable)
    )
}

fn systemd_service_with_timeout(text: &str) -> String {
    if text
        .lines()
        .any(|line| line.trim_start().starts_with("TimeoutStartSec="))
    {
        return text.to_string();
    }
    for anchor in ["Type=oneshot\n", "[Service]\n"] {
        if let Some(position) = text.find(anchor) {
            let insert_at = position + anchor.len();
            let mut revised = String::with_capacity(text.len() + "TimeoutStartSec=2h\n".len());
            revised.push_str(&text[..insert_at]);
            revised.push_str("TimeoutStartSec=2h\n");
            revised.push_str(&text[insert_at..]);
            return revised;
        }
    }
    text.to_string()
}

fn systemd_add(job: &Job, executable: &str) -> io::Result<()> {
    if !systemd_ready() {
        return Err(io::Error::other(
            "Пользовательский менеджер systemd недоступен.",
        ));
    }
    let dir = config_dir()?;
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let (timer, service) = unit_paths(&dir, &job.id);
    let state = state_path()
        .as_deref()
        .map(path_text)
        .transpose()?
        .map(|path| {
            format!(
                "Environment={}\n",
                unit_quote(&format!("XDG_STATE_HOME={path}"))
            )
        })
        .unwrap_or_default();
    let action = systemd_action(job);
    let service_text = systemd_service_text(&state, executable, &action);
    let timer_text = format!(
        "{MARKER}[Unit]\nDescription=SystemCareAssistant schedule\n[Timer]\nOnCalendar={}\nPersistent=false\nAccuracySec=1s\n[Install]\nWantedBy=timers.target\n",
        job.calendar
    );
    write_new(&service, &service_text)?;
    if let Err(error) = write_new(&timer, &timer_text) {
        let _ = fs::remove_file(&service);
        return Err(error);
    }
    let name = timer.file_name().unwrap();
    let result = systemd()?.args(["enable", "--now"]).arg(name).status();
    if !result.is_ok_and(|status| status.success()) {
        if let Ok(mut command) = systemd() {
            let _ = command.args(["disable", "--now"]).arg(name).status();
        }
        let _ = fs::remove_file(timer);
        let _ = fs::remove_file(service);
        if let Ok(mut command) = systemd() {
            let _ = command.arg("daemon-reload").status();
        }
        return Err(io::Error::other(
            "Не удалось включить пользовательский таймер.",
        ));
    }
    Ok(())
}

fn systemd_list() -> io::Result<()> {
    let dir = config_dir()?;
    let entries = match fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    };
    for entry in entries {
        let entry = entry?;
        let name = entry.file_name();
        let Some(id) = name
            .to_str()
            .and_then(|name| name.strip_prefix("systemcare-"))
            .and_then(|name| name.strip_suffix(".timer"))
            .filter(|id| valid_id(id))
        else {
            continue;
        };
        if !owned(&entry.path()) {
            continue;
        }
        let content = fs::read_to_string(entry.path())?;
        if let Some(calendar) = content
            .lines()
            .find_map(|line| line.strip_prefix("OnCalendar="))
        {
            println!("{id}\t{calendar}");
        }
    }
    Ok(())
}

fn systemd_remove(id: &str) -> io::Result<()> {
    let (timer, service) = unit_paths(&config_dir()?, id);
    if !owned(&timer) || !owned(&service) {
        return Err(io::Error::other("Расписание не найдено."));
    }
    if !systemd()?
        .args(["disable", "--now"])
        .arg(timer.file_name().unwrap())
        .status()?
        .success()
    {
        return Err(io::Error::other(
            "Не удалось выключить таймер. Его файлы сохранены.",
        ));
    }
    fs::remove_file(timer)?;
    fs::remove_file(service)?;
    if !systemd()?.arg("daemon-reload").status()?.success() {
        return Err(io::Error::other(
            "Таймер удалён, но systemd не перечитал конфигурацию.",
        ));
    }
    Ok(())
}

fn cron_table() -> io::Result<String> {
    let output = Command::new(Backend::Cron.tool()?)
        .env("LC_ALL", "C")
        .arg("-l")
        .output()?;
    if output.status.success() {
        return String::from_utf8(output.stdout).map_err(io::Error::other);
    }
    let message = String::from_utf8_lossy(&output.stderr);
    if output.status.code() == Some(1)
        && (message.contains("no crontab for")
            || (message.contains("can't open") && message.contains("No such file or directory")))
    {
        return Ok(String::new());
    }
    Err(io::Error::other(format!(
        "Не удалось прочитать crontab: {}",
        message.trim()
    )))
}

fn cron_write(old: &str, table: &str) -> io::Result<()> {
    if cron_table()? != old {
        return Err(io::Error::other("Crontab изменился. Повторите операцию."));
    }
    let mut child = Command::new(Backend::Cron.tool()?)
        .arg("-")
        .stdin(Stdio::piped())
        .spawn()?;
    let result = child
        .stdin
        .take()
        .expect("piped stdin")
        .write_all(table.as_bytes());
    let status = child.wait()?;
    result?;
    if !status.success() {
        return Err(io::Error::other("Crontab не принял расписание."));
    }
    Ok(())
}

fn cron_entry(line: &str) -> Option<(&str, &str)> {
    if line.trim_start().starts_with('#') {
        return None;
    }
    let (command, id) = line.rsplit_once(CRON_MARKER)?;
    let guarded = format!(" schedule --run-if-due {id} >/dev/null 2>&1");
    if !valid_id(id)
        || !(command.ends_with(" full --save >/dev/null 2>&1")
            || command.ends_with(" full --save --scheduled >/dev/null 2>&1")
            || command.ends_with(" health --record --json >/dev/null 2>&1")
            || command.ends_with(" health --record --scheduled --json >/dev/null 2>&1")
            || command.ends_with(&guarded))
    {
        return None;
    }
    let end = command.match_indices(' ').nth(4)?.0;
    Some((id, &command[..end]))
}

fn cron_command(job: &Job, executable: &str, state: Option<&Path>) -> io::Result<String> {
    let state = state
        .map(path_text)
        .transpose()?
        .map(shell_quote)
        .transpose()?
        .map(|path| format!("XDG_STATE_HOME={path} "))
        .unwrap_or_default();
    let action = if job.last_day {
        format!("schedule --run-if-due {} >/dev/null 2>&1", job.id)
    } else {
        format!("{} >/dev/null 2>&1", job_action(job))
    };
    Ok(format!("{state}{} {action}", shell_quote(executable)?))
}

fn cron_add(job: &Job, executable: &str) -> io::Result<()> {
    let old = cron_table()?;
    if old
        .lines()
        .any(|line| cron_entry(line).is_some_and(|entry| entry.0 == job.id))
    {
        return Err(io::Error::other("Такое расписание уже существует."));
    }
    let state = state_path();
    let command = cron_command(job, executable, state.as_deref())?;
    let mut table = old.clone();
    if !table.is_empty() && !table.ends_with('\n') {
        table.push('\n');
    }
    table.push_str(&format!("{} {command}{CRON_MARKER}{}\n", job.cron, job.id));
    cron_write(&old, &table)?;
    println!(
        "Расписание сохранено в пользовательском crontab. Для его выполнения требуется работающий cron."
    );
    Ok(())
}

fn cron_remove(id: &str) -> io::Result<()> {
    let old = cron_table()?;
    let mut table = String::new();
    let mut removed = false;
    for line in old.split_inclusive('\n') {
        if cron_entry(line.trim_end_matches('\n')).is_some_and(|entry| entry.0 == id) {
            removed = true;
        } else {
            table.push_str(line);
        }
    }
    if !removed {
        return Err(io::Error::other("Расписание не найдено."));
    }
    cron_write(&old, &table)
}

fn upgrade(backend: Backend) -> io::Result<usize> {
    let mut count = 0;
    match backend {
        Backend::Cron => {
            let old = cron_table()?;
            let mut revised = String::with_capacity(old.len());
            for line in old.split_inclusive('\n') {
                let content = line.trim_end_matches('\n');
                if let Some((command, id)) = content.rsplit_once(CRON_MARKER) {
                    if cron_entry(content).is_some() {
                        if let Some(prefix) = command.strip_suffix(" full --save >/dev/null 2>&1") {
                            revised.push_str(&format!(
                                "{prefix} full --save --scheduled >/dev/null 2>&1{CRON_MARKER}{id}"
                            ));
                            if line.ends_with('\n') {
                                revised.push('\n');
                            }
                            count += 1;
                            continue;
                        }
                        if let Some(prefix) =
                            command.strip_suffix(" health --record --json >/dev/null 2>&1")
                        {
                            revised.push_str(&format!(
                                "{prefix} health --record --scheduled --json >/dev/null 2>&1{CRON_MARKER}{id}"
                            ));
                            if line.ends_with('\n') {
                                revised.push('\n');
                            }
                            count += 1;
                            continue;
                        }
                    }
                }
                revised.push_str(line);
            }
            if count != 0 {
                cron_write(&old, &revised)?;
            }
        }
        Backend::Systemd => {
            let dir = config_dir()?;
            let entries = match fs::read_dir(&dir) {
                Ok(entries) => entries,
                Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(0),
                Err(error) => return Err(error),
            };
            for entry in entries {
                let path = entry?.path();
                let valid = path
                    .file_stem()
                    .and_then(|stem| stem.to_str())
                    .and_then(|stem| stem.strip_prefix("systemcare-"))
                    .is_some_and(valid_id);
                if !valid || path.extension().is_none_or(|ext| ext != "service") || !owned(&path) {
                    continue;
                }
                let old = fs::read_to_string(&path)?;
                let mut revised = systemd_service_with_timeout(&old);
                if let Some(exec) = revised
                    .lines()
                    .find(|line| line.starts_with("ExecStart=:") && line.ends_with(" full --save"))
                    .map(str::to_string)
                {
                    revised =
                        revised.replacen(&format!("{exec}\n"), &format!("{exec} --scheduled\n"), 1);
                }
                if let Some(exec) = revised
                    .lines()
                    .find(|line| {
                        line.starts_with("ExecStart=:") && line.ends_with(" health --record --json")
                    })
                    .map(str::to_string)
                {
                    revised = revised.replacen(
                        &format!("{exec}\n"),
                        &format!(
                            "{}\n",
                            exec.replacen(
                                " health --record --json",
                                " health --record --scheduled --json",
                                1
                            )
                        ),
                        1,
                    );
                }
                if old == revised {
                    continue;
                }
                let staging = path.with_extension(format!("upgrade-{}", std::process::id()));
                write_new(&staging, &revised)?;
                if let Err(error) = fs::rename(&staging, &path) {
                    let _ = fs::remove_file(staging);
                    return Err(error);
                }
                count += 1;
            }
            if systemd_ready() && !systemd()?.arg("daemon-reload").status()?.success() {
                return Err(io::Error::other(
                    "Не удалось перечитать пользовательские службы systemd.",
                ));
            }
        }
    }
    Ok(count)
}

fn is_last_day(date: chrono::NaiveDate) -> bool {
    use chrono::Datelike;
    date.succ_opt()
        .is_none_or(|tomorrow| tomorrow.month() != date.month())
}

pub fn run_if_due(id: &str) -> io::Result<Option<std::process::ExitCode>> {
    let health = id.starts_with("health-");
    let monthly_last = id.starts_with("monthly-last-") || id.starts_with("health-monthly-last-");
    if !valid_id(id) || !monthly_last {
        return Err(io::Error::other(
            "Некорректная задача последнего дня месяца.",
        ));
    }
    let today = chrono::Local::now().date_naive();
    if !is_last_day(today) {
        return Ok(None);
    }
    if health {
        crate::dashboard::health(&["--record", "--scheduled", "--json"])?;
        Ok(Some(std::process::ExitCode::SUCCESS))
    } else {
        crate::reports::record_full(true).map(Some)
    }
}

pub fn run(args: &[&str]) -> io::Result<()> {
    let (backend, args) = match args {
        ["--systemd", args @ ..] => (Backend::Systemd, args),
        ["--cron", args @ ..] => (Backend::Cron, args),
        _ if systemd_ready() => (Backend::Systemd, args),
        _ => (Backend::Cron, args),
    };
    match args {
        [] | ["list"] => {
            println!(
                "Планировщик: {}",
                match backend {
                    Backend::Systemd => "systemd (пользовательский)",
                    Backend::Cron => "cron",
                }
            );
            match backend {
                Backend::Systemd => systemd_list(),
                Backend::Cron => {
                    for (id, time) in cron_table()?.lines().filter_map(cron_entry) {
                        println!("{id}\t{time}");
                    }
                    Ok(())
                }
            }
        }
        ["add", rule @ ..] => {
            let job = parse_job(rule).ok_or_else(|| io::Error::other(USAGE))?;
            let executable = env::current_exe()?;
            let executable = path_text(&executable)?;
            match backend {
                Backend::Systemd => systemd_add(&job, executable)?,
                Backend::Cron => cron_add(&job, executable)?,
            }
            println!("Расписание создано: {} ({})", job.id, job.calendar);
            Ok(())
        }
        ["remove", id] if valid_id(id) => {
            match backend {
                Backend::Systemd => systemd_remove(id)?,
                Backend::Cron => cron_remove(id)?,
            }
            println!("Расписание удалено: {id}");
            Ok(())
        }
        ["upgrade"] => {
            println!("Расписаний обновлено: {}.", upgrade(backend)?);
            Ok(())
        }
        _ => Err(io::Error::other(USAGE)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_monthly_day() {
        let job = parse_job(&["monthly", "31", "06:17"]).unwrap();
        assert_eq!(job.id, "monthly-31-0617");
        assert_eq!(job.calendar, "*-*-31 06:17:00");
        assert_eq!(job.cron, "17 06 31 * *");
        assert!(!job.last_day);
    }

    #[test]
    fn parses_monthly_last_day() {
        let job = parse_job(&["monthly", "last", "06:17"]).unwrap();
        assert_eq!(job.id, "monthly-last-0617");
        assert_eq!(job.calendar, "*-*-* 06:17:00");
        assert_eq!(job.cron, "17 06 28-31 * *");
        assert!(job.last_day);
    }

    #[test]
    fn last_day_systemd_uses_guard() {
        let job = parse_job(&["monthly", "last", "06:17"]).unwrap();
        assert_eq!(
            systemd_action(&job),
            "schedule --run-if-due monthly-last-0617"
        );
    }

    #[test]
    fn ordinary_systemd_job_runs_full_report() {
        let job = parse_job(&["monthly", "31", "06:17"]).unwrap();
        assert_eq!(systemd_action(&job), "full --save --scheduled");
    }

    #[test]
    fn parses_and_schedules_health_snapshots() {
        let job = parse_job(&["health", "daily", "09:30"]).unwrap();
        assert_eq!(job.kind, JobKind::Health);
        assert_eq!(job.id, "health-daily-0930");
        assert_eq!(systemd_action(&job), "health --record --scheduled --json");
        assert_eq!(
            cron_command(&job, "/usr/bin/systemcare", None).unwrap(),
            "'/usr/bin/systemcare' health --record --scheduled --json >/dev/null 2>&1"
        );
        assert!(valid_id("health-daily-0930"));
    }

    #[test]
    fn schedules_health_snapshot_on_the_last_month_day() {
        let job = parse_job(&["health", "monthly", "last", "09:30"]).unwrap();
        assert_eq!(job.id, "health-monthly-last-0930");
        assert!(job.last_day);
        assert_eq!(
            systemd_action(&job),
            "schedule --run-if-due health-monthly-last-0930"
        );
        assert!(valid_id("health-monthly-last-0930"));
        assert!(!valid_id("health-monthly-32-0930"));
    }

    #[test]
    fn recognizes_health_snapshot_cron_entry() {
        let line = "30 9 * * * XDG_STATE_HOME='/home/user/.local/state' '/usr/bin/systemcare' health --record --scheduled --json >/dev/null 2>&1 # systemcare:health-daily-0930";
        assert_eq!(cron_entry(line), Some(("health-daily-0930", "30 9 * * *")));
        let legacy = "30 9 * * * XDG_STATE_HOME='/home/user/.local/state' '/usr/bin/systemcare' health --record --json >/dev/null 2>&1 # systemcare:health-daily-0930";
        assert_eq!(
            cron_entry(legacy),
            Some(("health-daily-0930", "30 9 * * *"))
        );
    }

    #[test]
    fn systemd_service_allows_long_diagnostics() {
        let text = systemd_service_text("", "/usr/bin/systemcare", "full --save --scheduled");
        assert!(text.contains("TimeoutStartSec=2h"));
    }

    #[test]
    fn upgrades_existing_service_timeout_once() {
        let old = format!(
            "{MARKER}[Unit]\nDescription=SystemCareAssistant diagnostics\n[Service]\nType=oneshot\nExecStart=:/usr/bin/systemcare full --save\nSuccessExitStatus=1 3\n"
        );
        let revised = systemd_service_with_timeout(&old);
        assert!(revised.contains("Type=oneshot\nTimeoutStartSec=2h\nExecStart="));
        assert_eq!(systemd_service_with_timeout(&revised), revised);
    }

    #[test]
    fn rejects_invalid_monthly_day() {
        assert!(parse_job(&["monthly", "0", "06:17"]).is_none());
        assert!(parse_job(&["monthly", "32", "06:17"]).is_none());
    }

    #[test]
    fn recognizes_last_day_cron_guard() {
        let line = "17 6 28-31 * * XDG_STATE_HOME='/home/user/.local/state' '/usr/bin/systemcare' schedule --run-if-due monthly-last-0617 >/dev/null 2>&1 # systemcare:monthly-last-0617";
        assert_eq!(
            cron_entry(line),
            Some(("monthly-last-0617", "17 6 28-31 * *"))
        );
    }

    #[test]
    fn last_day_cron_uses_guard() {
        let job = parse_job(&["monthly", "last", "06:17"]).unwrap();
        assert_eq!(
            cron_command(&job, "/usr/bin/systemcare", None).unwrap(),
            "'/usr/bin/systemcare' schedule --run-if-due monthly-last-0617 >/dev/null 2>&1"
        );
    }

    #[test]
    fn recognizes_month_end_dates() {
        use chrono::NaiveDate;
        for (date, expected) in [
            ("2026-02-27", false),
            ("2026-02-28", true),
            ("2026-04-29", false),
            ("2026-04-30", true),
        ] {
            assert_eq!(
                is_last_day(NaiveDate::parse_from_str(date, "%Y-%m-%d").unwrap()),
                expected,
                "{date}"
            );
        }
    }
}
