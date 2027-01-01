//! Every row of the primitive tables agrees with the Rust ports.
//! Tables: tests/prims/golden (committed), $PT3_CORPUS/_prims (corpus-mined, outside git) and
//! $PT3_PRIMS_EXTRA (further tables in the same format, outside git).

mod common;

use common::dispatch::run;
use common::typed::decode;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

struct Report {
    rows: usize,
    failed: usize,
    failures: Vec<String>, // the first 200, for the message
}

#[derive(serde::Deserialize)]
struct Row<'a> {
    #[serde(borrow, rename = "in")]
    input: &'a serde_json::value::RawValue,
    #[serde(borrow)]
    out: Option<&'a serde_json::value::RawValue>,
    #[serde(borrow)]
    throw: Option<&'a serde_json::value::RawValue>,
}

/// Outputs are parsed only for rows that are checked: some whole-parser rows nest deeper than serde_json's
/// recursion limit.
fn parse_deep(raw: &serde_json::value::RawValue) -> Value {
    let mut de = serde_json::Deserializer::from_str(raw.get());
    de.disable_recursion_limit();
    serde::Deserialize::deserialize(&mut de).expect("typed value")
}

fn check_table(path: &Path, report: &mut Report) {
    let id = path.file_stem().unwrap().to_str().unwrap().to_string();
    let text = fs::read_to_string(path).unwrap();
    for (n, line) in text.lines().enumerate() {
        let row: Row = serde_json::from_str(line).unwrap_or_else(|e| panic!("{}:{}: {e}", path.display(), n + 1));
        let input_json = parse_deep(row.input);
        let input = decode(&input_json);
        report.rows += 1;
        let got = run(&id, &input);
        let ok = match (&got, row.out, row.throw) {
            // The oracle wrote `out` with JSON.stringify(enc(value)); compare Rust's encoding byte for byte
            // (no decoding: some keys hold unpaired surrogates, some values nest thousands deep).
            (Ok(v), Some(out), None) => partytime3::jscompat::json::typed_json(v) == out.get(),
            (Err(e), None, Some(t)) => {
                let t = parse_deep(t);
                t["name"] == e.name && t["message"] == e.message.as_str()
            }
            _ => false,
        };
        if !ok {
            report.failed += 1;
        }
        if !ok && report.failures.len() < 200 {
            let want = row
                .out
                .or(row.throw)
                .map_or(String::new(), |r| r.get().chars().take(300).collect());
            report.failures.push(format!(
                "{id} line {}: in {}\n    want {}\n    got  {:?}",
                n + 1,
                input_json.to_string().chars().take(300).collect::<String>(),
                want,
                got.as_ref().map(partytime3::jscompat::json::typed_json)
            ));
        }
    }
}

/// Runs `check_dir` on a thread with a large stack: parse trees can nest 5,000 elements deep.
fn check_dir(dir: &Path) -> Report {
    let dir = dir.to_path_buf();
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || check_dir_here(&dir))
        .unwrap()
        .join()
        .unwrap()
}

fn check_dir_here(dir: &Path) -> Report {
    let mut report = Report {
        rows: 0,
        failed: 0,
        failures: Vec::new(),
    };
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|x| x == "jsonl"))
        .collect();
    // PT3_PRIM_ONLY=id1,id2 restricts a run to some primitives (used while porting them one at a time).
    if let Ok(only) = std::env::var("PT3_PRIM_ONLY") {
        let ids: Vec<&str> = only.split(',').collect();
        files.retain(|p| ids.contains(&p.file_stem().unwrap().to_str().unwrap()));
    }
    files.sort();
    assert!(
        !files.is_empty() || std::env::var("PT3_PRIM_ONLY").is_ok(),
        "no tables in {}",
        dir.display()
    );
    for f in &files {
        check_table(f, &mut report);
    }
    eprintln!("{}: {} rows, {} failures", dir.display(), report.rows, report.failed);
    report
}

fn assert_clean(report: Report) {
    if report.failed > 0 {
        panic!(
            "{} primitive rows disagree (first {}):\n{}",
            report.failed,
            report.failures.len().min(40),
            report.failures[..report.failures.len().min(40)].join("\n")
        );
    }
}

#[test]
fn golden_primitive_tables() {
    assert_clean(check_dir(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/prims/golden"),
    ));
}

#[test]
fn corpus_primitive_tables() {
    let Ok(corpus) = std::env::var("PT3_CORPUS").map(PathBuf::from) else {
        eprintln!("SKIP: PT3_CORPUS not set (the corpus tables are optional)");
        return;
    };
    let dir = corpus.join("_prims");
    if !dir.is_dir() {
        eprintln!(
            "SKIP: no corpus tables at {} (PT3_CORPUS points at nothing)",
            dir.display()
        );
        return;
    }
    assert_clean(check_dir(&dir));
}

#[test]
fn extra_primitive_tables() {
    let dir = match std::env::var("PT3_PRIMS_EXTRA") {
        Ok(d) => PathBuf::from(d),
        Err(_) => return,
    };
    assert_clean(check_dir(&dir));
}
