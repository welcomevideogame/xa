use std::ffi::OsString;
use std::io::{self, BufRead, Write};

pub enum Answer {
    Yes,
    No,
    All,
    Quit,
}

/// Prompt the user with the expanded command and ask y/N/a/q.
/// Reads from /dev/tty so it works even when stdin is a pipe.
pub fn prompt(argv: &[OsString]) -> Answer {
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

    eprint!("{} [y/N/a/q] ", parts.join(" "));
    let _ = io::stderr().flush();

    let Ok(tty) = std::fs::File::open("/dev/tty") else {
        // No TTY available — skip this item.
        eprintln!();
        return Answer::No;
    };

    let mut line = String::new();
    let mut reader = io::BufReader::new(tty);
    if reader.read_line(&mut line).is_err() {
        return Answer::No;
    }

    match line.trim().to_lowercase().as_str() {
        "y" | "yes" => Answer::Yes,
        "a" | "all" => Answer::All,
        "q" | "quit" => Answer::Quit,
        _ => Answer::No,
    }
}
