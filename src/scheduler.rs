use std::ffi::OsString;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::executor::run;
use crate::placeholder;
use crate::progress::Progress;

pub struct Job {
    pub index: usize,   // 1-based
    pub item: Vec<u8>,  // raw item bytes, for failure reporting
    pub argv: Vec<OsString>,
}

pub struct JobOutcome {
    pub index: usize,
    pub item: Vec<u8>,
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

/// Run `items` using a pool of `num_workers` threads.
///
/// Returns a list of items (raw bytes) whose commands failed.
pub fn run_parallel(
    items: &[Vec<u8>],
    command: &[String],
    num_workers: usize,
    keep_order: bool,
    interrupted: Arc<AtomicBool>,
    progress: Option<Progress>,
) -> Vec<Vec<u8>> {
    let capture = keep_order;

    // Channel: dispatcher → workers
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));

    // Channel: workers → collector
    let (result_tx, result_rx) = std::sync::mpsc::channel::<JobOutcome>();

    // Spawn workers.
    let mut handles = Vec::with_capacity(num_workers);
    for _ in 0..num_workers {
        let rx = Arc::clone(&rx);
        let result_tx = result_tx.clone();
        let progress = progress.clone();
        handles.push(thread::spawn(move || {
            loop {
                let job = {
                    let guard = rx.lock().unwrap();
                    guard.recv()
                };
                match job {
                    Ok(job) => {
                        let outcome = run(&job.argv, capture);
                        if let Some(ref p) = progress {
                            p.finish_job(outcome.success);
                        }
                        result_tx.send(JobOutcome {
                            index: job.index,
                            item: job.item,
                            success: outcome.success,
                            stdout: outcome.stdout,
                            stderr: outcome.stderr,
                        }).ok();
                    }
                    Err(_) => break, // channel closed
                }
            }
        }));
    }
    drop(result_tx); // drop our copy so the channel closes when all workers finish

    // Dispatch items.
    let total = items.len();
    for (i, item) in items.iter().enumerate() {
        if interrupted.load(Ordering::Relaxed) {
            break;
        }
        let index = i + 1;
        let slot = i % num_workers;
        let argv = placeholder::expand(command, item, index, slot);
        tx.send(Job { index, item: item.clone(), argv }).ok();
    }
    drop(tx); // signal workers that no more jobs are coming

    // Collect results.
    if keep_order {
        collect_ordered(result_rx, total)
    } else {
        collect_unordered(result_rx)
    }
}

/// Collect results in any order, flushing output immediately.
/// Returns list of failed item bytes.
fn collect_unordered(
    result_rx: std::sync::mpsc::Receiver<JobOutcome>,
) -> Vec<Vec<u8>> {
    let mut failures = Vec::new();
    for outcome in result_rx {
        if !outcome.success {
            failures.push(outcome.item);
        }
    }
    failures
}

/// Collect results and flush stdout/stderr in input order.
/// Returns list of failed item bytes.
fn collect_ordered(
    result_rx: std::sync::mpsc::Receiver<JobOutcome>,
    total: usize,
) -> Vec<Vec<u8>> {
    let mut pending: Vec<Option<JobOutcome>> = (0..total).map(|_| None).collect();
    let mut next_to_print = 1usize;
    let mut failures = Vec::new();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();

    for outcome in result_rx {
        if !outcome.success {
            failures.push(outcome.item.clone());
        }
        let idx = outcome.index;
        pending[idx - 1] = Some(outcome);

        while next_to_print <= total {
            match pending[next_to_print - 1].take() {
                Some(o) => {
                    if !o.stdout.is_empty() {
                        stdout.lock().write_all(&o.stdout).ok();
                    }
                    if !o.stderr.is_empty() {
                        stderr.lock().write_all(&o.stderr).ok();
                    }
                    next_to_print += 1;
                }
                None => break,
            }
        }
    }

    failures
}
