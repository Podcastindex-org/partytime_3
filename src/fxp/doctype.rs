//! fast-xml-parser 4.0.6 DocTypeReader: skips a `<!DOCTYPE …>` and collects its `<!ENTITY name "value">`s.

use super::value::DocEntity;
use crate::jsvalue::JsError;

fn err(message: &str) -> JsError {
    JsError {
        name: "Error",
        message: message.to_string(),
    }
}

fn at(s: &[u16], i: usize) -> u16 {
    s.get(i).copied().unwrap_or(0xFFFF)
}

fn starts(s: &[u16], i: usize, lit: &str) -> bool {
    lit.encode_utf16().enumerate().all(|(k, c)| at(s, i + k) == c)
}

/// readDocType(xmlData, i) with `i` at the '<': the entities and the index of the closing '>'.
pub fn read_doc_type(s: &[u16], mut i: usize) -> Result<(Vec<DocEntity>, usize), JsError> {
    let mut entities: Vec<DocEntity> = Vec::new();
    if !starts(s, i + 3, "OCTYPE") {
        return Err(err("Invalid Tag instead of DOCTYPE"));
    }
    i += 9;
    let mut angle = 1;
    let (mut has_body, mut entity, mut comment) = (false, false, false);
    let mut exp: Vec<u16> = Vec::new();
    while i < s.len() {
        let c = s[i];
        if c == b'<' as u16 {
            if has_body && starts(s, i + 1, "!ENTITY") {
                i += 7;
                entity = true;
            } else if has_body && starts(s, i + 1, "!ELEMENT") {
                i += 8; // not supported
            } else if starts(s, i + 1, "!--") {
                comment = true;
            } else {
                return Err(err("Invalid DOCTYPE"));
            }
            angle += 1;
            exp.clear();
        } else if c == b'>' as u16 {
            if comment {
                if i >= 2 && s[i - 1] == b'-' as u16 && s[i - 2] == b'-' as u16 {
                    comment = false;
                } else {
                    return Err(err("Invalid XML comment in DOCTYPE"));
                }
            } else if entity {
                parse_entity_exp(&exp, &mut entities);
                entity = false;
            }
            angle -= 1;
            if angle == 0 {
                break;
            }
        } else if c == b'[' as u16 {
            has_body = true;
        } else {
            exp.push(c);
        }
        i += 1;
    }
    if angle != 0 {
        return Err(err("Unclosed DOCTYPE"));
    }
    Ok((entities, i))
}

/// `^\s([a-zA-z0-0]+)[ \t](['"])([^&]+)\2`, then `entities[name] = {regx: /&name;/g, val}`.
/// Entity names are therefore made of A-Z, [ \ ] ^ _ `, a-z and 0. Names with a regex metacharacter
/// ([ \ ] ^) would make fast-xml-parser build a broken RegExp; no real feed declares one, and they are
/// not supported here.
fn parse_entity_exp(exp: &[u16], entities: &mut Vec<DocEntity>) {
    let is_space = |c: u16| crate::jscompat::string::is_js_whitespace(c as u32);
    let name_char = |c: u16| (b'A' as u16..=b'z' as u16).contains(&c) || c == b'0' as u16;
    if exp.is_empty() || !is_space(exp[0]) {
        return;
    }
    let mut k = 1;
    while k < exp.len() && name_char(exp[k]) {
        k += 1;
    }
    if k == 1 || k >= exp.len() || !(exp[k] == b' ' as u16 || exp[k] == b'\t' as u16) {
        return;
    }
    let name = String::from_utf16_lossy(&exp[1..k]);
    let q = match exp.get(k + 1) {
        Some(&c) if c == b'"' as u16 || c == b'\'' as u16 => c,
        _ => return,
    };
    let start = k + 2;
    // ([^&]+) is greedy but must be followed by the same quote: take the longest run without '&' that
    // ends right before a quote character.
    let mut end = start;
    while end < exp.len() && exp[end] != b'&' as u16 {
        end += 1;
    }
    let close = (start + 1..=end)
        .rev()
        .find(|&e| e < exp.len() && exp[e] == q && e > start);
    let close = match close {
        Some(c) => c,
        None => return,
    };
    let value = String::from_utf16_lossy(&exp[start..close]);
    // JS object property order: "0" is an array index and comes first.
    let entry = DocEntity {
        name: name.clone(),
        value,
    };
    if let Some(slot) = entities.iter_mut().find(|e| e.name == name) {
        *slot = entry;
    } else if name == "0" {
        entities.insert(0, entry);
    } else {
        entities.push(entry);
    }
}
