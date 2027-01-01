//! partytime2.js's top level: argv, global.conf, the feed-file listings, the error and unchanged UPDATEs,
//! the feed-list SELECT, the per-feed loop (`feed.rs`), and the 3-second interval that flushes the child
//! batches and exits.
//!
//! Timing model (partytime2's event loop): every statement is recorded when issued; its reply is chosen then and its
//! callback runs later, after everything issued before it, in issue order. So the whole feed loop issues its
//! statements before any item INSERT callback runs, and callbacks add child rows in issue order. The
//! interval only acts once no callback is pending: it flushes the batches, and on the next tick (or at once
//! when there was nothing to flush) removes drinks.txt and exits 0. A throw anywhere exits 1 at that point.
//! A feed-list SELECT that never answers ends the connection and exits 1 after 240 ticks; any other
//! unanswered statement keeps the loop waiting forever (`Outcome::Timeout`).

use std::collections::VecDeque;
use std::time::Duration;

use crate::config::ini_decode;
use crate::emit::batches::Batches;
use crate::emit::effects::{Effect, Outcome};
use crate::emit::sink::{Reply, Sink};
use crate::emit::sqlstring::format;
use crate::emit::statements;
use crate::ingest::listing::{
    feed_error_file_listing, feed_file_ids, feed_file_listing, feed_file_parse_names, feed_unchanged_file_listing,
};
use crate::jscompat::convert::to_js_string;
use crate::jscompat::hash;
use crate::jscompat::number::to_string;
use crate::jscompat::ops::{loose_eq, path, prop};
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsError, JsValue};
use crate::model::{ItemChildren, Stop};
use crate::sys::Fs;

pub const FEED_FILE_DIRECTORY: &str = "/opt/aggrivator/feeds";
pub const GLOBAL_CONF: &str = "/opt/api.podcastindex.org/conf/global.conf";
pub const DRINKS: &str = "/opt/aggrivator/drinks.txt";
/// `maxRowsToReturn`.
pub const MAX_ROWS_TO_RETURN: u32 = 1000;

/// A statement waiting for its callback: answered when issued (scripted replies), or not yet sent (a live
/// connection sends it when its turn comes).
#[derive(Debug)]
enum Queued {
    Answered(Reply),
    Unsent(JsString),
}

/// A queued statement: its reply or text, its callback, the index of its `Effect::Sql` (for the uncaught report),
/// and which attempt this is (1 = the original; D-001 re-issues a lock-error failure up to `RETRY_ATTEMPTS`).
#[derive(Debug)]
struct Pending {
    queued: Queued,
    cont: Cont,
    at: usize,
    attempt: u8,
}

/// D-001: how many times in all a statement answered with ER_LOCK_DEADLOCK or ER_LOCK_WAIT_TIMEOUT is sent.
pub const RETRY_ATTEMPTS: u8 = 3;
/// D-001: the production wait before the second and the third attempt. Replays never wait.
const RETRY_DELAYS: [Duration; 2] = [Duration::from_millis(100), Duration::from_secs(1)];

/// D-001: how long production waits before re-sending attempt `attempt + 1` (`attempt` is 1 for the original).
/// Replays and tests (`Clock::Frozen`, `Clock::Stepping`) never wait.
pub fn retry_delay(clock: Clock, attempt: u8) -> Option<Duration> {
    match clock {
        Clock::Wall => RETRY_DELAYS.get(usize::from(attempt.saturating_sub(1))).copied(),
        Clock::Frozen | Clock::Stepping { .. } => None,
    }
}

/// D-001: the two mysqljs codes MySQL itself asks the client to retry ("try restarting transaction").
fn is_retryable(code: &JsValue) -> bool {
    loose_eq(code, &JsValue::str("ER_LOCK_DEADLOCK")) || loose_eq(code, &JsValue::str("ER_LOCK_WAIT_TIMEOUT"))
}

/// D-002: a server verdict on the rows of a flush batch, by mysqljs code (the live sink names the errnos it knows and
/// writes the rest as `ER_<errno>`; both spellings count). An allow-list, not a deny-list: a code outside it ends
/// the run as before, so a table-wide failure (a revoked grant, a full table, a renamed column, a dropped table, a
/// parse error, a connection the server closed after 1153) still shows up as unfinished runs instead of a flood of
/// dropped-row lines behind exit 0. Lock codes are D-001's; duplicates are tolerated as always.
pub fn splits_on(code: &JsValue) -> bool {
    matches!(
        to_js_string(code).to_utf8_lossy().as_ref(),
        "ER_DATA_TOO_LONG" | "ER_1406"                          // 1406 value longer than the column
            | "ER_1452"                                        // 1452 no parent row (the item was purged)
            | "ER_TRUNCATED_WRONG_VALUE_FOR_FIELD" | "ER_1366" // 1366 a code point the column cannot hold
            | "ER_WARN_DATA_OUT_OF_RANGE" | "ER_1264"          // 1264 number out of range
            | "ER_1048"                                        // 1048 NULL into a NOT NULL column
            | "ER_1292"                                        // 1292 wrong value for the column type
            | "ER_1265"                                        // 1265 data truncated
            | "ER_3819" // 3819 CHECK constraint violated
    )
}

/// " after 1 retry" / " after N retries" for an attempt number (1 = the original), "" for the first attempt.
fn retries_suffix(attempt: u8) -> String {
    match attempt {
        1 => String::new(),
        2 => " after 1 retry".to_string(),
        n => format!(" after {} retries", n - 1),
    }
}

/// What a pending statement's callback does.
#[derive(Debug)]
pub(crate) enum Cont {
    ErrorFeed,
    Unchanged,
    Select,
    Purge,
    ItemInsert(ItemChildren),
    /// Feed UPDATE, error-path UPDATE, markFeedAsUnparseable, markFeedAsOversized: throw on error.
    FeedRow,
    Flush(usize),
    /// D-002: one row of a split flush batch, issued alone (`index` is 1-based, `of` the batch's row count).
    FlushRow {
        batch: usize,
        index: usize,
        of: usize,
    },
}

impl Cont {
    fn name(&self) -> &'static str {
        match self {
            Cont::ErrorFeed => "ErrorFeed",
            Cont::Unchanged => "Unchanged",
            Cont::Select => "Select",
            Cont::Purge => "Purge",
            Cont::ItemInsert(_) => "ItemInsert",
            Cont::FeedRow => "FeedRow",
            // A row statement is the flush, one row of it: log analysis keys stderr lines by callback.
            Cont::Flush(_) | Cont::FlushRow { .. } => "Flush",
        }
    }
}

/// Where `Date.now()` and zero-argument `new Date()` come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Clock {
    /// Every read is `Env::now_ms` (replays: the oracle freezes Date).
    Frozen,
    /// The system clock, read where partytime2 reads it (production).
    Wall,
    /// Tests: each read is `step_ms` later than the one before.
    Stepping { start_ms: f64, step_ms: f64 },
}

/// The inputs of one run.
pub struct Env {
    /// Where `/opt/...` and `/tmp/...` live (`/` in production).
    pub root: std::path::PathBuf,
    /// The clock: `Date.now()` and `new Date()` for the whole run.
    pub now_ms: f64,
    /// `process.argv.slice(2)`.
    pub argv: Vec<String>,
    /// Production: append loggit's lines to the log files named in global.conf (replays write none; the log
    /// is not an effect).
    pub logs: bool,
    /// The clock of every `Date.now()` after the start (`timestarted` and `monthago` stay `now_ms`).
    pub clock: Clock,
}

pub struct Run<'a> {
    pub(crate) fs: Fs,
    sink: &'a mut dyn Sink,
    pub(crate) effects: Vec<Effect>,
    /// Statements waiting for their callback, in issue order.
    pending: VecDeque<Pending>,
    pub(crate) dbcalls: i64,
    pub(crate) config: JsValue,
    pub(crate) now_ms: f64,
    /// `timestarted`.
    pub(crate) timestarted: f64,
    pub(crate) checkone: bool,
    pub(crate) batches: Batches,
    /// `lgCurrentWorkingSize`: UTF-16 length of every body read so far.
    pub(crate) lg_current_working_size: f64,
    still_waiting_for_db: bool,
    /// The sink's connection opened (always, for scripted replies).
    connected: bool,
    logs: bool,
    clock: Clock,
    clock_reads: std::cell::Cell<u32>,
    /// Log-line statistics: `feedcount`, `feedWorkCount`, `totalItemsAdded`, `itemQueriesQueued`.
    pub(crate) feed_count: usize,
    pub(crate) feed_work_count: u64,
    total_items_added: f64,
    pub(crate) item_queries_queued: u64,
    /// Where the uncaught exception happened, set at the throw site for `run_reporting`.
    throw_context: String,
    throw_server: Option<String>,
    /// The retry (D-001) and split (D-002) notices, in order (`run_with_notices`).
    notices: Vec<Notice>,
}

/// What an uncaught JS exception was and where it happened. Not an effect: partytime2 printed its stack trace to
/// the console and exited 1; partytime3 prints `line()` on stderr and exits 1 (console output is outside the
/// parity contract).
#[derive(Clone, Debug, PartialEq)]
pub struct Uncaught {
    pub error: JsError,
    /// "while processing feed <id> <url>" or "in the <callback> callback for: <statement, clipped>"; empty when
    /// the throw came from outside any callback (the synchronous script: a missing config key, a listing error).
    pub context: String,
    /// The MySQL server's errno and message behind a thrown error code, when the sink kept them.
    pub server: Option<String>,
}

impl Uncaught {
    /// One line for stderr: control characters from a feed url or a server message become spaces, so a
    /// line-oriented log wrapper can timestamp each message.
    pub fn line(&self) -> String {
        let mut out = format!("partytime3: uncaught {}: {}", self.error.name, self.error.message);
        if !self.context.is_empty() {
            out.push(' ');
            out.push_str(&self.context);
        }
        if let Some(server) = &self.server {
            out.push_str(&format!(" [server: {server}]"));
        }
        one_line(out)
    }
}

/// D-001: a statement re-issued after a lock error. Not an effect; production prints `line()` on stderr at the
/// moment of the retry (console output is outside the parity contract).
#[derive(Clone, Debug, PartialEq)]
pub struct Retry {
    /// 1 for the first retry (second attempt), 2 for the second.
    pub attempt: u8,
    /// The number of retries allowed (`RETRY_ATTEMPTS - 1`).
    pub of: u8,
    /// The mysqljs code the failed attempt returned.
    pub code: String,
    /// "in the <callback> callback for: <statement, clipped>".
    pub context: String,
    /// The MySQL server's errno and message behind the failed attempt, when the sink kept them.
    pub server: Option<String>,
}

impl Retry {
    pub fn line(&self) -> String {
        let mut out = format!(
            "partytime3: retry {}/{} after {} {}",
            self.attempt, self.of, self.code, self.context
        );
        if let Some(server) = &self.server {
            out.push_str(&format!(" [server: {server}]"));
        }
        one_line(out)
    }
}

/// D-002: a flush batch the server rejected for its rows, re-issued one row per statement. Not an effect;
/// production prints `line()` on stderr at the moment of the split.
#[derive(Clone, Debug, PartialEq)]
pub struct Split {
    pub table: String,
    pub rows: usize,
    /// The mysqljs code the batch returned.
    pub code: String,
    /// "in the Flush callback for: <batch statement, clipped>[ after N retries]".
    pub context: String,
    pub server: Option<String>,
}

impl Split {
    pub fn line(&self) -> String {
        let mut out = format!(
            "partytime3: split the {} batch ({} rows) after {} {}",
            self.table, self.rows, self.code, self.context
        );
        if let Some(server) = &self.server {
            out.push_str(&format!(" [server: {server}]"));
        }
        one_line(out)
    }
}

/// D-002: one row of a flush batch the server rejected on its own; it is gone. Not an effect; production prints
/// `line()` on stderr when the row's reply arrives.
#[derive(Clone, Debug, PartialEq)]
pub struct Dropped {
    /// 1-based row number within the batch, and the batch's row count.
    pub index: usize,
    pub of: usize,
    pub table: String,
    pub code: String,
    /// The single-row statement, clipped.
    pub statement: String,
    pub server: Option<String>,
}

impl Dropped {
    pub fn line(&self) -> String {
        let mut out = format!(
            "partytime3: dropped row {}/{} of the {} batch after {}: {}",
            self.index, self.of, self.table, self.code, self.statement
        );
        if let Some(server) = &self.server {
            out.push_str(&format!(" [server: {server}]"));
        }
        one_line(out)
    }
}

/// Everything a run says on stderr besides the uncaught report, in order: D-001 retries, D-002 splits and dropped
/// rows. `run_with_notices` hands them back so tests can pin their construction.
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Retry(Retry),
    Split(Split),
    Dropped(Dropped),
}

/// Control characters become spaces: stderr is one line per message so a line-oriented log wrapper can timestamp it.
fn one_line(s: String) -> String {
    s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect()
}

/// Runs partytime2 once: the effects in order, and how the run ended.
pub fn run(env: &Env, sink: &mut dyn Sink) -> (Vec<Effect>, Outcome) {
    let (effects, outcome, _) = run_reporting(env, sink);
    (effects, outcome)
}

/// `run`, plus what was thrown when the run ended in an uncaught exception.
pub fn run_reporting(env: &Env, sink: &mut dyn Sink) -> (Vec<Effect>, Outcome, Option<Uncaught>) {
    let (effects, outcome, uncaught, _) = run_with_notices(env, sink);
    (effects, outcome, uncaught)
}

/// `run_reporting`, plus every notice the run printed (or would have printed in production), in order.
pub fn run_with_notices(env: &Env, sink: &mut dyn Sink) -> (Vec<Effect>, Outcome, Option<Uncaught>, Vec<Notice>) {
    let mut r = Run {
        fs: Fs::new(env.root.clone()),
        sink,
        effects: Vec::new(),
        pending: VecDeque::new(),
        dbcalls: 0,
        config: JsValue::Undefined,
        now_ms: env.now_ms,
        timestarted: (env.now_ms / 1000.0).floor(),
        checkone: false,
        batches: Batches::new(),
        lg_current_working_size: 0.0,
        still_waiting_for_db: true,
        connected: true,
        logs: env.logs,
        clock: env.clock,
        clock_reads: std::cell::Cell::new(0),
        feed_count: 0,
        feed_work_count: 0,
        total_items_added: 0.0,
        item_queries_queued: 0,
        throw_context: String::new(),
        throw_server: None,
        notices: Vec::new(),
    };
    let (outcome, uncaught) = match r.script(&env.argv).and_then(|()| r.event_loop()) {
        Ok(o) => (o, None),
        Err(Stop::Throw(error)) => (
            Outcome::Exit(1),
            Some(Uncaught {
                error,
                context: std::mem::take(&mut r.throw_context),
                server: r.throw_server.take(),
            }),
        ),
    };
    (r.effects, outcome, uncaught, r.notices)
}

/// The first `max` characters of a statement, for the uncaught report.
fn clip(text: &JsString, max: usize) -> String {
    let s = text.to_utf8_lossy();
    if s.chars().count() <= max {
        s.into_owned()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

fn throw(e: std::io::Error) -> Stop {
    Stop::Throw(JsError {
        name: "Error",
        message: e.to_string(),
    })
}

impl Run<'_> {
    /// `config.a.b` stringified as the JS concatenates it (a missing section throws).
    pub(crate) fn conf(&self, section: &str, key: &str) -> Result<String, Stop> {
        Ok(to_js_string(path(&self.config, &[section, key])?)
            .to_utf8_lossy()
            .into_owned())
    }

    /// `loggit(lognum, message)`: the config reads it makes (they throw like the JS), then, in production, the
    /// line appended to its log file: `[<toLocaleString>] [LOCAL] (<program>) <message>` (the log itself is not
    /// an effect; the message is built only when it is written).
    pub(crate) fn loggit(&self, lognum: u32, message: impl FnOnce(&Self) -> String) -> Result<(), Stop> {
        path(&self.config, &["folders", "cg_log"])?;
        let key = match lognum {
            2 => "cg_errlog",
            _ => "cg_dbglog",
        };
        path(&self.config, &["logging", key])?;
        if self.logs {
            self.write_log(key, &message(self));
        }
        Ok(())
    }

    /// Appends one loggit line; a log that cannot be written is skipped (it is never an effect).
    fn write_log(&self, key: &str, message: &str) {
        use std::io::Write;
        let (Ok(dir), Ok(file)) = (self.conf("folders", "cg_log"), self.conf("logging", key)) else {
            return;
        };
        let now = self.clock_ms();
        let program = std::env::current_exe().map_or_else(|_| "partytime3".to_string(), |p| p.display().to_string());
        let line = format!(
            "[{}] [LOCAL] ({program}) {message}\n",
            crate::jscompat::v8date::to_locale_string_en_us(now)
        );
        let p = self.fs.map(&format!("/opt/api.podcastindex.org/{dir}/{file}"));
        if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).open(p) {
            let _ = f.write_all(line.as_bytes());
        }
    }

    /// `Math.floor(new Date() / 1000) - timestarted` (log lines only).
    fn seconds_running(&self) -> i64 {
        self.now_secs() as i64 - self.timestarted as i64
    }

    fn progress(&self, finished: bool) -> String {
        format!(
            "DEBUG: Partytime {} running. Processed: [{}] items in: [{}] feeds in: [{}] seconds{}",
            if finished { "finished" } else { "still" },
            to_string(self.total_items_added),
            self.feed_work_count,
            self.seconds_running(),
            if finished { "." } else { " so far." }
        )
    }

    /// `Math.floor(Date.now() / 1000)`: frozen in replays; in production the wall clock at the moment of the call,
    /// as partytime2 reads it (the parse can take a while, and the item value row's `createdon` is read in the item
    /// INSERT's callback).
    pub(crate) fn now_secs(&self) -> f64 {
        (self.clock_ms() / 1000.0).floor()
    }

    /// `Date.now()` from the run's clock.
    fn clock_ms(&self) -> f64 {
        match self.clock {
            Clock::Frozen => self.now_ms,
            Clock::Wall => std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(self.now_ms, |d| d.as_millis() as f64),
            Clock::Stepping { start_ms, step_ms } => {
                let n = self.clock_reads.get();
                self.clock_reads.set(n + 1);
                start_ms + step_ms * f64::from(n + 1)
            }
        }
    }

    /// `dbcalls++; connection.query(sql, binds, cb)`: records the formatted SQL and queues the callback.
    pub(crate) fn query(&mut self, sql: &str, binds: Option<Vec<JsValue>>, cont: Cont) {
        let text = format(sql, &binds.map_or(JsValue::Undefined, JsValue::Arr));
        self.effects.push(Effect::Sql(text.clone()));
        let at = self.effects.len() - 1;
        self.dbcalls += 1;
        if self.sink.one_at_a_time() {
            self.pending.push_back(Pending {
                queued: Queued::Unsent(text),
                cont,
                at,
                attempt: 1,
            });
            return;
        }
        match self.sink.query(&text) {
            Reply::Hang => {}
            reply => self.pending.push_back(Pending {
                queued: Queued::Answered(reply),
                cont,
                at,
                attempt: 1,
            }),
        }
    }

    /// D-001: re-issues the statement whose attempt just failed with a lock error. The same text becomes a new
    /// `Effect::Sql` (the effects stream records every issue) and goes to the head of the queue with the same
    /// callback, so it is the next statement sent; `dbcalls` keeps the original increment. Production waits first
    /// and says so on stderr; replays do neither.
    /// The `Effect::Sql` text at index `at` (every pending statement has one).
    fn text_at(&self, at: usize) -> JsString {
        match self.effects.get(at) {
            Some(Effect::Sql(q)) => q.clone(),
            _ => unreachable!("every pending statement has its Effect::Sql"),
        }
    }

    /// D-002: the flush batch `b`, answered with a splittable code, is re-issued one row per statement (a one-row
    /// batch is dropped outright). Releases the batch's `dbcalls`; each row statement takes its own.
    fn split(&mut self, b: usize, at: usize, attempt: u8, code: &JsValue) {
        let n = self.batches.list[b].len();
        self.dbcalls -= 1;
        if n == 1 {
            self.drop_row(b, 1, 1, at, code);
            self.batches.list[b].clear();
            return;
        }
        let report = Split {
            table: self.batches.list[b].table.to_string(),
            rows: n,
            code: to_js_string(code).to_utf8_lossy().into_owned(),
            context: format!(
                "in the Flush callback for: {}{}",
                clip(&self.text_at(at), 160),
                retries_suffix(attempt)
            ),
            server: self.sink.last_error_detail(),
        };
        if self.logs {
            eprintln!("{}", report.line());
        }
        self.notices.push(Notice::Split(report));
        let rows: Vec<(String, Option<Vec<JsValue>>)> = (0..n)
            .map(|i| (self.batches.list[b].row_statement(i), self.batches.list[b].row_binds(i)))
            .collect();
        self.batches.list[b].clear();
        for (i, (sql, binds)) in rows.into_iter().enumerate() {
            self.query(
                &sql,
                binds,
                Cont::FlushRow {
                    batch: b,
                    index: i + 1,
                    of: n,
                },
            );
        }
    }

    /// D-002: row `index` of batch `b` was rejected on its own; it is gone. The notice only: the caller settles
    /// `dbcalls` (the batch's in `split`, the row statement's in the event loop).
    fn drop_row(&mut self, b: usize, index: usize, of: usize, at: usize, code: &JsValue) {
        let report = Dropped {
            index,
            of,
            table: self.batches.list[b].table.to_string(),
            code: to_js_string(code).to_utf8_lossy().into_owned(),
            statement: clip(&self.text_at(at), 160),
            server: self.sink.last_error_detail(),
        };
        if self.logs {
            eprintln!("{}", report.line());
        }
        self.notices.push(Notice::Dropped(report));
    }

    fn retry(&mut self, cont: Cont, at: usize, attempt: u8, code: &JsValue) {
        let text = self.text_at(at);
        let report = Retry {
            attempt,
            of: RETRY_ATTEMPTS - 1,
            code: to_js_string(code).to_utf8_lossy().into_owned(),
            context: format!("in the {} callback for: {}", cont.name(), clip(&text, 160)),
            server: self.sink.last_error_detail(),
        };
        if self.logs {
            eprintln!("{}", report.line());
        }
        self.notices.push(Notice::Retry(report));
        if let Some(wait) = retry_delay(self.clock, attempt) {
            std::thread::sleep(wait);
        }
        self.effects.push(Effect::Sql(text.clone()));
        let at = self.effects.len() - 1;
        self.pending.push_front(Pending {
            queued: Queued::Unsent(text),
            cont,
            at,
            attempt: attempt + 1,
        });
    }

    /// `fs.unlinkSync(p)` inside a try/catch: the result is recorded either way.
    pub(crate) fn unlink(&mut self, p: &str) -> bool {
        let ok = self.fs.unlink(p).is_ok();
        self.effects.push(Effect::Unlink {
            path: p.to_string(),
            ok,
        });
        ok
    }

    /// `deleteFeedFile(id, status)`.
    pub(crate) fn delete_feed_file(&mut self, id: &JsValue, status: &str) {
        let p = format!(
            "/opt/aggrivator/feeds/{}_{status}.txt",
            to_js_string(id).to_utf8_lossy()
        );
        self.unlink(&p);
    }

    fn script(&mut self, argv: &[String]) -> Result<(), Stop> {
        let (mut checkall, mut ckoneurl) = (false, String::new());
        for val in argv {
            if val == "checkall" || val == "checkdead" {
                checkall = true;
            }
            if !checkall && val.contains("http") {
                ckoneurl = val.clone();
                self.checkone = true;
            }
        }

        let text = self.fs.read(GLOBAL_CONF).map_err(throw)?;
        self.config = ini_decode(&String::from_utf8_lossy(&text));
        self.loggit(3, |_| "DEBUG: It's party time!".to_string())?;
        for key in ["cg_dbhost", "cg_dbuser", "cg_dbpass", "cg_dbname"] {
            path(&self.config, &["database", key])?;
        }
        let database = path(&self.config, &["database"])?.clone();
        self.connected = self.sink.connect(&database);

        let files = self.fs.read_dir(FEED_FILE_DIRECTORY).map_err(throw)?;
        let feed_files = feed_file_listing(&files);
        let feed_ids = feed_file_ids(&feed_files);
        let mut clause = feed_ids
            .iter()
            .map(|id| format!("feeds.id = {id}"))
            .collect::<Vec<_>>()
            .join(" OR ");
        clause = format!("({clause})");

        let files = self.fs.read_dir(FEED_FILE_DIRECTORY).map_err(throw)?;
        let error_feeds = feed_file_parse_names(&feed_error_file_listing(&files));
        let now = self.now_secs();
        for f in &error_feeds {
            self.delete_feed_file(
                &JsValue::Num(f.id),
                &to_js_string(&JsValue::Num(f.status)).to_utf8_lossy(),
            );
            let sql = statements::error_feed_update(&self.conf("tables", "cg_table_newsfeeds")?);
            self.query(
                &sql,
                Some(vec![JsValue::Num(now), JsValue::Num(f.status), JsValue::Num(f.id)]),
                Cont::ErrorFeed,
            );
        }

        let files = self.fs.read_dir(FEED_FILE_DIRECTORY).map_err(throw)?;
        let unchanged = feed_file_parse_names(&feed_unchanged_file_listing(&files));
        if !unchanged.is_empty() {
            let mut binds = vec![JsValue::Num(now)];
            for f in &unchanged {
                self.delete_feed_file(
                    &JsValue::Num(f.id),
                    &to_js_string(&JsValue::Num(f.status)).to_utf8_lossy(),
                );
                binds.push(JsValue::Num(f.id));
            }
            let clause = format!(" ( {} ) ", vec![" id=? "; unchanged.len()].join(" OR "));
            let sql = statements::unchanged_update(&self.conf("tables", "cg_table_newsfeeds")?, &clause);
            self.query(&sql, Some(binds), Cont::Unchanged);
        }

        if feed_ids.is_empty() {
            clause = " TRUE=FALSE ".to_string();
        }
        let table = self.conf("tables", "cg_table_newsfeeds")?;
        let sql = if self.checkone {
            statements::select_checkone(&table, &ckoneurl, MAX_ROWS_TO_RETURN)
        } else {
            statements::select_feed_list(&table, &clause, MAX_ROWS_TO_RETURN)
        };
        self.query(&sql, None, Cont::Select);
        // `dbcalls--` right after issuing: the SELECT never holds up the interval.
        self.dbcalls -= 1;
        Ok(())
    }

    fn callback(&mut self, reply: Reply, cont: Cont) -> Result<(), Stop> {
        let (err, result) = match reply {
            Reply::Err(code) => (Some(code), JsValue::Undefined),
            Reply::Result(r) => (None, r),
            Reply::Hang => unreachable!("hung statements are never queued"),
        };
        let is_dup = |code: &JsValue| loose_eq(code, &JsValue::str("ER_DUP_ENTRY"));
        let db_error = |code: &JsValue| {
            Stop::Throw(JsError {
                name: "Error",
                message: to_js_string(code).to_utf8_lossy().into_owned(),
            })
        };
        match cont {
            Cont::ErrorFeed | Cont::FeedRow => {
                if let Some(code) = err {
                    return Err(db_error(&code));
                }
            }
            Cont::Unchanged => {
                if let Some(code) = err {
                    return Err(db_error(&code));
                }
                // The "affected 0 rows" log line reads `feed.url`, and no `feed` is in scope there.
                if prop(&result, "affectedRows")? == &JsValue::Num(0.0) {
                    return Err(Stop::reference_error("feed"));
                }
            }
            Cont::Purge => {
                if err.is_some() {
                    // `return reject(err)`: there is no `reject`.
                    return Err(Stop::reference_error("reject"));
                }
            }
            Cont::Select => {
                self.still_waiting_for_db = false;
                if let Some(code) = err {
                    return Err(db_error(&code));
                }
                self.loggit(3, |_| {
                    let n = match &result {
                        JsValue::Arr(rows) => rows.len().to_string(),
                        other => to_js_string(prop(other, "length").unwrap_or(&JsValue::Undefined))
                            .to_utf8_lossy()
                            .into_owned(),
                    };
                    format!("Pulled [{n}] feed bodies to parse...")
                })?;
                self.feed_loop(&result)?;
                self.loggit(3, |r| {
                    format!(
                        "MEMORY AFTER PARSE LOOP: heapUsed [{}] rss [{}] feeds [{}] completed [{}] item queries queued [{}] bytes read [{}]",
                        convert_bytes(0.0),
                        convert_bytes(crate::sys::rss_bytes()),
                        r.feed_count,
                        r.feed_work_count,
                        r.item_queries_queued,
                        to_string(r.lg_current_working_size)
                    )
                })?;
                // No `dbcalls--` here: it was taken back when the SELECT was issued.
                return Ok(());
            }
            Cont::ItemInsert(children) => {
                if let Some(code) = &err {
                    if !is_dup(code) {
                        return Err(db_error(code));
                    }
                }
                if !matches!(result, JsValue::Undefined) {
                    if let Ok(JsValue::Num(n)) = prop(&result, "affectedRows") {
                        if *n > 0.0 {
                            self.total_items_added += n;
                        }
                    }
                    let item_id = prop(&result, "insertId")?.clone();
                    if !matches!(item_id, JsValue::Undefined) {
                        self.add_child_rows(&item_id, &children);
                    }
                }
            }
            Cont::Flush(batch) => {
                if let Some(code) = &err {
                    if !is_dup(code) {
                        return Err(db_error(code));
                    }
                }
                self.batches.get_mut(batch).clear();
            }
            // A splittable code never reaches here (the event loop dropped the row); a lock code only after D-001's
            // attempts; a connection code at once: both end the run as a batch's would.
            Cont::FlushRow { .. } => {
                if let Some(code) = &err {
                    if !is_dup(code) {
                        return Err(db_error(code));
                    }
                }
            }
        }
        self.dbcalls -= 1;
        Ok(())
    }

    /// The item INSERT callback's child rows, in the JS order, keyed by the reply's `insertId`.
    fn add_child_rows(&mut self, item_id: &JsValue, children: &ItemChildren) {
        for (batch, values) in &children.rows {
            let mut row = vec![item_id.clone()];
            row.extend(values.iter().cloned());
            if *batch == crate::emit::batches::id::VALUE_ITEM {
                // `createdon`: `Math.floor(Date.now() / 1000)` in this callback, not when the item was parsed.
                if let Some(last) = row.last_mut() {
                    *last = JsValue::Num(self.now_secs());
                }
            }
            self.batches.get_mut(*batch).push_values(row);
        }
    }

    /// `for (var row in rows)`: array elements, or an object's property values.
    fn feed_loop(&mut self, rows: &JsValue) -> Result<(), Stop> {
        let list: Vec<JsValue> = match rows {
            JsValue::Arr(items) => items.clone(),
            JsValue::Obj(o) => o.iter().map(|(_, v)| v.clone()).collect(),
            JsValue::Str(s) => s
                .to_utf16()
                .iter()
                .map(|&u| JsValue::Str(JsString::from_utf16(&[u])))
                .collect(),
            _ => Vec::new(),
        };
        self.feed_count = list.len();
        for feed in &list {
            if let Err(stop) = self.process_feed(feed) {
                let field =
                    |k: &str| prop(feed, k).map_or(String::new(), |v| to_js_string(v).to_utf8_lossy().into_owned());
                self.throw_context = format!("while processing feed {} {}", field("id"), field("url"));
                return Err(stop);
            }
        }
        Ok(())
    }

    fn event_loop(&mut self) -> Result<Outcome, Stop> {
        if !self.connected {
            // `connection.connect(err => { ... process.exit(1) })`: the first callback to run.
            return Ok(Outcome::Exit(1));
        }
        loop {
            while let Some(Pending {
                queued,
                cont,
                at,
                attempt,
            }) = self.pending.pop_front()
            {
                let reply = match queued {
                    Queued::Answered(r) => r,
                    Queued::Unsent(sql) => match self.sink.query(&sql) {
                        Reply::Hang => continue,
                        r => r,
                    },
                };
                if let Reply::Err(code) = &reply {
                    if is_retryable(code) && attempt < RETRY_ATTEMPTS {
                        let code = code.clone();
                        self.retry(cont, at, attempt, &code);
                        continue;
                    }
                    match &cont {
                        Cont::Flush(b) if splits_on(code) => {
                            let (b, code) = (*b, code.clone());
                            self.split(b, at, attempt, &code);
                            continue;
                        }
                        Cont::FlushRow { batch, index, of } if splits_on(code) => {
                            let (b, i, n, code) = (*batch, *index, *of, code.clone());
                            self.drop_row(b, i, n, at, &code);
                            self.dbcalls -= 1;
                            continue;
                        }
                        _ => {}
                    }
                }
                let (kind, was_err) = (cont.name(), matches!(reply, Reply::Err(_)));
                if let Err(stop) = self.callback(reply, cont) {
                    let statement = clip(&self.text_at(at), 160);
                    let retries = retries_suffix(attempt);
                    // The feed loop runs inside the Select callback; a context it set is the more specific one.
                    if self.throw_context.is_empty() {
                        self.throw_context = format!("in the {kind} callback for: {statement}{retries}");
                    }
                    if was_err {
                        self.throw_server = self.sink.last_error_detail();
                    }
                    // mysqljs sends the next queued statement in the sequence's `finally`, after the callback
                    // threw and before the uncaught exception ends the process.
                    if let Some(Pending {
                        queued: Queued::Unsent(next),
                        ..
                    }) = self.pending.front()
                    {
                        let next = next.clone();
                        self.sink.query(&next);
                    }
                    return Err(stop);
                }
            }
            if self.still_waiting_for_db {
                if self.logs {
                    self.write_log(
                        "cg_dbglog",
                        "DEBUG: Error - Partytime is exiting.  The database query never returned a list of feeds.",
                    );
                }
                self.effects.push(Effect::End);
                self.sink.end();
                return Ok(Outcome::Exit(1));
            }
            if self.dbcalls != 0 {
                return Ok(Outcome::Timeout);
            }
            for b in 0..self.batches.list.len() {
                if self.batches.list[b].is_empty() {
                    continue;
                }
                let sql = self.batches.list[b].statement();
                let binds = self.batches.list[b].binds();
                self.query(&sql, binds, Cont::Flush(b));
            }
            if self.dbcalls > 0 && self.logs {
                self.write_log("cg_dbglog", &self.progress(false));
            }
            if self.dbcalls == 0 {
                self.loggit(3, |r| r.progress(true))?;
                self.unlink(DRINKS);
                return Ok(Outcome::Exit(0));
            }
        }
    }

    /// md5 hex of a JS string (UTF-8 of its code points, lone surrogates as U+FFFD).
    pub(crate) fn md5(v: &JsValue) -> JsValue {
        JsValue::str(&hash::md5_hex(&to_js_string(v)))
    }
}

/// partytime2's `convertBytes`: "n/a" for 0, bytes below 1 KB, else one decimal and the unit.
fn convert_bytes(bytes: f64) -> String {
    const SIZES: [&str; 5] = ["Bytes", "KB", "MB", "GB", "TB"];
    if bytes == 0.0 {
        return "n/a".to_string();
    }
    let i = ((bytes.ln() / 1024f64.ln()).floor() as usize).min(SIZES.len() - 1);
    if i == 0 {
        return format!("{} {}", to_string(bytes), SIZES[0]);
    }
    format!("{:.1} {}", bytes / 1024f64.powi(i as i32), SIZES[i])
}
