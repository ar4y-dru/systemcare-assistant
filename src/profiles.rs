use crate::result::{CheckResult, DiagnosticReport, Evidence, Finding, Severity, Status};
use crate::smart::{self, CommandAssessment};
use crate::write_json;
use std::process::{Command, ExitCode, Stdio};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const USAGE: &str = "systemcare diagnose [quick|storage|boot|full] [--json] [--include-output]";
const OUTPUT_LIMIT: usize = 32 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Mode {
    Battery,
    Events,
    Diagnostic,
    Boot,
    Kernel,
    Smart,
}

#[derive(Clone, Copy)]
struct StepSpec {
    id: &'static str,
    label: &'static str,
    args: &'static [&'static str],
    mode: Mode,
}

const QUICK_STEPS: &[StepSpec] = &[
    StepSpec {
        id: "battery",
        label: "Батарея",
        args: &["battery"],
        mode: Mode::Battery,
    },
    StepSpec {
        id: "events",
        label: "События ядра",
        args: &["events", "24"],
        mode: Mode::Events,
    },
];

const STORAGE_STEPS: &[StepSpec] = &[
    StepSpec {
        id: "integrity",
        label: "Целостность пакетов",
        args: &["integrity"],
        mode: Mode::Diagnostic,
    },
    StepSpec {
        id: "filesystem",
        label: "Файловая система",
        args: &["filesystem"],
        mode: Mode::Diagnostic,
    },
    StepSpec {
        id: "smart",
        label: "SMART накопителей",
        args: &["smart"],
        mode: Mode::Smart,
    },
];

const BOOT_STEPS: &[StepSpec] = &[
    StepSpec {
        id: "boot",
        label: "Загрузка",
        args: &["boot", "--json"],
        mode: Mode::Boot,
    },
    StepSpec {
        id: "kernel",
        label: "Обновления ядра",
        args: &["kernel"],
        mode: Mode::Kernel,
    },
];

const MEMORY_STEP: StepSpec = StepSpec {
    id: "memory",
    label: "Оперативная память",
    args: &["memory"],
    mode: Mode::Diagnostic,
};

#[derive(Clone, Debug)]
struct MeasuredOutput {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    exit_code: Option<i32>,
}

fn profile_steps(profile: &str) -> Option<Vec<StepSpec>> {
    match profile {
        "quick" => Some(QUICK_STEPS.to_vec()),
        "storage" => Some(STORAGE_STEPS.to_vec()),
        "boot" => Some(BOOT_STEPS.to_vec()),
        "full" => Some(vec![
            StepSpec {
                id: "integrity",
                label: "Целостность пакетов",
                args: &["integrity"],
                mode: Mode::Diagnostic,
            },
            StepSpec {
                id: "filesystem",
                label: "Файловая система",
                args: &["filesystem"],
                mode: Mode::Diagnostic,
            },
            MEMORY_STEP,
            StepSpec {
                id: "battery",
                label: "Батарея",
                args: &["battery"],
                mode: Mode::Battery,
            },
            StepSpec {
                id: "events",
                label: "События ядра",
                args: &["events", "24"],
                mode: Mode::Events,
            },
            StepSpec {
                id: "kernel",
                label: "Обновления ядра",
                args: &["kernel"],
                mode: Mode::Kernel,
            },
            StepSpec {
                id: "smart",
                label: "SMART накопителей",
                args: &["smart"],
                mode: Mode::Smart,
            },
        ]),
        _ => None,
    }
}

fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .map(str::trim)
        .find(|line| !line.is_empty() && !line.starts_with("@systemcare:"))
        .unwrap_or("Дополнительные сведения отсутствуют.")
        .to_owned()
}

fn clip(text: &str, limit: usize) -> (String, bool) {
    if text.len() <= limit {
        return (text.to_owned(), false);
    }
    let mut end = limit;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    (text[..end].to_owned(), true)
}

fn code_finding(
    spec: &StepSpec,
    suffix: &str,
    severity: Severity,
    message: impl Into<String>,
    recommendation: impl Into<String>,
) -> Finding {
    Finding::new(
        format!("{}.{}", spec.id, suffix),
        severity,
        spec.id,
        message,
    )
    .with_recommendation(recommendation)
}

const EVENTS_FOOTER: &str =
    "Показано до 200 доступных предупреждений и ошибок ядра. Охват зависит от прав и сохранённой истории.";

fn event_lines(stdout: &str) -> usize {
    stdout
        .lines()
        .map(str::trim)
        .filter(|line| {
            !line.is_empty()
                && *line != EVENTS_FOOTER
                && *line != "-- No entries --"
                && !line.starts_with("@systemcare:")
        })
        .count()
}

fn classify(spec: &StepSpec, output: &MeasuredOutput) -> (Status, Vec<Finding>) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let detail = if stderr.trim().is_empty() {
        last_line(&stdout)
    } else {
        last_line(&stderr)
    };

    match spec.mode {
        Mode::Diagnostic => match output.exit_code {
            Some(0) => (Status::Complete, Vec::new()),
            Some(1) => (
                Status::Findings,
                vec![code_finding(
                    spec,
                    "findings",
                    Severity::Warning,
                    "Проверка обнаружила отклонения.",
                    "Изучите подробности проверки и при необходимости откройте рекомендуемый сценарий.",
                )],
            ),
            Some(3) => (
                Status::Partial,
                vec![code_finding(
                    spec,
                    "partial",
                    Severity::Warning,
                    "Часть данных недоступна, результат проверки неполный.",
                    "Предоставьте необходимые права или установите зависимость и повторите проверку.",
                )],
            ),
            code => (
                Status::Error,
                vec![code_finding(
                    spec,
                    "failed",
                    Severity::Error,
                    format!("Проверка завершилась с ошибкой (код {}).", code.map_or_else(|| "сигнал".into(), |value| value.to_string())),
                    "Просмотрите технический вывод и повторите проверку после устранения причины.",
                )],
            ),
        },
        Mode::Battery => {
            if output.exit_code != Some(0) {
                (
                    Status::Partial,
                    vec![code_finding(
                        spec,
                        "unavailable",
                        Severity::Warning,
                        format!("Проверка недоступна: {detail}"),
                        "Проверьте оборудование и права доступа к sysfs, затем повторите проверку.",
                    )],
                )
            } else if stdout.contains("Батарея не обнаружена") {
                (
                    Status::Complete,
                    vec![code_finding(
                        spec,
                        "unavailable",
                        Severity::Info,
                        "Батарея в системе не обнаружена.",
                        "Для стационарного компьютера это ожидаемо; для ноутбука проверьте драйвер ACPI.",
                    )],
                )
            } else {
                (Status::Complete, Vec::new())
            }
        }
        Mode::Events => {
            if output.exit_code != Some(0) {
                return (
                    Status::Partial,
                    vec![code_finding(
                        spec,
                        "unavailable",
                        Severity::Warning,
                        format!("Журнал ядра недоступен: {detail}"),
                        "Проверьте права доступа к systemd-journal и наличие сохранённых журналов.",
                    )],
                );
            }
            let count = event_lines(&stdout);
            if count == 0 {
                (Status::Complete, Vec::new())
            } else {
                (
                    Status::Findings,
                    vec![code_finding(
                        spec,
                        "kernel_warnings",
                        Severity::Warning,
                        format!("В журнале ядра за 24 ч найдено предупреждений или ошибок: {count}."),
                        "Изучите события загрузки и устраните повторяющиеся ошибки драйверов и оборудования.",
                    )],
                )
            }
        }
        Mode::Kernel => {
            if output.exit_code != Some(0) {
                return (
                    Status::Partial,
                    vec![code_finding(
                        spec,
                        "unavailable",
                        Severity::Warning,
                        format!("Сведения об обновлениях ядра недоступны: {detail}"),
                        "Обновите локальные индексы пакетного менеджера и повторите проверку.",
                    )],
                );
            }
            if stdout.contains("Пакетный менеджер сообщает об обновлениях ядра:") {
                (
                    Status::Findings,
                    vec![code_finding(
                        spec,
                        "updates_available",
                        Severity::Info,
                        "В локальных индексах найдены обновления пакетов ядра.",
                        "Установите обновления штатным способом и перезагрузите систему в удобное время.",
                    )],
                )
            } else {
                (Status::Complete, Vec::new())
            }
        }
        Mode::Smart => {
            let command = smart::assess_command_exit(output.exit_code);
            if command == CommandAssessment::Error {
                return (
                    Status::Error,
                    vec![code_finding(
                        spec,
                        "failed",
                        Severity::Error,
                        format!("SMART завершился с ошибкой: {detail}"),
                        "Просмотрите технический вывод, проверьте smartctl и повторите проверку.",
                    )],
                );
            }
            if command == CommandAssessment::Findings
                || smart::reports_health_failure(&output.stdout)
            {
                (
                    Status::Findings,
                    vec![code_finding(
                        spec,
                        "failure",
                        Severity::Error,
                        "SMART сообщает о критическом состоянии накопителя или его истории.",
                        "Срочно сохраните резервную копию данных и проверьте состояние накопителя.",
                    )],
                )
            } else if command == CommandAssessment::Incomplete {
                (
                    Status::Partial,
                    vec![code_finding(
                        spec,
                        "unavailable",
                        Severity::Warning,
                        format!("SMART прочитан не полностью: {detail}"),
                        "Повторите проверку с правами администратора и убедитесь, что накопители не находятся в спящем режиме.",
                    )],
                )
            } else {
                (Status::Complete, Vec::new())
            }
        }
        Mode::Boot => {
            if output.exit_code != Some(0) {
                return (
                    Status::Error,
                    vec![code_finding(
                        spec,
                        "failed",
                        Severity::Error,
                        format!("Не удалось получить структурированный отчёт о загрузке: {detail}"),
                        "Запустите systemcare boot --json вручную и проверьте системные журналы.",
                    )],
                );
            }
            let Ok(data) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
                return (
                    Status::Error,
                    vec![code_finding(
                        spec,
                        "invalid_output",
                        Severity::Error,
                        "Отчёт о загрузке имеет некорректный JSON-формат.",
                        "Обновите SystemCareAssistant и повторите проверку.",
                    )],
                );
            };
            let mut findings = Vec::new();
            let mut partial = false;
            if data["timing"]["status"] != "available" {
                partial = true;
                findings.push(code_finding(
                    spec,
                    "timing_unavailable",
                    Severity::Warning,
                    "Раздел timing недоступен: время загрузки не определено.",
                    "Проверьте systemd-analyze и повторите проверку.",
                ));
            }
            for (key, suffix, message, recommendation) in [
                (
                    "failed_services",
                    "failed_services",
                    "Обнаружены сбойные системные службы.",
                    "Изучите список служб и журнал systemd для выяснения причины сбоя.",
                ),
                (
                    "boot_errors",
                    "errors",
                    "В журнале текущей загрузки есть сообщения уровня ошибки.",
                    "Проверьте журнал загрузки и устраните повторяющиеся ошибки.",
                ),
            ] {
                let section = &data[key];
                if section["status"] == "available" {
                    if section["text"]
                        .as_str()
                        .is_some_and(|text| !text.trim().is_empty())
                    {
                        findings.push(code_finding(
                            spec,
                            suffix,
                            Severity::Warning,
                            message,
                            recommendation,
                        ));
                    }
                } else {
                    partial = true;
                    findings.push(code_finding(
                        spec,
                        &format!("{suffix}_unavailable"),
                        Severity::Warning,
                        format!("Раздел {} недоступен.", key.replace('_', " ")),
                        "Проверьте права доступа к systemd и журналу текущей загрузки.",
                    ));
                }
            }
            let status = if findings.iter().any(|finding| finding.severity == Severity::Warning)
                && !partial
            {
                Status::Findings
            } else if partial {
                Status::Partial
            } else {
                Status::Complete
            };
            (status, findings)
        }
    }
}

fn check_from_output(
    spec: &StepSpec,
    output: MeasuredOutput,
    duration_ms: u64,
    include_output: bool,
) -> CheckResult {
    let (status, findings) = classify(spec, &output);
    let evidence = include_output.then(|| {
        let (stdout, stdout_truncated) =
            clip(&String::from_utf8_lossy(&output.stdout), OUTPUT_LIMIT);
        let (stderr, stderr_truncated) =
            clip(&String::from_utf8_lossy(&output.stderr), OUTPUT_LIMIT);
        Evidence {
            stdout,
            stderr,
            truncated: stdout_truncated || stderr_truncated,
        }
    });
    CheckResult {
        id: spec.id.to_owned(),
        label: spec.label.to_owned(),
        status,
        exit_code: output.exit_code,
        duration_ms,
        findings,
        evidence,
    }
}

fn run_step(spec: &StepSpec, executable: &std::path::Path, include_output: bool) -> CheckResult {
    let start = Instant::now();
    let result = Command::new(executable)
        .args(spec.args)
        .stdin(Stdio::null())
        .output();
    let duration_ms = start.elapsed().as_millis() as u64;
    match result {
        Ok(output) => check_from_output(
            spec,
            MeasuredOutput {
                stdout: output.stdout,
                stderr: output.stderr,
                exit_code: output.status.code(),
            },
            duration_ms,
            include_output,
        ),
        Err(error) => CheckResult {
            id: spec.id.to_owned(),
            label: spec.label.to_owned(),
            status: Status::Error,
            exit_code: None,
            duration_ms,
            findings: vec![code_finding(
                spec,
                "start_failed",
                Severity::Error,
                format!("Не удалось запустить проверку: {error}"),
                "Убедитесь, что исполняемый файл SystemCareAssistant доступен, и повторите попытку.",
            )],
            evidence: None,
        },
    }
}

fn print_human(report: &DiagnosticReport) {
    if let Some(distribution) = &report.environment.distribution {
        println!("Система: {distribution}");
    }
    println!("Профиль: {}", report.profile);
    for check in &report.checks {
        println!("\n=== {} ===", check.label);
        if let Some(evidence) = &check.evidence {
            if !evidence.stdout.is_empty() {
                println!("{}", evidence.stdout.trim_end());
            }
            if !evidence.stderr.is_empty() {
                eprintln!("{}", evidence.stderr.trim_end());
            }
        }
        println!("Статус: {}", check.status.label());
        for finding in &check.findings {
            println!("[{}] {}", finding.code, finding.message);
            if let Some(recommendation) = &finding.recommendation {
                println!("  Рекомендация: {recommendation}");
            }
        }
    }
    println!("\nИтог диагностики: {}", report.status.label());
    println!(
        "Проверок: {}; выполнено: {}; с замечаниями: {}; частично: {}; ошибок: {}.",
        report.summary.total,
        report.summary.complete,
        report.summary.findings,
        report.summary.partial,
        report.summary.error
    );
}

pub fn run(args: &[&str]) -> ExitCode {
    let mut json = false;
    let mut include_output = false;
    let mut profile = None;
    for arg in args {
        match *arg {
            "--json" => json = true,
            "--include-output" => include_output = true,
            "--help" | "-h" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            value if profile.is_none() && profile_steps(value).is_some() => profile = Some(value),
            _ => {
                eprintln!("{USAGE}");
                return ExitCode::from(2);
            }
        }
    }
    let profile = profile.unwrap_or("quick");
    let steps = profile_steps(profile).expect("validated profile");
    let executable = match std::env::current_exe() {
        Ok(path) => path,
        Err(error) => {
            eprintln!("Не удалось определить путь к SystemCareAssistant: {error}");
            return ExitCode::from(4);
        }
    };
    let started = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_millis() as u64)
        .unwrap_or(0);
    let id = format!("{started}-{}", std::process::id());
    let started_at = Instant::now();
    let mut checks = Vec::with_capacity(steps.len());
    for spec in &steps {
        checks.push(run_step(spec, &executable, include_output || !json));
    }
    let duration_ms = started_at.elapsed().as_millis() as u64;
    let report = DiagnosticReport::new(id, profile, started, duration_ms, checks);
    if json {
        if let Err(error) = write_json(&report) {
            eprintln!("Не удалось вывести отчёт: {error}");
            return ExitCode::from(4);
        }
    } else {
        print_human(&report);
    }
    match report.status {
        Status::Complete => ExitCode::SUCCESS,
        Status::Findings => ExitCode::from(1),
        Status::Partial => ExitCode::from(3),
        Status::Error => ExitCode::from(4),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn output(stdout: &str, stderr: &str, exit_code: i32) -> MeasuredOutput {
        MeasuredOutput {
            stdout: stdout.as_bytes().to_vec(),
            stderr: stderr.as_bytes().to_vec(),
            exit_code: Some(exit_code),
        }
    }

    fn spec(mode: Mode) -> StepSpec {
        StepSpec {
            id: "sample",
            label: "Пример",
            args: &["sample"],
            mode,
        }
    }

    #[test]
    fn known_profiles_have_unique_check_ids() {
        for profile in ["quick", "storage", "boot", "full"] {
            let steps = profile_steps(profile).unwrap();
            let mut ids = steps.iter().map(|step| step.id).collect::<Vec<_>>();
            ids.sort_unstable();
            ids.dedup();
            assert_eq!(ids.len(), steps.len(), "{profile}");
        }
        assert!(profile_steps("unknown").is_none());
    }

    #[test]
    fn full_profile_matches_direct_full_order() {
        let ids = profile_steps("full")
            .unwrap()
            .into_iter()
            .map(|step| step.id)
            .collect::<Vec<_>>();
        assert_eq!(
            ids,
            [
                "integrity",
                "filesystem",
                "memory",
                "battery",
                "events",
                "kernel",
                "smart"
            ]
        );
    }

    #[test]
    fn smart_wrapper_exit_codes_and_json_health_are_classified() {
        let spec = StepSpec {
            id: "smart",
            label: "SMART",
            args: &[],
            mode: Mode::Smart,
        };
        let (status, findings) = classify(&spec, &output("", "", 1));
        assert_eq!(status, Status::Findings);
        assert_eq!(findings[0].code, "smart.failure");
        let (status, findings) = classify(&spec, &output("", "", 3));
        assert_eq!(status, Status::Partial);
        assert_eq!(findings[0].code, "smart.unavailable");
        let (status, findings) = classify(&spec, &output("", "boom", 4));
        assert_eq!(status, Status::Error);
        assert_eq!(findings[0].code, "smart.failed");
        let (status, _) = classify(&spec, &output("", "", 0));
        assert_eq!(status, Status::Complete);
        let json = r#"{"smart_status":{"passed":false}}"#;
        let (status, findings) = classify(&spec, &output(json, "", 0));
        assert_eq!(status, Status::Findings);
        assert_eq!(findings[0].code, "smart.failure");
    }

    #[test]
    fn diagnostic_exit_codes_map_to_stable_codes() {
        let spec = spec(Mode::Diagnostic);
        let (status, findings) = classify(&spec, &output("", "", 1));
        assert_eq!(status, Status::Findings);
        assert_eq!(findings[0].code, "sample.findings");
        let (status, findings) = classify(&spec, &output("", "denied", 3));
        assert_eq!(status, Status::Partial);
        assert_eq!(findings[0].code, "sample.partial");
        let (status, findings) = classify(&spec, &output("", "boom", 4));
        assert_eq!(status, Status::Error);
        assert_eq!(findings[0].code, "sample.failed");
        let (status, findings) = classify(&spec, &output("", "boom", 9));
        assert_eq!(status, Status::Error);
        assert_eq!(findings[0].code, "sample.failed");
    }

    #[test]
    fn boot_json_is_converted_to_structured_findings() {
        let spec = StepSpec {
            id: "boot",
            label: "Загрузка",
            args: &[],
            mode: Mode::Boot,
        };
        let data = serde_json::json!({
            "timing": {"status": "available", "text": "Startup finished"},
            "failed_services": {"status": "available", "text": "broken.service loaded failed"},
            "boot_errors": {"status": "available", "text": ""}
        });
        let (status, findings) = classify(&spec, &output(&data.to_string(), "", 0));
        assert_eq!(status, Status::Findings);
        assert_eq!(findings.len(), 1);
        assert_eq!(findings[0].code, "boot.failed_services");

        let data = serde_json::json!({
            "timing": {"status": "unavailable", "text": ""},
            "failed_services": {"status": "available", "text": ""},
            "boot_errors": {"status": "available", "text": ""}
        });
        let (status, findings) = classify(&spec, &output(&data.to_string(), "", 0));
        assert_eq!(status, Status::Partial);
        assert_eq!(findings[0].code, "boot.timing_unavailable");
        assert_eq!(findings[0].severity, Severity::Warning);
    }

    #[test]
    fn kernel_update_is_reported_without_making_other_checks_fail() {
        let spec = StepSpec {
            id: "kernel",
            label: "Ядро",
            args: &[],
            mode: Mode::Kernel,
        };
        let (status, findings) = classify(
            &spec,
            &output(
                "Пакетный менеджер сообщает об обновлениях ядра:\nlinux 6.12",
                "",
                0,
            ),
        );
        assert_eq!(status, Status::Findings);
        assert_eq!(findings[0].code, "kernel.updates_available");
    }

    #[test]
    fn battery_absence_is_a_complete_informational_result() {
        let spec = StepSpec {
            id: "battery",
            label: "Батарея",
            args: &[],
            mode: Mode::Battery,
        };
        let (status, findings) =
            classify(&spec, &output("Батарея не обнаружена в sysfs.\n", "", 0));
        assert_eq!(status, Status::Complete);
        assert_eq!(findings[0].code, "battery.unavailable");
        assert_eq!(findings[0].severity, Severity::Info);

        let (status, findings) = classify(&spec, &output("", "Permission denied", 3));
        assert_eq!(status, Status::Partial);
        assert_eq!(findings[0].code, "battery.unavailable");
        assert_eq!(findings[0].severity, Severity::Warning);
    }

    #[test]
    fn kernel_event_lines_are_reported_without_counting_footer() {
        let spec = StepSpec {
            id: "events",
            label: "События ядра",
            args: &[],
            mode: Mode::Events,
        };
        let (status, findings) = classify(&spec, &output(&format!("{EVENTS_FOOTER}\n"), "", 0));
        assert_eq!(status, Status::Complete);
        assert!(findings.is_empty());

        let (status, findings) = classify(
            &spec,
            &output(
                &format!("Dec 14 10:00:00 host kernel: warning: fixture\n{EVENTS_FOOTER}\n"),
                "",
                0,
            ),
        );
        assert_eq!(status, Status::Findings);
        assert_eq!(findings[0].code, "events.kernel_warnings");
    }

    #[test]
    fn output_evidence_is_clipped_on_utf8_boundary() {
        let (text, truncated) = clip("абвгд", 5);
        assert!(truncated);
        assert!(text.len() <= 5);
        assert!(std::str::from_utf8(text.as_bytes()).is_ok());
    }
}
