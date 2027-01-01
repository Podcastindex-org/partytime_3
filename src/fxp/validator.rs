//! fast-xml-parser 4.0.6 `XMLValidator.validate(xmlData)` with default options (partytime2 passes none):
//! `true`, or `{err: {code, msg, line, col}}`, or a thrown TypeError (a closing tag with nothing open).
//! Works on UTF-16 code units like the JS: every index, lookahead and column is in code units.

use crate::jscompat::json;
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsError, JsObject, JsValue};

/// The validator's verdict.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    Valid,
    /// The `{err: {...}}` object.
    Invalid(JsValue),
}

impl Verdict {
    /// What `XMLValidator.validate` returns, as a JS value (`true` or the error object).
    pub fn to_js(&self) -> JsValue {
        match self {
            Verdict::Valid => JsValue::Bool(true),
            Verdict::Invalid(e) => e.clone(),
        }
    }
}

/// `{line, col}` of getLineNumberForPosition, or a bare line number (col undefined).
enum Pos {
    LineCol(usize, usize),
    Line(usize),
}

fn error(code: &str, msg: JsString, pos: Pos) -> Verdict {
    let (line, col) = match pos {
        Pos::LineCol(l, c) => (JsValue::Num(l as f64), JsValue::Num(c as f64)),
        Pos::Line(l) => (JsValue::Num(l as f64), JsValue::Undefined),
    };
    let mut err = JsObject::new();
    err.set(JsString::from("code"), JsValue::str(code));
    err.set(JsString::from("msg"), JsValue::Str(msg));
    err.set(JsString::from("line"), line);
    err.set(JsString::from("col"), col);
    let mut o = JsObject::new();
    o.set(JsString::from("err"), JsValue::Obj(err));
    Verdict::Invalid(JsValue::Obj(o))
}

fn msg(parts: &[&[u16]]) -> JsString {
    let units: Vec<u16> = parts.concat();
    JsString::from_utf16(&units)
}

fn u(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

const NONE: u32 = 0x11_0000; // `xmlData[i]` past the end is undefined

struct Doc<'a> {
    s: &'a [u16],
}

impl Doc<'_> {
    fn at(&self, i: usize) -> u32 {
        self.s.get(i).map_or(NONE, |&c| c as u32)
    }
    fn is(&self, i: usize, c: u8) -> bool {
        self.at(i) == c as u32
    }
    fn len(&self) -> usize {
        self.s.len()
    }
    /// getLineNumberForPosition: lines of `substring(0, index)` split on /\r?\n/.
    fn line_col(&self, index: usize) -> Pos {
        let end = index.min(self.len());
        let head = &self.s[..end];
        let mut line = 1;
        let mut line_start = 0;
        for (k, &c) in head.iter().enumerate() {
            if c == b'\n' as u16 {
                line += 1;
                line_start = k + 1;
            }
        }
        let mut col_len = end - line_start;
        // A "\r" right before a "\n" belongs to the separator, not to the previous line; only the last
        // line's length matters here and it cannot contain a "\n".
        let _ = &mut col_len;
        Pos::LineCol(line, col_len + 1)
    }
}

fn is_ws(c: u32) -> bool {
    c == b' ' as u32 || c == b'\t' as u32 || c == b'\n' as u32 || c == b'\r' as u32
}

/// JS `\s` (WhiteSpace + LineTerminator).
pub(crate) fn is_js_space(c: u32) -> bool {
    crate::jscompat::string::is_js_whitespace(c)
}

fn in_ranges(c: u32, ranges: &[(u32, u32)]) -> bool {
    ranges.iter().any(|&(a, b)| a <= c && c <= b)
}

const NAME_START: &[(u32, u32)] = &[
    (b':' as u32, b':' as u32),
    (b'A' as u32, b'Z' as u32),
    (b'a' as u32, b'z' as u32),
    (b'_' as u32, b'_' as u32),
    (0xC0, 0xD6),
    (0xD8, 0xF6),
    (0xF8, 0x2FF),
    (0x370, 0x37D),
    (0x37F, 0x1FFF),
    (0x200C, 0x200D),
    (0x2070, 0x218F),
    (0x2C00, 0x2FEF),
    (0x3001, 0xD7FF),
    (0xF900, 0xFDCF),
    (0xFDF0, 0xFFFD),
];
const NAME_EXTRA: &[(u32, u32)] = &[
    (b'-' as u32, b'-' as u32),
    (b'.' as u32, b'.' as u32),
    (b'0' as u32, b'9' as u32),
    (0xB7, 0xB7),
    (0x300, 0x36F),
    (0x203F, 0x2040),
];

/// util.isName on UTF-16 code units (surrogates are never name characters).
pub fn is_name(name: &[u16]) -> bool {
    match name.split_first() {
        None => false,
        Some((&first, rest)) => {
            in_ranges(first as u32, NAME_START)
                && rest
                    .iter()
                    .all(|&c| in_ranges(c as u32, NAME_START) || in_ranges(c as u32, NAME_EXTRA))
        }
    }
}

/// JS `String.prototype.trim` on code units.
fn trim_units(s: &[u16]) -> &[u16] {
    let mut a = 0;
    let mut b = s.len();
    while a < b && is_js_space(s[a] as u32) {
        a += 1;
    }
    while b > a && is_js_space(s[b - 1] as u32) {
        b -= 1;
    }
    &s[a..b]
}

/// `XMLValidator.validate(xmlData)`.
pub fn validate(xml: &[u16]) -> Result<Verdict, JsError> {
    // A leading BOM is dropped; positions are then relative to the rest.
    let xml = if xml.first() == Some(&0xFEFF) { &xml[1..] } else { xml };
    let d = Doc { s: xml };
    struct Open {
        name: Vec<u16>,
        start: usize,
    }
    let mut tags: Vec<Open> = Vec::new();
    let mut tag_found = false;
    let mut reached_root = false;

    let mut i = 0;
    while i < d.len() {
        if d.is(i, b'<') && d.is(i + 1, b'?') {
            i += 2;
            match read_pi(&d, i) {
                Ok(n) => i = n,
                Err(v) => return Ok(v),
            }
        } else if d.is(i, b'<') {
            let tag_start = i;
            i += 1;
            if d.is(i, b'!') {
                i = read_comment_and_cdata(&d, i);
                i += 1;
                continue;
            }
            let mut closing = false;
            if d.is(i, b'/') {
                closing = true;
                i += 1;
            }
            let name_start = i;
            while i < d.len() && !matches!(d.at(i), 0x3E | 0x20 | 0x09 | 0x0A | 0x0D) {
                i += 1;
            }
            let mut tag_name: Vec<u16> = trim_units(&xml[name_start..i]).to_vec();
            if tag_name.last() == Some(&(b'/' as u16)) {
                tag_name.pop();
                i -= 1;
            }
            if !is_name(&tag_name) {
                let m = if trim_units(&tag_name).is_empty() {
                    JsString::from("Invalid space after '<'.")
                } else {
                    msg(&[&u("Tag '"), &tag_name, &u("' is an invalid name.")])
                };
                return Ok(error("InvalidTag", m, d.line_col(i)));
            }
            let (attr_str, index, tag_closed) = match read_attribute_str(&d, i) {
                Some(r) => r,
                None => {
                    return Ok(error(
                        "InvalidAttr",
                        msg(&[&u("Attributes for '"), &tag_name, &u("' have open quote.")]),
                        d.line_col(i),
                    ))
                }
            };
            i = index;
            if attr_str.last() == Some(&(b'/' as u16)) {
                // self-closing tag
                let attr_start = i - attr_str.len();
                let attrs = &attr_str[..attr_str.len() - 1];
                match validate_attribute_string(attrs)? {
                    None => tag_found = true,
                    Some((code, m, at)) => return Ok(error(code, m, d.line_col(attr_start + at))),
                }
            } else if closing {
                if !tag_closed {
                    return Ok(error(
                        "InvalidTag",
                        msg(&[&u("Closing tag '"), &tag_name, &u("' doesn't have proper closing.")]),
                        d.line_col(i),
                    ));
                } else if !trim_units(&attr_str).is_empty() {
                    return Ok(error(
                        "InvalidTag",
                        msg(&[
                            &u("Closing tag '"),
                            &tag_name,
                            &u("' can't have attributes or invalid starting."),
                        ]),
                        d.line_col(tag_start),
                    ));
                }
                let otg = tags.pop().ok_or_else(|| JsError {
                    name: "TypeError",
                    message: "Cannot read properties of undefined (reading 'tagName')".to_string(),
                })?;
                if tag_name != otg.name {
                    let (ol, oc) = match d.line_col(otg.start) {
                        Pos::LineCol(l, c) => (l, c),
                        Pos::Line(l) => (l, 0),
                    };
                    return Ok(error(
                        "InvalidTag",
                        msg(&[
                            &u("Expected closing tag '"),
                            &otg.name,
                            &u(&format!("' (opened in line {ol}, col {oc}) instead of closing tag '")),
                            &tag_name,
                            &u("'."),
                        ]),
                        d.line_col(tag_start),
                    ));
                }
                if tags.is_empty() {
                    reached_root = true;
                }
            } else {
                if let Some((code, m, at)) = validate_attribute_string(&attr_str)? {
                    return Ok(error(code, m, d.line_col(i - attr_str.len() + at)));
                }
                if reached_root {
                    return Ok(error(
                        "InvalidXml",
                        JsString::from("Multiple possible root nodes found."),
                        d.line_col(i),
                    ));
                }
                tags.push(Open {
                    name: tag_name,
                    start: tag_start,
                });
                tag_found = true;
            }

            // skip tag text value (it may include comments and CDATA)
            i += 1;
            while i < d.len() {
                if d.is(i, b'<') {
                    if d.is(i + 1, b'!') {
                        i += 1;
                        i = read_comment_and_cdata(&d, i);
                        i += 1;
                        continue;
                    } else if d.is(i + 1, b'?') {
                        i += 1;
                        match read_pi(&d, i) {
                            Ok(n) => i = n,
                            Err(v) => return Ok(v),
                        }
                    } else {
                        break;
                    }
                } else if d.is(i, b'&') {
                    match validate_ampersand(&d, i) {
                        None => {
                            return Ok(error(
                                "InvalidChar",
                                JsString::from("char '&' is not expected."),
                                d.line_col(i),
                            ))
                        }
                        Some(n) => i = n,
                    }
                } else if reached_root && !is_ws(d.at(i)) {
                    return Ok(error(
                        "InvalidXml",
                        JsString::from("Extra text at the end"),
                        d.line_col(i),
                    ));
                }
                i += 1;
            }
            if d.is(i, b'<') {
                i -= 1;
            }
        } else {
            if is_ws(d.at(i)) {
                i += 1;
                continue;
            }
            return Ok(error(
                "InvalidChar",
                msg(&[&u("char '"), &xml[i..i + 1], &u("' is not expected.")]),
                d.line_col(i),
            ));
        }
        i += 1;
    }

    if !tag_found {
        return Ok(error("InvalidXml", JsString::from("Start tag expected."), Pos::Line(1)));
    } else if tags.len() == 1 {
        return Ok(error(
            "InvalidTag",
            msg(&[&u("Unclosed tag '"), &tags[0].name, &u("'.")]),
            d.line_col(tags[0].start),
        ));
    } else if tags.len() > 1 {
        // "Invalid '" + JSON.stringify(names, null, 4) with newlines removed + "' found."
        let mut list = JsString::from("[");
        for (k, t) in tags.iter().enumerate() {
            list.push_str(if k == 0 { "    " } else { ",    " });
            json::quote(&JsString::from_utf16(&t.name), &mut list);
        }
        list.push_str("]");
        let mut m = JsString::from("Invalid '");
        m.push_js(&list);
        m.push_str("' found.");
        return Ok(error("InvalidXml", m, Pos::LineCol(1, 1)));
    }
    Ok(Verdict::Valid)
}

/// readPI: skip a processing instruction; the index of its closing '>' (or where the scan stopped).
fn read_pi(d: &Doc, mut i: usize) -> Result<usize, Verdict> {
    let start = i;
    while i < d.len() {
        if d.is(i, b'?') || d.is(i, b' ') {
            let tagname = &d.s[start..i];
            if i > 5 && tagname == u("xml").as_slice() {
                return Err(error(
                    "InvalidXml",
                    JsString::from("XML declaration allowed only at the start of the document."),
                    d.line_col(i),
                ));
            } else if d.is(i, b'?') && d.is(i + 1, b'>') {
                i += 1;
                break;
            }
        }
        i += 1;
    }
    Ok(i)
}

fn starts(d: &Doc, i: usize, lit: &str) -> bool {
    lit.bytes().enumerate().all(|(k, b)| d.is(i + k, b))
}

/// readCommentAndCDATA: `i` is at the '!'; returns the index of the last character consumed.
fn read_comment_and_cdata(d: &Doc, mut i: usize) -> usize {
    if d.len() > i + 5 && d.is(i + 1, b'-') && d.is(i + 2, b'-') {
        i += 3;
        while i < d.len() {
            if d.is(i, b'-') && d.is(i + 1, b'-') && d.is(i + 2, b'>') {
                i += 2;
                break;
            }
            i += 1;
        }
    } else if d.len() > i + 8 && starts(d, i + 1, "DOCTYPE") {
        let mut angle = 1;
        i += 8;
        while i < d.len() {
            if d.is(i, b'<') {
                angle += 1;
            } else if d.is(i, b'>') {
                angle -= 1;
                if angle == 0 {
                    break;
                }
            }
            i += 1;
        }
    } else if d.len() > i + 9 && starts(d, i + 1, "[CDATA[") {
        i += 8;
        while i < d.len() {
            if d.is(i, b']') && d.is(i + 1, b']') && d.is(i + 2, b'>') {
                i += 2;
                break;
            }
            i += 1;
        }
    }
    i
}

/// readAttributeStr: up to the '>' outside quotes. `None` if a quote is left open.
fn read_attribute_str(d: &Doc, mut i: usize) -> Option<(Vec<u16>, usize, bool)> {
    let mut attr = Vec::new();
    let mut quote: u32 = 0;
    let mut closed = false;
    while i < d.len() {
        let c = d.at(i);
        if c == b'"' as u32 || c == b'\'' as u32 {
            if quote == 0 {
                quote = c;
            } else if quote == c {
                quote = 0;
            }
        } else if c == b'>' as u32 && quote == 0 {
            closed = true;
            break;
        }
        attr.push(d.s[i]);
        i += 1;
    }
    if quote != 0 {
        return None;
    }
    Some((attr, i, closed))
}

/// One match of `(\s*)([^\s=]+)(\s*=)?(\s*(['"])(([\s\S])*?)\5)?` (global), as positions in `s`.
struct AttrMatch {
    start: usize,
    name: (usize, usize),
    has_eq: bool,
    has_value: bool,
    end: usize,
}

fn attr_matches(s: &[u16]) -> Vec<AttrMatch> {
    let ws = |k: usize| k < s.len() && is_js_space(s[k] as u32);
    let name_char = |k: usize| k < s.len() && !is_js_space(s[k] as u32) && s[k] != b'=' as u16;
    let mut out = Vec::new();
    let mut p = 0;
    while p < s.len() {
        // Leftmost start: a (possibly empty) whitespace run followed by a name character.
        let mut start = p;
        let q = loop {
            let mut q = start;
            while ws(q) {
                q += 1;
            }
            if name_char(q) {
                break Some(q);
            }
            start += 1;
            if start >= s.len() {
                break None;
            }
        };
        let q = match q {
            Some(q) => q,
            None => break,
        };
        let mut r = q;
        while name_char(r) {
            r += 1;
        }
        let mut cur = r;
        let mut t = r;
        while ws(t) {
            t += 1;
        }
        let has_eq = t < s.len() && s[t] == b'=' as u16;
        if has_eq {
            cur = t + 1;
        }
        let mut v = cur;
        while ws(v) {
            v += 1;
        }
        let mut has_value = false;
        if v < s.len() && (s[v] == b'"' as u16 || s[v] == b'\'' as u16) {
            if let Some(close) = s[v + 1..].iter().position(|&c| c == s[v]) {
                has_value = true;
                cur = v + 1 + close + 1;
            }
        }
        out.push(AttrMatch {
            start,
            name: (q, r),
            has_eq,
            has_value,
            end: cur,
        });
        p = cur;
    }
    out
}

/// validateAttributeString: `Ok(None)` if valid, `Ok(Some((code, msg, position within the string)))` if not, and
/// `Err` for the TypeError the JS throws once an attribute named `hasOwnProperty` has shadowed
/// `attrNames.hasOwnProperty` (seen names live in a plain object; `__proto__` is never recorded there).
fn validate_attribute_string(s: &[u16]) -> Result<Option<(&'static str, JsString, usize)>, JsError> {
    let mut seen: Vec<&[u16]> = Vec::new();
    let has_own_property: Vec<u16> = u("hasOwnProperty");
    let proto: Vec<u16> = u("__proto__");
    for m in attr_matches(s) {
        let name = &s[m.name.0..m.name.1];
        let pos = m.name.0; // startIndex + match[1].length
        let _ = m.start;
        let _ = m.end;
        if m.name.0 == m.start {
            return Ok(Some((
                "InvalidAttr",
                msg(&[&u("Attribute '"), name, &u("' has no space in starting.")]),
                pos,
            )));
        } else if m.has_eq && !m.has_value {
            return Ok(Some((
                "InvalidAttr",
                msg(&[&u("Attribute '"), name, &u("' is without value.")]),
                pos,
            )));
        } else if !m.has_eq {
            // allowBooleanAttributes is false by default
            return Ok(Some((
                "InvalidAttr",
                msg(&[&u("boolean attribute '"), name, &u("' is not allowed.")]),
                pos,
            )));
        }
        if !is_name(name) {
            return Ok(Some((
                "InvalidAttr",
                msg(&[&u("Attribute '"), name, &u("' is an invalid name.")]),
                pos,
            )));
        }
        if seen.contains(&has_own_property.as_slice()) {
            return Err(JsError {
                name: "TypeError",
                message: "attrNames.hasOwnProperty is not a function".to_string(),
            });
        }
        if seen.contains(&name) {
            return Ok(Some((
                "InvalidAttr",
                msg(&[&u("Attribute '"), name, &u("' is repeated.")]),
                pos,
            )));
        }
        if name != proto.as_slice() {
            seen.push(name);
        }
    }
    Ok(None)
}

fn is_word(c: u32) -> bool {
    c < 0x80 && ((c as u8).is_ascii_alphanumeric() || c == b'_' as u32)
}

/// validateAmpersand: index of the ';' ending the reference, or `None` for a bare '&'.
fn validate_ampersand(d: &Doc, mut i: usize) -> Option<usize> {
    i += 1;
    if d.is(i, b';') {
        return None;
    }
    if d.is(i, b'#') {
        i += 1;
        let hex = d.is(i, b'x');
        if hex {
            i += 1;
        }
        while i < d.len() {
            if d.is(i, b';') {
                return Some(i);
            }
            let c = d.at(i);
            let ok = if hex {
                c < 0x80 && (c as u8).is_ascii_hexdigit()
            } else {
                c < 0x80 && (c as u8).is_ascii_digit()
            };
            if !ok {
                break;
            }
            i += 1;
        }
        return None;
    }
    let mut count = 0;
    while i < d.len() {
        if is_word(d.at(i)) && count < 20 {
            i += 1;
            count += 1;
            continue;
        }
        if d.is(i, b';') {
            break;
        }
        return None;
    }
    Some(i)
}
