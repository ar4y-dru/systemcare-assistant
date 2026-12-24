use crate::config::HealthConfig;
use crate::{release_value, reports, system_tool, write_json};
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const HEALTH_USAGE: &str = "systemcare health [--record [--scheduled]] [--json] [--install]";
const TRENDS_USAGE: &str = "systemcare trends [--limit N] [--json]";
const SUPPORT_USAGE: &str = "systemcare support [--json] [--boot-errors] [--failed-services]\nsystemcare support export [--output PATH] [--all] [--failed-services] [--boot-errors] [--force]";
const SUPPORT_EXPORT_USAGE: &str = "systemcare support export [--output PATH] [--all] [--failed-services] [--boot-errors] [--force]";

fn collect(tool: &str, args: &[&str]) -> io::Result<String> {
    let path = system_tool(tool).ok_or_else(|| io::Error::other(format!("{tool} недоступен.")))?;
    let replay = args
        .iter()
        .map(|arg| std::ffi::OsString::from(*arg))
        .collect::<Vec<_>>();
    let mut output = Command::new(&path).env("LC_ALL", "C").args(args).output()?;
    if !output.status.success()
        && crate::privilege::permission_denied(&output.stdout, &output.stderr)
        && crate::privilege::can_prompt()
    {
        output = crate::privilege::run_privileged(&path, &replay)?;
    }
    if !output.status.success() {
        let detail = String::from_utf8_lossy(&output.stderr);
        if crate::privilege::permission_denied(&output.stdout, &output.stderr) {
            return Err(io::Error::other(format!(
                "{tool}: доступ запрещён. Предоставьте права администратора или проверьте членство в системной группе."
            )));
        }
        return Err(io::Error::other(format!("{tool}: {}", detail.trim())));
    }
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

fn failed_services() -> io::Result<String> {
    collect(
        "systemctl",
        &[
            "list-units",
            "--system",
            "--type=service",
            "--state=failed",
            "--plain",
            "--no-legend",
            "--no-pager",
            "--full",
        ],
    )
}

fn boot_errors() -> io::Result<String> {
    collect(
        "journalctl",
        &[
            "--boot=0",
            "--priority=err",
            "--lines=100",
            "--no-pager",
            "--output=short-monotonic",
        ],
    )
    .and_then(|text| {
        if text == "-- No entries --" || text.is_empty() {
            let journal = collect("journalctl", &["--list-boots", "--no-pager", "--no-legend"])?;
            if journal.is_empty() || journal == "-- No entries --" {
                return Err(io::Error::other("Журнал текущей загрузки недоступен."));
            }
            Ok(String::new())
        } else {
            Ok(text)
        }
    })
}

fn section(result: io::Result<String>) -> Value {
    match result {
        Ok(text) => json!({"status": "available", "text": text}),
        Err(error) => json!({"status": "unavailable", "error": error.to_string()}),
    }
}

fn print_section(title: &str, data: &Value) {
    println!("\n=== {title} ===");
    if let Some(text) = data["text"].as_str() {
        println!(
            "{}",
            if text.is_empty() {
                "Записей нет."
            } else {
                text
            }
        );
    } else if let Some(error) = data["error"].as_str() {
        println!("{error}");
    }
}

pub fn boot(args: &[&str]) -> io::Result<()> {
    if !args.is_empty() && args != ["--json"] {
        return Err(io::Error::other("systemcare boot [--json]"));
    }
    crate::progress::report(5, "Загрузка · время старта");
    let timing = section(collect("systemd-analyze", &["--no-pager", "time"]));
    crate::progress::report(35, "Загрузка · сбойные службы");
    let failed = section(failed_services());
    crate::progress::report(65, "Загрузка · ошибки журнала");
    let errors = section(boot_errors());
    let sections = json!({
        "schema_version": 1,
        "timing": timing,
        "failed_services": failed,
        "boot_errors": errors
    });
    if args == ["--json"] {
        let result = write_json(&sections);
        if result.is_ok() {
            crate::progress::report(100, "Проверка загрузки завершена");
        }
        return result;
    }
    for (key, title) in [
        ("timing", "Время загрузки"),
        ("failed_services", "Сбойные службы"),
        ("boot_errors", "Ошибки текущей загрузки"),
    ] {
        print_section(title, &sections[key]);
    }
    crate::progress::report(100, "Проверка загрузки завершена");
    Ok(())
}

fn support_details(with_failed_services: bool, with_boot_errors: bool) -> Value {
    let mut data = json!({
        "schema_version": 1,
        "app_version": env!("CARGO_PKG_VERSION"),
        "distribution": release_value("PRETTY_NAME"),
        "kernel": fs::read_to_string("/proc/sys/kernel/osrelease").ok().map(|value| value.trim().to_owned()),
        "architecture": std::env::consts::ARCH,
        "last_diagnostics": reports::last_status().unwrap_or(Value::Null)
    });
    if with_failed_services {
        data["failed_services"] = section(failed_services());
    }
    if with_boot_errors {
        data["boot_errors"] = section(boot_errors());
    }
    data
}

fn now_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0)
}

fn write_private_export(path: &Path, bytes: &[u8], force: bool) -> io::Result<()> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    if !parent.is_dir() {
        return Err(io::Error::other(format!(
            "Папка для сохранения не найдена: {}",
            parent.display()
        )));
    }
    if !force && fs::symlink_metadata(path).is_ok() {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            format!(
                "Файл уже существует: {}. Укажите другое имя или добавьте --force.",
                path.display()
            ),
        ));
    }
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_nanos())
        .unwrap_or(0);
    let temporary = parent.join(format!(
        ".systemcare-support-{}-{nonce}.tmp",
        std::process::id()
    ));
    let result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&temporary)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        if force {
            fs::rename(&temporary, path)
        } else {
            fs::hard_link(&temporary, path)
        }
    })();
    let _ = fs::remove_file(&temporary);
    result
}

#[derive(Default)]
struct SupportExportOptions {
    output: Option<PathBuf>,
    force: bool,
    failed_services: bool,
    boot_errors: bool,
}

fn parse_support_export(args: &[&str]) -> io::Result<SupportExportOptions> {
    let mut options = SupportExportOptions::default();
    let mut index = 0;
    while index < args.len() {
        match args[index] {
            "--output" => {
                let value = args.get(index + 1).ok_or_else(|| {
                    io::Error::other("После --output укажите путь к файлу или - для stdout.")
                })?;
                if value.is_empty() {
                    return Err(io::Error::other("Путь для --output не может быть пустым."));
                }
                options.output = Some(PathBuf::from(value));
                index += 2;
            }
            "--force" => {
                options.force = true;
                index += 1;
            }
            "--failed-services" => {
                options.failed_services = true;
                index += 1;
            }
            "--boot-errors" => {
                options.boot_errors = true;
                index += 1;
            }
            "--all" => {
                options.failed_services = true;
                options.boot_errors = true;
                index += 1;
            }
            _ => return Err(io::Error::other(SUPPORT_EXPORT_USAGE)),
        }
    }
    Ok(options)
}

fn support_export(args: &[&str]) -> io::Result<()> {
    if matches!(args, ["--help"] | ["-h"] | ["help"]) {
        println!("{SUPPORT_EXPORT_USAGE}");
        return Ok(());
    }
    let options = parse_support_export(args)?;
    crate::progress::report(5, "Пакет поддержки · сбор сведений");
    let details = support_details(options.failed_services, options.boot_errors);
    let generated_unix_ms = now_unix_ms();
    let mut sections = serde_json::Map::new();
    sections.insert(
        "last_diagnostics".into(),
        details["last_diagnostics"].clone(),
    );
    if options.failed_services {
        sections.insert("failed_services".into(), details["failed_services"].clone());
    }
    if options.boot_errors {
        sections.insert("boot_errors".into(), details["boot_errors"].clone());
    }
    match reports::latest_diagnostic_report() {
        Ok(Some(report)) => {
            sections.insert("latest_diagnostic_report".into(), report);
        }
        Ok(None) => {}
        Err(error) => {
            sections.insert(
                "latest_diagnostic_report".into(),
                json!({"status": "unavailable", "error": error.to_string()}),
            );
        }
    }
    let mut bundle = json!({
        "schema_version": 1,
        "kind": "systemcare.support_bundle",
        "generated_unix_ms": generated_unix_ms,
        "app_version": env!("CARGO_PKG_VERSION"),
        "environment": {
            "distribution": details["distribution"],
            "kernel": details["kernel"],
            "architecture": details["architecture"]
        },
        "sections": Value::Object(sections)
    });
    crate::progress::report(60, "Пакет поддержки · редактирование данных");
    let mut redactor = crate::redaction::Redactor::new();
    redactor.redact_value(&mut bundle);
    bundle["redaction"] = json!({
        "version": 1,
        "replacements": redactor.replacements()
    });
    let stdout_output = options
        .output
        .as_deref()
        .is_some_and(|path| path == Path::new("-"));
    if stdout_output {
        crate::write_json(&bundle)?;
        crate::progress::report(100, "Пакет поддержки готов");
        return Ok(());
    }
    let output = options.output.unwrap_or_else(|| {
        PathBuf::from(
            chrono::Local::now()
                .format("systemcare-support-%Y%m%d-%H%M%S.json")
                .to_string(),
        )
    });
    let mut encoded = serde_json::to_vec_pretty(&bundle).map_err(io::Error::other)?;
    encoded.push(b'\n');
    crate::progress::report(80, "Пакет поддержки · сохранение");
    write_private_export(&output, &encoded, options.force)?;
    println!("Пакет поддержки сохранён: {}", output.display());
    println!(
        "Отредактировано чувствительных фрагментов: {}",
        redactor.replacements()
    );
    crate::progress::report(100, "Пакет поддержки готов");
    Ok(())
}

pub fn support(args: &[&str]) -> io::Result<()> {
    if args.first() == Some(&"export") {
        return support_export(&args[1..]);
    }
    crate::progress::report(3, "Отчёт поддержки · сбор сведений");
    if args
        .iter()
        .any(|arg| !matches!(*arg, "--json" | "--failed-services" | "--boot-errors"))
    {
        return Err(io::Error::other(SUPPORT_USAGE));
    }
    let with_failed_services = args.contains(&"--failed-services");
    let with_boot_errors = args.contains(&"--boot-errors");
    if with_failed_services {
        crate::progress::report(30, "Отчёт поддержки · сбойные службы");
    }
    if with_boot_errors {
        crate::progress::report(60, "Отчёт поддержки · журнал загрузки");
    }
    let data = support_details(with_failed_services, with_boot_errors);
    if args.contains(&"--json") {
        let result = write_json(&data);
        if result.is_ok() {
            crate::progress::report(100, "Отчёт поддержки готов");
        }
        return result;
    }
    println!(
        "Отчёт для поддержки SystemCare {}",
        env!("CARGO_PKG_VERSION")
    );
    for (key, title) in [
        ("distribution", "Система"),
        ("kernel", "Ядро"),
        ("architecture", "Архитектура"),
    ] {
        println!("{title}: {}", data[key].as_str().unwrap_or("нет данных"));
    }
    let last = &data["last_diagnostics"];
    println!(
        "Последняя диагностика: {}",
        last["status"]
            .as_str()
            .map(reports::status_label)
            .unwrap_or("нет данных")
    );
    if let Some(issues) = last["issues"].as_array() {
        for issue in issues.iter().filter_map(Value::as_str) {
            println!("  {issue}");
        }
    }
    for (key, title) in [
        ("failed_services", "Сбойные службы"),
        ("boot_errors", "Ошибки текущей загрузки"),
    ] {
        if !data[key].is_null() {
            print_section(title, &data[key]);
        }
    }
    crate::progress::report(100, "Отчёт поддержки готов");
    Ok(())
}
fn batteries(root: &Path) -> io::Result<Vec<Value>> {
    Ok(crate::battery::read(root)?
        .into_iter()
        .map(|battery| {
            let mut metrics = Map::new();
            for (key, value) in [
                ("capacity", battery.number("capacity")),
                ("energy_full", battery.energy.full),
                ("energy_full_design", battery.energy.design),
                ("charge_full", battery.charge.full),
                ("charge_full_design", battery.charge.design),
                ("cycle_count", battery.number("cycle_count")),
                ("health_percent", battery.health_percent()),
            ] {
                if let Some(value) = value {
                    metrics.insert(key.into(), json!(value));
                }
            }
            let identity = [
                battery.name.clone(),
                battery.attribute("manufacturer").unwrap_or_default(),
                battery.attribute("model_name").unwrap_or_default(),
                battery.attribute("serial_number").unwrap_or_default(),
            ];
            json!({"kind": "battery", "name": battery.name, "metrics": metrics, "identity": identity})
        })
        .collect())
}

fn disk_metrics(data: &Value) -> Map<String, Value> {
    let mut metrics = Map::new();
    for (key, value) in [
        (
            "media_errors",
            &data["nvme_smart_health_information_log"]["media_errors"],
        ),
        (
            "percentage_used",
            &data["nvme_smart_health_information_log"]["percentage_used"],
        ),
        ("power_on_hours", &data["power_on_time"]["hours"]),
        ("temperature_c", &data["temperature"]["current"]),
    ] {
        if value.is_i64() || value.is_u64() {
            metrics.insert(key.into(), value.clone());
        }
    }
    if let Some(attributes) = data["ata_smart_attributes"]["table"].as_array() {
        for row in attributes {
            let key = match (row["id"].as_u64(), row["name"].as_str()) {
                (Some(5), Some("Reallocated_Sector_Ct")) => "reallocated_sectors",
                (Some(197), Some("Current_Pending_Sector")) => "pending_sectors",
                (Some(198), Some("Offline_Uncorrectable")) => "offline_uncorrectable",
                _ => continue,
            };
            if row["raw"]["value"].is_u64() {
                metrics.insert(key.into(), row["raw"]["value"].clone());
            }
        }
    }
    if let Some(passed) = data["smart_status"]["passed"].as_bool() {
        metrics.insert("smart_passed".into(), json!(passed));
    }
    metrics
}

fn smart_devices() -> io::Result<(Vec<Value>, Vec<String>)> {
    crate::progress::report(20, "Диски · поиск накопителей");
    let tool = system_tool("smartctl").ok_or_else(|| io::Error::other("Для замеров дисков нужен smartctl. Установите smartmontools или используйте systemcare smart --install."))?;
    let scan = collect("smartctl", &["--scan", "-j"])?;
    let scan: Value = serde_json::from_str(&scan)?;
    let devices = scan["devices"].as_array().map_or(&[][..], Vec::as_slice);
    let mut measurements = Vec::new();
    let mut unavailable = Vec::new();
    for (index, device) in devices.iter().enumerate() {
        let Some(name) = device["name"]
            .as_str()
            .filter(|name| name.starts_with("/dev/"))
        else {
            continue;
        };
        let percent = 25 + ((index as u32 * 55) / devices.len().max(1) as u32) as u8;
        crate::progress::report(percent, &format!("Диски · {name}"));
        let mut args = vec![
            std::ffi::OsString::from("-a"),
            std::ffi::OsString::from("-j"),
            std::ffi::OsString::from("-n"),
            std::ffi::OsString::from("standby,2"),
        ];
        if let Some(kind) = device["type"].as_str() {
            args.push(std::ffi::OsString::from(format!("--device={kind}")));
        }
        args.push(std::ffi::OsString::from(name));
        let result = crate::smart::run(&tool, &args)?;
        let data = serde_json::from_slice::<Value>(&result.output.stdout).unwrap_or(Value::Null);
        let metrics = disk_metrics(&data);
        if metrics.is_empty() || result.output.status.code().is_none_or(|code| code & 7 != 0) {
            let reason = if crate::privilege::permission_denied(
                &result.output.stdout,
                &result.output.stderr,
            ) {
                "нет прав на чтение SMART"
            } else if result
                .output
                .status
                .code()
                .is_some_and(|code| code & 2 != 0)
            {
                "накопитель недоступен или спит"
            } else {
                "SMART не вернул показатели"
            };
            unavailable.push(format!("{name}: {reason}."));
            continue;
        }
        let identity = data["serial_number"]
            .as_str()
            .filter(|value| !value.is_empty())
            .map(|serial| json!([data["model_name"], serial]));
        measurements
            .push(json!({"kind": "disk", "name": name, "identity": identity, "metrics": metrics}));
    }
    if devices.is_empty() {
        unavailable.push("SMART не обнаружил доступных накопителей.".into());
    }
    Ok((measurements, unavailable))
}

fn previous_samples(directory: &Path, limit: usize) -> io::Result<Vec<Value>> {
    let dir = match fs::read_dir(directory) {
        Ok(dir) => dir,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error),
    };
    let mut entries = dir
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect::<Vec<_>>();
    entries.sort_unstable_by(|a, b| b.cmp(a));
    Ok(entries
        .into_iter()
        .take(limit)
        .filter_map(|path| {
            let file = OpenOptions::new()
                .read(true)
                .custom_flags(0o400000 | 0o4000)
                .open(path)
                .ok()?;
            if !file.metadata().ok()?.is_file() {
                return None;
            }
            let mut text = String::new();
            file.take(1048576).read_to_string(&mut text).ok()?;
            serde_json::from_str(&text).ok()
        })
        .collect())
}

fn changes(current: &Value, samples: &[Value]) -> Value {
    let mut result = Map::new();
    if current["identity"].is_null() {
        return json!(result);
    }
    let Some(metrics) = current["metrics"].as_object() else {
        return json!(result);
    };
    for (key, value) in metrics {
        let now = value
            .as_i64()
            .map(i128::from)
            .or_else(|| value.as_u64().map(i128::from));
        let past = samples.iter().find_map(|sample| {
            sample["devices"].as_array()?.iter().find_map(|device| {
                (device["kind"] == current["kind"] && device["identity"] == current["identity"])
                    .then(|| device["metrics"].get(key))
                    .flatten()
                    .and_then(|value| {
                        value
                            .as_i64()
                            .map(i128::from)
                            .or_else(|| value.as_u64().map(i128::from))
                    })
                    .map(|value| (value, &sample["recorded_unix_ms"]))
            })
        });
        if let (Some(now), Some((before, time))) = (now, past) {
            let Some(delta) = i64::try_from(now - before).ok() else {
                continue;
            };
            result.insert(
                key.clone(),
                json!({"delta": delta, "previous_unix_ms": time}),
            );
        }
    }
    json!(result)
}

fn metric_label(key: &str) -> &str {
    match key {
        "capacity" => "Заряд, %",
        "health_percent" => "Остаточная ёмкость, %",
        "energy_full" => "Полная ёмкость, мкВт·ч",
        "energy_full_design" => "Проектная ёмкость, мкВт·ч",
        "charge_full" => "Полная ёмкость, мкА·ч",
        "charge_full_design" => "Проектная ёмкость, мкА·ч",
        "cycle_count" => "Циклы зарядки",
        "media_errors" => "Ошибки носителя",
        "percentage_used" => "Ресурс SSD использован, %",
        "power_on_hours" => "Наработка, ч",
        "temperature_c" => "Температура, °C",
        "reallocated_sectors" => "Переназначенные секторы",
        "pending_sectors" => "Нестабильные секторы",
        "offline_uncorrectable" => "Неисправимые секторы",
        _ => key,
    }
}

fn number_as_i128(value: &Value) -> Option<i128> {
    value
        .as_i64()
        .map(i128::from)
        .or_else(|| value.as_u64().map(i128::from))
}

fn integer_json(value: i128) -> Value {
    i64::try_from(value)
        .map(Value::from)
        .or_else(|_| u64::try_from(value).map(Value::from))
        .unwrap_or(Value::Null)
}

struct HealthAlert {
    signature: String,
    value: Value,
}

fn health_alert(
    device: &Value,
    code: &str,
    severity: &str,
    metric: &str,
    value: i128,
    threshold: i128,
    message: String,
) -> HealthAlert {
    let kind = device["kind"].as_str().unwrap_or("unknown");
    let name = device["name"].as_str().unwrap_or("");
    let identity = device.get("identity").unwrap_or(&Value::Null).to_string();
    HealthAlert {
        signature: format!("{kind}\0{name}\0{identity}\0{code}\0{threshold}"),
        value: json!({
            "code": code,
            "severity": severity,
            "device_kind": kind,
            "device_name": name,
            "metric": metric,
            "value": integer_json(value),
            "threshold": integer_json(threshold),
            "message": message,
        }),
    }
}

fn metric_value(metrics: &Map<String, Value>, key: &str) -> Option<i128> {
    metrics.get(key).and_then(number_as_i128)
}

fn health_alerts(devices: &[Value], thresholds: &HealthConfig) -> Vec<HealthAlert> {
    let mut alerts = Vec::new();
    for device in devices {
        let Some(kind) = device["kind"].as_str() else {
            continue;
        };
        let Some(name) = device["name"].as_str() else {
            continue;
        };
        let Some(metrics) = device["metrics"].as_object() else {
            continue;
        };

        if kind == "disk" && metrics.get("smart_passed") == Some(&Value::Bool(false)) {
            alerts.push(health_alert(
                device,
                "disk.smart_failed",
                "error",
                "smart_passed",
                0,
                1,
                format!("Накопитель {name}: SMART сообщает о критическом состоянии."),
            ));
        }

        if kind == "battery" {
            if thresholds.battery_health_percent > 0 {
                let threshold = i128::from(thresholds.battery_health_percent);
                if let Some(value) =
                    metric_value(metrics, "health_percent").filter(|value| *value < threshold)
                {
                    alerts.push(health_alert(
                        device,
                        "battery.health_low",
                        "warning",
                        "health_percent",
                        value,
                        threshold,
                        format!(
                            "Батарея {name}: остаточная ёмкость {value}% ниже порога {threshold}%."
                        ),
                    ));
                }
            }
            if thresholds.battery_cycle_count > 0 {
                let threshold = i128::from(thresholds.battery_cycle_count);
                if let Some(value) =
                    metric_value(metrics, "cycle_count").filter(|value| *value >= threshold)
                {
                    alerts.push(health_alert(
                        device,
                        "battery.cycles_high",
                        "warning",
                        "cycle_count",
                        value,
                        threshold,
                        format!("Батарея {name}: циклов зарядки {value} (порог {threshold})."),
                    ));
                }
            }
        } else if kind == "disk" {
            if thresholds.disk_wear_percent > 0 {
                let threshold = i128::from(thresholds.disk_wear_percent);
                if let Some(value) =
                    metric_value(metrics, "percentage_used").filter(|value| *value >= threshold)
                {
                    alerts.push(health_alert(
                        device,
                        "disk.wear_high",
                        "warning",
                        "percentage_used",
                        value,
                        threshold,
                        format!(
                            "Накопитель {name}: ресурс использован на {value}% (порог {threshold}%)."
                        ),
                    ));
                }
            }
            if thresholds.disk_temperature_c > 0 {
                let threshold = i128::from(thresholds.disk_temperature_c);
                if let Some(value) =
                    metric_value(metrics, "temperature_c").filter(|value| *value >= threshold)
                {
                    alerts.push(health_alert(
                        device,
                        "disk.temperature_high",
                        "warning",
                        "temperature_c",
                        value,
                        threshold,
                        format!(
                            "Накопитель {name}: температура {value} °C (порог {threshold} °C)."
                        ),
                    ));
                }
            }
            if thresholds.media_errors > 0 {
                let threshold = i128::from(thresholds.media_errors);
                if let Some(value) =
                    metric_value(metrics, "media_errors").filter(|value| *value >= threshold)
                {
                    alerts.push(health_alert(
                        device,
                        "disk.media_errors",
                        "error",
                        "media_errors",
                        value,
                        threshold,
                        format!("Накопитель {name}: ошибок носителя {value} (порог {threshold})."),
                    ));
                }
            }
            if thresholds.sector_errors > 0 {
                let threshold = i128::from(thresholds.sector_errors);
                for (metric, code) in [
                    ("reallocated_sectors", "disk.reallocated_sectors"),
                    ("pending_sectors", "disk.pending_sectors"),
                    ("offline_uncorrectable", "disk.offline_uncorrectable"),
                ] {
                    if let Some(value) =
                        metric_value(metrics, metric).filter(|value| *value >= threshold)
                    {
                        alerts.push(health_alert(
                            device,
                            code,
                            "error",
                            metric,
                            value,
                            threshold,
                            format!(
                                "Накопитель {name}: {} — {value} (порог {threshold}).",
                                metric_label(metric)
                            ),
                        ));
                    }
                }
            }
        }
    }
    alerts
}

fn new_health_alerts<'a>(
    alerts: &'a [HealthAlert],
    previous_sample: Option<&Value>,
    thresholds: &HealthConfig,
) -> Vec<&'a HealthAlert> {
    let previous = previous_sample
        .and_then(|sample| sample["alert_signatures"].as_array())
        .map(|signatures| {
            signatures
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect::<BTreeSet<_>>()
        })
        .unwrap_or_else(|| {
            previous_sample
                .and_then(|sample| sample["devices"].as_array())
                .map(|devices| {
                    health_alerts(devices, thresholds)
                        .into_iter()
                        .map(|alert| alert.signature)
                        .collect()
                })
                .unwrap_or_default()
        });
    alerts
        .iter()
        .filter(|alert| !previous.contains(&alert.signature))
        .collect()
}

struct DeviceSeries {
    kind: String,
    name: String,
    model: Option<String>,
    samples: usize,
    first_unix_ms: u64,
    last_unix_ms: u64,
    metrics: BTreeMap<String, Vec<(u64, i128)>>,
}

fn trends_from_samples(samples: &[Value]) -> Value {
    let mut ordered = samples
        .iter()
        .filter(|sample| sample["recorded_unix_ms"].as_u64().is_some())
        .collect::<Vec<_>>();
    ordered.sort_by_key(|sample| sample["recorded_unix_ms"].as_u64().unwrap_or(0));

    let mut sample_times = Vec::with_capacity(ordered.len());
    let mut devices: BTreeMap<(String, String, String), DeviceSeries> = BTreeMap::new();
    for sample in &ordered {
        let Some(time) = sample["recorded_unix_ms"].as_u64() else {
            continue;
        };
        sample_times.push(time);
        let Some(items) = sample["devices"].as_array() else {
            continue;
        };
        for device in items {
            let Some(kind) = device["kind"].as_str() else {
                continue;
            };
            let Some(name) = device["name"].as_str() else {
                continue;
            };
            // Identity is used only to keep buckets separate. It is intentionally
            // absent from the returned summary so serial numbers cannot leak.
            let identity_value = device.get("identity").unwrap_or(&Value::Null);
            let identity = identity_value.to_string();
            let model = identity_value
                .as_array()
                .and_then(|parts| match kind {
                    "battery" => parts.get(2),
                    "disk" => parts.first(),
                    _ => None,
                })
                .and_then(Value::as_str)
                .filter(|value| !value.is_empty())
                .map(str::to_owned);
            let key = (kind.to_owned(), name.to_owned(), identity);
            let series = devices.entry(key).or_insert_with(|| DeviceSeries {
                kind: kind.to_owned(),
                name: name.to_owned(),
                model,
                samples: 0,
                first_unix_ms: time,
                last_unix_ms: time,
                metrics: BTreeMap::new(),
            });
            series.samples += 1;
            series.first_unix_ms = series.first_unix_ms.min(time);
            series.last_unix_ms = series.last_unix_ms.max(time);
            let Some(metrics) = device["metrics"].as_object() else {
                continue;
            };
            for (metric, value) in metrics {
                let Some(value) = number_as_i128(value) else {
                    continue;
                };
                series
                    .metrics
                    .entry(metric.clone())
                    .or_default()
                    .push((time, value));
            }
        }
    }

    let summaries = devices
        .into_values()
        .map(|series| {
            let metrics = series
                .metrics
                .into_iter()
                .filter_map(|(key, points)| {
                    let first = points.first()?;
                    let last = points.last()?;
                    let previous = points.iter().rev().nth(1);
                    let minimum = points.iter().map(|(_, value)| *value).min()?;
                    let maximum = points.iter().map(|(_, value)| *value).max()?;
                    let change_previous = previous
                        .map(|(_, value)| integer_json(last.1 - *value))
                        .unwrap_or(Value::Null);
                    Some((
                        key,
                        json!({
                            "current": integer_json(last.1),
                            "min": integer_json(minimum),
                            "max": integer_json(maximum),
                            "change_first": integer_json(last.1 - first.1),
                            "change_previous": change_previous,
                            "points": points.len(),
                            "first_unix_ms": first.0,
                            "last_unix_ms": last.0,
                        }),
                    ))
                })
                .collect::<Map<_, _>>();
            json!({
                "kind": series.kind,
                "name": series.name,
                "model": series.model,
                "samples": series.samples,
                "first_unix_ms": series.first_unix_ms,
                "last_unix_ms": series.last_unix_ms,
                "metrics": metrics,
            })
        })
        .collect::<Vec<_>>();

    json!({
        "schema_version": 1,
        "schema": "https://github.com/ar4y-dru/systemcare-assistant/blob/main/schemas/health-trends-v1.schema.json",
        "kind": "systemcare.health_trends",
        "samples": ordered.len(),
        "first_unix_ms": sample_times.first().copied(),
        "last_unix_ms": sample_times.last().copied(),
        "devices": summaries,
    })
}

fn parse_trends_args(args: &[&str]) -> io::Result<(bool, usize)> {
    let mut json_format = false;
    let mut limit = 30usize;
    let mut index = 0;
    while index < args.len() {
        match args[index] {
            "--json" => json_format = true,
            "--limit" => {
                index += 1;
                let value = args
                    .get(index)
                    .ok_or_else(|| io::Error::other(TRENDS_USAGE))?;
                limit = parse_trend_limit(value)?;
            }
            arg if arg.starts_with("--limit=") => {
                limit = parse_trend_limit(&arg["--limit=".len()..])?;
            }
            _ => return Err(io::Error::other(TRENDS_USAGE)),
        }
        index += 1;
    }
    Ok((json_format, limit))
}

fn parse_trend_limit(value: &str) -> io::Result<usize> {
    value
        .parse::<usize>()
        .ok()
        .filter(|limit| (1..=120).contains(limit))
        .ok_or_else(|| io::Error::other(TRENDS_USAGE))
}

fn format_unix_ms(value: &Value) -> String {
    value
        .as_u64()
        .and_then(|time| i64::try_from(time).ok())
        .and_then(chrono::DateTime::<chrono::Utc>::from_timestamp_millis)
        .map(|time| {
            time.with_timezone(&chrono::Local)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_else(|| "время неизвестно".into())
}

fn signed_delta(value: &Value) -> String {
    value
        .as_i64()
        .map_or_else(|| "нет данных".into(), |delta| format!("{delta:+}"))
}

pub fn trends(args: &[&str]) -> io::Result<()> {
    let (json_format, limit) = parse_trends_args(args)?;
    crate::progress::report(10, "Тренды · чтение истории");
    let directory = reports::state_directory()?.join("health");
    let samples = previous_samples(&directory, limit)?;
    let summary = trends_from_samples(&samples);
    if json_format {
        let result = write_json(&summary);
        if result.is_ok() {
            crate::progress::report(100, "Тренды готовы");
        }
        return result;
    }

    let sample_count = summary["samples"].as_u64().unwrap_or(0);
    if sample_count == 0 {
        println!("История замеров пока пуста.");
        println!("Сохраните первый замер командой: systemcare health --record");
        crate::progress::report(100, "Тренды готовы");
        return Ok(());
    }

    println!(
        "Тренды по замерам: {} ({} — {}).",
        sample_count,
        format_unix_ms(&summary["first_unix_ms"]),
        format_unix_ms(&summary["last_unix_ms"])
    );
    for device in summary["devices"].as_array().into_iter().flatten() {
        let kind = match device["kind"].as_str() {
            Some("battery") => "Батарея",
            Some("disk") => "Накопитель",
            _ => "Устройство",
        };
        let model = device["model"]
            .as_str()
            .map(|value| format!(" ({value})"))
            .unwrap_or_default();
        println!(
            "\n=== {} {}{} ===",
            kind,
            device["name"].as_str().unwrap_or(""),
            model
        );
        for (key, metric) in device["metrics"].as_object().into_iter().flatten() {
            println!(
                "{}: {} (мин {}, макс {}, к первому {}, к предыдущему {}, точек {})",
                metric_label(key),
                metric["current"],
                metric["min"],
                metric["max"],
                signed_delta(&metric["change_first"]),
                signed_delta(&metric["change_previous"]),
                metric["points"]
            );
        }
    }
    crate::progress::report(100, "Тренды готовы");
    Ok(())
}

pub fn health(args: &[&str]) -> io::Result<()> {
    let record = args.contains(&"--record");
    let scheduled = args.contains(&"--scheduled");
    let install = args.contains(&"--install");
    let json_format = args.contains(&"--json");
    if args
        .iter()
        .any(|arg| !matches!(*arg, "--record" | "--scheduled" | "--json" | "--install"))
        || install && json_format
        || scheduled && !record
    {
        return Err(io::Error::other(HEALTH_USAGE));
    }
    crate::progress::report(5, "Замеры · батарея");
    let mut unavailable = Vec::new();
    let mut devices = match batteries(Path::new(crate::battery::SYSFS)) {
        Ok(devices) if !devices.is_empty() => devices,
        Ok(_) => {
            unavailable.push("Батарея не обнаружена.".into());
            Vec::new()
        }
        Err(error) => {
            unavailable.push(format!("Данные батареи недоступны: {error}"));
            Vec::new()
        }
    };
    let operation = if record { "health --record" } else { "health" };
    if !json_format && system_tool("smartctl").is_none() {
        crate::dependency("smartctl", "smartmontools", operation, install)?;
    }
    crate::progress::report(15, "Замеры · накопители");
    match smart_devices() {
        Ok((disks, errors)) => {
            devices.extend(disks);
            unavailable.extend(errors);
        }
        Err(error) => unavailable.push(error.to_string()),
    }
    crate::progress::report(85, "Замеры · сравнение истории");
    devices.sort_unstable_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let dir = reports::state_directory()?.join("health");
    let prior = previous_samples(&dir, 120)?;
    let thresholds = crate::config::load()?.health;
    let alerts = health_alerts(&devices, &thresholds);
    let previous_sample = prior.iter().find(|sample| {
        sample["devices"]
            .as_array()
            .is_some_and(|devices| !devices.is_empty())
    });
    let new_alerts = new_health_alerts(&alerts, previous_sample, &thresholds);
    let alert_values = alerts
        .iter()
        .map(|alert| alert.value.clone())
        .collect::<Vec<_>>();
    let new_alert_values = new_alerts
        .iter()
        .map(|alert| alert.value.clone())
        .collect::<Vec<_>>();
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis() as u64;
    let recorded = record && !devices.is_empty();
    if recorded {
        DirBuilder::new().recursive(true).mode(0o700).create(&dir)?;
        let name = format!("{time}-{}", std::process::id());
        let partial = dir.join(format!("{name}.partial"));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial)?;
        let result = (|| -> io::Result<()> {
            let alert_signatures = alerts
                .iter()
                .map(|alert| alert.signature.as_str())
                .collect::<Vec<_>>();
            serde_json::to_writer(
                &mut file,
                &json!({
                    "recorded_unix_ms": time,
                    "devices": devices,
                    "alert_signatures": alert_signatures,
                }),
            )?;
            file.flush()?;
            file.sync_all()?;
            fs::hard_link(&partial, dir.join(format!("{name}.json")))
        })();
        let cleanup = fs::remove_file(partial);
        result?;
        cleanup?;
    }
    if scheduled
        && !new_alert_values.is_empty()
        && reports::notifications_enabled().unwrap_or(false)
    {
        let mut lines = new_alert_values
            .iter()
            .take(5)
            .filter_map(|alert| alert["message"].as_str().map(str::to_owned))
            .collect::<Vec<_>>();
        if new_alert_values.len() > lines.len() {
            lines.push(format!(
                "Ещё предупреждений: {}.",
                new_alert_values.len() - lines.len()
            ));
        }
        let _ = reports::notify("Состояние оборудования SystemCare", &lines.join("\n"));
    }
    for device in &mut devices {
        device["changes"] = changes(device, &prior);
        if let Some(data) = device.as_object_mut() {
            data.remove("identity");
        }
    }
    if json_format {
        return write_json(
            &json!({"schema_version": 1, "recorded": recorded, "measured_unix_ms": time, "devices": devices, "alerts": alert_values, "new_alerts": new_alert_values, "unavailable": unavailable}),
        );
    }
    for device in &devices {
        println!("\n=== {} ===", device["name"].as_str().unwrap_or(""));
        if let Some(metrics) = device["metrics"].as_object() {
            for (key, value) in metrics {
                let label = metric_label(key);
                let delta = device["changes"][key]["delta"]
                    .as_i64()
                    .map_or_else(String::new, |delta| {
                        format!(" ({delta:+} к предыдущему замеру)")
                    });
                println!("{label}: {value}{delta}");
            }
        }
    }
    if !alert_values.is_empty() {
        println!("\nПороговые предупреждения:");
        for alert in &alert_values {
            println!("- {}", alert["message"].as_str().unwrap_or(""));
        }
    }
    for message in unavailable {
        println!("{message}");
    }
    if recorded {
        println!("Замер сохранён.");
    }
    crate::progress::report(100, "Замеры завершены");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_only_matching_hardware_and_measured_fields() {
        let current = json!({"kind":"disk", "identity":["model","key"], "metrics":{"media_errors":9, "temperature_c":21}});
        let samples = [
            json!({"recorded_unix_ms": 40, "devices": [{"kind":"disk", "identity":["model","other"], "metrics":{"media_errors":0}}]}),
            json!({"recorded_unix_ms": 30, "devices": [{"kind":"disk", "identity":["model","key"], "metrics":{"media_errors":7}}]}),
            json!({"recorded_unix_ms": 20, "devices": [{"kind":"disk", "identity":["model","key"], "metrics":{"media_errors":1, "temperature_c":32}}]}),
        ];
        let trend = changes(&current, &samples);
        assert_eq!(
            trend["media_errors"],
            json!({"delta":2, "previous_unix_ms":30})
        );
        assert_eq!(
            trend["temperature_c"],
            json!({"delta":-11, "previous_unix_ms":20})
        );
    }

    #[test]
    fn builds_compact_trends_without_device_identities() {
        let samples = [
            json!({
                "recorded_unix_ms": 300,
                "devices": [
                    {"kind":"disk", "name":"/dev/nvme0", "identity":["model-a", "private-serial-a"], "metrics":{"media_errors":9, "temperature_c":25}},
                    {"kind":"disk", "name":"/dev/nvme0", "identity":["model-b", "private-serial-b"], "metrics":{"media_errors":40}}
                ]
            }),
            json!({
                "recorded_unix_ms": 100,
                "devices": [
                    {"kind":"disk", "name":"/dev/nvme0", "identity":["model-a", "private-serial-a"], "metrics":{"media_errors":3, "temperature_c":30}}
                ]
            }),
            json!({
                "recorded_unix_ms": 200,
                "devices": [
                    {"kind":"disk", "name":"/dev/nvme0", "identity":["model-a", "private-serial-a"], "metrics":{"media_errors":7, "temperature_c":25}},
                    {"kind":"disk", "name":"/dev/nvme0", "identity":["model-b", "private-serial-b"], "metrics":{"media_errors":20}}
                ]
            }),
        ];
        let summary = trends_from_samples(&samples);
        assert_eq!(summary["samples"], 3);
        assert_eq!(summary["first_unix_ms"], 100);
        assert_eq!(summary["last_unix_ms"], 300);
        let devices = summary["devices"].as_array().unwrap();
        assert_eq!(devices.len(), 2);
        let primary = devices
            .iter()
            .find(|device| device["metrics"]["media_errors"]["current"] == 9)
            .unwrap();
        assert_eq!(primary["metrics"]["media_errors"]["min"], 3);
        assert_eq!(primary["metrics"]["media_errors"]["max"], 9);
        assert_eq!(primary["metrics"]["media_errors"]["change_first"], 6);
        assert_eq!(primary["metrics"]["media_errors"]["change_previous"], 2);
        assert_eq!(primary["metrics"]["media_errors"]["points"], 3);
        assert_eq!(primary["metrics"]["temperature_c"]["change_previous"], 0);
        let encoded = serde_json::to_string(&summary).unwrap();
        assert!(!encoded.contains("private-serial"));
    }

    #[test]
    fn empty_trends_and_argument_validation_are_safe() {
        let summary = trends_from_samples(&[]);
        assert_eq!(summary["samples"], 0);
        assert_eq!(summary["devices"], json!([]));
        assert!(summary["first_unix_ms"].is_null());
        assert_eq!(parse_trends_args(&[]).unwrap(), (false, 30));
        assert_eq!(
            parse_trends_args(&["--json", "--limit=12"]).unwrap(),
            (true, 12)
        );
        assert!(parse_trends_args(&["--limit", "0"]).is_err());
        assert!(parse_trends_args(&["--limit", "121"]).is_err());
        assert!(parse_trends_args(&["--unknown"]).is_err());
    }

    #[test]
    fn export_writer_is_private_and_requires_force_to_overwrite() {
        use std::os::unix::fs::PermissionsExt;
        let root = std::env::temp_dir().join(format!(
            "systemcare-export-test-{}-{}",
            std::process::id(),
            now_unix_ms()
        ));
        fs::create_dir(&root).unwrap();
        let path = root.join("support.json");
        write_private_export(&path, b"first\n", false).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"first\n");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
        assert_eq!(
            write_private_export(&path, b"second\n", false)
                .unwrap_err()
                .kind(),
            io::ErrorKind::AlreadyExists
        );
        assert_eq!(fs::read(&path).unwrap(), b"first\n");
        write_private_export(&path, b"second\n", true).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"second\n");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn reports_every_configured_health_threshold() {
        let thresholds = HealthConfig::default();
        let devices = [
            json!({
                "kind": "battery",
                "name": "BAT0",
                "identity": ["battery", "vendor", "private-battery-serial"],
                "metrics": {"health_percent": 79, "cycle_count": 1000}
            }),
            json!({
                "kind": "disk",
                "name": "/dev/nvme0",
                "identity": ["model-a", "private-disk-serial"],
                "metrics": {
                    "percentage_used": 80,
                    "temperature_c": 70,
                    "media_errors": 1,
                    "reallocated_sectors": 1,
                    "pending_sectors": 1,
                    "offline_uncorrectable": 1
                }
            }),
        ];
        let alerts = health_alerts(&devices, &thresholds);
        let codes = alerts
            .iter()
            .map(|alert| alert.value["code"].as_str().unwrap())
            .collect::<BTreeSet<_>>();
        assert_eq!(
            codes,
            BTreeSet::from([
                "battery.cycles_high",
                "battery.health_low",
                "disk.media_errors",
                "disk.offline_uncorrectable",
                "disk.pending_sectors",
                "disk.reallocated_sectors",
                "disk.temperature_high",
                "disk.wear_high",
            ])
        );
        assert_eq!(alerts.len(), 8);
        let values = alerts
            .iter()
            .map(|alert| alert.value.clone())
            .collect::<Vec<_>>();
        let encoded = serde_json::to_string(&values).unwrap();
        assert!(!encoded.contains("private-battery-serial"));
        assert!(!encoded.contains("private-disk-serial"));
    }

    #[test]
    fn health_threshold_boundaries_and_disable_zero_are_safe() {
        let thresholds = HealthConfig::default();
        let boundary = [
            json!({
                "kind": "battery",
                "name": "BAT0",
                "identity": ["battery", "vendor", "serial"],
                "metrics": {"health_percent": 80, "cycle_count": 999}
            }),
            json!({
                "kind": "disk",
                "name": "/dev/nvme0",
                "identity": ["model", "serial"],
                "metrics": {
                    "percentage_used": 79,
                    "temperature_c": 69,
                    "media_errors": 0,
                    "reallocated_sectors": 0,
                    "pending_sectors": 0,
                    "offline_uncorrectable": 0
                }
            }),
        ];
        assert!(health_alerts(&boundary, &thresholds).is_empty());
        let disabled = HealthConfig {
            battery_health_percent: 0,
            battery_cycle_count: 0,
            disk_wear_percent: 0,
            disk_temperature_c: 0,
            media_errors: 0,
            sector_errors: 0,
        };
        let bad = [
            json!({"kind": "battery", "name": "BAT0", "metrics": {"health_percent": 1, "cycle_count": 5000}}),
            json!({"kind": "disk", "name": "/dev/nvme0", "metrics": {"percentage_used": 100, "temperature_c": 150, "media_errors": 50, "reallocated_sectors": 50}}),
        ];
        assert!(health_alerts(&bad, &disabled).is_empty());
    }

    #[test]
    fn new_alerts_are_deduplicated_and_threshold_changes_rearm_them() {
        let old_thresholds = HealthConfig {
            media_errors: 1,
            ..HealthConfig::default()
        };
        let previous_devices = [json!({
            "kind": "disk",
            "name": "/dev/nvme0",
            "identity": ["model", "private-serial"],
            "metrics": {"media_errors": 2}
        })];
        let previous_alerts = health_alerts(&previous_devices, &old_thresholds);
        let previous_sample = json!({
            "devices": previous_devices.clone(),
            "alert_signatures": previous_alerts
                .iter()
                .map(|alert| alert.signature.as_str())
                .collect::<Vec<_>>()
        });
        let new_thresholds = HealthConfig {
            media_errors: 2,
            ..HealthConfig::default()
        };
        let current_alerts = health_alerts(&previous_devices, &new_thresholds);
        assert_eq!(
            new_health_alerts(&current_alerts, Some(&previous_sample), &new_thresholds).len(),
            1
        );
        let same = new_health_alerts(&current_alerts, None, &new_thresholds);
        assert_eq!(same.len(), 1);
        let saved = json!({
            "devices": previous_devices.clone(),
            "alert_signatures": current_alerts
                .iter()
                .map(|alert| alert.signature.as_str())
                .collect::<Vec<_>>()
        });
        assert!(new_health_alerts(&current_alerts, Some(&saved), &new_thresholds).is_empty());
    }

    #[test]
    fn smart_health_failure_always_creates_an_alert() {
        let disabled = HealthConfig {
            battery_health_percent: 0,
            battery_cycle_count: 0,
            disk_wear_percent: 0,
            disk_temperature_c: 0,
            media_errors: 0,
            sector_errors: 0,
        };
        let devices = [json!({
            "kind": "disk",
            "name": "/dev/sda",
            "identity": ["disk", "serial"],
            "metrics": {"smart_passed": false}
        })];
        let alerts = health_alerts(&devices, &disabled);
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].value["code"], "disk.smart_failed");
    }

    #[test]
    fn accepts_known_smart_counters_without_mixing_vendor_attributes() {
        let source = json!({
            "nvme_smart_health_information_log": {"media_errors":8},
            "ata_smart_attributes": {"table":[
                {"id":5, "name":"Reallocated_Sector_Ct", "raw":{"value":4}},
                {"id":197, "name":"Vendor_Attribute", "raw":{"value":400}}
            ]}
        });
        let metrics = disk_metrics(&source);
        assert_eq!(metrics["media_errors"], 8);
        assert_eq!(metrics["reallocated_sectors"], 4);
        assert!(!metrics.contains_key("pending_sectors"));
        let healthy = json!({"smart_status": {"passed": true}});
        assert_eq!(disk_metrics(&healthy)["smart_passed"], true);
    }
}
