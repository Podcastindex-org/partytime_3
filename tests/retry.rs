//! D-001: a statement answered with ER_LOCK_DEADLOCK or ER_LOCK_WAIT_TIMEOUT is re-issued, three attempts in all,
//! instead of ending the run. The retry is one
//! more `sql` effect with the same text; the callback runs on success or on the third failure.

use partytime3::run::Retry;

#[test]
fn the_retry_line_names_the_attempt_the_code_the_callback_and_the_server_detail() {
    let r = Retry {
        attempt: 1,
        of: 2,
        code: "ER_LOCK_DEADLOCK".to_string(),
        context: "in the Flush callback for: INSERT INTO `nfguids` (`feedid`, `guid`) VALUES  (1,'a')".to_string(),
        server: Some("1213 Deadlock found when trying to get lock; try restarting transaction".to_string()),
    };
    assert_eq!(
        r.line(),
        "partytime3: retry 1/2 after ER_LOCK_DEADLOCK in the Flush callback for: INSERT INTO `nfguids` (`feedid`, `guid`) VALUES  (1,'a') [server: 1213 Deadlock found when trying to get lock; try restarting transaction]"
    );
    let r = Retry {
        attempt: 2,
        of: 2,
        code: "ER_LOCK_WAIT_TIMEOUT".to_string(),
        context: "in the FeedRow callback for: UPDATE newsfeeds SET type=0,title='a\nb'".to_string(),
        server: None,
    };
    // One line whatever the statement holds: stderr is one line per message so a line-oriented log wrapper can timestamp it.
    assert_eq!(
        r.line(),
        "partytime3: retry 2/2 after ER_LOCK_WAIT_TIMEOUT in the FeedRow callback for: UPDATE newsfeeds SET type=0,title='a b'"
    );
}

use partytime3::emit::effects::{to_jsonl, Effect, Outcome};
use partytime3::replay::{load_case, replay_case_reporting, FIXTURE_CONF};
use partytime3::run::Uncaught;
use std::path::{Path, PathBuf};

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pt3-retry-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// A case directory holding `case.json` and the given feed files, replayed in reporting mode.
fn replay(name: &str, case_json: &str, feeds: &[(&str, String)]) -> (Vec<Effect>, Outcome, Option<Uncaught>) {
    let dir = scratch(name);
    let case_dir = dir.join("case");
    std::fs::create_dir_all(case_dir.join("feeds")).unwrap();
    std::fs::write(case_dir.join("case.json"), case_json).unwrap();
    for (file, body) in feeds {
        std::fs::write(case_dir.join("feeds").join(file), body).unwrap();
    }
    let c = load_case(&case_dir).unwrap();
    let out = replay_case_reporting(&c, &repo().join(FIXTURE_CONF), &dir.join("sb")).unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    out
}

fn sql_lines(effects: &[Effect]) -> Vec<String> {
    effects
        .iter()
        .filter_map(|e| match e {
            Effect::Sql(q) => Some(q.to_utf8_lossy().into_owned()),
            _ => None,
        })
        .collect()
}

const NOW_MS: &str = "1758801600000";

/// An unchanged-status file only: the run issues the unchanged UPDATE and the feed-list SELECT, nothing else.
fn unchanged_case(replies: &str) -> String {
    format!(r#"{{"description":"test","nowMs":{NOW_MS},"rows":[],"replies":{replies}}}"#)
}

/// One feed with one transcript item, so the run issues a feed UPDATE, an item INSERT and a transcripts flush.
const ONE_FEED_ROW: &str = r#"{"id":101,"title":"Old Title 101","url":"https://example.com/feeds/101.xml","content":"","newest_item_pubdate":0,"update_frequency":9,"podcast_owner":"","parsenow":0,"dead":0,"priority":0,"apple_itunes_id":null,"itunes_id":null,"chash":"","itemcount":0,"podcastguid":null,"item_content_hash":""}"#;

/// The feed file of the tier-A case `flush-error-crash` (the DSL's `one` body: one item with one transcript), so
/// this fixture is exactly what the generated cases parse.
fn one_feed_body() -> String {
    std::fs::read_to_string(repo().join("tests/cases/db-responses/flush-error-crash/feeds/101_200.txt")).unwrap()
}

fn one_feed_case(replies: &str) -> String {
    format!(r#"{{"description":"test","nowMs":{NOW_MS},"rows":[{ONE_FEED_ROW}],"replies":{replies}}}"#)
}

#[test]
fn a_deadlock_on_the_unchanged_update_is_retried_and_the_run_finishes() {
    let (effects, outcome, uncaught) = replay(
        "unchanged-once",
        &unchanged_case(r#"[{"match":"WHERE  (","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("56_304.txt", String::new())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert!(uncaught.is_none());
    let sql = sql_lines(&effects);
    // unchanged UPDATE, feed-list SELECT, then the retried UPDATE (identical text), nothing else.
    assert_eq!(sql.len(), 3, "{sql:#?}");
    assert!(sql[0].starts_with("UPDATE newsfeeds SET lastcheck="), "{}", sql[0]);
    assert!(sql[1].starts_with("SELECT "), "{}", sql[1]);
    assert_eq!(sql[2], sql[0]);
}

#[test]
fn three_failures_end_the_run_as_before_and_the_report_counts_the_retries() {
    let (effects, outcome, uncaught) = replay(
        "unchanged-exhausted",
        &unchanged_case(r#"[{"match":"WHERE  (","reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("56_304.txt", String::new())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    let sql = sql_lines(&effects);
    assert_eq!(sql.len(), 4, "{sql:#?}"); // UPDATE, SELECT, UPDATE, UPDATE
    assert_eq!(sql[2], sql[0]);
    assert_eq!(sql[3], sql[0]);
    let u = uncaught.expect("the third failure throws");
    assert_eq!(u.error.message, "ER_LOCK_DEADLOCK");
    assert!(
        u.context
            .starts_with("in the Unchanged callback for: UPDATE newsfeeds SET lastcheck="),
        "{}",
        u.context
    );
    assert!(u.context.ends_with(" after 2 retries"), "{}", u.context);
    // The stream still ends in exit 1, as the oracle's does for the same scripted failure.
    assert!(to_jsonl(&effects, &outcome)
        .trim_end()
        .ends_with("{\"k\":\"exit\",\"code\":1}"));
}

#[test]
fn a_lock_wait_timeout_on_the_feed_row_update_is_retried() {
    let (effects, outcome, uncaught) = replay(
        "feedrow-timeout",
        &one_feed_case(r#"[{"match":"UPDATE newsfeeds SET type=","nth":1,"reply":{"err":"ER_LOCK_WAIT_TIMEOUT"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0), "{:?}", uncaught);
    let sql = sql_lines(&effects);
    let updates: Vec<&String> = sql
        .iter()
        .filter(|q| q.starts_with("UPDATE newsfeeds SET type="))
        .collect();
    assert_eq!(updates.len(), 2, "{sql:#?}");
    assert_eq!(updates[0], updates[1]);
    // The flush behind the failed UPDATE still happened.
    assert!(sql.iter().any(|q| q.contains("nfitem_transcripts")), "{sql:#?}");
}

#[test]
fn a_retried_item_insert_keys_its_children_to_the_retrys_insert_id() {
    let (effects, outcome, _) = replay(
        "item-retry",
        &one_feed_case(r#"[{"match":"INSERT INTO nfitems","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    let sql = sql_lines(&effects);
    // The failed attempt consumed no insert id: the retry got 1000, and so did the child row.
    assert!(
        sql.iter()
            .any(|q| q.contains("VALUES  (1000,'https://example.com/t1.vtt',3)")),
        "{sql:#?}"
    );
}

#[test]
fn a_retry_that_fails_with_a_connection_code_throws_that_code() {
    // (a retry that fails with a row-level server code splits the batch instead: D-002, tests/split.rs)
    let (_, outcome, uncaught) = replay(
        "other-code-on-retry",
        &one_feed_case(
            r#"[{"match":"nfitem_transcripts","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}},{"match":"nfitem_transcripts","nth":2,"reply":{"err":"PROTOCOL_CONNECTION_LOST"}}]"#,
        ),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    let u = uncaught.expect("throws");
    assert_eq!(u.error.message, "PROTOCOL_CONNECTION_LOST");
    assert!(
        u.context
            .starts_with("in the Flush callback for: INSERT INTO `nfitem_transcripts`"),
        "{}",
        u.context
    );
    assert!(u.context.ends_with(" after 1 retry"), "{}", u.context);
}

#[test]
fn a_duplicate_on_the_retry_is_tolerated_like_any_duplicate() {
    let (effects, outcome, uncaught) = replay(
        "dup-on-retry",
        &one_feed_case(
            r#"[{"match":"INSERT INTO nfitems","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}},{"match":"INSERT INTO nfitems","nth":2,"reply":{"err":"ER_DUP_ENTRY"}}]"#,
        ),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0), "{:?}", uncaught);
    let sql = sql_lines(&effects);
    assert_eq!(sql.iter().filter(|q| q.starts_with("INSERT INTO nfitems ")).count(), 2);
    // A duplicate item gets no child rows (partytime2 parity), retried or not.
    assert!(!sql.iter().any(|q| q.contains("nfitem_transcripts")), "{sql:#?}");
}

#[test]
fn a_hanging_retry_times_out_like_any_hung_statement() {
    let (_, outcome, _) = replay(
        "hang-on-retry",
        &one_feed_case(
            r#"[{"match":"nfitem_transcripts","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}},{"match":"nfitem_transcripts","nth":2,"reply":{"hang":true}}]"#,
        ),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Timeout);
}

#[test]
fn the_feed_list_select_is_retried_too() {
    let (effects, outcome, uncaught) = replay(
        "select-retry",
        &one_feed_case(r#"[{"match":"SELECT","nth":1,"reply":{"err":"ER_LOCK_WAIT_TIMEOUT"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0), "{:?}", uncaught);
    let sql = sql_lines(&effects);
    assert_eq!(sql.iter().filter(|q| q.starts_with("SELECT ")).count(), 2, "{sql:#?}");
    assert!(
        sql.iter().any(|q| q.starts_with("INSERT INTO nfitems ")),
        "the feed was parsed after the retry"
    );
}

#[test]
fn only_the_production_clock_waits_between_attempts() {
    use partytime3::run::{retry_delay, Clock};
    use std::time::Duration;
    assert_eq!(retry_delay(Clock::Wall, 1), Some(Duration::from_millis(100)));
    assert_eq!(retry_delay(Clock::Wall, 2), Some(Duration::from_secs(1)));
    assert_eq!(retry_delay(Clock::Frozen, 1), None);
    assert_eq!(retry_delay(Clock::Frozen, 2), None);
    assert_eq!(
        retry_delay(
            Clock::Stepping {
                start_ms: 0.0,
                step_ms: 1.0
            },
            1
        ),
        None
    );
}

#[test]
fn replays_do_not_sleep_between_attempts() {
    // The exhausted path would wait 1.1 s in production; a replay on a slow filesystem still finishes well inside that.
    let t = std::time::Instant::now();
    let (_, outcome, _) = replay(
        "no-sleep",
        &unchanged_case(r#"[{"match":"WHERE  (","reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("56_304.txt", String::new())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    assert!(t.elapsed() < std::time::Duration::from_millis(900), "{:?}", t.elapsed());
}

#[test]
fn the_retry_is_answered_before_the_statements_queued_behind_it() {
    // Two items, each with a transcript. The first item's INSERT fails once. The retry must run before the second
    // item's callback, so the first item's child row comes first in the flush and takes the later insert id (the
    // scripted sink hands out ids in the order statements are answered: 1000 to item 2 at issue, 1001 to the retry).
    let body = one_feed_body().replace(
        "</channel>",
        "<item><title>Two</title><guid>guid-2</guid><pubDate>Wed, 24 Sep 2025 11:00:00 GMT</pubDate><enclosure url=\"https://example.com/ep2.mp3\" length=\"1000\" type=\"audio/mpeg\"/><podcast:transcript url=\"https://example.com/t2.vtt\" type=\"text/vtt\"/></item>\n</channel>",
    );
    let (effects, outcome, uncaught) = replay(
        "two-items",
        &one_feed_case(r#"[{"match":"INSERT INTO nfitems","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("101_200.txt", body)],
    );
    assert_eq!(outcome, Outcome::Exit(0), "{:?}", uncaught);
    let sql = sql_lines(&effects);
    let flush = sql
        .iter()
        .find(|q| q.contains("nfitem_transcripts"))
        .expect("one transcripts flush");
    assert!(
        flush.contains("VALUES  (1001,'https://example.com/t1.vtt',3), (1000,'https://example.com/t2.vtt',3)"),
        "{flush}"
    );
}

/// A sink that answers one statement at a time, like the live MySQL connection: it records what was sent, fails
/// the first `fail` sends matching `pattern` with `code`, and keeps the detail of the last reply only.
struct Live {
    inner: partytime3::emit::sink::ScriptedSink,
    sent: Vec<String>,
    detail: Option<String>,
    pattern: &'static str,
    fail: u32,
    code: &'static str,
}

impl partytime3::emit::sink::Sink for Live {
    fn query(&mut self, sql: &partytime3::jscompat::string::JsString) -> partytime3::emit::sink::Reply {
        self.detail = None;
        let text = sql.to_utf8_lossy().into_owned();
        self.sent.push(text.chars().take(40).collect());
        if text.contains(self.pattern) && self.fail > 0 {
            self.fail -= 1;
            self.detail = Some(format!("1213 attempt detail {}", self.sent.len()));
            return partytime3::emit::sink::Reply::Err(partytime3::jsvalue::JsValue::str(self.code));
        }
        self.inner.query(sql)
    }
    fn one_at_a_time(&self) -> bool {
        true
    }
    fn last_error_detail(&self) -> Option<String> {
        self.detail.clone()
    }
}

/// The unchanged-feeds case on a live-style sink: the sent order, the outcome and the report.
fn live(name: &str, fail: u32) -> (Vec<String>, Outcome, Option<Uncaught>) {
    use partytime3::replay::build_sandbox;
    use partytime3::run::{run_reporting, Clock, Env};
    let dir = scratch(name);
    let case_dir = dir.join("case");
    std::fs::create_dir_all(case_dir.join("feeds")).unwrap();
    std::fs::write(case_dir.join("case.json"), unchanged_case("[]")).unwrap();
    std::fs::write(case_dir.join("feeds/56_304.txt"), "").unwrap();
    let c = load_case(&case_dir).unwrap();
    let sb = build_sandbox(&c, &repo().join(FIXTURE_CONF), &dir.join("sb")).unwrap();
    let mut sink = Live {
        inner: partytime3::emit::sink::ScriptedSink::new(&c.def, "nfitems"),
        sent: Vec::new(),
        detail: None,
        pattern: "WHERE  (",
        fail,
        code: "ER_LOCK_DEADLOCK",
    };
    let env = Env {
        root: sb,
        now_ms: 1758801600000.0,
        argv: Vec::new(),
        logs: false,
        clock: Clock::Frozen,
    };
    let (_, outcome, uncaught) = run_reporting(&env, &mut sink);
    std::fs::remove_dir_all(dir).unwrap();
    (sink.sent, outcome, uncaught)
}

#[test]
fn on_a_live_connection_the_retry_is_the_next_statement_sent() {
    let (sent, outcome, uncaught) = live("live-once", 1);
    assert_eq!(outcome, Outcome::Exit(0), "{:?}", uncaught);
    assert_eq!(sent.len(), 3, "{sent:#?}");
    assert!(sent[0].starts_with("UPDATE newsfeeds SET lastcheck="), "{}", sent[0]);
    assert_eq!(
        sent[1], sent[0],
        "the retry goes out before the SELECT that was queued behind the UPDATE"
    );
    assert!(sent[2].starts_with("SELECT "), "{}", sent[2]);
}

#[test]
fn on_a_live_connection_exhausted_retries_take_the_old_path_with_the_last_attempts_detail() {
    let (sent, outcome, uncaught) = live("live-exhausted", 3);
    assert_eq!(outcome, Outcome::Exit(1));
    // Three attempts, then mysqljs's quirk: the queued SELECT is still sent before the process dies.
    assert_eq!(sent.len(), 4, "{sent:#?}");
    assert_eq!(sent[0], sent[1]);
    assert_eq!(sent[1], sent[2]);
    assert!(sent[3].starts_with("SELECT "), "{}", sent[3]);
    let u = uncaught.expect("throws");
    assert!(u.context.ends_with(" after 2 retries"), "{}", u.context);
    assert_eq!(u.server.as_deref(), Some("1213 attempt detail 3"));
}

#[test]
fn duplicates_and_other_errors_are_not_retried() {
    // ER_DUP_ENTRY on a flush: one statement, tolerated, exit 0 (as the tier-A case flush-dup-continues).
    let (effects, outcome, _) = replay(
        "dup-not-retried",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"ER_DUP_ENTRY"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert_eq!(
        sql_lines(&effects)
            .iter()
            .filter(|q| q.contains("nfitem_transcripts"))
            .count(),
        1
    );
    // A connection failure on a flush: one statement, throw, no "after … retries" (a row-level server code would
    // split the batch instead: D-002, tests/split.rs).
    let (effects, outcome, uncaught) = replay(
        "other-not-retried",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"PROTOCOL_CONNECTION_LOST"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    assert_eq!(
        sql_lines(&effects)
            .iter()
            .filter(|q| q.contains("nfitem_transcripts"))
            .count(),
        1
    );
    assert!(!uncaught.unwrap().context.contains(" after "));
}
