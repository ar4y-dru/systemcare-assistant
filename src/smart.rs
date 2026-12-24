use crate::privilege;
use crate::progress;
use serde_json::Value;
use std::ffi::OsString;
use std::io;
use std::path::Path;
use std::process::{Command, Output};

pub struct SmartOutput {
    pub output: Output,
    pub elevated: bool,
}

pub fn run(tool: &Path, args: &[OsString]) -> io::Result<SmartOutput> {
    let output = Command::new(tool).env("LC_ALL", "C").args(args).output()?;
    if !privilege::permission_denied(&output.stdout, &output.stderr) || !privilege::can_prompt() {
        return Ok(SmartOutput {
            output,
            elevated: false,
        });
    }
    progress::report(52, "SMART · запрос прав администратора");
    let elevated = privilege::run_privileged(tool, args)?;
    Ok(SmartOutput {
        output: elevated,
        elevated: true,
    })
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ExitAssessment {
    Complete,
    Findings,
    Incomplete,
}

/// Classify the exit status of the `systemcare smart` wrapper itself.
///
/// `smartctl` uses a bit mask, but the wrapper deliberately maps its own
/// result to the same small set of codes as other diagnostic commands.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CommandAssessment {
    Complete,
    Findings,
    Incomplete,
    Error,
}

pub fn assess_command_exit(code: Option<i32>) -> CommandAssessment {
    match code {
        Some(0) => CommandAssessment::Complete,
        Some(1) => CommandAssessment::Findings,
        Some(3) => CommandAssessment::Incomplete,
        _ => CommandAssessment::Error,
    }
}

/// Classify the smartctl exit status bit mask.
///
/// Bits 0-2 mean that data could not be read reliably and therefore take
/// precedence over every finding bit. Bits 3-7 report failed health, failed
/// attributes, or recorded device history and are findings.
pub fn assess_exit(code: Option<i32>) -> ExitAssessment {
    let Some(code) = code else {
        return ExitAssessment::Incomplete;
    };
    if code & 0x07 != 0 {
        return ExitAssessment::Incomplete;
    }
    if code & 0xf8 != 0 {
        return ExitAssessment::Findings;
    }
    if code == 0 {
        ExitAssessment::Complete
    } else {
        // Unknown non-zero bits must not silently turn into a clean result.
        ExitAssessment::Incomplete
    }
}

fn json_has_failure(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            if map
                .get("smart_status")
                .and_then(|status| status.get("passed"))
                == Some(&Value::Bool(false))
            {
                return true;
            }
            if let Some(warning) = map.get("critical_warning") {
                let non_zero = warning.as_u64().is_some_and(|value| value != 0)
                    || warning.as_i64().is_some_and(|value| value != 0)
                    || warning
                        .as_str()
                        .is_some_and(|value| !matches!(value.trim(), "0" | "0x0" | "0x00"));
                if non_zero {
                    return true;
                }
            }
            map.values().any(json_has_failure)
        }
        Value::Array(items) => items.iter().any(json_has_failure),
        _ => false,
    }
}

/// Detect health failures in both `smartctl -a -j` JSON and the legacy
/// human-readable report. Read/open failures are handled separately through
/// [`assess_exit`], so their text does not become a health finding.
pub fn reports_health_failure(stdout: &[u8]) -> bool {
    if let Ok(value) = serde_json::from_slice::<Value>(stdout) {
        return json_has_failure(&value);
    }
    let text = String::from_utf8_lossy(stdout).to_ascii_lowercase();
    text.contains("overall-health self-assessment test result: failed")
        || text.lines().any(|line| {
            let Some((_, rest)) = line.split_once("\"critical_warning\"") else {
                return false;
            };
            let Some((_, value)) = rest.split_once(':') else {
                return false;
            };
            let value = value
                .trim()
                .trim_end_matches(',')
                .trim_end_matches('}')
                .trim_matches('"')
                .to_ascii_lowercase();
            !matches!(value.as_str(), "0" | "0x0" | "0x00")
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_bits_distinguish_incomplete_and_findings() {
        assert_eq!(assess_exit(Some(0)), ExitAssessment::Complete);
        for code in [1, 2, 4, 2 | 8] {
            assert_eq!(
                assess_exit(Some(code)),
                ExitAssessment::Incomplete,
                "{code}"
            );
        }
        for code in [8, 16, 32, 64, 128] {
            assert_eq!(assess_exit(Some(code)), ExitAssessment::Findings, "{code}");
        }
        assert_eq!(assess_exit(None), ExitAssessment::Incomplete);
    }

    #[test]
    fn health_failure_is_detected_in_json_and_text() {
        assert!(reports_health_failure(
            br#"{"smart_status":{"passed":false}}"#
        ));
        assert!(reports_health_failure(
            br#"{"nvme_smart_health_information_log":{"critical_warning":2}}"#
        ));
        assert!(!reports_health_failure(
            br#"{"smart_status":{"passed":true},"critical_warning":0}"#
        ));
        assert!(!reports_health_failure(
            b"prefix \"critical_warning\": \"0x0\"\n"
        ));
        assert!(reports_health_failure(
            b"SMART overall-health self-assessment test result: FAILED\n"
        ));
        assert!(!reports_health_failure(
            b"SMART overall-health self-assessment test result: PASSED\n"
        ));
    }
}
