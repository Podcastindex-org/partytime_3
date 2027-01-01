//! The production sink: partytime2's single mysql connection, live. Each statement is sent when issued and
//! answered before the next (mysqljs 2.18.1 also sends one at a time, in issue order), and the answer is
//! turned into what mysqljs would hand the callback:
//! - an OK packet → `{affectedRows, insertId}` (the only fields partytime2 reads),
//! - rows → an array of objects, values converted as mysqljs `typeCast` does (numbers for integer, float and
//!   decimal columns unless zero-filled, strings for text; NULL → null),
//! - an error → its mysqljs `code` (`ER_DUP_ENTRY`, ...).
//!
//! A connection that cannot be opened (refused, 10 s TCP timeout, refused login) makes the run exit 1 after the
//! synchronous script (mysqljs's connect callback runs first); a connection that fails later answers every
//! statement with a fatal error code, which partytime2's callbacks throw.
//!
//! partytime2's interval gives the feed-list SELECT 240 ticks of 3 s (it exits on the 241st: `connection.end()`,
//! exit 1). Until the SELECT answers, the handshake and every read here wait at most that long from the connect;
//! then the connection stalls, and the run takes partytime2's "never returned" path.

use super::sink::{Reply, Sink};
use crate::jscompat::number::string_to_number;
use crate::jscompat::ops::prop;
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsObject, JsValue};
use crate::mysql::{Column, Connection, Fatal, Options, Response};
use std::time::{Duration, Instant};

/// partytime2's interval exits on the 241st tick while the SELECT has not answered.
const WATCHDOG_TICKS: u32 = 241;
/// mysqljs's `connectTimeout`.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

// Column types (mysqljs lib/protocol/constants/types.js).
const DECIMAL: u8 = 0;
const TINY: u8 = 1;
const SHORT: u8 = 2;
const LONG: u8 = 3;
const FLOAT: u8 = 4;
const DOUBLE: u8 = 5;
const TIMESTAMP: u8 = 7;
const LONGLONG: u8 = 8;
const INT24: u8 = 9;
const DATE: u8 = 10;
const DATETIME: u8 = 12;
const YEAR: u8 = 13;
const NEWDATE: u8 = 14;
const BIT: u8 = 16;
const TIMESTAMP2: u8 = 17;
const DATETIME2: u8 = 18;
const NEWDECIMAL: u8 = 246;
const TINY_BLOB: u8 = 249;
const MEDIUM_BLOB: u8 = 250;
const LONG_BLOB: u8 = 251;
const BLOB: u8 = 252;
const VAR_STRING: u8 = 253;
const STRING: u8 = 254;
const GEOMETRY: u8 = 255;
const ZEROFILL_FLAG: u16 = 0x40;
const BINARY_CHARSET: u16 = 63;

/// What the uncaught report shows for a server error: the errno and the server's own message.
fn server_detail(errno: u16, message: &str) -> String {
    format!("{errno} {}", message.trim())
}

/// mysqljs `err.code` for a server errno (lib/protocol/constants/errors.js); only ER_DUP_ENTRY changes what
/// partytime2 does, the rest only name the thrown error.
fn error_code(errno: u16) -> String {
    match errno {
        1062 => "ER_DUP_ENTRY",
        1064 => "ER_PARSE_ERROR",
        1146 => "ER_NO_SUCH_TABLE",
        1054 => "ER_BAD_FIELD_ERROR",
        1406 => "ER_DATA_TOO_LONG",
        1366 => "ER_TRUNCATED_WRONG_VALUE_FOR_FIELD",
        1264 => "ER_WARN_DATA_OUT_OF_RANGE",
        1213 => "ER_LOCK_DEADLOCK",
        1205 => "ER_LOCK_WAIT_TIMEOUT",
        1153 => "ER_NET_PACKET_TOO_LARGE",
        3024 => "ER_QUERY_TIMEOUT",
        _ => return format!("ER_{errno}"),
    }
    .to_string()
}

/// One column value as mysqljs `typeCast` returns it; `Err` for types partytime2 never selects (Buffer, Date,
/// geometry), which have no `JsValue`.
pub fn cast(column: &Column, raw: Option<&[u8]>) -> Result<JsValue, String> {
    let Some(raw) = raw else {
        return Ok(JsValue::Null);
    };
    let text = || JsValue::Str(JsString::from(String::from_utf8_lossy(raw).into_owned()));
    let unsupported = |what: &str| Err(format!("column {} is {what}: not supported", column.name));
    match column.column_type {
        TIMESTAMP | TIMESTAMP2 | DATE | DATETIME | DATETIME2 | NEWDATE => unsupported("a date (a JS Date)"),
        TINY | SHORT | LONG | INT24 | YEAR | FLOAT | DOUBLE | NEWDECIMAL | LONGLONG | DECIMAL => {
            let s = String::from_utf8_lossy(raw);
            // Zero-filled values keep their text; DECIMAL (0) is not among typeCast's number cases.
            if (column.flags & ZEROFILL_FLAG != 0 && s.starts_with('0')) || column.column_type == DECIMAL {
                Ok(text())
            } else {
                Ok(JsValue::Num(string_to_number(&s)))
            }
        }
        BIT => unsupported("BIT (a Buffer)"),
        STRING | VAR_STRING | TINY_BLOB | MEDIUM_BLOB | LONG_BLOB | BLOB if column.charset == BINARY_CHARSET => {
            unsupported("binary (a Buffer)")
        }
        GEOMETRY => unsupported("GEOMETRY"),
        _ => Ok(text()),
    }
}

/// A result set as mysqljs RowDataPackets: `row[field.name] = value` in column order.
pub fn rows_value(columns: &[Column], rows: &[Vec<Option<Vec<u8>>>]) -> Result<JsValue, String> {
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        let mut o = JsObject::new();
        for (c, v) in columns.iter().zip(row) {
            o.set(JsString::from(c.name.as_str()), cast(c, v.as_deref())?);
        }
        out.push(JsValue::Obj(o));
    }
    Ok(JsValue::Arr(out))
}

enum State {
    NotConnected,
    Open(Connection),
    /// The connect failed: the run exits 1 once the synchronous script is done.
    ConnectFailed(String),
    /// The connection broke after it was open: every statement gets this code.
    Broken(String),
    /// The server did not answer before the feed-list SELECT's deadline: no statement is ever answered.
    Stalled,
}

pub struct MySqlSink {
    port: u16,
    /// "<errno> <message>" of the last server error, for `Uncaught::server`.
    last_server_error: Option<String>,
    /// Until the feed-list SELECT answers: when partytime2's watchdog would give up.
    deadline: Option<Instant>,
    tick: Duration,
    state: State,
    /// Statements sent, for the progress output.
    pub sent: usize,
}

impl MySqlSink {
    /// `port`: mysqljs's default 3306 (partytime2 passes none); tests point it at a scratch server. `tick_ms`:
    /// partytime2's interval, 3000 (tests match the oracle's shorter one).
    pub fn new(port: u16, tick_ms: u64) -> MySqlSink {
        MySqlSink {
            port,
            last_server_error: None,
            deadline: None,
            tick: Duration::from_millis(tick_ms),
            state: State::NotConnected,
            sent: 0,
        }
    }

    fn stall(&mut self) -> Reply {
        eprintln!("partytime3: the database did not answer before partytime2's watchdog would give up");
        self.state = State::Stalled;
        Reply::Hang
    }

    pub fn connect_error(&self) -> Option<&str> {
        match &self.state {
            State::ConnectFailed(m) => Some(m),
            _ => None,
        }
    }
}

fn conf_str(database: &JsValue, key: &str) -> String {
    match prop(database, key) {
        Ok(v @ JsValue::Str(_)) => v.as_js_str().unwrap().to_utf8_lossy().into_owned(),
        Ok(JsValue::Num(n)) => crate::jscompat::number::to_string(*n),
        Ok(JsValue::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

impl Sink for MySqlSink {
    fn connect(&mut self, database: &JsValue) -> bool {
        let o = Options {
            host: conf_str(database, "cg_dbhost"),
            port: self.port,
            user: conf_str(database, "cg_dbuser"),
            password: conf_str(database, "cg_dbpass"),
            database: conf_str(database, "cg_dbname"),
        };
        let deadline = Instant::now() + self.tick * WATCHDOG_TICKS;
        self.deadline = Some(deadline);
        self.state = match Connection::open(&o, CONNECT_TIMEOUT) {
            Err(e) => State::ConnectFailed(e.to_string()),
            Ok(mut c) => {
                let shaken = c
                    .set_read_timeout(Some(deadline.saturating_duration_since(Instant::now())))
                    .and_then(|()| c.handshake(&o));
                match shaken {
                    Ok(()) => State::Open(c),
                    // mysqljs queues the statements behind the handshake; the watchdog ends the run.
                    Err(e) if e.is_timeout() => State::Stalled,
                    Err(e) => State::ConnectFailed(e.to_string()),
                }
            }
        };
        !matches!(self.state, State::ConnectFailed(_))
    }

    fn query(&mut self, sql: &JsString) -> Reply {
        // The detail belongs to the reply handed back by this call only (a tolerated ER_DUP_ENTRY must not show
        // up beside a later connection loss).
        self.last_server_error = None;
        let conn = match &mut self.state {
            State::Open(c) => c,
            State::Broken(code) => return Reply::Err(JsValue::str(code)),
            // mysqljs queues statements until the handshake; a failed connect ends the run first.
            State::NotConnected | State::ConnectFailed(_) | State::Stalled => return Reply::Hang,
        };
        if let Some(deadline) = self.deadline {
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() || conn.set_read_timeout(Some(left)).is_err() {
                return self.stall();
            }
        }
        self.sent += 1;
        let answer = conn.query(sql.to_utf8_lossy().as_bytes());
        if self.deadline.is_some() && matches!(answer, Ok(Response::Rows { .. })) {
            // The feed-list SELECT answered: from here partytime2 waits as long as it takes.
            self.deadline = None;
            let _ = conn.set_read_timeout(None);
        }
        match answer {
            Ok(Response::Ok {
                affected_rows,
                insert_id,
                ..
            }) => {
                let mut o = JsObject::new();
                o.set(JsString::from("affectedRows"), JsValue::Num(affected_rows as f64));
                o.set(JsString::from("insertId"), JsValue::Num(insert_id as f64));
                Reply::Result(JsValue::Obj(o))
            }
            Ok(Response::Rows { columns, rows }) => match rows_value(&columns, &rows) {
                Ok(v) => Reply::Result(v),
                Err(m) => {
                    eprintln!("partytime3: {m}");
                    Reply::Err(JsValue::str("PT3_UNSUPPORTED_COLUMN"))
                }
            },
            Ok(Response::Err { errno, message, .. }) => {
                self.last_server_error = Some(server_detail(errno, &message));
                Reply::Err(JsValue::Str(JsString::from(error_code(errno))))
            }
            Err(e) if e.is_timeout() && self.deadline.is_some() => self.stall(),
            Err(e) => {
                let code = match e {
                    Fatal::Io(_) => "PROTOCOL_CONNECTION_LOST",
                    _ => "PROTOCOL_PACKETS_OUT_OF_ORDER",
                };
                eprintln!("partytime3: the database connection failed: {e}");
                self.state = State::Broken(code.to_string());
                Reply::Err(JsValue::str(code))
            }
        }
    }

    fn one_at_a_time(&self) -> bool {
        true
    }
    fn last_error_detail(&self) -> Option<String> {
        self.last_server_error.clone()
    }

    fn end(&mut self) {
        if let State::Open(c) = std::mem::replace(&mut self.state, State::NotConnected) {
            c.quit();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn col(column_type: u8, charset: u16, flags: u16) -> Column {
        Column {
            name: "c".into(),
            charset,
            column_type,
            flags,
        }
    }

    #[test]
    fn values_are_cast_as_mysqljs_does() {
        let n = |t| cast(&col(t, 63, 0), Some(b"42")).unwrap();
        for t in [TINY, SHORT, LONG, INT24, YEAR, FLOAT, DOUBLE, LONGLONG, NEWDECIMAL] {
            assert_eq!(n(t), JsValue::Num(42.0), "type {t}");
        }
        assert_eq!(
            cast(&col(LONGLONG, 63, 0), Some(b"9007199254740993")).unwrap(),
            JsValue::Num(9007199254740992.0)
        );
        assert_eq!(
            cast(&col(LONG, 63, ZEROFILL_FLAG), Some(b"007")).unwrap(),
            JsValue::str("007")
        );
        assert_eq!(
            cast(&col(VAR_STRING, 45, 0), Some("héllo".as_bytes())).unwrap(),
            JsValue::str("héllo")
        );
        assert_eq!(cast(&col(BLOB, 45, 0), Some(b"text")).unwrap(), JsValue::str("text"));
        assert_eq!(cast(&col(LONG, 63, 0), None).unwrap(), JsValue::Null);
        assert!(cast(&col(BLOB, BINARY_CHARSET, 0), Some(b"x")).is_err());
        assert!(cast(&col(DATETIME, 63, 0), Some(b"2025-01-01 00:00:00")).is_err());
    }

    #[test]
    fn a_later_column_with_the_same_name_overwrites_in_place() {
        let cols = vec![
            Column {
                name: "a".into(),
                charset: 45,
                column_type: VAR_STRING,
                flags: 0,
            },
            Column {
                name: "b".into(),
                charset: 45,
                column_type: VAR_STRING,
                flags: 0,
            },
            Column {
                name: "a".into(),
                charset: 45,
                column_type: VAR_STRING,
                flags: 0,
            },
        ];
        let v = rows_value(
            &cols,
            &[vec![Some(b"1".to_vec()), Some(b"2".to_vec()), Some(b"3".to_vec())]],
        )
        .unwrap();
        let JsValue::Arr(rows) = v else { panic!() };
        let JsValue::Obj(o) = &rows[0] else { panic!() };
        let keys: Vec<_> = o
            .iter()
            .map(|(k, v)| (k.to_utf8_lossy().into_owned(), v.clone()))
            .collect();
        assert_eq!(
            keys,
            vec![("a".into(), JsValue::str("3")), ("b".into(), JsValue::str("2"))]
        );
    }

    #[test]
    fn a_reply_that_is_not_a_server_error_clears_the_server_detail() {
        // A tolerated ER_DUP_ENTRY left a detail behind; the connection then breaks. The report for the thrown
        // PROTOCOL_CONNECTION_LOST must not carry the duplicate-key message.
        let mut sink = MySqlSink::new(1, 20);
        sink.last_server_error = Some("1062 Duplicate entry 'x' for key 'guid'".to_string());
        sink.state = State::Broken("PROTOCOL_CONNECTION_LOST".to_string());
        assert!(matches!(sink.query(&JsString::from("SELECT 1")), Reply::Err(_)));
        assert_eq!(sink.last_error_detail(), None);
    }

    #[test]
    fn the_server_detail_is_the_errno_and_the_trimmed_message() {
        assert_eq!(
            server_detail(
                1213,
                " Deadlock found when trying to get lock; try restarting transaction\n"
            ),
            "1213 Deadlock found when trying to get lock; try restarting transaction"
        );
    }

    #[test]
    fn only_a_duplicate_key_has_the_code_partytime2_tolerates() {
        assert_eq!(error_code(1062), "ER_DUP_ENTRY");
        assert_ne!(error_code(1406), "ER_DUP_ENTRY");
    }
}
