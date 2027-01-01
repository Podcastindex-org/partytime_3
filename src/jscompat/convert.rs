//! Abstract operations ToString and ToNumber on `JsValue`s.

use crate::jscompat::number;
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;

/// ECMAScript ToString (`String(v)`, `v + ''`).
pub fn to_js_string(v: &JsValue) -> JsString {
    match v {
        JsValue::Undefined => JsString::from("undefined"),
        JsValue::Null => JsString::from("null"),
        JsValue::Bool(b) => JsString::from(if *b { "true" } else { "false" }),
        JsValue::Num(n) => JsString::from(number::to_string(*n)),
        JsValue::Str(s) => s.clone(),
        JsValue::Arr(items) => {
            let mut out = JsString::new();
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",");
                }
                if !matches!(item, JsValue::Undefined | JsValue::Null) {
                    out.push_js(&to_js_string(item));
                }
            }
            out
        }
        JsValue::Obj(_) => JsString::from("[object Object]"),
    }
}

/// ECMAScript ToNumber (`Number(v)`, unary `+v`).
pub fn to_number(v: &JsValue) -> f64 {
    match v {
        JsValue::Undefined => f64::NAN,
        JsValue::Null => 0.0,
        JsValue::Bool(b) => {
            if *b {
                1.0
            } else {
                0.0
            }
        }
        JsValue::Num(n) => *n,
        JsValue::Str(s) => s.as_str().map_or(f64::NAN, number::string_to_number),
        JsValue::Arr(_) | JsValue::Obj(_) => {
            let s = to_js_string(v);
            s.as_str().map_or(f64::NAN, number::string_to_number)
        }
    }
}
