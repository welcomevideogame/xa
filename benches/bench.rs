use criterion::{Criterion, Throughput, criterion_group, criterion_main};
use std::io::Write;
use std::process::{Command, Stdio};

const XA: &str = env!("CARGO_BIN_EXE_xa");

fn run_xa(args: &[&str], stdin: &[u8]) {
    let mut child = Command::new(XA)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn xa");
    let _ = child.stdin.take().unwrap().write_all(stdin);
    child.wait().expect("xa did not finish");
}

fn null_items(items: &[&str]) -> Vec<u8> {
    items
        .iter()
        .flat_map(|s| s.bytes().chain(std::iter::once(0u8)))
        .collect()
}

/// N items where each is just a small string.
fn make_items(n: usize) -> Vec<u8> {
    let names: Vec<String> = (0..n).map(|i| format!("item{i}")).collect();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    null_items(&refs)
}

fn bench_sequential(c: &mut Criterion) {
    let input = make_items(100);
    let mut g = c.benchmark_group("sequential");
    g.throughput(Throughput::Elements(100));
    g.bench_function("100 items echo", |b| {
        b.iter(|| run_xa(&["--", "echo", "{}"], &input));
    });
    g.finish();
}

fn bench_parallel(c: &mut Criterion) {
    let input = make_items(100);
    let mut g = c.benchmark_group("parallel");
    g.throughput(Throughput::Elements(100));
    g.bench_function("100 items echo -j4", |b| {
        b.iter(|| run_xa(&["-j4", "--", "echo", "{}"], &input));
    });
    g.finish();
}

fn bench_dry_run(c: &mut Criterion) {
    // Measures pure placeholder expansion overhead (no subprocess spawning).
    let input = make_items(1000);
    let mut g = c.benchmark_group("dry_run");
    g.throughput(Throughput::Elements(1000));
    g.bench_function("1000 items dry-run", |b| {
        b.iter(|| run_xa(&["--dry-run", "--", "echo", "{/}", "{.}", "{/.}"], &input));
    });
    g.finish();
}

fn bench_batch(c: &mut Criterion) {
    let input = make_items(100);
    let mut g = c.benchmark_group("batch");
    g.throughput(Throughput::Elements(100));
    g.bench_function("100 items -n10 echo", |b| {
        b.iter(|| run_xa(&["-n10", "--", "echo"], &input));
    });
    g.finish();
}

criterion_group!(
    benches,
    bench_sequential,
    bench_parallel,
    bench_dry_run,
    bench_batch
);
criterion_main!(benches);
