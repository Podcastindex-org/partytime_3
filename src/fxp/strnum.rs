//! strnum 1.0.5 `toNumber(str, {hex: true, leadingZeros: true, eNotation: true})`: fast-xml-parser's
//! number detection. Returns the number, or the original string when strnum declines.

use crate::jscompat::number;
use crate::jscompat::string::trim;
use crate::jsvalue::JsValue;
use regex::Regex;
use std::sync::OnceLock;

fn num_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"^([\-\+])?(0*)(\.[0-9]+([eE]\-?[0-9]+)?|[0-9]+(\.[0-9]+([eE]\-?[0-9]+)?)?)$").unwrap()
    })
}

fn hex_regex() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[-+]?0x[a-fA-F0-9]+$").unwrap())
}

pub fn to_number(s: &str) -> JsValue {
    let unchanged = || JsValue::str(s);
    if s.is_empty() {
        return unchanged();
    }
    let trimmed = trim(s);
    // Both patterns only use these characters; anything else means "not a number" without a regex run.
    if !trimmed
        .bytes()
        .all(|b| b.is_ascii_hexdigit() || matches!(b, b'x' | b'+' | b'-' | b'.'))
    {
        return unchanged();
    }
    if hex_regex().is_match(trimmed) {
        // Number.parseInt(trimmed, 16): sign, then the 0x prefix is skipped for radix 16.
        let (neg, body) = match trimmed.as_bytes()[0] {
            b'-' => (true, &trimmed[1..]),
            b'+' => (false, &trimmed[1..]),
            _ => (false, trimmed),
        };
        let v = number::string_to_number(body);
        return JsValue::Num(if neg { -v } else { v });
    }
    let caps = match num_regex().captures(trimmed) {
        Some(c) => c,
        None => return unchanged(),
    };
    // JS string concatenation with a missing capture yields "undefined".
    let sign = caps.get(1).map_or("undefined", |m| m.as_str());
    let has_sign = caps.get(1).is_some();
    let leading_zeros = caps.get(2).map_or("", |m| m.as_str());
    let trimmed_by_zeros = trim_zeros(caps.get(3).map_or("", |m| m.as_str()));
    let e_notation = caps.get(4).is_some() || caps.get(6).is_some();

    let num = number::string_to_number(trimmed);
    let num_str = number::to_string(num);
    // A number JS prints in e-notation, or input written in e-notation: accepted as is.
    if num_str.contains('e') || num_str.contains('E') || e_notation {
        return JsValue::Num(num);
    } else if trimmed.contains('.') {
        if (num_str == "0" && trimmed_by_zeros.is_empty())
            || num_str == trimmed_by_zeros
            || (has_sign && num_str == format!("-{}", trimmed_by_zeros))
        {
            return JsValue::Num(num);
        }
        return unchanged();
    }
    if !leading_zeros.is_empty() {
        if trimmed_by_zeros == num_str || format!("{}{}", sign, trimmed_by_zeros) == num_str {
            return JsValue::Num(num);
        }
        return unchanged();
    }
    if trimmed == num_str || trimmed == format!("{}{}", sign, num_str) {
        return JsValue::Num(num);
    }
    unchanged()
}

fn trim_zeros(num_str: &str) -> String {
    if !num_str.is_empty() && num_str.contains('.') {
        let t = num_str.trim_end_matches('0');
        if t == "." {
            return "0".to_string();
        } else if let Some(rest) = t.strip_prefix('.') {
            return format!("0.{}", rest);
        } else if let Some(rest) = t.strip_suffix('.') {
            return rest.to_string();
        }
        return t.to_string();
    }
    num_str.to_string()
}
