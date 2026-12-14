use crate::privilege;
use crate::progress;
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
