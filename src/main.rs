mod cli;
mod executor;
mod input;
mod placeholder;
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

    let all_ok = if num_workers <= 1 {
        // Sequential path — no threads, output inherited directly.
        let mut all_ok = true;
        for (i, item) in items.iter().enumerate() {
            if interrupted.load(Ordering::Relaxed) {
                break;
            }
            let index = i + 1;
            let argv = placeholder::expand(&command, item, index, 0);
            let result = run(&argv, false);
            if !result.success {
                all_ok = false;
            }
        }
        all_ok
    } else {
        scheduler::run_parallel(&items, &command, num_workers, cli.keep_order, Arc::clone(&interrupted))
    };

    if interrupted.load(Ordering::Relaxed) {
        std::process::exit(130);
    }

    std::process::exit(if all_ok { 0 } else { 1 });
}
