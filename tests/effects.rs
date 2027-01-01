//! Whole runs: every case directory is replayed through the Rust port and its effects must equal
//! `expected.effects.jsonl` byte for byte.

#[allow(dead_code, unused_imports)]
mod common;

use common::cases::{check_root, repo};
use partytime3::emit::effects::{to_jsonl, Outcome};
use partytime3::replay::{load_case, replay_case, FIXTURE_CONF};
use std::fs;

#[test]
fn synthetic_cases_match_partytime2() {
    check_root(&repo().join("tests/cases"), None);
}

/// No synthetic case can hold this (the oracle only reports `timeout` after its 10-minute kill; checked once
/// by hand during planning): an unanswered feed UPDATE keeps partytime2 waiting forever, so the run never
/// flushes, never removes drinks.txt and never exits.
#[test]
fn an_unanswered_statement_other_than_the_select_never_ends_the_run() {
    let mut case = load_case(&repo().join("tests/cases/ingest/basic")).unwrap();
    let rule =
        partytime3::jscompat::json::parse(r#"[{"match":"UPDATE newsfeeds SET type=","reply":{"hang":true}}]"#).unwrap();
    let partytime3::jsvalue::JsValue::Obj(def) = &mut case.def else {
        panic!("case.json is an object")
    };
    def.set("replies".into(), rule);
    let scratch = std::env::temp_dir().join(format!("pt3-effects-hang-{}", std::process::id()));
    let (effects, outcome) = replay_case(&case, &repo().join(FIXTURE_CONF), &scratch).unwrap();
    let _ = fs::remove_dir_all(&scratch);
    assert_eq!(outcome, Outcome::Timeout);
    let want = fs::read_to_string(repo().join("tests/cases/ingest/basic/expected.effects.jsonl")).unwrap();
    let want: Vec<&str> = want
        .lines()
        .filter(|l| !l.contains("drinks.txt") && !l.contains(r#""k":"exit""#))
        .collect();
    let got = to_jsonl(&effects, &outcome);
    assert_eq!(got.lines().take(effects.len()).collect::<Vec<_>>(), want);
}
