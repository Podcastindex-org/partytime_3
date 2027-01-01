//! Every feed file of the synthetic cases and of the corpus goes through the Rust feed-file reader, body
//! preparation, validate/fix-up ladder and parser, and must match what the recording harness captured from the
//! pinned partytime2.js: each validator result, the final body (sha256) and the parsed object (sha256 of its
//! typed JSON) or the exception.
//!   synthetic: tests/parse/expected.jsonl (committed)   corpus: $PT3_CORPUS/_parse/expected.jsonl
//! The streaming parser (reassembled, tests/common/stream.rs) must give the same object or exception.
//! On a mismatch, Rust writes its typed JSON to $PT3_PARSE_DUMP/<id>.json when that variable is set, for
//! comparison with the recorded one.

#[allow(dead_code, unused_imports)]
mod common;

use common::stream::stream_as_tree;
use partytime3::fxp::ladder::{validate_and_parse, Validation};
use partytime3::ingest::{feed_file::read_feed_file_200, prepare_body};
use partytime3::jscompat::json::typed_json;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

fn sha(s: &str) -> String {
    Sha256::digest(s.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// JSON.stringify writes `\udXXX` escapes only for unpaired surrogates (in some rows' titles); serde_json
/// rejects them, and only ids and URLs are needed here, so they become U+FFFD first.
fn lenient_json(text: &str) -> Value {
    let b = text.as_bytes();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < b.len() {
        let lone = b[i] == b'\\'
            && b.get(i + 1) == Some(&b'u')
            && b.get(i + 2) == Some(&b'd')
            && b.get(i + 3).is_some_and(|c| matches!(c, b'8'..=b'9' | b'a'..=b'f'));
        if lone && i + 6 <= b.len() {
            out.push_str("\\ufffd");
            i += 6;
        } else {
            let ch = text[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    serde_json::from_str(&out).unwrap()
}

fn row_urls(case_dir: &Path) -> HashMap<i64, String> {
    let def = lenient_json(&fs::read_to_string(case_dir.join("case.json")).unwrap());
    let mut out = HashMap::new();
    for row in def["rows"].as_array().into_iter().flatten() {
        if let (Some(id), Some(url)) = (row["id"].as_i64(), row["url"].as_str()) {
            out.entry(id).or_insert_with(|| url.to_string());
        }
    }
    out
}

/// Replays one expected line; `None` when it matches, else the problems.
fn replay_line(root: &Path, line: &str, url_of: &dyn Fn(&str, i64) -> String, dump: Option<&Path>) -> Option<String> {
    let want: Value = serde_json::from_str(line).unwrap();
    let case = want["case"].as_str().unwrap();
    let id = want["id"].as_i64().unwrap();
    let bytes = fs::read(root.join(case).join("feeds").join(format!("{id}_200.txt"))).unwrap();
    let body = prepare_body(&read_feed_file_200(&bytes).data, &url_of(case, id));
    let got = validate_and_parse(&body, &partytime3::quirks::parse_options_for_id(id));

    let validations: Vec<Value> = got
        .validations
        .iter()
        .map(|v| match v {
            Validation::Verdict(v) => json!({ "v": typed_json(&v.to_js()) }),
            Validation::Threw(e) => json!({ "throw": { "name": e.name, "message": e.message } }),
        })
        .collect();
    let parse = match &got.parsed {
        None => Value::Null,
        Some(Ok(v)) => {
            let t = typed_json(v);
            if let Some(d) = dump {
                fs::create_dir_all(d).unwrap();
                fs::write(d.join(format!("{id}.json")), format!("{t}\n")).unwrap();
            }
            json!({ "sha": sha(&t) })
        }
        Some(Err(e)) => json!({ "throw": { "name": e.name, "message": e.message } }),
    };
    // The streaming parser on the same body; a document the driver parses again as a tree counts as the tree.
    let streamed = got.parsed.as_ref().map(|_| {
        let units: Vec<u16> = got.content.encode_utf16().collect();
        match stream_as_tree(&units, &partytime3::quirks::parse_options_for_id(id)) {
            Ok(Some(v)) => json!({ "sha": sha(&typed_json(&v)) }),
            Ok(None) => parse.clone(),
            Err(e) => json!({ "throw": { "name": e.name, "message": e.message } }),
        }
    });
    let mut problems = Vec::new();
    if let Some(s) = streamed {
        if s != want["parse"] {
            problems.push(format!("streamed parse: want {}, got {}", want["parse"], s));
        }
    }
    if Value::Array(validations.clone()) != want["validations"] {
        problems.push(format!(
            "validations: want {}, got {}",
            want["validations"],
            Value::Array(validations)
        ));
    }
    if sha(&got.content) != want["contentSha"] {
        problems.push("final body differs (contentSha)".to_string());
    }
    if parse != want["parse"] {
        problems.push(format!("parse: want {}, got {}", want["parse"], parse));
    }
    if problems.is_empty() {
        None
    } else {
        Some(format!("{case} feed {id}: {}", problems.join("; ")))
    }
}

/// Replays every line of `expected` (feeds under `root`) on all cores; returns (feeds, failed, first failures).
fn replay(root: &Path, expected: &Path) -> (usize, usize, Vec<String>) {
    let text = fs::read_to_string(expected).unwrap_or_else(|e| panic!("{}: {e}", expected.display()));
    let lines: Vec<&str> = text.lines().collect();
    let dump = std::env::var("PT3_PARSE_DUMP").ok().map(PathBuf::from);
    let urls: std::sync::Mutex<HashMap<String, HashMap<i64, String>>> = Default::default();
    let url_of = |case: &str, id: i64| -> String {
        let mut m = urls.lock().unwrap();
        m.entry(case.to_string()).or_insert_with(|| row_urls(&root.join(case)))[&id].clone()
    };
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = lines.len().div_ceil(threads).max(1);
    let results: Vec<Vec<String>> = std::thread::scope(|scope| {
        let handles: Vec<_> = lines
            .chunks(chunk)
            .map(|part| {
                let url_of = &url_of;
                let dump = dump.as_deref();
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn_scoped(scope, move || {
                        part.iter()
                            .filter_map(|line| replay_line(root, line, url_of, dump))
                            .collect::<Vec<_>>()
                    })
                    .unwrap()
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let failures: Vec<String> = results.into_iter().flatten().collect();
    eprintln!(
        "{}: {} feeds, {} differ",
        expected.display(),
        lines.len(),
        failures.len()
    );
    let failed = failures.len();
    (lines.len(), failed, failures.into_iter().take(50).collect())
}

fn check(root: PathBuf, expected: PathBuf) {
    let (feeds, failed, failures) = replay(&root, &expected);
    assert!(feeds > 0, "no feeds replayed");
    assert!(
        failed == 0,
        "{failed} feeds differ from the oracle (first {}):\n{}",
        failures.len(),
        failures.join("\n")
    );
}

#[test]
fn synthetic_feeds_parse_like_partytime2() {
    let repo = Path::new(env!("CARGO_MANIFEST_DIR"));
    check(repo.join("tests/cases"), repo.join("tests/parse/expected.jsonl"));
}

#[test]
fn corpus_feeds_parse_like_partytime2() {
    let Ok(corpus) = std::env::var("PT3_CORPUS").map(PathBuf::from) else {
        eprintln!("SKIP: PT3_CORPUS not set (the corpus tables are optional)");
        return;
    };
    let expected = corpus.join("_parse/expected.jsonl");
    if !expected.is_file() {
        eprintln!("SKIP: no {} (PT3_CORPUS points at nothing)", expected.display());
        return;
    }
    check(corpus, expected);
}
