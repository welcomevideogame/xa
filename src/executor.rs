use std::ffi::OsString;
use std::process::Command;

pub enum RunResult {
    Success,
    Failure,
}

/// Executes `argv[0]` with `argv[1..]` as arguments.
/// Inherits stdin/stdout/stderr from the parent process.
pub fn run(argv: &[OsString]) -> RunResult {
    assert!(!argv.is_empty(), "run() called with empty argv");

    let status = Command::new(&argv[0])
        .args(&argv[1..])
        .status();

    match status {
        Ok(s) => {
            if s.success() {
                RunResult::Success
            } else {
                RunResult::Failure
            }
        }
        Err(e) => {
            eprintln!("xa: failed to execute {:?}: {}", argv[0], e);
            RunResult::Failure
        }
    }
}
