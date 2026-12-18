use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;
pub const SCHEMA_ID: &str =
    "https://github.com/ar4y-dru/systemcare-assistant/blob/main/schemas/diagnostic-report-v1.schema.json";
pub const KIND: &str = "systemcare.diagnostic_report";
pub const STREAM_MARKER: &str = "@systemcare:structured:";

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Complete,
    Findings,
    Partial,
    Error,
}

impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Complete => "complete",
            Self::Findings => "findings",
            Self::Partial => "partial",
            Self::Error => "error",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Complete => "выполнено",
            Self::Findings => "есть замечания",
            Self::Partial => "выполнено частично",
            Self::Error => "ошибка",
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Info,
    Warning,
    Error,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Finding {
    pub code: String,
    pub severity: Severity,
    pub check_id: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recommendation: Option<String>,
}

impl Finding {
    pub fn new(
        code: impl Into<String>,
        severity: Severity,
        check_id: impl Into<String>,
        message: impl Into<String>,
    ) -> Self {
        Self {
            code: code.into(),
            severity,
            check_id: check_id.into(),
            message: message.into(),
            recommendation: None,
        }
    }

    pub fn with_recommendation(mut self, recommendation: impl Into<String>) -> Self {
        self.recommendation = Some(recommendation.into());
        self
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Evidence {
    pub stdout: String,
    pub stderr: String,
    pub truncated: bool,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct CheckResult {
    pub id: String,
    pub label: String,
    pub status: Status,
    pub exit_code: Option<i32>,
    pub duration_ms: u64,
    pub findings: Vec<Finding>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evidence: Option<Evidence>,
}

#[derive(Clone, Debug, Default, Deserialize, Eq, PartialEq, Serialize)]
pub struct Summary {
    pub total: usize,
    pub complete: usize,
    pub findings: usize,
    pub partial: usize,
    pub error: usize,
}

impl Summary {
    pub fn from_checks(checks: &[CheckResult]) -> Self {
        let mut summary = Self {
            total: checks.len(),
            ..Self::default()
        };
        for check in checks {
            match check.status {
                Status::Complete => summary.complete += 1,
                Status::Findings => summary.findings += 1,
                Status::Partial => summary.partial += 1,
                Status::Error => summary.error += 1,
            }
        }
        summary
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct Environment {
    pub distribution: Option<String>,
    pub kernel: Option<String>,
    pub architecture: String,
}

impl Environment {
    pub fn detect() -> Self {
        let distribution = std::fs::read_to_string("/etc/os-release")
            .or_else(|_| std::fs::read_to_string("/usr/lib/os-release"))
            .ok()
            .and_then(|text| {
                text.lines().find_map(|line| {
                    let (name, value) = line.split_once('=')?;
                    (name == "PRETTY_NAME").then(|| value.trim_matches(['"', '\'']).to_owned())
                })
            });
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty());
        Self {
            distribution,
            kernel,
            architecture: std::env::consts::ARCH.to_owned(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub struct DiagnosticReport {
    pub schema_version: u32,
    pub schema: String,
    pub kind: String,
    pub id: String,
    pub app_version: String,
    pub profile: String,
    pub status: Status,
    pub started_unix_ms: u64,
    pub duration_ms: u64,
    pub environment: Environment,
    pub summary: Summary,
    pub checks: Vec<CheckResult>,
    pub findings: Vec<Finding>,
}

impl DiagnosticReport {
    pub fn new(
        id: String,
        profile: &str,
        started_unix_ms: u64,
        duration_ms: u64,
        checks: Vec<CheckResult>,
    ) -> Self {
        let summary = Summary::from_checks(&checks);
        let status = if summary.error > 0 {
            Status::Error
        } else if summary.findings > 0 {
            Status::Findings
        } else if summary.partial > 0 {
            Status::Partial
        } else {
            Status::Complete
        };
        let findings = checks
            .iter()
            .flat_map(|check| check.findings.iter().cloned())
            .collect();
        Self {
            schema_version: SCHEMA_VERSION,
            schema: SCHEMA_ID.to_owned(),
            kind: KIND.to_owned(),
            id,
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            profile: profile.to_owned(),
            status,
            started_unix_ms,
            duration_ms,
            environment: Environment::detect(),
            summary,
            checks,
            findings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(status: Status, finding: Option<Finding>) -> CheckResult {
        CheckResult {
            id: "sample".into(),
            label: "Пример".into(),
            status,
            exit_code: Some(0),
            duration_ms: 3,
            findings: finding.into_iter().collect(),
            evidence: None,
        }
    }

    #[test]
    fn overall_status_uses_error_then_findings_then_partial() {
        let complete = check(Status::Complete, None);
        let partial = check(Status::Partial, None);
        let finding = Finding::new(
            "sample.findings",
            Severity::Warning,
            "sample",
            "Есть замечания",
        );
        let findings = check(Status::Findings, Some(finding));
        assert_eq!(
            DiagnosticReport::new("1-1".into(), "quick", 1, 2, vec![complete.clone()]).status,
            Status::Complete
        );
        assert_eq!(
            DiagnosticReport::new(
                "1-1".into(),
                "quick",
                1,
                2,
                vec![complete.clone(), partial.clone()]
            )
            .status,
            Status::Partial
        );
        assert_eq!(
            DiagnosticReport::new("1-1".into(), "quick", 1, 2, vec![partial, findings.clone()])
                .status,
            Status::Findings
        );
        assert_eq!(
            DiagnosticReport::new(
                "1-1".into(),
                "quick",
                1,
                2,
                vec![findings, check(Status::Error, None)]
            )
            .status,
            Status::Error
        );
    }

    #[test]
    fn json_schema_matches_the_serialized_contract() {
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../schemas/diagnostic-report-v1.schema.json"))
                .unwrap();
        let report = DiagnosticReport::new(
            "1700000000000-42".into(),
            "quick",
            1_700_000_000_000,
            15,
            vec![check(Status::Complete, None)],
        );
        let serialized = serde_json::to_value(&report).unwrap();
        let required = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|value| value.as_str().unwrap())
            .collect::<std::collections::BTreeSet<_>>();
        let actual = serialized
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect::<std::collections::BTreeSet<_>>();
        assert_eq!(actual, required);
        assert_eq!(
            schema["properties"]["schema_version"]["const"],
            SCHEMA_VERSION
        );
        assert_eq!(schema["properties"]["kind"]["const"], KIND);
        assert_eq!(schema["properties"]["schema"]["const"], SCHEMA_ID);
    }

    #[test]
    fn report_round_trips_through_versioned_json() {
        let report = DiagnosticReport::new(
            "1700000000000-42".into(),
            "quick",
            1_700_000_000_000,
            15,
            vec![check(Status::Complete, None)],
        );
        let encoded = serde_json::to_string(&report).unwrap();
        let decoded: DiagnosticReport = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, report);
        assert_eq!(decoded.schema_version, SCHEMA_VERSION);
        assert_eq!(decoded.kind, KIND);
    }
}
