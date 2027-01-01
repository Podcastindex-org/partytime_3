//! Production-mode behaviour that replays cannot show, because replays freeze the clock and write no logs:
//! partytime2 reads the wall clock where it calls `Date.now()` (the item INSERT's `lastupdate`, the item value
//! row's `createdon` inside the INSERT callback), and appends its loggit lines to the configured files.

use partytime3::emit::effects::to_jsonl;
use partytime3::emit::sink::ScriptedSink;
use partytime3::replay::{build_sandbox, load_case, FIXTURE_CONF};
use partytime3::run::{run, Clock, Env};
use std::path::{Path, PathBuf};

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Runs a synthetic case the way production does (scripted replies, the given clock and logging); returns the
/// effects and the sandbox (removed by the caller).
fn production_run(case: &str, clock: Clock, logs: bool) -> (String, PathBuf) {
    let name = case;
    let case = load_case(&repo().join("tests/cases").join(name)).unwrap();
    let scratch = std::env::temp_dir().join(format!(
        "pt3-prod-{}-{}-{}",
        std::process::id(),
        logs,
        name.replace('/', "-")
    ));
    std::fs::create_dir_all(&scratch).unwrap();
    let sb = build_sandbox(&case, &repo().join(FIXTURE_CONF), &scratch).unwrap();
    let mut sink = ScriptedSink::new(&case.def, "nfitems");
    let now_ms = partytime3::jscompat::convert::to_number(partytime3::jscompat::ops::prop(&case.def, "nowMs").unwrap());
    let env = Env {
        root: sb.clone(),
        now_ms,
        argv: Vec::new(),
        logs,
        clock,
    };
    let (effects, outcome) = run(&env, &mut sink);
    (to_jsonl(&effects, &outcome), scratch)
}

fn number_after(text: &str, marker: &str) -> f64 {
    let at = text
        .find(marker)
        .unwrap_or_else(|| panic!("no {marker} in the effects"))
        + marker.len();
    text[at..]
        .chars()
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap()
}

#[test]
fn the_wall_clock_is_read_where_partytime2_reads_it() {
    // Every read of a stepping clock is one second later than the one before.
    let start = 1758801600000.0;
    let (effects, scratch) = production_run(
        "rss-item/item-vts-single",
        Clock::Stepping {
            start_ms: start,
            step_ms: 1000.0,
        },
        false,
    );
    std::fs::remove_dir_all(scratch).unwrap();
    let lastupdate = number_after(&effects, "lastupdate=");
    assert!(
        lastupdate > start / 1000.0,
        "lastupdate {lastupdate} is the start time: {effects}"
    );
    // The item value row is built in the item INSERT's callback, after the feed UPDATE was issued.
    let value_row = &effects[effects.find("INSERT INTO `nfitem_value`").expect("an item value row")..];
    let createdon = number_after(value_row, "',0,");
    assert!(
        createdon > lastupdate,
        "createdon {createdon} not read in the callback (lastupdate {lastupdate})"
    );
}

#[test]
fn production_logs_have_partytime2s_lines() {
    let (_, scratch) = production_run("ingest/basic", Clock::Frozen, true);
    let sb = std::fs::read_dir(&scratch).unwrap().next().unwrap().unwrap().path();
    let log = std::fs::read_to_string(sb.join("opt/api.podcastindex.org/logs/debug.log")).unwrap();
    std::fs::remove_dir_all(scratch).unwrap();
    for line in [
        "DEBUG: It's party time!",
        "Pulled [1] feed bodies to parse...",
        "MEMORY AFTER PARSE LOOP:",
        "DEBUG: Partytime finished running.",
    ] {
        assert!(log.contains(line), "no {line:?} in:\n{log}");
    }
    assert!(log.starts_with("[9/25/2025, "), "{log}");
}

#[test]
fn a_feed_that_fails_to_parse_counts_as_completed() {
    // partytime2's error path (saveErrorFeedFile + the parse_errors UPDATE) is an else branch, not a `continue`:
    // the loop still reaches `feedWorkCount++`, so the feed counts in "completed [..]" and "in: [..] feeds".
    let (_, scratch) = production_run("ingest/header-only", Clock::Frozen, true);
    let sb = std::fs::read_dir(&scratch).unwrap().next().unwrap().unwrap().path();
    let log = std::fs::read_to_string(sb.join("opt/api.podcastindex.org/logs/debug.log")).unwrap();
    std::fs::remove_dir_all(scratch).unwrap();
    assert!(log.contains("feeds [1] completed [1]"), "{log}");
    assert!(log.contains("in: [1] feeds in:"), "{log}");
}
