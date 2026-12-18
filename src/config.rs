use serde::{Deserialize, Serialize};
use std::env;
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
const DEFAULT_RETENTION_DAYS: u32 = 90;
const DEFAULT_MAX_REPORTS: usize = 200;
const MAX_CONFIG_BYTES: u64 = 64 * 1024;
const MAX_RETENTION_DAYS: u32 = 3650;
const MAX_REPORTS: usize = 10_000;

fn default_schema_version() -> u32 {
    SCHEMA_VERSION
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub reports: ReportsConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            reports: ReportsConfig::default(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReportsConfig {
    pub retention_days: u32,
    pub max_reports: usize,
    pub auto_prune: bool,
}

impl Default for ReportsConfig {
    fn default() -> Self {
        Self {
            retention_days: DEFAULT_RETENTION_DAYS,
            max_reports: DEFAULT_MAX_REPORTS,
            auto_prune: true,
        }
    }
}

impl Config {
    pub fn validate(&self) -> io::Result<()> {
        if self.schema_version != SCHEMA_VERSION {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "Неподдерживаемая версия конфигурации: {} (ожидается {SCHEMA_VERSION}).",
                    self.schema_version
                ),
            ));
        }
        if self.reports.retention_days > MAX_RETENTION_DAYS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "reports.retention_days должен быть от 0 до {MAX_RETENTION_DAYS}; 0 отключает ограничение."
                ),
            ));
        }
        if self.reports.max_reports > MAX_REPORTS {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "reports.max_reports должен быть от 0 до {MAX_REPORTS}; 0 отключает ограничение."
                ),
            ));
        }
        Ok(())
    }
}

fn config_directory() -> io::Result<PathBuf> {
    let base = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")))
        .filter(|path| path.is_absolute())
        .ok_or_else(|| {
            io::Error::other("Укажите абсолютный XDG_CONFIG_HOME или HOME для настроек.")
        })?;
    Ok(base.join("systemcare"))
}

pub fn config_path() -> io::Result<PathBuf> {
    Ok(config_directory()?.join("config.json"))
}

fn read_file(path: &Path) -> io::Result<Config> {
    let file = OpenOptions::new()
        .read(true)
        .custom_flags(0o400000 | 0o4000)
        .open(path)?;
    if !file.metadata()?.is_file() {
        return Err(io::Error::other("Конфигурация должна быть обычным файлом."));
    }
    let mut bytes = Vec::new();
    file.take(MAX_CONFIG_BYTES + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CONFIG_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Файл конфигурации слишком большой.",
        ));
    }
    let config: Config = serde_json::from_slice(&bytes).map_err(|error| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("Некорректная конфигурация {}: {error}", path.display()),
        )
    })?;
    config.validate()?;
    Ok(config)
}

pub fn load() -> io::Result<Config> {
    let path = config_path()?;
    match read_file(&path) {
        Ok(config) => Ok(config),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Config::default()),
        Err(error) => Err(error),
    }
}

fn save(config: &Config) -> io::Result<PathBuf> {
    config.validate()?;
    let dir = config_directory()?;
    DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
    let path = dir.join("config.json");
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let temporary = dir.join(format!(".config-{}-{nonce}.tmp", std::process::id()));
    let result = (|| {
        let mut options = OpenOptions::new();
        options.write(true).create_new(true).mode(0o600);
        let mut file = options.open(&temporary)?;
        serde_json::to_writer_pretty(&mut file, config).map_err(io::Error::other)?;
        file.write_all(b"\n")?;
        file.sync_all()?;
        fs::rename(&temporary, &path)?;
        Ok(path.clone())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn parse_bool(value: &str) -> io::Result<bool> {
    match value {
        "on" | "true" | "1" => Ok(true),
        "off" | "false" | "0" => Ok(false),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Ожидается on/off или true/false.",
        )),
    }
}

fn set_value(config: &mut Config, key: &str, value: &str) -> io::Result<String> {
    match key {
        "reports.retention_days" => {
            config.reports.retention_days = value.parse().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "reports.retention_days должен быть целым числом.",
                )
            })?;
        }
        "reports.max_reports" => {
            config.reports.max_reports = value.parse().map_err(|_| {
                io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "reports.max_reports должен быть целым числом.",
                )
            })?;
        }
        "reports.auto_prune" => config.reports.auto_prune = parse_bool(value)?,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Неизвестный ключ. Доступны: reports.retention_days, reports.max_reports, reports.auto_prune.",
            ))
        }
    }
    config.validate()?;
    Ok(match key {
        "reports.retention_days" => {
            format!("reports.retention_days = {}", config.reports.retention_days)
        }
        "reports.max_reports" => format!("reports.max_reports = {}", config.reports.max_reports),
        "reports.auto_prune" => format!("reports.auto_prune = {}", config.reports.auto_prune),
        _ => unreachable!(),
    })
}

const USAGE: &str = "systemcare config show [--json] | path | set KEY VALUE | reset";

fn show(json: bool) -> io::Result<()> {
    let path = config_path()?;
    let config = load()?;
    if json {
        return crate::write_json(&serde_json::json!({
            "schema_version": config.schema_version,
            "path": path,
            "reports": config.reports,
        }));
    }
    println!("Файл конфигурации: {}", path.display());
    println!(
        "Срок хранения отчётов: {}",
        if config.reports.retention_days == 0 {
            "без ограничения".to_owned()
        } else {
            format!("{} дн.", config.reports.retention_days)
        }
    );
    println!(
        "Максимум отчётов: {}",
        if config.reports.max_reports == 0 {
            "без ограничения".to_owned()
        } else {
            config.reports.max_reports.to_string()
        }
    );
    println!(
        "Автоматическая очистка: {}",
        if config.reports.auto_prune {
            "включена"
        } else {
            "выключена"
        }
    );
    Ok(())
}

fn reset() -> io::Result<()> {
    let path = config_path()?;
    match fs::symlink_metadata(&path) {
        Ok(metadata) if metadata.file_type().is_file() || metadata.file_type().is_symlink() => {
            fs::remove_file(path)?;
            println!("Настройки сброшены к значениям по умолчанию.");
        }
        Ok(_) => return Err(io::Error::other("Путь конфигурации занят не файлом.")),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            println!("Настройки уже используют значения по умолчанию.");
        }
        Err(error) => return Err(error),
    }
    Ok(())
}

pub fn run(args: &[&str]) -> io::Result<()> {
    match args {
        [] | ["show"] => show(false)?,
        ["show", "--json"] => show(true)?,
        ["path"] => println!("{}", config_path()?.display()),
        ["set", key, value] => {
            let mut config = load()?;
            let line = set_value(&mut config, key, value)?;
            save(&config)?;
            println!("{line}");
        }
        ["reset"] => reset()?,
        ["--help"] | ["help"] | ["-h"] => println!("{USAGE}"),
        _ => return Err(io::Error::other(USAGE)),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_config_uses_safe_defaults() {
        let config: Config =
            serde_json::from_str(r#"{"schema_version":1,"reports":{"retention_days":30}}"#)
                .unwrap();
        assert_eq!(config.reports.retention_days, 30);
        assert_eq!(config.reports.max_reports, DEFAULT_MAX_REPORTS);
        assert!(config.reports.auto_prune);
        config.validate().unwrap();
    }

    #[test]
    fn unknown_keys_are_rejected() {
        let result = serde_json::from_str::<Config>(
            r#"{"schema_version":1,"reports":{"retained_days":30}}"#,
        );
        assert!(result.is_err());
    }

    #[test]
    fn setter_validates_and_returns_effective_value() {
        let mut config = Config::default();
        assert_eq!(
            set_value(&mut config, "reports.retention_days", "14").unwrap(),
            "reports.retention_days = 14"
        );
        assert_eq!(
            set_value(&mut config, "reports.max_reports", "25").unwrap(),
            "reports.max_reports = 25"
        );
        assert_eq!(
            set_value(&mut config, "reports.auto_prune", "off").unwrap(),
            "reports.auto_prune = false"
        );
        assert!(!config.reports.auto_prune);
        assert!(set_value(&mut config, "reports.retention_days", "99999").is_err());
        assert!(set_value(&mut config, "unknown", "1").is_err());
    }
}
