use std::ffi::OsString;
use std::io::Write;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use crate::executor::run;
use crate::placeholder;
use crate::progress::Progress;

pub struct Job {
    pub index: usize,   // 1-based batch index
    pub label: Vec<u8>, // display label (items joined with space)
    pub argv: Vec<OsString>,
}

pub struct JobOutcome {
    pub index: usize,
    pub label: Vec<u8>,
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub duration: std::time::Duration,
}

pub struct ParallelOpts<'a> {
    pub items: &'a [Vec<u8>],
    pub command: &'a [String],
    pub num_workers: usize,
    pub batch_size: usize,
    pub keep_order: bool,
    pub halt_on_error: bool,
    pub rate: Option<f64>,
    pub json_log: bool,
    pub interrupted: Arc<AtomicBool>,
    pub progress: Option<Progress>,
}

/// Run `items` using a pool of `num_workers` threads.
/// Returns a list of labels (raw bytes) whose commands failed.
pub fn run_parallel(opts: &ParallelOpts) -> Vec<Vec<u8>> {
    let capture = opts.keep_order || opts.json_log;
    let halt_flag = Arc::new(AtomicBool::new(false));

    let total = opts.items.len();
    let effective_batch = if opts.batch_size == 0 {
        total
    } else {
        opts.batch_size
    };
    let total_batches = total.div_ceil(effective_batch);

    // Channel: dispatcher → workers
    let (tx, rx) = std::sync::mpsc::channel::<Job>();
    let rx = Arc::new(Mutex::new(rx));

    // Channel: workers → collector
    let (result_tx, result_rx) = std::sync::mpsc::channel::<JobOutcome>();

    // Spawn workers.
    let mut handles = Vec::with_capacity(opts.num_workers);
    for _ in 0..opts.num_workers {
        let rx = Arc::clone(&rx);
        let result_tx = result_tx.clone();
        let progress = opts.progress.clone();
        let halt_flag = Arc::clone(&halt_flag);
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
                        if !outcome.success {
                            halt_flag.store(true, Ordering::Relaxed);
                        }
                        result_tx
                            .send(JobOutcome {
                                index: job.index,
                                label: job.label,
                                success: outcome.success,
                                stdout: outcome.stdout,
                                stderr: outcome.stderr,
                                duration: outcome.duration,
                            })
                            .ok();
                    }
                    Err(_) => break, // channel closed
                }
            }
        }));
    }
    drop(result_tx);

    // Dispatch batches — respecting rate limit and halt flag.
    let mut rate_limiter = opts.rate.map(crate::rate::RateLimiter::new);

    for (batch_idx, chunk) in opts.items.chunks(effective_batch).enumerate() {
        if opts.interrupted.load(Ordering::Relaxed) {
            break;
        }
        if opts.halt_on_error && halt_flag.load(Ordering::Relaxed) {
            break;
        }
        if let Some(ref mut rl) = rate_limiter {
            rl.wait();
        }
        let batch_index = batch_idx + 1;
        let slot = batch_idx % opts.num_workers;
        let argv = placeholder::expand_batch(opts.command, chunk, batch_index, slot);
        let label = batch_label(chunk);
        tx.send(Job {
            index: batch_index,
            label,
            argv,
        })
        .ok();
    }
    drop(tx);

    // Wait for all worker threads to finish.
    for handle in handles {
        handle.join().ok();
    }

    // Collect results.
    if opts.keep_order {
        collect_ordered(result_rx, total_batches, opts.json_log)
    } else {
        collect_unordered(result_rx, opts.json_log)
    }
}

fn batch_label(items: &[Vec<u8>]) -> Vec<u8> {
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if i > 0 {
            out.push(b' ');
        }
        out.extend_from_slice(item);
    }
    out
}

fn collect_unordered(
    result_rx: std::sync::mpsc::Receiver<JobOutcome>,
    json_log: bool,
) -> Vec<Vec<u8>> {
    let mut failures = Vec::new();
    for outcome in result_rx {
        if json_log {
            crate::jsonlog::emit(
                &outcome.label,
                outcome.success,
                outcome.duration,
                &outcome.stdout,
                &outcome.stderr,
            );
        }
        if !outcome.success {
            failures.push(outcome.label);
        }
    }
    failures
}

fn collect_ordered(
    result_rx: std::sync::mpsc::Receiver<JobOutcome>,
    total_batches: usize,
    json_log: bool,
) -> Vec<Vec<u8>> {
    let mut pending: Vec<Option<JobOutcome>> = (0..total_batches).map(|_| None).collect();
    let mut next_to_print = 1usize;
    let mut failures = Vec::new();
    let stdout = std::io::stdout();
    let stderr = std::io::stderr();

    for outcome in result_rx {
        if !outcome.success {
            failures.push(outcome.label.clone());
        }
        let idx = outcome.index;
        pending[idx - 1] = Some(outcome);

        while next_to_print <= total_batches {
            match pending[next_to_print - 1].take() {
                Some(o) => {
                    if json_log {
                        crate::jsonlog::emit(&o.label, o.success, o.duration, &o.stdout, &o.stderr);
                    }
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
