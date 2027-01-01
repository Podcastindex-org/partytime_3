//! A partytime2-parity throw still exits 1 with the same effects, but production mode now says on stderr what
//! was thrown and where (the feed being parsed, or the callback and statement being answered). The effects stream
//! is untouched, so nothing here changes what partytime2 wrote.

use partytime3::jsvalue::JsError;
use partytime3::replay::{load_case, replay_case_reporting, FIXTURE_CONF};
use partytime3::run::Uncaught;
use std::path::{Path, PathBuf};

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pt3-uncaught-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn report(case: &str) -> Option<Uncaught> {
    let dir = scratch(case.replace('/', "-").as_str());
    let c = load_case(&repo().join("tests/cases").join(case)).unwrap();
    let (effects, outcome, uncaught) = replay_case_reporting(&c, &repo().join(FIXTURE_CONF), &dir).unwrap();
    // The effects are exactly the oracle's, reporting or not.
    let want = std::fs::read_to_string(repo().join("tests/cases").join(case).join("expected.effects.jsonl")).unwrap();
    assert_eq!(partytime3::emit::effects::to_jsonl(&effects, &outcome), want);
    std::fs::remove_dir_all(dir).unwrap();
    uncaught
}

#[test]
fn a_database_error_in_a_callback_names_the_callback_and_the_statement() {
    let u = report("db-responses/item-other-error-crash").expect("the run throws");
    assert_eq!((u.error.name, u.error.message.as_str()), ("Error", "ER_DATA_TOO_LONG"));
    assert!(
        u.context
            .starts_with("in the ItemInsert callback for: INSERT INTO nfitems ("),
        "{}",
        u.context
    );
    let statement = &u.context["in the ItemInsert callback for: ".len()..];
    assert!(
        statement.ends_with('…') && statement.chars().count() == 161,
        "clipped to 160 chars: {statement}"
    );
}

#[test]
fn a_database_error_on_a_flush_batch_names_the_flush_callback() {
    let u = report("db-responses/flush-error-crash").expect("the run throws");
    assert!(
        u.context.starts_with("in the Flush callback for: INSERT INTO "),
        "{}",
        u.context
    );
}

#[test]
fn a_failing_feed_list_select_names_the_select_callback() {
    let u = report("db-responses/select-error").expect("the run throws");
    assert!(
        u.context.starts_with("in the Select callback for: SELECT feeds.id"),
        "{}",
        u.context
    );
}

#[test]
fn a_throw_while_parsing_names_the_feed() {
    let u = report("atom/atom-link-child-crash").expect("the run throws");
    assert_eq!(u.error.name, "TypeError");
    assert_eq!(u.context, "while processing feed 101 https://example.com/feeds/101.xml");
}

#[test]
fn a_clean_run_reports_nothing() {
    assert!(report("ingest/basic").is_none());
}

#[test]
fn the_stderr_line_has_the_error_the_context_and_any_server_detail() {
    let u = Uncaught {
        error: JsError {
            name: "Error",
            message: "ER_LOCK_DEADLOCK".to_string(),
        },
        context: "in the ItemInsert callback for: INSERT INTO nfitems (feedid) VALUES (1)".to_string(),
        server: Some("1213 Deadlock found when trying to get lock; try restarting transaction".to_string()),
    };
    assert_eq!(
        u.line(),
        "partytime3: uncaught Error: ER_LOCK_DEADLOCK in the ItemInsert callback for: INSERT INTO nfitems (feedid) VALUES (1) [server: 1213 Deadlock found when trying to get lock; try restarting transaction]"
    );
    let u = Uncaught {
        error: JsError {
            name: "TypeError",
            message: "Cannot read properties of undefined (reading 'attr')".to_string(),
        },
        context: "while processing feed 101 https://example.com/feeds/101.xml".to_string(),
        server: None,
    };
    assert_eq!(
        u.line(),
        "partytime3: uncaught TypeError: Cannot read properties of undefined (reading 'attr') while processing feed 101 https://example.com/feeds/101.xml"
    );
    // One line, whatever the feed url or the server message holds: stderr is one line per message so a log wrapper can timestamp it.
    let u = Uncaught {
        error: JsError {
            name: "Error",
            message: "ER_PARSE_ERROR".to_string(),
        },
        context: "while processing feed 7 https://example.com/a\r\nb.xml".to_string(),
        server: Some("1064 You have an error\nnear 'x'".to_string()),
    };
    let line = u.line();
    assert!(!line.contains('\n') && !line.contains('\r'), "{line}");
    assert!(
        line.contains("https://example.com/a  b.xml") && line.contains("error near 'x'"),
        "{line}"
    );
}
