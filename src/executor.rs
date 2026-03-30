use std::ffi::OsString;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub struct JobResult {
    pub success: bool,
    pub duration: Duration,
    /// Captured stdout — only populated when `capture` is true.
    pub stdout: Vec<u8>,
    /// Captured stderr — only populated when `capture` is true.
    pub stderr: Vec<u8>,
}

/// Executes `argv[0]` with `argv[1..]` as arguments.
///
/// When `capture` is false, stdout/stderr are inherited from the parent process.
/// When `capture` is true, they are captured and returned for ordered flushing
/// or JSON logging.
pub fn run(argv: &[OsString], capture: bool) -> JobResult {
    assert!(!argv.is_empty(), "run() called with empty argv");

    let start = Instant::now();
    let mut cmd = Command::new(&argv[0]);
    cmd.args(&argv[1..]);

    if capture {
        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());
        match cmd.output() {
            Ok(out) => JobResult {
                success: out.status.success(),
                duration: start.elapsed(),
                stdout: out.stdout,
                stderr: out.stderr,
            },
            Err(e) => {
                eprintln!("xa: failed to execute {}: {}", argv[0].display(), e);
                JobResult {
                    success: false,
                    duration: start.elapsed(),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                }
            }
        }
    } else {
        match cmd.status() {
            Ok(s) => JobResult {
                success: s.success(),
                duration: start.elapsed(),
                stdout: Vec::new(),
                stderr: Vec::new(),
            },
            Err(e) => {
                eprintln!("xa: failed to execute {}: {}", argv[0].display(), e);
                JobResult {
                    success: false,
                    duration: start.elapsed(),
                    stdout: Vec::new(),
                    stderr: Vec::new(),
                }
            }
        }
    }
}

/// Executes a command with up to `retries` retry attempts on failure.
/// Backoff: 1s, 2s, 4s, … (capped at 32s).
pub fn run_with_retry(argv: &[OsString], capture: bool, retries: u32) -> JobResult {
    let mut result = run(argv, capture);
    if result.success || retries == 0 {
        return result;
    }

    for attempt in 0..retries {
        let delay = Duration::from_secs(1u64 << attempt.min(5)); // 1,2,4,8,16,32
        eprintln!(
            "xa: command failed, retrying in {}s (attempt {}/{})…",
            delay.as_secs(),
            attempt + 1,
            retries
        );
        std::thread::sleep(delay);
        result = run(argv, capture);
        if result.success {
            break;
        }
    }

    result
}
