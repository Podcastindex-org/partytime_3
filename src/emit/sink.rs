//! Where the SQL goes. partytime2 issues every statement on one mysql connection, which answers them in
//! issue order; the answer decides what the statement's callback does. `Sink::query` receives the final
//! formatted SQL text and returns the answer the callback will see.
//!
//! `ScriptedSink` answers from a case's reply script exactly as the recording harness's scripted database did
//! (docs/case-format.md "DB replies"); `mysql_sink::MySqlSink` is the live database (production mode).

use crate::jscompat::ops::{prop, truthy};
use crate::jscompat::string::{is_js_whitespace, JsString};
use crate::jsvalue::{JsObject, JsValue};

/// What a query's callback receives.
#[derive(Clone, Debug, PartialEq)]
pub enum Reply {
    /// `cb(err)`: an Error whose `code` property is this value; `result` is undefined.
    Err(JsValue),
    /// `cb(null, result)`: an OkPacket-like `{affectedRows, insertId}` object, or the rows array.
    Result(JsValue),
    /// The callback is never called.
    Hang,
}

pub trait Sink {
    /// `mysql.createConnection(config.database)` + `connect`: false when the connection cannot be opened (the
    /// run then exits 1 after the synchronous script, where mysqljs's connect callback would).
    fn connect(&mut self, _database: &JsValue) -> bool {
        true
    }
    fn query(&mut self, sql: &JsString) -> Reply;
    /// A live connection answers one statement at a time, when its turn comes (mysqljs sends statement i+1
    /// after i's reply and i's callback); scripted replies are chosen when a statement is issued.
    fn one_at_a_time(&self) -> bool {
        false
    }
    /// `connection.end()`.
    fn end(&mut self) {}
    /// The server's errno and message behind the last `Reply::Err`, for the uncaught report (the live sink only).
    fn last_error_detail(&self) -> Option<String> {
        None
    }
}

struct Rule {
    pattern: Vec<u16>,
    nth: Option<f64>,
    reply: JsValue,
    seen: f64,
}

/// The scripted database of a case (the recording harness's `createReplier`).
pub struct ScriptedSink {
    rules: Vec<Rule>,
    rows: JsValue,
    next_insert_id: f64,
    items_prefix: Vec<u16>,
}

fn contains(hay: &[u16], needle: &[u16]) -> bool {
    needle.is_empty() || hay.windows(needle.len()).any(|w| w == needle)
}

/// `/^\s*SELECT/i`.
fn is_select(sql: &[u16]) -> bool {
    let rest: Vec<u16> = sql
        .iter()
        .copied()
        .skip_while(|&u| is_js_whitespace(u as u32))
        .collect();
    rest.len() >= 6
        && rest[..6]
            .iter()
            .zip(b"SELECT")
            .all(|(&u, &c)| u < 128 && (u as u8).eq_ignore_ascii_case(&c))
}

fn ok_packet(affected_rows: JsValue, insert_id: JsValue) -> JsValue {
    let mut o = JsObject::new();
    o.set(JsString::from("affectedRows"), affected_rows);
    o.set(JsString::from("insertId"), insert_id);
    JsValue::Obj(o)
}

/// `materialize(rule.reply)` followed by `deliver`.
fn materialize(r: &JsValue) -> Reply {
    let get = |k: &str| prop(r, k).cloned().unwrap_or(JsValue::Undefined);
    if truthy(&get("hang")) {
        return Reply::Hang;
    }
    if truthy(&get("err")) {
        return Reply::Err(get("err"));
    }
    if truthy(&get("rows")) {
        return Reply::Result(get("rows"));
    }
    let or = |v: JsValue, d: f64| if v == JsValue::Undefined { JsValue::Num(d) } else { v };
    Reply::Result(ok_packet(or(get("affectedRows"), 1.0), or(get("insertId"), 0.0)))
}

impl ScriptedSink {
    /// `def` is the loaded case.json (its `replies`, `rows` and `firstInsertId`); `items_table` is the
    /// sandbox config's `tables.cg_table_newsfeed_items` (or "nfitems").
    pub fn new(def: &JsValue, items_table: &str) -> ScriptedSink {
        let get = |k: &str| prop(def, k).cloned().unwrap_or(JsValue::Undefined);
        let rules = match get("replies") {
            JsValue::Arr(rs) => rs
                .iter()
                .map(|r| Rule {
                    pattern: prop(r, "match")
                        .ok()
                        .and_then(|m| m.as_js_str())
                        .map(|m| m.to_utf16())
                        .unwrap_or_default(),
                    nth: match prop(r, "nth") {
                        Ok(JsValue::Num(n)) => Some(*n),
                        _ => None,
                    },
                    reply: prop(r, "reply").cloned().unwrap_or(JsValue::Undefined),
                    seen: 0.0,
                })
                .collect(),
            _ => Vec::new(),
        };
        let rows = match get("rows") {
            JsValue::Undefined => JsValue::Arr(Vec::new()),
            r => r,
        };
        let next_insert_id = match get("firstInsertId") {
            JsValue::Num(n) => n,
            _ => 1000.0,
        };
        ScriptedSink {
            rules,
            rows,
            next_insert_id,
            items_prefix: format!("INSERT INTO {items_table} ").encode_utf16().collect(),
        }
    }
}

impl Sink for ScriptedSink {
    fn query(&mut self, sql: &JsString) -> Reply {
        let text = sql.to_utf16();
        let mut chosen: Option<JsValue> = None;
        for rule in &mut self.rules {
            if !contains(&text, &rule.pattern) {
                continue;
            }
            rule.seen += 1.0;
            if chosen.is_none() && rule.nth.is_none_or(|n| n == rule.seen) {
                chosen = Some(rule.reply.clone());
            }
        }
        if let Some(r) = chosen {
            return materialize(&r);
        }
        if is_select(&text) {
            // deliver() hands `rows` to the callback only when it is truthy (`def.rows || []`).
            return Reply::Result(if truthy(&self.rows) {
                self.rows.clone()
            } else {
                JsValue::Arr(Vec::new())
            });
        }
        if text.starts_with(&self.items_prefix) {
            let id = self.next_insert_id;
            self.next_insert_id += 1.0;
            return Reply::Result(ok_packet(JsValue::Num(1.0), JsValue::Num(id)));
        }
        Reply::Result(ok_packet(JsValue::Num(1.0), JsValue::Num(0.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jscompat::json::parse;

    fn sink(def: &str) -> ScriptedSink {
        ScriptedSink::new(&parse(def).unwrap(), "nfitems")
    }
    fn q(s: &mut ScriptedSink, sql: &str) -> Reply {
        s.query(&JsString::from(sql))
    }
    fn ok(a: f64, i: f64) -> Reply {
        Reply::Result(ok_packet(JsValue::Num(a), JsValue::Num(i)))
    }

    #[test]
    fn defaults_count_item_insert_ids_only() {
        let mut s = sink(r#"{"rows":[{"id":1}],"firstInsertId":5}"#);
        assert_eq!(q(&mut s, "  select x"), Reply::Result(parse(r#"[{"id":1}]"#).unwrap()));
        assert_eq!(q(&mut s, "INSERT INTO nfitems (a)"), ok(1.0, 5.0));
        assert_eq!(q(&mut s, "INSERT INTO nfitems_x (a)"), ok(1.0, 0.0));
        assert_eq!(q(&mut s, "INSERT INTO nfitems (a)"), ok(1.0, 6.0));
    }

    #[test]
    fn every_matching_rule_counts_and_the_first_eligible_wins() {
        let mut s = sink(
            r#"{"replies":[{"match":"UPDATE","nth":2,"reply":{"err":"ER_X"}},{"match":"UPD","reply":{"affectedRows":0}}]}"#,
        );
        assert_eq!(q(&mut s, "UPDATE a"), ok(0.0, 0.0));
        assert_eq!(q(&mut s, "UPDATE b"), Reply::Err(JsValue::str("ER_X")));
        assert_eq!(q(&mut s, "UPDATE c"), ok(0.0, 0.0));
    }

    #[test]
    fn hang_and_rows_replies() {
        let mut s = sink(r#"{"replies":[{"match":"A","reply":{"hang":true}},{"match":"B","reply":{"rows":[]}}]}"#);
        assert_eq!(q(&mut s, "A"), Reply::Hang);
        assert_eq!(q(&mut s, "B"), Reply::Result(JsValue::Arr(vec![])));
    }
}
