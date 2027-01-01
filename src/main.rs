//! partytime3 command line.
//!
//!     partytime3 [--root <dir>] [--effects-log <file>] [checkall | checkdead | checkerror | force | <url> ...]
//!
//! Production mode: partytime2.js's run, with the same arguments, /opt/api.podcastindex.org/conf/global.conf,
//! the feed directory under /opt/aggrivator, drinks.txt and the log files, against the live database
//! (`[database]`, port 3306 as mysqljs). The exit code is partytime2's.
//!
//! `--root <dir>` is the directory under which `/opt` and `/tmp` resolve (default `/`). `--effects-log <file>`
//! also writes the run's effects: every statement, unlink and write, in the form `replay` prints.
//!
//! Test-time environment: `PT3_ROOT` is the equivalent of `--root` (the flag wins when both are given),
//! `PT3_NOW_MS` freezes the clock, `PT3_DB_PORT` sets the database port, and `PT3_DB_WAIT_TICK_MS` sets
//! partytime2's 3 s watchdog tick.
//!
//!     partytime3 replay <caseDir> [--out <effects.jsonl>] [--conf <global.conf>]
//!
//! replays a synthetic case or corpus snapshot (docs/case-format.md) against its scripted database replies
//! and writes the effects in the form the recording harness around the pinned partytime2.js wrote them. `--conf` is the fixture global.conf the case's `conf`
//! is merged into (default: the build's `tests/fixtures/global.conf`).

use std::path::{Path, PathBuf};
use std::process::ExitCode;

// rustfmt resolves a `mod` file whatever its cfg, so it is told to skip this one.
#[cfg(feature = "pi")]
#[rustfmt::skip]
mod ledger_cli;

use partytime3::emit::effects::{to_jsonl, Outcome};
use partytime3::emit::mysql_sink::MySqlSink;
use partytime3::replay::{load_case, replay_case_jsonl, FIXTURE_CONF};
use partytime3::run::{run_reporting, Clock, Env};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("replay") => replay(&args[1..]),
        #[cfg(feature = "pi")]
        Some(c) if c == ledger_cli::COMMAND => ledger_cli::run(&args[1..]),
        _ => production(&args),
    }
}

/// A test-only override from the environment, or the default.
fn env_or<T: std::str::FromStr>(name: &str, default: T) -> Result<T, String> {
    match std::env::var(name) {
        Ok(v) => v.parse().map_err(|_| format!("{name}={v} is not valid")),
        Err(_) => Ok(default),
    }
}

fn production(args: &[String]) -> ExitCode {
    let mut effects_log = None;
    let mut root_flag = None;
    let mut argv = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--effects-log" {
            match it.next() {
                Some(p) => effects_log = Some(PathBuf::from(p)),
                None => {
                    eprintln!("partytime3: --effects-log needs a file");
                    return ExitCode::from(2);
                }
            }
        } else if a == "--root" {
            match it.next() {
                Some(p) => root_flag = Some(PathBuf::from(p)),
                None => {
                    eprintln!("partytime3: --root needs a directory");
                    return ExitCode::from(2);
                }
            }
        } else {
            argv.push(a.clone());
        }
    }
    let wall = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_millis() as f64);
    let settings = (|| -> Result<_, String> {
        Ok((
            match root_flag {
                Some(r) => r,
                None => env_or("PT3_ROOT", PathBuf::from("/"))?,
            },
            env_or("PT3_NOW_MS", wall)?,
            env_or("PT3_DB_PORT", 3306u16)?,
            env_or("PT3_DB_WAIT_TICK_MS", 3000u64)?,
        ))
    })();
    let (root, now_ms, port, tick_ms) = match settings {
        Ok(s) => s,
        Err(e) => {
            eprintln!("partytime3: {e}");
            return ExitCode::from(2);
        }
    };
    // A test-set PT3_NOW_MS freezes the clock (as the oracle does); otherwise it is the wall clock.
    let clock = if std::env::var("PT3_NOW_MS").is_ok() {
        Clock::Frozen
    } else {
        Clock::Wall
    };
    let env = Env {
        root,
        now_ms,
        argv,
        logs: true,
        clock,
    };
    let mut sink = MySqlSink::new(port, tick_ms);
    let (effects, outcome, uncaught) = run_reporting(&env, &mut sink);
    if let Some(e) = sink.connect_error() {
        eprintln!("Error connecting to mysql: {e}");
    }
    // partytime2 printed the uncaught exception's stack trace here; this is partytime3's version of it.
    if let Some(u) = uncaught {
        eprintln!("{}", u.line());
    }
    if let Some(p) = effects_log {
        if let Err(e) = std::fs::write(&p, to_jsonl(&effects, &outcome)) {
            eprintln!("partytime3: {}: {e}", p.display());
        }
    }
    let code = match outcome {
        Outcome::Exit(n) => n as u8,
        Outcome::Timeout => 1,
    };
    println!(
        "partytime3: {} statements sent, {} effects, exit {code}",
        sink.sent,
        effects.len()
    );
    ExitCode::from(code)
}

fn replay(args: &[String]) -> ExitCode {
    let usage = || {
        eprintln!("usage: partytime3 replay <caseDir> [--out <file>] [--conf <global.conf>]");
        ExitCode::from(2)
    };
    let Some(dir) = args.first() else {
        return usage();
    };
    let (mut out, mut conf) = (None, None);
    let mut opts = args[1..].iter();
    while let Some(opt) = opts.next() {
        let slot = match opt.as_str() {
            "--out" => &mut out,
            "--conf" => &mut conf,
            _ => return usage(),
        };
        match opts.next() {
            Some(v) => *slot = Some(PathBuf::from(v)),
            None => return usage(),
        }
    }
    let conf = conf.unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_CONF));
    if !conf.is_file() {
        eprintln!("partytime3: no config file {}", conf.display());
        return ExitCode::from(2);
    }
    let result = load_case(Path::new(dir)).and_then(|case| replay_case_jsonl(&case, &conf, &std::env::temp_dir()));
    match result {
        Ok(text) => {
            if let Some(out) = out {
                if let Err(e) = std::fs::write(&out, text) {
                    eprintln!("partytime3: {}: {e}", out.display());
                    return ExitCode::from(2);
                }
            } else {
                print!("{text}");
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("partytime3: {e}");
            ExitCode::from(2)
        }
    }
}
