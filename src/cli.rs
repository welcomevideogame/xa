use clap::Parser;

#[derive(Parser, Debug)]
#[allow(clippy::struct_excessive_bools)] // CLI flag structs legitimately have many bools
#[command(
    name = "xa",
    version,
    about = "A modern, safe replacement for xargs",
    after_help = "COMMAND is executed once per input item by default.\n\
                  Placeholders: {} {.} {/} {/.} {ext} {#} {slot}\n\
                  If no placeholder is present, the item is appended as a trailing argument.\n\
                  If no COMMAND is given, defaults to: echo {}"
)]
pub struct Cli {
    // -- Input mode --
    /// Null-delimited input (default; this flag is a no-op provided for clarity)
    #[arg(short = '0', long = "null", overrides_with_all = ["line", "delimiter", "split_whitespace"])]
    pub null: bool,

    /// Newline-delimited input
    #[arg(short = 'l', long = "line", overrides_with_all = ["null", "delimiter", "split_whitespace"])]
    pub line: bool,

    /// Delimiter character (single byte)
    #[arg(short = 'd', long = "delimiter", value_name = "CHAR", overrides_with_all = ["null", "line", "split_whitespace"])]
    pub delimiter: Option<char>,

    // -- Parallelism --
    /// Number of parallel workers (default: 1, 0 = number of CPUs)
    #[arg(short = 'j', long = "jobs", value_name = "N", default_value = "1")]
    pub jobs: usize,

    /// Buffer output and print in input order (only meaningful with -j > 1)
    #[arg(short = 'k', long = "keep-order")]
    pub keep_order: bool,

    // -- Batching --
    /// Pass N items per command invocation (0 = all items at once)
    #[arg(short = 'n', long = "batch", value_name = "N", default_value = "1")]
    pub batch: usize,

    // -- Input mode (continued) --
    /// Split input on whitespace with shell quoting (legacy xargs mode)
    #[arg(short = 's', long = "split-whitespace", overrides_with_all = ["null", "line", "delimiter"])]
    pub split_whitespace: bool,

    // -- Execution --
    /// Wrap command in sh -c '...'
    #[arg(short = 'S', long = "shell")]
    pub shell: bool,

    /// Print commands without executing them
    #[arg(long = "dry-run")]
    pub dry_run: bool,

    /// Print each command before executing it
    #[arg(long = "verbose", short = 'v')]
    pub verbose: bool,

    /// Prompt before each command: y=yes, n=no, a=all, q=quit (forces -j1)
    #[arg(long = "confirm")]
    pub confirm: bool,

    // -- Resilience --
    /// Retry failed commands up to N times with exponential backoff (forces -j1)
    #[arg(long = "retry", value_name = "N", default_value = "0")]
    pub retry: u32,

    /// Stop processing after the first failure
    #[arg(long = "halt-on-error", visible_alias = "fail-fast")]
    pub halt_on_error: bool,

    /// Limit execution to at most N commands per second
    #[arg(long = "rate", value_name = "N")]
    pub rate: Option<f64>,

    // -- Output --
    /// Prefix each output line with the source item
    #[arg(long = "tag")]
    pub tag: bool,

    /// Show progress bar on stderr
    #[arg(short = 'p', long = "progress")]
    pub progress: bool,

    /// Emit one JSON line per completed command to stderr
    #[arg(long = "json-log")]
    pub json_log: bool,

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
