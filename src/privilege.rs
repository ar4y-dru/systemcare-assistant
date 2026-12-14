use crate::progress;
use crate::system_tool;
use std::env;
use std::ffi::OsString;
use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::{Command, Output};

pub fn is_root() -> bool {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|status| {
            status
                .lines()
                .find_map(|line| line.strip_prefix("Uid:")?.split_whitespace().nth(1))
                .map(str::to_owned)
        })
        .as_deref()
        == Some("0")
}

pub fn can_prompt() -> bool {
    if env::var_os("SYSTEMCARE_NONINTERACTIVE").is_some() {
        return false;
    }
    is_root()
        || env::var_os("SYSTEMCARE_GUI_JOB").is_some()
        || env::var_os("DISPLAY").is_some_and(|value| !value.is_empty())
        || env::var_os("WAYLAND_DISPLAY").is_some_and(|value| !value.is_empty())
        || io::stdin().is_terminal()
}

pub fn permission_denied(stdout: &[u8], stderr: &[u8]) -> bool {
    permission_text(&String::from_utf8_lossy(stdout))
        || permission_text(&String::from_utf8_lossy(stderr))
}

pub fn permission_text(text: &str) -> bool {
    let text = text.to_ascii_lowercase();
    [
        "permission denied",
        "operation not permitted",
        "must be root",
        "requires root",
        "insufficient privileges",
        "access denied",
        "недостаточно прав",
        "нет прав",
    ]
    .iter()
    .any(|needle| text.contains(needle))
}

pub struct CommandOutput {
    pub output: Output,
    pub elevated: bool,
}

pub fn run_with_permission_fallback(
    program: &Path,
    args: &[OsString],
    stage: &str,
) -> io::Result<CommandOutput> {
    let output = Command::new(program)
        .env("LC_ALL", "C")
        .args(args)
        .output()?;
    if !permission_denied(&output.stdout, &output.stderr) || !can_prompt() {
        return Ok(CommandOutput {
            output,
            elevated: false,
        });
    }
    progress::report(50, &format!("{stage} · запрос прав администратора"));
    let output = run_privileged(program, args)?;
    Ok(CommandOutput {
        output,
        elevated: true,
    })
}

pub fn run_privileged(program: &Path, args: &[OsString]) -> io::Result<Output> {
    if is_root() {
        return Command::new(program).env("LC_ALL", "C").args(args).output();
    }
    let pkexec = system_tool("pkexec").ok_or_else(|| {
        io::Error::other(
            "Для этой операции нужны права администратора, но pkexec/polkit не установлен.",
        )
    })?;
    let mut command = Command::new(pkexec);
    if env::var_os("SYSTEMCARE_GUI_JOB").is_some() {
        command.arg("--disable-internal-agent");
    }
    // Newer polkit releases parse `--` as the program name. PROGRAM is always
    // an absolute path here, so the portable syntax is to pass it directly.
    let output = command
        .env("LC_ALL", "C")
        .arg(program)
        .args(args)
        .output()?;
    if output.status.code() == Some(126) || output.status.code() == Some(127) {
        return Err(io::Error::other(elevation_error(&String::from_utf8_lossy(
            &output.stderr,
        ))));
    }
    Ok(output)
}

fn elevation_error(detail: &str) -> String {
    let lower = detail.to_ascii_lowercase();
    if lower.contains("no authentication agent found")
        || lower.contains("authentication agent is not available")
    {
        return "Не найден агент подтверждения polkit. Запустите агент в графической сессии или выполните команду через sudo.".to_owned();
    }
    if lower.contains("not authorized")
        || lower.contains("authentication failed")
        || lower.contains("dismissed")
        || lower.contains("cancelled")
        || lower.contains("canceled")
    {
        return "Запрос прав администратора отклонён или отменён пользователем.".to_owned();
    }
    if detail.trim().is_empty() {
        return "Запрос прав администратора отменён или не выполнен.".to_owned();
    }
    format!(
        "Не удалось запросить права администратора: {}",
        detail.trim()
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_common_elevation_failures_in_russian() {
        assert!(elevation_error(
            "Error executing command as another user: No authentication agent found."
        )
        .contains("агент подтверждения polkit"));
        assert!(
            elevation_error("Error executing command as another user: Not authorized")
                .contains("отклонён или отменён")
        );
    }

    #[test]
    fn recognizes_common_linux_permission_errors() {
        for text in [
            "Smartctl open device: /dev/nvme0 failed: Permission denied",
            "Operation not permitted",
            "This command must be root",
            "недостаточно прав для чтения",
        ] {
            assert!(permission_text(text), "{text}");
        }
        assert!(!permission_text("No such file or directory"));
    }
}
