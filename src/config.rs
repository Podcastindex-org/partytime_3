//! `global.conf` loading with ini 1.3.8 `decode` semantics (what partytime2's `ini.parse` returns).

use crate::jscompat::convert::to_js_string;
use crate::jscompat::json;
use crate::jscompat::string::{is_js_whitespace, trim, JsString};
use crate::jsvalue::{array_index, JsObject, JsValue};
use regex::Regex;
use std::sync::OnceLock;

/// `ini.parse(str)`.
pub fn ini_decode(s: &str) -> JsValue {
    static LINE: OnceLock<Regex> = OnceLock::new();
    static SPLIT: OnceLock<Regex> = OnceLock::new();
    // JS `.` stops at line terminators; lines are already split on CR/LF.
    let line_re = LINE.get_or_init(|| Regex::new(r"^\[([^\]]*)\]$|^([^=]+)(=([^\n\r\u{2028}\u{2029}]*))?$").unwrap());
    let split_re = SPLIT.get_or_init(|| Regex::new(r"[\r\n]+").unwrap());

    let mut out = JsValue::Obj(JsObject::new());
    let mut section: Option<JsString> = None; // None: keys go to the top level
    let mut detached = JsValue::Obj(JsObject::new()); // target for a `[__proto__]` section (parsed, then dropped)
    let mut in_detached = false;

    for line in split_re.split(s) {
        if line.is_empty() || is_comment(line) {
            continue;
        }
        let caps = match line_re.captures(line) {
            Some(c) => c,
            None => continue,
        };
        if let Some(sec) = caps.get(1) {
            let name = to_js_string(&unsafe_value(sec.as_str()));
            if name.as_str() == Some("__proto__") {
                detached = JsValue::Obj(JsObject::new());
                in_detached = true;
                continue;
            }
            in_detached = false;
            // `p = out[section] = out[section] || {}`: any truthy value is kept (an array stays an array).
            if !prop(&out, &name).is_some_and(truthy) {
                set_prop(&mut out, name.clone(), JsValue::Obj(JsObject::new()));
            }
            section = Some(name);
            continue;
        }
        let key_v = unsafe_value(caps.get(2).map_or("", |m| m.as_str()));
        let mut key = to_js_string(&key_v);
        if key.as_str() == Some("__proto__") {
            continue;
        }
        let mut value = match caps.get(3) {
            Some(_) => unsafe_value(caps.get(4).map_or("", |m| m.as_str())),
            None => JsValue::Bool(true),
        };
        if let JsValue::Str(v) = &value {
            match v.as_str() {
                Some("true") => value = JsValue::Bool(true),
                Some("false") => value = JsValue::Bool(false),
                Some("null") => value = JsValue::Null,
                _ => {}
            }
        }
        let target: &mut JsValue = if in_detached {
            &mut detached
        } else {
            match &section {
                None => &mut out,
                Some(name) => match prop_mut(&mut out, name) {
                    Some(t @ (JsValue::Obj(_) | JsValue::Arr(_))) => t,
                    _ => continue, // keys written to a primitive go nowhere
                },
            }
        };
        let mut make_array = false;
        if matches!(key_v, JsValue::Str(_)) {
            let k = key.to_utf8_lossy().into_owned();
            if key.utf16_len() > 2 && k.ends_with("[]") {
                key = JsString::from(&k[..k.len() - 2]);
                if key.as_str() == Some("__proto__") {
                    continue;
                }
                make_array = true;
            }
        }
        if make_array {
            match prop(target, &key) {
                Some(existing) if truthy(existing) => {
                    if !matches!(existing, JsValue::Arr(_)) {
                        let prev = existing.clone();
                        set_prop(target, key.clone(), JsValue::Arr(vec![prev]));
                    }
                }
                _ => set_prop(target, key.clone(), JsValue::Arr(Vec::new())),
            }
        }
        match prop_mut(target, &key) {
            Some(JsValue::Arr(items)) => items.push(value),
            _ => set_prop(target, key, value),
        }
    }

    // {a:{y:1},"a.b":{x:2}} --> {a:{y:1,b:{x:2}}}
    let keys: Vec<JsString> = match &out {
        JsValue::Obj(o) => o.iter().map(|(k, _)| k.clone()).collect(),
        _ => unreachable!(),
    };
    let mut delete = Vec::new();
    for k in keys {
        let v = match prop(&out, &k) {
            Some(v @ JsValue::Obj(_)) => v.clone(),
            _ => continue,
        };
        let key = k.to_utf8_lossy().into_owned();
        let mut parts = dot_split(&key);
        let l = parts.pop().unwrap_or_default();
        let nl = l.replace("\\.", ".");
        let parts: Vec<String> = parts.into_iter().filter(|p| p != "__proto__").collect();
        if parts.is_empty() && nl == l {
            continue;
        }
        let mut p: Option<&mut JsValue> = Some(&mut out);
        for part in &parts {
            let Some(cur) = p else { break };
            let part = JsString::from(part.as_str());
            // `if (!p[part] || typeof p[part] !== 'object') p[part] = {}` — arrays are objects too.
            if !prop(cur, &part).is_some_and(|x| truthy(x) && matches!(x, JsValue::Obj(_) | JsValue::Arr(_))) {
                set_prop(cur, part.clone(), JsValue::Obj(JsObject::new()));
            }
            // A non-index property of an array is not representable: the rest of the path is lost, as in the
            // typed tables.
            p = prop_mut(cur, &part);
        }
        if let Some(target) = p {
            set_prop(target, JsString::from(nl), v);
        }
        delete.push(k);
    }
    if let JsValue::Obj(o) = &mut out {
        for k in delete {
            o.remove(&k.to_utf8_lossy());
        }
    }
    out
}

/// `c[key]` for an object or array value (arrays only carry index properties).
fn prop<'a>(c: &'a JsValue, key: &JsString) -> Option<&'a JsValue> {
    match c {
        JsValue::Obj(o) => o.get(&key.to_utf8_lossy()),
        JsValue::Arr(a) => array_index(key).and_then(|i| a.get(i as usize)),
        _ => None,
    }
}

fn prop_mut<'a>(c: &'a mut JsValue, key: &JsString) -> Option<&'a mut JsValue> {
    match c {
        JsValue::Obj(o) => o.get_mut(&key.to_utf8_lossy()),
        JsValue::Arr(a) => array_index(key).and_then(move |i| a.get_mut(i as usize)),
        _ => None,
    }
}

/// `c[key] = v`. Non-index properties of arrays cannot be represented in `JsValue` and are dropped;
/// holes below a new index are filled with `undefined`.
fn set_prop(c: &mut JsValue, key: JsString, v: JsValue) {
    match c {
        JsValue::Obj(o) => o.set(key, v),
        JsValue::Arr(a) => {
            if let Some(i) = array_index(&key) {
                let i = i as usize;
                if i < a.len() {
                    a[i] = v;
                } else {
                    a.resize(i, JsValue::Undefined);
                    a.push(v);
                }
            }
        }
        _ => {}
    }
}

fn truthy(v: &JsValue) -> bool {
    match v {
        JsValue::Undefined | JsValue::Null => false,
        JsValue::Bool(b) => *b,
        JsValue::Num(n) => *n != 0.0 && !n.is_nan(),
        JsValue::Str(s) => !s.is_empty(),
        JsValue::Arr(_) | JsValue::Obj(_) => true,
    }
}

/// `/^\s*[;#]/`.
fn is_comment(line: &str) -> bool {
    let t = line.trim_start_matches(|c: char| is_js_whitespace(c as u32));
    t.starts_with(';') || t.starts_with('#')
}

fn is_quoted(v: &str) -> bool {
    (v.starts_with('"') && v.ends_with('"')) || (v.starts_with('\'') && v.ends_with('\''))
}

/// ini's `unsafe(val)`: unquote (via JSON.parse) or strip an unescaped `;`/`#` comment.
fn unsafe_value(val: &str) -> JsValue {
    let val = trim(val);
    if is_quoted(val) {
        let inner: String = if val.starts_with('\'') {
            // val.substr(1, val.length - 2); a lone "'" gives ""
            let units: Vec<u16> = val.encode_utf16().collect();
            if units.len() < 2 {
                String::new()
            } else {
                String::from_utf16_lossy(&units[1..units.len() - 1])
            }
        } else {
            val.to_string()
        };
        return json::parse(&inner).unwrap_or_else(|| JsValue::str(&inner));
    }
    let mut esc = false;
    let mut unesc = String::new();
    for c in val.chars() {
        if esc {
            if "\\;#".contains(c) {
                unesc.push(c);
            } else {
                unesc.push('\\');
                unesc.push(c);
            }
            esc = false;
        } else if c == ';' || c == '#' {
            break;
        } else if c == '\\' {
            esc = true;
        } else {
            unesc.push(c);
        }
    }
    if esc {
        unesc.push('\\');
    }
    JsValue::str(trim(&unesc))
}

/// ini's dotSplit: split a section name on unescaped dots.
fn dot_split(s: &str) -> Vec<String> {
    s.replace('\u{1}', "\u{2}LITERAL\\1LITERAL\u{2}")
        .replace("\\.", "\u{1}")
        .split('.')
        .map(|part| {
            part.replace('\u{1}', "\\.")
                .replace("\u{2}LITERAL\\1LITERAL\u{2}", "\u{1}")
        })
        .collect()
}
