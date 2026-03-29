mod cli;
mod confirm;
mod executor;
mod input;
mod placeholder;
mod progress;
mod scheduler;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use clap::Parser;
use cli::Cli;
use executor::run;

fn main() {
    let cli = Cli::parse();

    // Validate delimiter if provided.
    if let Some(c) = cli.delimiter {
        if !c.is_ascii() {
            eprintln!("xa: delimiter must be a single ASCII byte, got '{c}'");
            std::process::exit(2);
        }
    }

    // --confirm forces sequential execution.
    if cli.confirm && cli.jobs != 1 {
        eprintln!("xa: --confirm requires -j1 (sequential mode)");
        std::process::exit(2);
    }

    // --tag and --keep-order are incompatible.
    if cli.tag && cli.keep_order {
        eprintln!("xa: --tag and --keep-order cannot be used together");
        std::process::exit(2);
    }

    let delim = cli.delimiter_byte();

    // Resolve worker count: 0 = number of available CPUs.
    let num_workers = if cli.jobs == 0 {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    } else {
        cli.jobs
    };

    let items = match input::read_items(delim) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("xa: failed to read stdin: {e}");
            std::process::exit(2);
        }
    };

    // Empty input → exit 0, run nothing.
    if items.is_empty() {
        std::process::exit(0);
    }

    // If no command given, default to `echo {}`.
    let command: Vec<String> = if cli.command.is_empty() {
        vec!["echo".to_string(), "{}".to_string()]
    } else {
        cli.command.clone()
    };

    // --dry-run: expand and print all commands, then exit.
    if cli.dry_run {
        for (i, item) in items.iter().enumerate() {
            let index = i + 1;
            let slot = if num_workers > 0 { i % num_workers } else { 0 };
            let argv = placeholder::expand(&command, item, index, slot);
            let parts: Vec<String> = argv
                .iter()
                .map(|a| {
                    let s = a.to_string_lossy();
                    if s.contains(' ') { format!("'{s}'") } else { s.into_owned() }
                })
                .collect();
            println!("{}", parts.join(" "));
        }
        std::process::exit(0);
    }

    // Set up SIGINT handler.
    let interrupted = Arc::new(AtomicBool::new(false));
    {
        let flag = Arc::clone(&interrupted);
        ctrlc::set_handler(move || {
            flag.store(true, Ordering::Relaxed);
        })
        .expect("xa: failed to install SIGINT handler");
    }

    let prog = cli.progress.then(|| progress::Progress::new(items.len(), num_workers));

    let failures: Vec<Vec<u8>> = if num_workers <= 1 {
        run_sequential(&items, &command, &cli, &interrupted, prog.clone())
    } else {
        scheduler::run_parallel(&items, &command, num_workers, cli.keep_order, Arc::clone(&interrupted), prog.clone())
    };

    if let Some(p) = prog {
        p.finish();
    }

    if interrupted.load(Ordering::Relaxed) {
        print_failure_summary(&failures);
        std::process::exit(130);
    }

    print_failure_summary(&failures);
    std::process::exit(if failures.is_empty() { 0 } else { 1 });
}

/// Run items sequentially, handling --verbose and --confirm.
/// Returns list of failed item bytes.
fn run_sequential(
    items: &[Vec<u8>],
    command: &[String],
    cli: &Cli,
    interrupted: &Arc<AtomicBool>,
    prog: Option<progress::Progress>,
) -> Vec<Vec<u8>> {
    let mut failures = Vec::new();
    let mut confirm_all = false; // set when user answered 'a'

    for (i, item) in items.iter().enumerate() {
        if interrupted.load(Ordering::Relaxed) {
            break;
        }

        let index = i + 1;
        let argv = placeholder::expand(command, item, index, 0);

        if cli.verbose {
            let parts: Vec<String> = argv
                .iter()
                .map(|a| {
                    let s = a.to_string_lossy();
                    if s.contains(' ') { format!("'{s}'") } else { s.into_owned() }
                })
                .collect();
            eprintln!("+ {}", parts.join(" "));
        }

        if cli.confirm && !confirm_all {
            match confirm::prompt(&argv) {
                confirm::Answer::Yes => {}
                confirm::Answer::No => continue,
                confirm::Answer::All => { confirm_all = true; }
                confirm::Answer::Quit => {
                    interrupted.store(true, std::sync::atomic::Ordering::Relaxed);
                    break;
                }
            }
        }

        let capture = cli.tag;
        let result = run(&argv, capture);

        if cli.tag && !result.stdout.is_empty() {
            let prefix = format!("{}\t", String::from_utf8_lossy(item));
            for line in result.stdout.split(|&b| b == b'\n') {
                if line.is_empty() { continue; }
                println!("{prefix}{}", String::from_utf8_lossy(line));
            }
        }

        if let Some(ref p) = prog {
            p.finish_job(result.success);
        }

        if !result.success {
            failures.push(item.to_vec());
        }
    }

    failures
}

fn print_failure_summary(failures: &[Vec<u8>]) {
    if failures.is_empty() {
        return;
    }
    eprintln!("\nxa: {} command(s) failed:", failures.len());
    for item in failures {
        eprintln!("  {}", String::from_utf8_lossy(item));
    }
}
