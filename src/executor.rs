use std::ffi::OsString;
use std::process::{Command, Stdio};

pub struct JobResult {
    pub success: bool,
    /// Captured stdout, only populated when keep_order is true.
    pub stdout: Vec<u8>,
    /// Captured stderr, only populated when keep_order is true.
    pub stderr: Vec<u8>,
}

/// Executes `argv[0]` with `argv[1..]` as arguments.
///
/// When `capture` is false, stdout/stderr are inherited from the parent process.
/// When `capture` is true, they are captured and returned in `JobResult` for
/// ordered output flushing by the caller.
pub fn run(argv: &[OsString], capture: bool) -> JobResult {
    assert!(!argv.is_empty(), "run() called with empty argv");

    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);

    if capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        match cmd.output() {
            Ok(out) => JobResult {
                success: out.status.success(),
                stdout: out.stdout,
                stderr: out.stderr,
            },
            Err(e) => {
                eprintln!("xa: failed to execute {:?}: {}", argv[0], e);
                JobResult { success: false, stdout: Vec::new(), stderr: Vec::new() }
            }
        }
    } else {
        // Inherit stdin/stdout/stderr from the parent process.
        match cmd.status() {
            Ok(s) => JobResult { success: s.success(), stdout: Vec::new(), stderr: Vec::new() },
            Err(e) => {
                eprintln!("xa: failed to execute {:?}: {}", argv[0], e);
                JobResult { success: false, stdout: Vec::new(), stderr: Vec::new() }
            }
        }
    }
}
