//! D-002: a flush batch the server rejects for a bad row is re-issued one row per statement; a rejected row is
//! dropped and reported; the run finishes.
//! Connection failures, exhausted lock retries and whole-statement codes keep ending the run.

use partytime3::emit::effects::{Effect, Outcome};
use partytime3::replay::{build_sandbox, load_case, FIXTURE_CONF};
use partytime3::run::{run_with_notices, Clock, Dropped, Env, Notice, Split, Uncaught};
use std::path::{Path, PathBuf};

#[test]
fn the_split_line_names_the_table_the_row_count_the_code_the_batch_and_the_server() {
    let s = Split {
        table: "nfitem_transcripts".to_string(),
        rows: 37,
        code: "ER_DATA_TOO_LONG".to_string(),
        context: "in the Flush callback for: INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (61954293150,'https://a/… after 1 retry".to_string(),
        server: Some("1406 Data too long for column 'url' at row 12".to_string()),
    };
    assert_eq!(
        s.line(),
        "partytime3: split the nfitem_transcripts batch (37 rows) after ER_DATA_TOO_LONG in the Flush callback for: INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (61954293150,'https://a/… after 1 retry [server: 1406 Data too long for column 'url' at row 12]"
    );
}

#[test]
fn the_dropped_row_line_names_the_row_the_table_the_code_and_the_statement_on_one_line() {
    let d = Dropped {
        index: 12,
        of: 37,
        table: "nfitem_transcripts".to_string(),
        code: "ER_DATA_TOO_LONG".to_string(),
        statement: "INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (61954293150,'https://x/a\nb')"
            .to_string(),
        server: None,
    };
    assert_eq!(
        d.line(),
        "partytime3: dropped row 12/37 of the nfitem_transcripts batch after ER_DATA_TOO_LONG: INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (61954293150,'https://x/a b')"
    );
}

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pt3-split-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

type Replayed = (Vec<Effect>, Outcome, Option<Uncaught>, Vec<Notice>);

/// A case directory holding `case.json` and the given feed files, run on the scripted sink with the given clock.
fn replay_with_clock(name: &str, case_json: &str, feeds: &[(&str, String)], clock: Clock) -> Replayed {
    let dir = scratch(name);
    let case_dir = dir.join("case");
    std::fs::create_dir_all(case_dir.join("feeds")).unwrap();
    std::fs::write(case_dir.join("case.json"), case_json).unwrap();
    for (file, body) in feeds {
        std::fs::write(case_dir.join("feeds").join(file), body).unwrap();
    }
    let c = load_case(&case_dir).unwrap();
    let sb = build_sandbox(&c, &repo().join(FIXTURE_CONF), &dir.join("sb")).unwrap();
    let mut sink = partytime3::emit::sink::ScriptedSink::new(&c.def, "nfitems");
    let env = Env {
        root: sb,
        now_ms: 1758801600000.0,
        argv: Vec::new(),
        logs: false,
        clock,
    };
    let out = run_with_notices(&env, &mut sink);
    std::fs::remove_dir_all(dir).unwrap();
    out
}

fn replay_notices(name: &str, case_json: &str, feeds: &[(&str, String)]) -> Replayed {
    replay_with_clock(name, case_json, feeds, Clock::Frozen)
}

#[allow(dead_code)]
fn replay_notices_stepping(name: &str, case_json: &str, feeds: &[(&str, String)]) -> Replayed {
    replay_with_clock(
        name,
        case_json,
        feeds,
        Clock::Stepping {
            start_ms: 1758801600000.0,
            step_ms: 1000.0,
        },
    )
}

#[allow(dead_code)]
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

const ONE_FEED_ROW: &str = r#"{"id":101,"title":"Old Title 101","url":"https://example.com/feeds/101.xml","content":"","newest_item_pubdate":0,"update_frequency":9,"podcast_owner":"","parsenow":0,"dead":0,"priority":0,"apple_itunes_id":null,"itunes_id":null,"chash":"","itemcount":0,"podcastguid":null,"item_content_hash":""}"#;

/// One item with one transcript (the feed file of the tier-A case `flush-error-crash`).
fn one_feed_body() -> String {
    std::fs::read_to_string(repo().join("tests/cases/db-responses/flush-error-crash/feeds/101_200.txt")).unwrap()
}

fn one_feed_case(replies: &str) -> String {
    format!(r#"{{"description":"test","nowMs":{NOW_MS},"rows":[{ONE_FEED_ROW}],"replies":{replies}}}"#)
}

#[test]
fn a_retry_is_handed_back_as_a_notice() {
    let (_, outcome, _, notices) = replay_notices(
        "retry-notice",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert_eq!(notices.len(), 1);
    let Notice::Retry(r) = &notices[0] else {
        panic!("{notices:?}")
    };
    assert_eq!((r.attempt, r.of, r.code.as_str()), (1, 2, "ER_LOCK_DEADLOCK"));
    assert!(
        r.context
            .starts_with("in the Flush callback for: INSERT INTO `nfitem_transcripts`"),
        "{}",
        r.context
    );
}

/// Three items, each with one transcript (`t1.vtt`..`t3.vtt`; the feed file of the tier-A case `item-dup-entry`).
fn three_tx_body() -> String {
    std::fs::read_to_string(repo().join("tests/cases/db-responses/item-dup-entry/feeds/101_200.txt")).unwrap()
}

const TX1: &str = "VALUES  (1000,'https://example.com/t1.vtt',3) ON DUPLICATE";
const TX2: &str = "VALUES  (1001,'https://example.com/t2.vtt',3) ON DUPLICATE";
const TX3: &str = "VALUES  (1002,'https://example.com/t3.vtt',3) ON DUPLICATE";

fn tx_rows(sql: &[String]) -> Vec<&String> {
    sql.iter().filter(|q| q.contains("nfitem_transcripts")).collect()
}

#[test]
fn a_rejected_row_is_dropped_and_the_other_rows_and_batches_land() {
    let (effects, outcome, uncaught, notices) = replay_notices(
        "drop-one",
        &one_feed_case(r#"[{"match":"t2.vtt","reply":{"err":"ER_DATA_TOO_LONG"}}]"#),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0), "{uncaught:?}");
    let sql = sql_lines(&effects);
    let tx = tx_rows(&sql);
    // the batch, then its three rows, in row order, each pre + one row + post
    assert_eq!(tx.len(), 4, "{tx:#?}");
    assert!(tx[0].contains("t1.vtt',3), (1001,"), "{}", tx[0]);
    assert!(
        tx[1].contains(TX1) && tx[2].contains(TX2) && tx[3].contains(TX3),
        "{tx:#?}"
    );
    assert!(
        tx[1].starts_with("INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (1000,"),
        "{}",
        tx[1]
    );
    // notices: one split, one dropped (row 2 of 3)
    assert_eq!(notices.len(), 2, "{notices:#?}");
    let Notice::Split(s) = &notices[0] else {
        panic!("{notices:?}")
    };
    assert_eq!(
        (s.table.as_str(), s.rows, s.code.as_str()),
        ("nfitem_transcripts", 3, "ER_DATA_TOO_LONG")
    );
    assert!(
        s.context
            .starts_with("in the Flush callback for: INSERT INTO `nfitem_transcripts`")
            && !s.context.contains(" after "),
        "{}",
        s.context
    );
    let Notice::Dropped(d) = &notices[1] else {
        panic!("{notices:?}")
    };
    assert_eq!(
        (d.index, d.of, d.table.as_str(), d.code.as_str()),
        (2, 3, "nfitem_transcripts", "ER_DATA_TOO_LONG")
    );
    assert!(
        d.statement.contains("(1001,'https://example.com/t2.vtt',3)"),
        "{}",
        d.statement
    );
}

#[test]
fn a_one_row_batch_is_dropped_without_being_re_issued() {
    let (effects, outcome, _, notices) = replay_notices(
        "drop-only-row",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"ER_DATA_TOO_LONG"}}]"#),
        &[("101_200.txt", one_feed_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert_eq!(tx_rows(&sql_lines(&effects)).len(), 1);
    assert_eq!(notices.len(), 1);
    let Notice::Dropped(d) = &notices[0] else {
        panic!("{notices:?}")
    };
    assert_eq!((d.index, d.of), (1, 1));
}

#[test]
fn when_every_row_fails_every_row_is_dropped_and_the_run_finishes() {
    let (effects, outcome, _, notices) = replay_notices(
        "drop-all",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"ER_TRUNCATED_WRONG_VALUE_FOR_FIELD"}}]"#),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert_eq!(tx_rows(&sql_lines(&effects)).len(), 4);
    assert_eq!(notices.iter().filter(|n| matches!(n, Notice::Dropped(_))).count(), 3);
    assert_eq!(notices.iter().filter(|n| matches!(n, Notice::Split(_))).count(), 1);
}

#[test]
fn a_batch_rejected_on_its_retry_splits_with_the_retry_in_its_context() {
    let (_, outcome, _, notices) = replay_notices(
        "split-after-retry",
        &one_feed_case(
            r#"[{"match":"nfitem_transcripts","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}},{"match":"nfitem_transcripts","nth":2,"reply":{"err":"ER_DATA_TOO_LONG"}}]"#,
        ),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert!(matches!(notices[0], Notice::Retry(_)), "{notices:?}");
    let Notice::Split(s) = &notices[1] else {
        panic!("{notices:?}")
    };
    assert!(s.context.ends_with(" after 1 retry"), "{}", s.context);
}

#[test]
fn codes_outside_the_row_verdict_list_end_the_run_and_every_listed_one_splits() {
    // whole-statement codes, a privilege error (1142, which the live sink names ER_1142), a server-state error
    // (1114, table full) and 1153 (the server closes the connection after it): today's path
    for code in [
        "ER_BAD_FIELD_ERROR",
        "ER_NO_SUCH_TABLE",
        "ER_PARSE_ERROR",
        "ER_1142",
        "ER_1114",
        "ER_NET_PACKET_TOO_LARGE",
    ] {
        let (_, outcome, uncaught, notices) = replay_notices(
            &format!("whole-{code}"),
            &one_feed_case(&format!(
                r#"[{{"match":"nfitem_transcripts","reply":{{"err":"{code}"}}}}]"#
            )),
            &[("101_200.txt", three_tx_body())],
        );
        assert_eq!(outcome, Outcome::Exit(1), "{code}");
        assert_eq!(uncaught.unwrap().error.message, code);
        assert!(notices.is_empty(), "{code}: {notices:?}");
    }
    // every row-verdict code, by the live sink's name where it has one and by its ER_<errno> form
    for code in [
        "ER_DATA_TOO_LONG",
        "ER_1406",
        "ER_1452",
        "ER_TRUNCATED_WRONG_VALUE_FOR_FIELD",
        "ER_1366",
        "ER_WARN_DATA_OUT_OF_RANGE",
        "ER_1264",
        "ER_1048",
        "ER_1292",
        "ER_1265",
        "ER_3819",
    ] {
        let (_, outcome, _, notices) = replay_notices(
            &format!("row-{code}"),
            &one_feed_case(&format!(
                r#"[{{"match":"nfitem_transcripts","nth":1,"reply":{{"err":"{code}"}}}}]"#
            )),
            &[("101_200.txt", three_tx_body())],
        );
        assert_eq!(outcome, Outcome::Exit(0), "{code}");
        assert!(matches!(notices.as_slice(), [Notice::Split(_)]), "{code}: {notices:?}");
    }
}

#[test]
fn connection_failures_duplicates_and_exhausted_locks_on_a_flush_keep_todays_path() {
    let (effects, outcome, uncaught, notices) = replay_notices(
        "conn-lost",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"PROTOCOL_CONNECTION_LOST"}}]"#),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    assert_eq!(tx_rows(&sql_lines(&effects)).len(), 1);
    assert!(uncaught
        .unwrap()
        .context
        .starts_with("in the Flush callback for: INSERT INTO `nfitem_transcripts`"));
    assert!(notices.is_empty());

    let (effects, outcome, _, notices) = replay_notices(
        "dup",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"ER_DUP_ENTRY"}}]"#),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    assert_eq!(tx_rows(&sql_lines(&effects)).len(), 1);
    assert!(notices.is_empty());

    let (_, outcome, uncaught, notices) = replay_notices(
        "locks-exhausted",
        &one_feed_case(r#"[{"match":"nfitem_transcripts","reply":{"err":"ER_LOCK_DEADLOCK"}}]"#),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    assert!(uncaught.unwrap().context.ends_with(" after 2 retries"));
    assert_eq!(notices.len(), 2, "two retries, no split: {notices:?}");
}

#[test]
fn a_connection_failure_on_a_row_statement_ends_the_run() {
    // the batch is rejected; its second row's statement then loses the connection
    let (_, outcome, uncaught, notices) = replay_notices(
        "row-conn-lost",
        &one_feed_case(
            r#"[{"match":"nfitem_transcripts","nth":1,"reply":{"err":"ER_DATA_TOO_LONG"}},{"match":"VALUES  (1001,","reply":{"err":"PROTOCOL_CONNECTION_LOST"}}]"#,
        ),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(1));
    let u = uncaught.unwrap();
    assert_eq!(u.error.message, "PROTOCOL_CONNECTION_LOST");
    assert!(
        u.context.starts_with(
            "in the Flush callback for: INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (1001,"
        ),
        "{}",
        u.context
    );
    assert!(matches!(notices.as_slice(), [Notice::Split(_)]), "{notices:?}");
}

#[test]
fn a_row_statement_that_deadlocks_is_retried_as_a_flush_statement() {
    let (effects, outcome, _, notices) = replay_notices(
        "row-deadlock",
        &one_feed_case(
            r#"[{"match":"t2.vtt","reply":{"err":"ER_DATA_TOO_LONG"}},{"match":"VALUES  (1000,'https://example.com/t1.vtt',3) ON","nth":1,"reply":{"err":"ER_LOCK_DEADLOCK"}}]"#,
        ),
        &[("101_200.txt", three_tx_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0));
    // batch, 3 rows, the retried row 1 again
    assert_eq!(tx_rows(&sql_lines(&effects)).len(), 5);
    let retry = notices
        .iter()
        .find_map(|n| match n {
            Notice::Retry(r) => Some(r),
            _ => None,
        })
        .expect("a retry");
    assert!(
        retry.context.starts_with(
            "in the Flush callback for: INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES  (1000,"
        ),
        "{}",
        retry.context
    );
}

/// Two items, each with a value block (nfitem_value carries `createdon`), recipients A and B, behind the four
/// header lines every feed file starts with (lastMod, etag, url, checkDate), taken from a generated one.
fn two_value_items_body() -> String {
    let header: String = one_feed_body().lines().take(4).map(|l| format!("{l}\n")).collect();
    let value = |name: &str| {
        format!(
            r#"<podcast:value type="lightning" method="keysend"><podcast:valueRecipient name="{name}" type="node" address="1" split="100"/></podcast:value>"#
        )
    };
    let item = |n: u32, name: &str| {
        format!(
            r#"<item><title>Episode {n}</title><guid>guid-{n}</guid><pubDate>Wed, 24 Sep 2025 12:00:00 GMT</pubDate><enclosure url="https://example.com/ep{n}.mp3" length="1000" type="audio/mpeg"/>{}</item>"#,
            value(name)
        )
    };
    format!(
        "{header}<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\" xmlns:podcast=\"https://podcastindex.org/namespace/1.0\" xmlns:content=\"http://purl.org/rss/1.0/modules/content/\" xmlns:atom=\"http://www.w3.org/2005/Atom\">\n<channel>\n<title>Show</title>\n{}\n{}\n</channel>\n</rss>\n",
        item(1, "RecipientA"),
        item(2, "RecipientB")
    )
}

#[test]
fn a_split_row_keeps_the_batchs_createdon() {
    // Clock::Stepping: every clock read advances, so a split that re-read the clock would change createdon.
    // The second row is rejected by its recipient's name, which occurs only in that row's value_block JSON.
    let (effects, outcome, uncaught, _) = replay_notices_stepping(
        "createdon",
        &one_feed_case(r#"[{"match":"RecipientB","reply":{"err":"ER_DATA_TOO_LONG"}}]"#),
        &[("101_200.txt", two_value_items_body())],
    );
    assert_eq!(outcome, Outcome::Exit(0), "{uncaught:?}");
    let sql = sql_lines(&effects);
    let value: Vec<&String> = sql.iter().filter(|q| q.contains("nfitem_value`")).collect();
    assert_eq!(value.len(), 3, "{value:#?}"); // batch + 2 rows
    let created = |q: &str| q.rsplit(',').next().unwrap().split(')').next().unwrap().to_string();
    let batch_first_row = value[0].split("), (").next().unwrap();
    assert_eq!(
        created(batch_first_row),
        created(value[1].split(" ON DUPLICATE").next().unwrap())
    );
}

/// A sink that answers one statement at a time, like the live MySQL connection: it records what was sent and
/// fails the first `fail` sends matching `pattern` with `code`.
struct Live {
    inner: partytime3::emit::sink::ScriptedSink,
    sent: Vec<String>,
    pattern: &'static str,
    fail: u32,
    code: &'static str,
}

impl partytime3::emit::sink::Sink for Live {
    fn query(&mut self, sql: &partytime3::jscompat::string::JsString) -> partytime3::emit::sink::Reply {
        let text = sql.to_utf8_lossy().into_owned();
        self.sent.push(text.chars().take(40).collect());
        if text.contains(self.pattern) && self.fail > 0 {
            self.fail -= 1;
            return partytime3::emit::sink::Reply::Err(partytime3::jsvalue::JsValue::str(self.code));
        }
        self.inner.query(sql)
    }
    fn one_at_a_time(&self) -> bool {
        true
    }
}

/// Three transcript items plus a channel guid, so two batches are pending at the flush; the transcripts batch and
/// then its second row are rejected.
fn live_split(name: &str) -> (Vec<String>, Outcome, Option<Uncaught>) {
    let dir = scratch(name);
    let case_dir = dir.join("case");
    std::fs::create_dir_all(case_dir.join("feeds")).unwrap();
    std::fs::write(case_dir.join("case.json"), one_feed_case("[]")).unwrap();
    let body = three_tx_body().replacen(
        "<title>Show</title>",
        "<title>Show</title><podcast:guid>917393e3-1b1e-5cef-ace4-edaa54e1f810</podcast:guid>",
        1,
    );
    std::fs::write(case_dir.join("feeds/101_200.txt"), body).unwrap();
    let c = load_case(&case_dir).unwrap();
    let sb = build_sandbox(&c, &repo().join(FIXTURE_CONF), &dir.join("sb")).unwrap();
    let mut sink = Live {
        inner: partytime3::emit::sink::ScriptedSink::new(&c.def, "nfitems"),
        sent: Vec::new(),
        pattern: "t2.vtt",
        fail: 2,
        code: "ER_DATA_TOO_LONG",
    };
    let env = Env {
        root: sb,
        now_ms: 1758801600000.0,
        argv: Vec::new(),
        logs: false,
        clock: Clock::Frozen,
    };
    let (_, outcome, uncaught, _) = run_with_notices(&env, &mut sink);
    std::fs::remove_dir_all(dir).unwrap();
    (sink.sent, outcome, uncaught)
}

#[test]
fn on_a_live_connection_the_row_statements_go_out_after_every_pending_batch() {
    let (sent, outcome, uncaught) = live_split("live-order");
    assert_eq!(outcome, Outcome::Exit(0), "{uncaught:?}");
    let tx: Vec<usize> = sent
        .iter()
        .enumerate()
        .filter(|(_, s)| s.contains("nfitem_transcripts"))
        .map(|(i, _)| i)
        .collect();
    let guids = sent.iter().position(|s| s.contains("nfguids")).expect("a guids batch");
    assert_eq!(tx.len(), 4, "{sent:#?}");
    assert!(
        tx[0] < guids && guids < tx[1],
        "batch, then the pending guids batch, then the rows: {sent:#?}"
    );
}
