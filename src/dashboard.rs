use crate::{release_value, reports, system_tool, write_json};
use serde_json::{json, Map, Value};
use std::fs::{self, DirBuilder, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::Path;
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

const HEALTH_USAGE: &str = "systemcare health [--record] [--json] [--install]";
const SUPPORT_USAGE: &str = "systemcare support [--json] [--boot-errors] [--failed-services]";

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

pub fn support(args: &[&str]) -> io::Result<()> {
    crate::progress::report(3, "Отчёт поддержки · сбор сведений");
    if args
        .iter()
        .any(|arg| !matches!(*arg, "--json" | "--failed-services" | "--boot-errors"))
    {
        return Err(io::Error::other(SUPPORT_USAGE));
    }
    let mut data = json!({
        "schema_version": 1,
        "app_version": env!("CARGO_PKG_VERSION"),
        "distribution": release_value("PRETTY_NAME"),
        "kernel": fs::read_to_string("/proc/sys/kernel/osrelease").ok().map(|value| value.trim().to_owned()),
        "architecture": std::env::consts::ARCH,
        "last_diagnostics": reports::last_status().unwrap_or(Value::Null)
    });
    if args.contains(&"--failed-services") {
        crate::progress::report(30, "Отчёт поддержки · сбойные службы");
        data["failed_services"] = section(failed_services());
    }
    if args.contains(&"--boot-errors") {
        crate::progress::report(60, "Отчёт поддержки · журнал загрузки");
        data["boot_errors"] = section(boot_errors());
    }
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

fn previous_samples(directory: &Path) -> io::Result<Vec<Value>> {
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
        .take(120)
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

pub fn health(args: &[&str]) -> io::Result<()> {
    let install = args.contains(&"--install");
    let json_format = args.contains(&"--json");
    if args
        .iter()
        .any(|arg| !matches!(*arg, "--record" | "--json" | "--install"))
        || install && json_format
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
    let operation = if args.contains(&"--record") {
        "health --record"
    } else {
        "health"
    };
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
    let prior = previous_samples(&dir)?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis() as u64;
    let recorded = args.contains(&"--record") && !devices.is_empty();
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
            serde_json::to_writer(
                &mut file,
                &json!({"recorded_unix_ms": time, "devices": devices}),
            )?;
            file.flush()?;
            file.sync_all()?;
            fs::hard_link(&partial, dir.join(format!("{name}.json")))
        })();
        let cleanup = fs::remove_file(partial);
        result?;
        cleanup?;
    }
    for device in &mut devices {
        device["changes"] = changes(device, &prior);
        if let Some(data) = device.as_object_mut() {
            data.remove("identity");
        }
    }
    if json_format {
        return write_json(
            &json!({"schema_version": 1, "recorded": recorded, "measured_unix_ms": time, "devices": devices, "unavailable": unavailable}),
        );
    }
    for device in &devices {
        println!("\n=== {} ===", device["name"].as_str().unwrap_or(""));
        if let Some(metrics) = device["metrics"].as_object() {
            for (key, value) in metrics {
                let label = match key.as_str() {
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
                };
                let delta = device["changes"][key]["delta"]
                    .as_i64()
                    .map_or_else(String::new, |delta| {
                        format!(" ({delta:+} к предыдущему замеру)")
                    });
                println!("{label}: {value}{delta}");
            }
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
    }
}
