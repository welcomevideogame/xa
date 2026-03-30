use std::fmt::Write as _;
use std::time::Duration;

/// Emit one JSON log line to stderr for a completed command.
///
/// Format:
/// `{"item":"...","exit_code":0,"duration_ms":142,"stdout":"...","stderr":"..."}`
///
/// `stdout`/`stderr` are only populated when capture is active (i.e. `--keep-order` or `--json-log`).
pub fn emit(item: &[u8], success: bool, duration: Duration, stdout: &[u8], stderr: &[u8]) {
    let item_s = escape_json(String::from_utf8_lossy(item).as_ref());
    let exit_code = i32::from(!success);
    let duration_ms = duration.as_millis();
    let stdout_s = escape_json(&String::from_utf8_lossy(stdout));
    let stderr_s = escape_json(&String::from_utf8_lossy(stderr));
    eprintln!(
        "{{\"item\":\"{item_s}\",\"exit_code\":{exit_code},\"duration_ms\":{duration_ms},\"stdout\":\"{stdout_s}\",\"stderr\":\"{stderr_s}\"}}"
    );
}

fn escape_json(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"'  => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn escape_basic() {
        assert_eq!(escape_json("hello"), "hello");
        assert_eq!(escape_json("say \"hi\""), "say \\\"hi\\\"");
        assert_eq!(escape_json("line1\nline2"), "line1\\nline2");
        assert_eq!(escape_json("tab\there"), "tab\\there");
    }
}
