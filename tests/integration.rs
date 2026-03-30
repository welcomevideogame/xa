use std::process::{Command, Output, Stdio};

/// Run xa with the given args and stdin bytes. Returns the Output.
fn xa(args: &[&str], stdin: &[u8]) -> Output {
    let bin = env!("CARGO_BIN_EXE_xa");
    let mut child = Command::new(bin)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to spawn xa");

    use std::io::Write;
    // Ignore broken-pipe: the process may exit before reading all stdin (e.g. validation errors).
    let _ = child.stdin.take().unwrap().write_all(stdin);
    child.wait_with_output().unwrap()
}

fn null_items(items: &[&str]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|s| s.bytes().chain(std::iter::once(0u8)))
        .collect()
}

fn line_items(items: &[&str]) -> Vec<u8> {
    items.join("\n").into_bytes()
}

// ---------------------------------------------------------------------------
// v0.1.0 — input modes, placeholders, dry-run
// ---------------------------------------------------------------------------

#[test]
fn null_delimited_default() {
    let out = xa(&["--", "echo", "{}"], &null_items(&["foo", "bar", "baz"]));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "foo\nbar\nbaz\n");
}

#[test]
fn line_delimited() {
    let out = xa(&["-l", "--", "echo", "{}"], &line_items(&["a", "b", "c"]));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a\nb\nc\n");
}

#[test]
fn custom_delimiter() {
    let out = xa(&["-d:", "--", "echo", "{}"], b"x:y:z");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "x\ny\nz\n");
}

#[test]
fn empty_input_exits_zero() {
    let out = xa(&["--", "echo", "{}"], b"");
    assert!(out.status.success());
    assert_eq!(out.stdout, b"");
}

#[test]
fn no_command_defaults_to_echo() {
    let out = xa(&[], &null_items(&["hello", "world"]));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello\nworld\n");
}

#[test]
fn no_placeholder_appends_item() {
    let out = xa(&["--", "echo", "prefix"], &null_items(&["suffix"]));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "prefix suffix\n");
}

#[test]
fn placeholder_slash() {
    let out = xa(
        &["--", "echo", "{/}"],
        &null_items(&["/home/user/photo.png"]),
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "photo.png\n");
}

#[test]
fn placeholder_dot() {
    let out = xa(
        &["--", "echo", "{.}"],
        &null_items(&["/home/user/photo.png"]),
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "/home/user/photo\n");
}

#[test]
fn placeholder_slashdot() {
    let out = xa(
        &["--", "echo", "{/.}"],
        &null_items(&["/home/user/photo.png"]),
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "photo\n");
}

#[test]
fn dry_run_prints_no_execute() {
    let out = xa(
        &["--dry-run", "--", "rm", "{}"],
        &null_items(&["a.txt", "b.txt"]),
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "rm a.txt\nrm b.txt\n");
    // Nothing was deleted — stdout has the commands, stderr is empty.
    assert_eq!(out.stderr, b"");
}

#[test]
fn failed_command_exits_one() {
    let out = xa(&["--", "false"], &null_items(&["x"]));
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn xa_error_exits_two() {
    let out = xa(
        &["--retry", "1", "-j2", "--", "echo", "{}"],
        &null_items(&["x"]),
    );
    assert_eq!(out.status.code(), Some(2));
}

// ---------------------------------------------------------------------------
// v0.2.0 — parallelism, keep-order, {#}, {slot}
// ---------------------------------------------------------------------------

#[test]
fn parallel_produces_all_output() {
    let out = xa(
        &["-j4", "--", "echo", "{}"],
        &null_items(&["a", "b", "c", "d", "e"]),
    );
    assert!(out.status.success());
    let mut lines: Vec<&str> = std::str::from_utf8(&out.stdout).unwrap().lines().collect();
    lines.sort_unstable();
    assert_eq!(lines, ["a", "b", "c", "d", "e"]);
}

#[test]
fn keep_order_preserves_input_order() {
    let out = xa(
        &["-j4", "-k", "--", "echo", "{}"],
        &null_items(&["1", "2", "3", "4", "5"]),
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n2\n3\n4\n5\n");
}

#[test]
fn index_placeholder() {
    let out = xa(&["--", "echo", "{#}"], &null_items(&["a", "b", "c"]));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1\n2\n3\n");
}

// ---------------------------------------------------------------------------
// v0.3.0 — verbose, tag, failure summary
// ---------------------------------------------------------------------------

#[test]
fn verbose_prints_to_stderr() {
    let out = xa(&["--verbose", "--", "echo", "{}"], &null_items(&["x"]));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("+ echo x"),
        "expected '+ echo x' in stderr, got: {stderr}"
    );
}

#[test]
fn tag_prefixes_output_lines() {
    let out = xa(
        &["--tag", "--", "echo", "hello"],
        &null_items(&["foo", "bar"]),
    );
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        stdout.contains("foo\thello"),
        "missing foo prefix: {stdout}"
    );
    assert!(
        stdout.contains("bar\thello"),
        "missing bar prefix: {stdout}"
    );
}

#[test]
fn failure_summary_on_stderr() {
    let out = xa(
        &[
            "--",
            "bash",
            "-c",
            r#"[[ "$1" != "bad" ]] || exit 1"#,
            "--",
            "{}",
        ],
        &null_items(&["good", "bad", "good2"]),
    );
    assert_eq!(out.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("1 command(s) failed"),
        "expected failure summary: {stderr}"
    );
    assert!(
        stderr.contains("bad"),
        "expected 'bad' in summary: {stderr}"
    );
}

// ---------------------------------------------------------------------------
// v0.4.0 — halt-on-error, rate, json-log, retry validation
// ---------------------------------------------------------------------------

#[test]
fn halt_on_error_stops_early() {
    // 5 items, second one fails — only 2 should have run (good, bad).
    // We verify by checking that "good2", "good3", "good4" do NOT appear in stdout.
    let out = xa(
        &[
            "--halt-on-error",
            "--",
            "bash",
            "-c",
            r#"[[ "$1" == "bad" ]] && exit 1; echo "$1""#,
            "--",
            "{}",
        ],
        &null_items(&["good", "bad", "good2", "good3", "good4"]),
    );
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(stdout.contains("good\n"), "first item should have run");
    assert!(
        !stdout.contains("good2"),
        "good2 should not have run after halt"
    );
}

#[test]
fn json_log_emits_to_stderr() {
    let out = xa(&["--json-log", "--", "echo", "{}"], &null_items(&["item1"]));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("\"item\":\"item1\""),
        "missing item field: {stderr}"
    );
    assert!(
        stderr.contains("\"exit_code\":0"),
        "missing exit_code: {stderr}"
    );
    assert!(
        stderr.contains("\"duration_ms\":"),
        "missing duration_ms: {stderr}"
    );
}

#[test]
fn json_log_failure_exit_code() {
    let out = xa(&["--json-log", "--", "false"], &null_items(&["x"]));
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("\"exit_code\":1"),
        "expected exit_code 1: {stderr}"
    );
    assert_eq!(out.status.code(), Some(1));
}

#[test]
fn rate_flag_accepted() {
    // Just verify xa accepts --rate and runs correctly (timing is too flaky for CI).
    let out = xa(
        &["--rate", "100", "--", "echo", "{}"],
        &null_items(&["a", "b"]),
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a\nb\n");
}

#[test]
fn retry_requires_sequential() {
    let out = xa(
        &["--retry", "2", "-j2", "--", "echo", "{}"],
        &null_items(&["a"]),
    );
    assert_eq!(out.status.code(), Some(2));
}

#[test]
fn retry_succeeds_eventually() {
    // Write a script that fails the first two times, then succeeds.
    let tmp = std::env::temp_dir().join("xa_retry_test_counter");
    let _ = std::fs::remove_file(&tmp);

    let script = format!(
        r#"count=$(cat "{0}" 2>/dev/null || echo 0); echo $((count+1)) > "{0}"; [ "$count" -ge 2 ]"#,
        tmp.display()
    );

    let out = xa(
        &["--retry", "3", "--", "bash", "-c", &script],
        &null_items(&["ignored"]),
    );
    assert!(out.status.success(), "expected success after retries");
    let _ = std::fs::remove_file(&tmp);
}

// ---------------------------------------------------------------------------
// v0.5.0 — batch, shell, split-whitespace, {ext}
// ---------------------------------------------------------------------------

#[test]
fn ext_placeholder() {
    let out = xa(
        &["--", "echo", "{ext}"],
        &null_items(&["/home/user/photo.png"]),
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout), "png\n");
}

#[test]
fn ext_placeholder_no_ext() {
    let out = xa(&["--", "echo", "{ext}"], &null_items(&["Makefile"]));
    // No extension → empty string → echo prints an empty line
    assert_eq!(String::from_utf8_lossy(&out.stdout), "\n");
}

#[test]
fn batch_no_placeholder_appends_all() {
    // -n3 with no placeholder: all three items appended to one command
    let out = xa(&["-n3", "--", "echo"], &null_items(&["a", "b", "c"]));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a b c\n");
}

#[test]
fn batch_with_placeholder_repeats_args() {
    // -n2: items are paired up and expanded as repeated args
    let out = xa(
        &["-n2", "--", "echo", "{}"],
        &null_items(&["a", "b", "c", "d"]),
    );
    assert!(out.status.success());
    // Two invocations: "echo a b" and "echo c d"
    assert_eq!(String::from_utf8_lossy(&out.stdout), "a b\nc d\n");
}

#[test]
fn batch_zero_means_all() {
    // -n0: all items in one invocation
    let out = xa(&["-n0", "--", "echo"], &null_items(&["x", "y", "z"]));
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "x y z\n");
}

#[test]
fn batch_index_placeholder() {
    // With -n2, {#} should give the batch number (1, 2)
    let out = xa(
        &["-n2", "--", "echo", "{#}"],
        &null_items(&["a", "b", "c", "d"]),
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "1 1\n2 2\n");
}

#[test]
fn shell_flag_enables_metacharacters() {
    let out = xa(
        &["--shell", "--", "echo {} | tr a-z A-Z"],
        &null_items(&["hello"]),
    );
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "HELLO\n");
}

#[test]
fn split_whitespace_basic() {
    let out = xa(&["-s", "--", "echo", "{}"], b"foo bar baz");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "foo\nbar\nbaz\n");
}

#[test]
fn split_whitespace_single_quotes() {
    let out = xa(&["-s", "--", "echo", "{}"], b"'hello world' bye");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello world\nbye\n");
}

#[test]
fn split_whitespace_double_quotes() {
    let out = xa(&["-s", "--", "echo", "{}"], b"\"hello world\" bye");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout), "hello world\nbye\n");
}
