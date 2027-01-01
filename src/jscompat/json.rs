//! `JSON.stringify` (ES2019 well-formed: unpaired surrogates are escaped as `\udxxx`).

use crate::jscompat::number;
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;

/// `JSON.stringify(v)`; `None` where JS returns `undefined`.
pub fn stringify(v: &JsValue) -> Option<JsString> {
    let mut out = JsString::new();
    if write_value(v, &mut out) {
        Some(out)
    } else {
        None
    }
}

fn write_value(v: &JsValue, out: &mut JsString) -> bool {
    match v {
        JsValue::Undefined => return false,
        JsValue::Null => out.push_str("null"),
        JsValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsValue::Num(n) => out.push_str(&if n.is_finite() {
            number::to_string(*n)
        } else {
            "null".to_string()
        }),
        JsValue::Str(s) => quote(s, out),
        JsValue::Arr(items) => {
            out.push_str("[");
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",");
                }
                if !write_value(item, out) {
                    out.push_str("null");
                }
            }
            out.push_str("]");
        }
        JsValue::Obj(obj) => {
            out.push_str("{");
            let mut first = true;
            for (k, val) in obj.iter() {
                if matches!(val, JsValue::Undefined) {
                    continue;
                }
                if !first {
                    out.push_str(",");
                }
                first = false;
                quote(k, out);
                out.push_str(":");
                write_value(val, out);
            }
            out.push_str("}");
        }
    }
    true
}

/// JSON QuoteJSONString.
pub fn quote(s: &JsString, out: &mut JsString) {
    let mut buf = String::with_capacity(s.as_wtf8().len() + 2);
    buf.push('"');
    for c in s.code_points() {
        match c {
            0x22 => buf.push_str("\\\""),
            0x5C => buf.push_str("\\\\"),
            0x08 => buf.push_str("\\b"),
            0x0C => buf.push_str("\\f"),
            0x0A => buf.push_str("\\n"),
            0x0D => buf.push_str("\\r"),
            0x09 => buf.push_str("\\t"),
            c if c < 0x20 || (0xD800..=0xDFFF).contains(&c) => buf.push_str(&format!("\\u{:04x}", c)),
            c => buf.push(char::from_u32(c).unwrap()),
        }
    }
    buf.push('"');
    out.push_str(&buf);
}

/// `JSON.stringify(enc(v))` for the typed encoding (docs/prims-format.md), byte for byte: the primitive and
/// feed tests compare Rust results with the recorded text, or its sha256.
pub fn typed_json(v: &JsValue) -> String {
    let mut out = JsString::new();
    write_typed(v, &mut out);
    // Every non-ASCII character JSON leaves raw is well-formed, and unpaired surrogates are escaped.
    out.as_str().expect("typed JSON is well-formed").to_string()
}

fn write_typed(v: &JsValue, out: &mut JsString) {
    match v {
        JsValue::Undefined => out.push_str(r#"{"t":"u"}"#),
        JsValue::Null => out.push_str(r#"{"t":"null"}"#),
        JsValue::Bool(b) => out.push_str(if *b {
            r#"{"t":"b","v":true}"#
        } else {
            r#"{"t":"b","v":false}"#
        }),
        JsValue::Num(n) => {
            let text = if *n == 0.0 && n.is_sign_negative() {
                "-0".to_string()
            } else {
                number::to_string(*n)
            };
            out.push_str(r#"{"t":"n","v":""#);
            out.push_str(&text);
            out.push_str(r#""}"#);
        }
        JsValue::Str(s) => {
            if s.as_str().is_some() {
                out.push_str(r#"{"t":"s","v":"#);
                quote(s, out);
            } else {
                out.push_str(r#"{"t":"s16","v":["#);
                let units: Vec<String> = s.to_utf16().iter().map(|u| u.to_string()).collect();
                out.push_str(&units.join(","));
                out.push_str("]");
            }
            out.push_str("}");
        }
        JsValue::Arr(items) => {
            out.push_str(r#"{"t":"a","v":["#);
            for (i, item) in items.iter().enumerate() {
                if i > 0 {
                    out.push_str(",");
                }
                write_typed(item, out);
            }
            out.push_str("]}");
        }
        JsValue::Obj(obj) => {
            out.push_str(r#"{"t":"o","v":["#);
            for (i, (k, val)) in obj.iter().enumerate() {
                if i > 0 {
                    out.push_str(",");
                }
                out.push_str("[");
                quote(k, out);
                out.push_str(",");
                write_typed(val, out);
                out.push_str("]");
            }
            out.push_str("]}");
        }
    }
}

/// `JSON.parse(text)`; `None` where JS throws. Strings may carry unpaired surrogates from `\u` escapes,
/// numbers out of range become ±Infinity or 0, duplicate keys keep the first position and the last value.
pub fn parse(text: &str) -> Option<JsValue> {
    let mut p = Parser {
        b: text.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    if p.i == p.b.len() {
        Some(v)
    } else {
        None
    }
}

struct Parser<'a> {
    b: &'a [u8],
    i: usize,
}

impl Parser<'_> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\t' | b'\n' | b'\r') {
            self.i += 1;
        }
    }

    fn eat(&mut self, lit: &[u8]) -> bool {
        if self.b[self.i..].starts_with(lit) {
            self.i += lit.len();
            true
        } else {
            false
        }
    }

    fn value(&mut self) -> Option<JsValue> {
        match *self.b.get(self.i)? {
            b'{' => {
                self.i += 1;
                let mut obj = crate::jsvalue::JsObject::new();
                self.ws();
                if self.eat(b"}") {
                    return Some(JsValue::Obj(obj));
                }
                loop {
                    self.ws();
                    if self.b.get(self.i) != Some(&b'"') {
                        return None;
                    }
                    let key = self.string()?;
                    self.ws();
                    if !self.eat(b":") {
                        return None;
                    }
                    self.ws();
                    let v = self.value()?;
                    obj.set(key, v);
                    self.ws();
                    if self.eat(b"}") {
                        return Some(JsValue::Obj(obj));
                    }
                    if !self.eat(b",") {
                        return None;
                    }
                }
            }
            b'[' => {
                self.i += 1;
                let mut items = Vec::new();
                self.ws();
                if self.eat(b"]") {
                    return Some(JsValue::Arr(items));
                }
                loop {
                    self.ws();
                    items.push(self.value()?);
                    self.ws();
                    if self.eat(b"]") {
                        return Some(JsValue::Arr(items));
                    }
                    if !self.eat(b",") {
                        return None;
                    }
                }
            }
            b'"' => self.string().map(JsValue::Str),
            b't' if self.eat(b"true") => Some(JsValue::Bool(true)),
            b'f' if self.eat(b"false") => Some(JsValue::Bool(false)),
            b'n' if self.eat(b"null") => Some(JsValue::Null),
            _ => self.number(),
        }
    }

    fn number(&mut self) -> Option<JsValue> {
        let start = self.i;
        let digits = |p: &mut Self| {
            let s = p.i;
            while p.i < p.b.len() && p.b[p.i].is_ascii_digit() {
                p.i += 1;
            }
            p.i > s
        };
        self.eat(b"-");
        if !self.eat(b"0") && !digits(self) {
            return None;
        }
        if self.eat(b".") && !digits(self) {
            return None;
        }
        if self.i < self.b.len() && (self.b[self.i] == b'e' || self.b[self.i] == b'E') {
            self.i += 1;
            if !self.eat(b"+") {
                self.eat(b"-");
            }
            if !digits(self) {
                return None;
            }
        }
        let text = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        text.parse::<f64>().ok().map(JsValue::Num) // Rust parses "1e400" as inf, like JS
    }

    /// A JSON string starting at the opening quote, as UTF-16 code units (lone surrogates allowed).
    fn string(&mut self) -> Option<JsString> {
        self.i += 1;
        let mut units: Vec<u16> = Vec::new();
        loop {
            let c = *self.b.get(self.i)?;
            match c {
                b'"' => {
                    self.i += 1;
                    return Some(JsString::from_utf16(&units));
                }
                b'\\' => {
                    let e = *self.b.get(self.i + 1)?;
                    self.i += 2;
                    let u = match e {
                        b'"' => 0x22,
                        b'\\' => 0x5C,
                        b'/' => 0x2F,
                        b'b' => 0x08,
                        b'f' => 0x0C,
                        b'n' => 0x0A,
                        b'r' => 0x0D,
                        b't' => 0x09,
                        b'u' => {
                            let hex = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
                            if !hex.bytes().all(|h| h.is_ascii_hexdigit()) {
                                return None;
                            }
                            self.i += 4;
                            u16::from_str_radix(hex, 16).ok()?
                        }
                        _ => return None,
                    };
                    units.push(u);
                }
                c if c < 0x20 => return None,
                _ => {
                    // Copy one UTF-8 character.
                    let len = match c {
                        x if x < 0x80 => 1,
                        x if x < 0xE0 => 2,
                        x if x < 0xF0 => 3,
                        _ => 4,
                    };
                    let ch = std::str::from_utf8(self.b.get(self.i..self.i + len)?)
                        .ok()?
                        .chars()
                        .next()?;
                    crate::jscompat::string::push_utf16(&mut units, ch as u32);
                    self.i += len;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_keeps_lone_surrogate_escapes_and_saturates_numbers() {
        assert_eq!(
            parse(r#""\ud800x""#),
            Some(JsValue::Str(JsString::from_utf16(&[0xD800, 0x78])))
        );
        assert_eq!(parse(r#""\ud83d\ude00""#), Some(JsValue::str("\u{1F600}")));
        assert_eq!(parse("1e400"), Some(JsValue::Num(f64::INFINITY)));
        assert_eq!(parse("-1e400"), Some(JsValue::Num(f64::NEG_INFINITY)));
    }

    #[test]
    fn parse_rejects_what_json_parse_rejects() {
        for bad in [
            "",
            "01",
            "1.",
            ".5",
            "+1",
            "[1,]",
            "{\"a\":1,}",
            "'x'",
            "\"a\nb\"",
            "tru",
            "1 2",
            "\"\\x\"",
        ] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn duplicate_keys_keep_first_position_and_last_value() {
        let v = parse(r#"{"a":1,"b":2,"a":3}"#).unwrap();
        assert_eq!(stringify(&v).unwrap().as_str(), Some(r#"{"a":3,"b":2}"#));
    }
}
