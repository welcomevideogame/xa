mod cli;
mod confirm;
mod executor;
mod input;
mod jsonlog;
mod placeholder;
mod progress;
mod rate;
mod scheduler;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::Parser;
use cli::Cli;
use executor::run_with_retry;

fn main() {
    let cli = Cli::parse();
    validate_flags(&cli);

    let num_workers = if cli.jobs == 0 {
        std::thread::available_parallelism()
            .map(std::num::NonZero::get)
            .unwrap_or(1)
    } else {
        cli.jobs
    };

    let items = read_items(&cli);
    if items.is_empty() {
        std::process::exit(0);
    }

    let command = build_command(&cli);
    let effective_batch = if cli.batch == 0 {
        items.len()
    } else {
        cli.batch
    };

    if cli.dry_run {
        dry_run(&items, &command, effective_batch, num_workers);
    }

    let interrupted = Arc::new(AtomicBool::new(false));
    {
        let flag = Arc::clone(&interrupted);
        ctrlc::set_handler(move || flag.store(true, Ordering::Relaxed))
            .expect("xa: failed to install SIGINT handler");
    }

    let prog = cli
        .progress
        .then(|| progress::Progress::new(items.len(), num_workers));

    let failures: Vec<Vec<u8>> = if num_workers <= 1 {
        run_sequential(
            &items,
            &command,
            &cli,
            effective_batch,
            &interrupted,
            prog.as_ref(),
        )
    } else {
        scheduler::run_parallel(&scheduler::ParallelOpts {
            items: &items,
            command: &command,
            num_workers,
            batch_size: effective_batch,
            keep_order: cli.keep_order,
            halt_on_error: cli.halt_on_error,
            rate: cli.rate,
            json_log: cli.json_log,
            interrupted: Arc::clone(&interrupted),
            progress: prog.clone(),
        })
    };

    if let Some(p) = prog {
        p.finish();
    }

    if interrupted.load(Ordering::Relaxed) {
        print_failure_summary(&failures);
        std::process::exit(130);
    }

    print_failure_summary(&failures);
    std::process::exit(i32::from(!failures.is_empty()));
}

fn validate_flags(cli: &Cli) {
    if let Some(c) = cli.delimiter
        && !c.is_ascii()
    {
        eprintln!("xa: delimiter must be a single ASCII byte, got '{c}'");
        std::process::exit(2);
    }
    if cli.confirm && cli.jobs != 1 {
        eprintln!("xa: --confirm requires -j1 (sequential mode)");
        std::process::exit(2);
    }
    if cli.retry > 0 && cli.jobs != 1 {
        eprintln!("xa: --retry requires -j1 (sequential mode)");
        std::process::exit(2);
    }
    if cli.tag && cli.keep_order {
        eprintln!("xa: --tag and --keep-order cannot be used together");
        std::process::exit(2);
    }
    if let Some(r) = cli.rate
        && r <= 0.0
    {
        eprintln!("xa: --rate must be a positive number");
        std::process::exit(2);
    }
}

fn read_items(cli: &Cli) -> Vec<Vec<u8>> {
    let result = if cli.split_whitespace {
        input::read_items_whitespace()
    } else {
        input::read_items(cli.delimiter_byte())
    };
    match result {
        Ok(v) => v,
        Err(e) => {
            eprintln!("xa: failed to read stdin: {e}");
            std::process::exit(2);
        }
    }
}

fn build_command(cli: &Cli) -> Vec<String> {
    if cli.command.is_empty() {
        vec!["echo".to_string(), "{}".to_string()]
    } else if cli.shell {
        vec!["sh".to_string(), "-c".to_string(), cli.command.join(" ")]
    } else {
        cli.command.clone()
    }
}

fn dry_run(items: &[Vec<u8>], command: &[String], effective_batch: usize, num_workers: usize) {
    for (batch_idx, chunk) in items.chunks(effective_batch).enumerate() {
        let batch_index = batch_idx + 1;
        let slot = if num_workers > 0 {
            batch_idx % num_workers
        } else {
            0
        };
        let argv = placeholder::expand_batch(command, chunk, batch_index, slot);
        let parts: Vec<String> = argv.iter().map(shell_quote).collect();
        println!("{}", parts.join(" "));
    }
    std::process::exit(0);
}

fn run_sequential(
    items: &[Vec<u8>],
    command: &[String],
    cli: &Cli,
    effective_batch: usize,
    interrupted: &Arc<AtomicBool>,
    prog: Option<&progress::Progress>,
) -> Vec<Vec<u8>> {
    let mut failures = Vec::new();
    let mut confirm_all = false;
    let mut rate_limiter = cli.rate.map(rate::RateLimiter::new);
    let capture = cli.tag || cli.json_log;

    for (batch_idx, chunk) in items.chunks(effective_batch).enumerate() {
        if interrupted.load(Ordering::Relaxed) {
            break;
        }
        if cli.halt_on_error && !failures.is_empty() {
            break;
        }

        let batch_index = batch_idx + 1;
        let argv = placeholder::expand_batch(command, chunk, batch_index, 0);
        let label = batch_label(chunk);

        if cli.verbose {
            let parts: Vec<String> = argv.iter().map(shell_quote).collect();
            eprintln!("+ {}", parts.join(" "));
        }

        if cli.confirm && !confirm_all {
            match confirm::prompt(&argv) {
                confirm::Answer::Yes => {}
                confirm::Answer::No => continue,
                confirm::Answer::All => {
                    confirm_all = true;
                }
                confirm::Answer::Quit => {
                    interrupted.store(true, Ordering::Relaxed);
                    break;
                }
            }
        }

        if let Some(ref mut rl) = rate_limiter {
            rl.wait();
        }

        let result = run_with_retry(&argv, capture, cli.retry);

        if cli.json_log {
            jsonlog::emit(
                &label,
                result.success,
                result.duration,
                &result.stdout,
                &result.stderr,
            );
        }

        if cli.tag && !result.stdout.is_empty() {
            let prefix = format!("{}\t", String::from_utf8_lossy(&label));
            for line in result.stdout.split(|&b| b == b'\n') {
                if line.is_empty() {
                    continue;
                }
                println!("{prefix}{}", String::from_utf8_lossy(line));
            }
        }

        if let Some(p) = prog {
            p.finish_job(result.success);
        }

        if !result.success {
            failures.push(label);
        }
    }

    failures
}

fn print_failure_summary(failures: &[Vec<u8>]) {
    if failures.is_empty() {
        return;
    }
    eprintln!("\nxa: {} command(s) failed:", failures.len());
    for label in failures {
        eprintln!("  {}", String::from_utf8_lossy(label));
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

fn shell_quote(a: &std::ffi::OsString) -> String {
    let s = a.to_string_lossy();
    if s.contains(' ') {
        format!("'{s}'")
    } else {
        s.into_owned()
    }
}
