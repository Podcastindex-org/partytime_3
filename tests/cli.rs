//! The `partytime3` binary's command line. `replay` takes the config path at run time (`--conf`) so a build installed
//! away from the repo can replay a case with the fixture config.

use std::path::{Path, PathBuf};
use std::process::Command;

fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn replay(args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_partytime3"))
        .arg("replay")
        .args(args)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("pt3-cli-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn replay_takes_the_config_from_conf_and_writes_the_oracle_effects() {
    let case = repo().join("tests/cases/ingest/basic");
    let dir = scratch("conf");
    let conf = dir.join("global.conf");
    std::fs::copy(repo().join("tests/fixtures/global.conf"), &conf).unwrap();
    let out = dir.join("effects.jsonl");
    let (code, _, err) = replay(&[
        case.to_str().unwrap(),
        "--conf",
        conf.to_str().unwrap(),
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, 0, "{err}");
    let want = std::fs::read_to_string(case.join("expected.effects.jsonl")).unwrap();
    assert_eq!(std::fs::read_to_string(&out).unwrap(), want);
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn replay_with_a_missing_conf_or_an_unknown_option_exits_2() {
    let case = repo().join("tests/cases/ingest/basic");
    let (code, _, err) = replay(&[case.to_str().unwrap(), "--conf", "/nonexistent/global.conf"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("/nonexistent/global.conf"), "{err}");
    let (code, _, err) = replay(&[case.to_str().unwrap(), "--bogus"]);
    assert_eq!(code, 2, "{err}");
    assert!(err.contains("usage"), "{err}");
}

fn production(args: &[&str], env: &[(&str, &str)]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_partytime3"))
        .args(args)
        .envs(env.iter().copied())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn production_options_that_cannot_work_exit_2() {
    let (code, _, err) = production(&["--effects-log"], &[("PT3_ROOT", "/nonexistent")]);
    assert_eq!(code, 2, "{err}");
    let (code, _, err) = production(&[], &[("PT3_DB_PORT", "not-a-port"), ("PT3_ROOT", "/nonexistent")]);
    assert_eq!((code, err.contains("PT3_DB_PORT")), (2, true), "{err}");
}

#[test]
fn a_refused_database_connection_exits_1_after_the_synchronous_effects() {
    use partytime3::replay::{build_sandbox, load_case, FIXTURE_CONF};
    let case = load_case(&repo().join("tests/cases/status-files/error-404")).unwrap();
    let dir = scratch("refused");
    let sb = build_sandbox(&case, &repo().join(FIXTURE_CONF), &dir).unwrap();
    let log = dir.join("effects.jsonl");
    let (code, _, err) = production(
        &["--effects-log", log.to_str().unwrap()],
        &[
            ("PT3_ROOT", sb.to_str().unwrap()),
            ("PT3_NOW_MS", "1758801600000"),
            ("PT3_DB_PORT", "1"),
        ],
    );
    assert_eq!(code, 1, "{err}");
    assert!(err.contains("Error connecting to mysql"), "{err}");
    let effects = std::fs::read_to_string(&log).unwrap();
    assert!(effects.contains(r#""k":"unlink""#), "{effects}");
    assert!(effects.ends_with("{\"k\":\"exit\",\"code\":1}\n"), "{effects}");
    assert!(!effects.contains(r#""k":"end""#), "{effects}");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn root_flag_needs_a_value() {
    let (code, _, err) = production(&["--root"], &[("PT3_ROOT", "/nonexistent")]);
    assert_eq!((code, err.contains("--root needs a directory")), (2, true), "{err}");
}

#[test]
fn root_flag_works_like_pt3_root_and_beats_it() {
    use partytime3::replay::{build_sandbox, load_case, FIXTURE_CONF};
    let case = load_case(&repo().join("tests/cases/status-files/error-404")).unwrap();
    let dir = scratch("root-flag");
    let sb_a = build_sandbox(&case, &repo().join(FIXTURE_CONF), &dir.join("a")).unwrap();
    let sb_b = build_sandbox(&case, &repo().join(FIXTURE_CONF), &dir.join("b")).unwrap();
    let log_a = dir.join("a.jsonl");
    let log_b = dir.join("b.jsonl");
    let (code_a, _, err_a) = production(
        &["--effects-log", log_a.to_str().unwrap()],
        &[
            ("PT3_ROOT", sb_a.to_str().unwrap()),
            ("PT3_NOW_MS", "1758801600000"),
            ("PT3_DB_PORT", "1"),
        ],
    );
    let (code_b, _, err_b) = production(
        &[
            "--root",
            sb_b.to_str().unwrap(),
            "--effects-log",
            log_b.to_str().unwrap(),
        ],
        &[
            ("PT3_ROOT", "/nonexistent"),
            ("PT3_NOW_MS", "1758801600000"),
            ("PT3_DB_PORT", "1"),
        ],
    );
    assert_eq!((code_a, code_b), (1, 1), "{err_a} / {err_b}");
    let a = std::fs::read_to_string(&log_a)
        .unwrap()
        .replace(sb_a.to_str().unwrap(), "<sb>");
    let b = std::fs::read_to_string(&log_b)
        .unwrap()
        .replace(sb_b.to_str().unwrap(), "<sb>");
    assert!(a.contains(r#""k":"unlink""#), "{a}");
    assert_eq!(a, b);
    std::fs::remove_dir_all(dir).unwrap();
}
