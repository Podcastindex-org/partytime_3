//! sqlstring 2.3.1 (bundled by mysql 2.18.1): `escape`, `escapeId`, `format`, with the settings
//! partytime2's connection uses (stringifyObjects false, timeZone 'local').

use crate::jscompat::convert::to_js_string;
use crate::jscompat::number;
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;

/// `SqlString.escape(val, stringifyObjects)`.
pub fn escape(val: &JsValue, stringify_objects: bool) -> JsString {
    match val {
        JsValue::Undefined | JsValue::Null => JsString::from("NULL"),
        JsValue::Bool(b) => JsString::from(if *b { "true" } else { "false" }),
        JsValue::Num(n) => JsString::from(number::to_string(*n)),
        JsValue::Arr(items) => array_to_list(items),
        JsValue::Obj(obj) => {
            if stringify_objects {
                escape_string(&to_js_string(val))
            } else {
                let mut sql = JsString::new();
                for (key, v) in obj.iter() {
                    if !sql.is_empty() {
                        sql.push_str(", ");
                    }
                    sql.push_js(&escape_id(&JsValue::Str(key.clone())));
                    sql.push_str(" = ");
                    sql.push_js(&escape(v, true));
                }
                sql
            }
        }
        JsValue::Str(s) => escape_string(s),
    }
}

fn array_to_list(items: &[JsValue]) -> JsString {
    let mut sql = JsString::new();
    for (i, v) in items.iter().enumerate() {
        if i > 0 {
            sql.push_str(", ");
        }
        match v {
            JsValue::Arr(inner) => {
                sql.push_str("(");
                sql.push_js(&array_to_list(inner));
                sql.push_str(")");
            }
            _ => sql.push_js(&escape(v, true)),
        }
    }
    sql
}

/// `SqlString.escapeId(val)` (qualified: dots split identifiers).
pub fn escape_id(val: &JsValue) -> JsString {
    if let JsValue::Arr(items) = val {
        let mut sql = JsString::new();
        for (i, v) in items.iter().enumerate() {
            if i > 0 {
                sql.push_str(", ");
            }
            sql.push_js(&escape_id(v));
        }
        return sql;
    }
    let s = to_js_string(val);
    let body = s.map_str(|x| x.replace('`', "``").replace('.', "`.`"));
    let mut out = JsString::from("`");
    out.push_js(&body);
    out.push_str("`");
    out
}

/// sqlstring's escapeString: quote, escaping \0 \b \t \n \r \x1a " ' \.
pub fn escape_string(s: &JsString) -> JsString {
    let escaped = s.map_str(|x| {
        let mut out = String::with_capacity(x.len() + 2);
        for c in x.chars() {
            match c {
                '\0' => out.push_str("\\0"),
                '\u{8}' => out.push_str("\\b"),
                '\t' => out.push_str("\\t"),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\u{1a}' => out.push_str("\\Z"),
                '"' => out.push_str("\\\""),
                '\'' => out.push_str("\\'"),
                '\\' => out.push_str("\\\\"),
                c => out.push(c),
            }
        }
        out
    });
    let mut out = JsString::from("'");
    out.push_js(&escaped);
    out.push_str("'");
    out
}

/// `SqlString.format(sql, values, false, 'local')`: `?` → escape, `??` → escapeId, longer runs untouched.
pub fn format(sql: &str, values: &JsValue) -> JsString {
    let values: Vec<JsValue> = match values {
        JsValue::Undefined | JsValue::Null => return JsString::from(sql),
        JsValue::Arr(items) => items.clone(),
        other => vec![other.clone()],
    };
    let bytes = sql.as_bytes();
    let mut result = JsString::new();
    let mut chunk = 0;
    let mut vi = 0;
    let mut i = 0;
    while vi < values.len() && i < bytes.len() {
        if bytes[i] != b'?' {
            i += 1;
            continue;
        }
        let start = i;
        while i < bytes.len() && bytes[i] == b'?' {
            i += 1;
        }
        let len = i - start;
        if len > 2 {
            continue;
        }
        result.push_str(&sql[chunk..start]);
        result.push_js(&if len == 2 {
            escape_id(&values[vi])
        } else {
            escape(&values[vi], false)
        });
        chunk = i;
        vi += 1;
    }
    if chunk == 0 {
        return JsString::from(sql);
    }
    if chunk < sql.len() {
        result.push_str(&sql[chunk..]);
    }
    result
}
