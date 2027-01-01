//! The typed JSON encoding of JS values used by tests/prims (docs/prims-format.md).

use partytime3::jscompat::string::JsString;
use partytime3::jsvalue::{JsObject, JsValue};
use serde_json::Value;

pub fn decode(v: &Value) -> JsValue {
    let t = v.get("t").and_then(Value::as_str);
    let inner = v.get("v");
    match (t, inner) {
        (Some("u"), _) => JsValue::Undefined,
        (Some("null"), _) => JsValue::Null,
        (Some("b"), Some(b)) => JsValue::Bool(b.as_bool().expect("bool")),
        (Some("n"), Some(n)) => JsValue::Num(parse_num(n.as_str().expect("number string"))),
        (Some("s"), Some(s)) => JsValue::str(s.as_str().expect("string")),
        (Some("s16"), Some(u)) => {
            let units: Vec<u16> = u
                .as_array()
                .expect("s16 array")
                .iter()
                .map(|x| x.as_u64().unwrap() as u16)
                .collect();
            JsValue::Str(JsString::from_utf16(&units))
        }
        (Some("a"), Some(a)) => JsValue::Arr(a.as_array().expect("array").iter().map(decode).collect()),
        (Some("o"), Some(o)) => {
            let mut obj = JsObject::new();
            for pair in o.as_array().expect("object pairs") {
                let key = pair[0].as_str().expect("key");
                obj.set(JsString::from(key), decode(&pair[1]));
            }
            JsValue::Obj(obj)
        }
        // Seeds may be plain JSON.
        _ => plain(v),
    }
}

fn plain(v: &Value) -> JsValue {
    match v {
        Value::Null => JsValue::Null,
        Value::Bool(b) => JsValue::Bool(*b),
        Value::Number(n) => JsValue::Num(n.as_f64().unwrap()),
        Value::String(s) => JsValue::str(s),
        Value::Array(a) => JsValue::Arr(a.iter().map(decode).collect()),
        Value::Object(o) => {
            let mut obj = JsObject::new();
            for (k, x) in o {
                obj.set(JsString::from(k.as_str()), decode(x));
            }
            JsValue::Obj(obj)
        }
    }
}

fn parse_num(s: &str) -> f64 {
    match s {
        "NaN" => f64::NAN,
        "Infinity" => f64::INFINITY,
        "-Infinity" => f64::NEG_INFINITY,
        "-0" => -0.0,
        _ => s.parse().unwrap_or_else(|_| panic!("bad number {s}")),
    }
}
