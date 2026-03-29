mod cli;
mod executor;
mod input;
mod placeholder;

use clap::Parser;
use cli::Cli;
use executor::{run, RunResult};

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

    let mut any_failure = false;

    for item in &items {
        let argv = placeholder::expand(&command, item);

        if cli.dry_run {
            // Print the expanded command, space-separated, quoting args with spaces.
            let parts: Vec<String> = argv
                .iter()
                .map(|a| {
                    let s = a.to_string_lossy();
                    if s.contains(' ') {
                        format!("'{s}'")
                    } else {
                        s.into_owned()
                    }
                })
                .collect();
            println!("{}", parts.join(" "));
        } else {
            match run(&argv) {
                RunResult::Success => {}
                RunResult::Failure => {
                    any_failure = true;
                }
            }
        }
    }

    std::process::exit(if any_failure { 1 } else { 0 });
}
