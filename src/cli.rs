use clap::Parser;

#[derive(Parser, Debug)]
#[command(
    name = "xa",
    version,
    about = "A modern, safe replacement for xargs",
    after_help = "COMMAND is executed once per input item by default.\n\
                  Placeholders: {} {.} {/} {/.}\n\
                  If no placeholder is present, the item is appended as a trailing argument.\n\
                  If no COMMAND is given, defaults to: echo {}"
)]
pub struct Cli {
    // -- Input mode --
    /// Null-delimited input (default; this flag is a no-op provided for clarity)
    #[arg(short = '0', long = "null", overrides_with_all = ["line", "delimiter"])]
    pub null: bool,

    /// Newline-delimited input
    #[arg(short = 'l', long = "line", overrides_with_all = ["null", "delimiter"])]
    pub line: bool,

    /// Delimiter character (single byte)
    #[arg(short = 'd', long = "delimiter", value_name = "CHAR", overrides_with_all = ["null", "line"])]
    pub delimiter: Option<char>,

    // -- Execution --
    /// Print commands without executing them
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Command and arguments (use -- to separate from xa flags)
    #[arg(last = true, value_name = "COMMAND")]
    pub command: Vec<String>,
}

impl Cli {
    /// Returns the byte used as the item delimiter.
    pub fn delimiter_byte(&self) -> u8 {
        if self.line {
            return b'\n';
        }
        if let Some(c) = self.delimiter {
            // Only single-byte (ASCII) delimiters are supported for now.
            if c.is_ascii() {
                return c as u8;
            }
            // Non-ASCII char: fall through to null (shouldn't happen with validation, but be safe)
        }
        b'\0'
    }
}
