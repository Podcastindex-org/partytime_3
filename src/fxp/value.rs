//! How fast-xml-parser 4.0.6, with partytime2's options, turns raw text and attribute values into
//! JS values (`parseTextData`, `buildAttributesMap`): trim → DOCTYPE entities → built-in entities
//! (amp, apos, gt, lt, quot) → he.decode → if unchanged, "true"/"false"/strnum (text only, and only when
//! `parseTagValue`; attribute values stay strings).

use super::entities::decode_str;
use super::strnum;
use crate::jscompat::string::trim;
use crate::jsvalue::JsValue;

/// fast-xml-parser's `lastEntities`, applied in this order, each as a global replace.
const XML_ENTITIES: [([&str; 3], &str); 5] = [
    (["&amp;", "&#38;", "&#x26;"], "&"),
    (["&apos;", "&#39;", "&#x27;"], "'"),
    (["&gt;", "&#62;", "&#x3E;"], ">"),
    (["&lt;", "&#60;", "&#x3C;"], "<"),
    (["&quot;", "&#34;", "&#x22;"], "\""),
];

/// An `<!ENTITY name "value">` declared in the document's DOCTYPE.
#[derive(Clone, Debug, PartialEq)]
pub struct DocEntity {
    pub name: String,
    pub value: String,
}

/// What value conversion needs to know about the document and the parser options.
#[derive(Clone, Debug, Default)]
pub struct ValueCtx {
    /// DOCTYPE entities in JS property order.
    pub doc_entities: Vec<DocEntity>,
    /// Options `parseTagValue`.
    pub parse_tag_value: bool,
}

impl ValueCtx {
    /// partytime2's normal options, no DOCTYPE entities.
    pub fn prod() -> Self {
        ValueCtx {
            doc_entities: Vec::new(),
            parse_tag_value: true,
        }
    }
}

/// `str.replace(/&name;/g, value)` including the replacement-pattern rules of String.prototype.replace
/// (`$$`, `$&`, `` $` ``, `$'`; `$1`… stay literal because the pattern has no groups).
fn replace_all_js(s: &str, pat: &str, value: &str) -> String {
    if !s.contains(pat) {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut last = 0;
    for (at, _) in s.match_indices(pat) {
        out.push_str(&s[last..at]);
        let mut chars = value.char_indices().peekable();
        while let Some((_, c)) = chars.next() {
            if c == '$' {
                match chars.peek().map(|&(_, n)| n) {
                    Some('$') => {
                        out.push('$');
                        chars.next();
                    }
                    Some('&') => {
                        out.push_str(pat);
                        chars.next();
                    }
                    Some('`') => {
                        out.push_str(&s[..at]);
                        chars.next();
                    }
                    Some('\'') => {
                        out.push_str(&s[at + pat.len()..]);
                        chars.next();
                    }
                    _ => out.push('$'),
                }
            } else {
                out.push(c);
            }
        }
        last = at + pat.len();
    }
    out.push_str(&s[last..]);
    out
}

/// replaceEntitiesValue: DOCTYPE entities, then the five XML entities.
pub fn replace_entities(s: &str, ctx: &ValueCtx) -> String {
    let mut cur = s.to_string();
    for e in &ctx.doc_entities {
        cur = replace_all_js(&cur, &format!("&{};", e.name), &e.value);
    }
    replace_xml_entities_in(cur)
}

/// Only the five XML entities.
pub fn replace_xml_entities(s: &str) -> String {
    replace_xml_entities_in(s.to_string())
}

fn replace_xml_entities_in(mut cur: String) -> String {
    for (forms, value) in XML_ENTITIES {
        if !cur.contains('&') {
            break;
        }
        let mut out = String::with_capacity(cur.len());
        let mut rest = cur.as_str();
        while let Some(k) = rest.find('&') {
            out.push_str(&rest[..k]);
            let tail = &rest[k..];
            match forms.iter().find(|f| tail.starts_with(*f)) {
                Some(f) => {
                    out.push_str(value);
                    rest = &tail[f.len()..];
                }
                None => {
                    out.push('&');
                    rest = &tail[1..];
                }
            }
        }
        out.push_str(rest);
        cur = out;
    }
    cur
}

/// fast-xml-parser parseValue.
fn parse_value(val: &str, should_parse: bool) -> JsValue {
    if !should_parse {
        return JsValue::str(val);
    }
    match trim(val) {
        "true" => JsValue::Bool(true),
        "false" => JsValue::Bool(false),
        _ => strnum::to_number(val),
    }
}

/// parseTextData(val, …, dontTrim, …, escapeEntities); `None` when there is nothing to store.
pub fn parse_text_data(raw: &str, ctx: &ValueCtx, dont_trim: bool, escape_entities: bool) -> Option<JsValue> {
    let val = if dont_trim { raw } else { trim(raw) };
    if val.is_empty() {
        return None;
    }
    let val = if escape_entities {
        val.to_string()
    } else {
        replace_entities(val, ctx)
    };
    let decoded = decode_str(&val, false);
    if decoded != val {
        return Some(JsValue::str(&decoded));
    }
    Some(parse_value(&val, ctx.parse_tag_value))
}

/// A text node's value with partytime2's normal options.
pub fn text_value(raw: &str) -> Option<JsValue> {
    parse_text_data(raw, &ValueCtx::prod(), false, false)
}

/// An attribute's value (buildAttributesMap with parseAttributeValue false): always a string.
pub fn attr_value_in(raw: &str, ctx: &ValueCtx) -> JsValue {
    let val = replace_entities(trim(raw), ctx);
    JsValue::str(&decode_str(&val, true))
}

/// An attribute's value with no DOCTYPE entities.
pub fn attr_value(raw: &str) -> JsValue {
    attr_value_in(raw, &ValueCtx::prod())
}
