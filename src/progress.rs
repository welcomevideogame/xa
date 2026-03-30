use std::io::IsTerminal;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use indicatif::{ProgressBar, ProgressDrawTarget, ProgressStyle};

/// A cheaply-cloneable progress tracker.
/// When stderr is not a TTY, all operations are no-ops.
#[derive(Clone)]
pub struct Progress {
    bar: ProgressBar,
    failures: Arc<AtomicUsize>,
    num_workers: usize,
}

impl Progress {
    pub fn new(total: usize, num_workers: usize) -> Self {
        let target = if std::io::stderr().is_terminal() {
            ProgressDrawTarget::stderr()
        } else {
            ProgressDrawTarget::hidden()
        };

        let bar = ProgressBar::with_draw_target(Some(total as u64), target);
        bar.set_style(
            ProgressStyle::with_template("{bar:40.green/white.dim}  {pos}/{len}  {msg}  ETA {eta}")
                .unwrap()
                .progress_chars("█░"),
        );

        let failures = Arc::new(AtomicUsize::new(0));
        let p = Self {
            bar,
            failures,
            num_workers,
        };
        p.refresh_message();
        p
    }

    /// Call after each completed job.
    pub fn finish_job(&self, success: bool) {
        if !success {
            self.failures.fetch_add(1, Ordering::Relaxed);
        }
        self.bar.inc(1);
        self.refresh_message();
    }

    /// Call when all work is done — clears the bar from the terminal.
    pub fn finish(&self) {
        self.bar.finish_and_clear();
    }

    fn refresh_message(&self) {
        let f = self.failures.load(Ordering::Relaxed);
        let workers_str = if self.num_workers == 1 {
            "1 worker".to_string()
        } else {
            format!("{} workers", self.num_workers)
        };
        let msg = if f == 0 {
            format!("({workers_str})")
        } else {
            format!("({workers_str})  \x1b[31m{f} failed\x1b[0m")
        };
        self.bar.set_message(msg);
    }
}
