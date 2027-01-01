//! he 1.2.0 `decode(html, {isAttributeValue})` (non-strict), which partytime2 installs as
//! fast-xml-parser's tag and attribute value processor.

use super::entities_data::{LEGACY, NAMED, NUMERIC};
use crate::jscompat::number;
use crate::jscompat::string::JsString;

pub fn he_decode(s: &JsString, is_attribute_value: bool) -> JsString {
    s.map_str(|x| decode_str(x, is_attribute_value))
}

pub fn decode_str(s: &str, is_attribute_value: bool) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut last = 0; // start of text not yet copied
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'&' {
            i += 1;
            continue;
        }
        let after = i + 1;
        let run_end = after + b[after..].iter().take_while(|c| c.is_ascii_alphanumeric()).count();
        let run = &s[after..run_end];
        // 1. &name;
        if !run.is_empty() && b.get(run_end) == Some(&b';') {
            if let Ok(k) = NAMED.binary_search_by(|(n, _)| n.as_bytes().cmp(run.as_bytes())) {
                out.push_str(&s[last..i]);
                out.push_str(NAMED[k].1);
                i = run_end + 1;
                last = i;
                continue;
            }
        }
        // 2. legacy &name not followed by ';', plus one optional [=a-zA-Z0-9]
        if let Some((name, value)) = LEGACY
            .iter()
            .find(|(n, _)| run.starts_with(n) && b.get(after + n.len()) != Some(&b';'))
        {
            let name_end = after + name.len();
            let next_len = match b.get(name_end) {
                Some(c) if c.is_ascii_alphanumeric() || *c == b'=' => 1,
                _ => 0,
            };
            let end = name_end + next_len;
            out.push_str(&s[last..i]);
            if next_len == 1 && is_attribute_value {
                out.push_str(&s[i..end]);
            } else {
                out.push_str(value);
                out.push_str(&s[name_end..end]);
            }
            i = end;
            last = i;
            continue;
        }
        if b.get(after) == Some(&b'#') {
            // 3. &#digits;?   4. &#xhex;?
            let (digits_start, hex) = match b.get(after + 1) {
                Some(b'x') | Some(b'X') => (after + 2, true),
                _ => (after + 1, false),
            };
            let digits_end = digits_start
                + b[digits_start..]
                    .iter()
                    .take_while(|c| if hex { c.is_ascii_hexdigit() } else { c.is_ascii_digit() })
                    .count();
            if digits_end > digits_start {
                let digits = &s[digits_start..digits_end];
                let code_point = if hex {
                    number::string_to_number(&format!("0x{}", digits))
                } else {
                    number::parse_int(digits)
                };
                let end = if b.get(digits_end) == Some(&b';') {
                    digits_end + 1
                } else {
                    digits_end
                };
                out.push_str(&s[last..i]);
                code_point_to_symbol(code_point, &mut out);
                i = end;
                last = i;
                continue;
            }
            i = after;
            continue;
        }
        // 5. &alnum+ : ambiguous ampersand, left as is (and not rescanned)
        if !run.is_empty() {
            i = run_end;
            continue;
        }
        i = after;
    }
    out.push_str(&s[last..]);
    out
}

fn code_point_to_symbol(cp: f64, out: &mut String) {
    if (0xD800 as f64..=0xDFFF as f64).contains(&cp) || cp > 0x10FFFF as f64 {
        out.push('\u{FFFD}');
        return;
    }
    let c = cp as u32;
    if let Ok(k) = NUMERIC.binary_search_by(|(n, _)| n.cmp(&c)) {
        out.push_str(NUMERIC[k].1);
        return;
    }
    out.push(char::from_u32(c).expect("non-surrogate code point"));
}
