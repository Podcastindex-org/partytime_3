//! `findAtomItemEnclosures` and `findAtomItemAlternateLinks`: an entry's `<link rel="enclosure">` and
//! `<link rel="alternate">` hrefs. For a single link element the JS returns `undefined` on a mismatch (and
//! throws when the link has no attributes and is checked for an enclosure); `None` is that `undefined`.

use crate::jscompat::number::parse_int;
use crate::jscompat::ops::prop;
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;
use crate::model::Stop;
use crate::tags::util::guess_enclosure_type;

/// An enclosure: url, length, type.
pub type Enclosure = (JsString, f64, JsValue);

/// The href, length and type of one enclosure link element whose `rel` was already checked; `None` when
/// the href is missing or empty.
fn enclosure_of(attr: &JsValue) -> Result<Option<Enclosure>, Stop> {
    let url = match prop(attr, "@_href")? {
        JsValue::Str(h) if !h.is_empty() => h.clone(),
        _ => return Ok(None),
    };
    let mut length = match prop(attr, "@_length")? {
        JsValue::Str(l) => parse_int(&l.to_utf8_lossy()),
        JsValue::Num(n) => *n,
        _ => 0.0,
    };
    if length.is_nan() {
        length = 0.0;
    }
    let mut kind = JsValue::str("");
    if let t @ JsValue::Str(_) = prop(attr, "@_type")? {
        kind = t.clone();
    }
    if kind == JsValue::str("") {
        kind = JsValue::str(guess_enclosure_type(&url.to_utf8_lossy()));
    }
    Ok(Some((url, length, kind)))
}

pub fn find_enclosures(entry: &JsValue) -> Result<Option<Vec<Enclosure>>, Stop> {
    let link = prop(entry, "link")?;
    let mut out = Vec::new();
    match link {
        JsValue::Arr(items) => {
            for item in items {
                let attr = prop(item, "attr")?;
                if attr.type_of() != "object" {
                    continue;
                }
                if let JsValue::Str(rel) = prop(attr, "@_rel")? {
                    if rel.as_str() != Some("enclosure") {
                        continue;
                    }
                    if let Some(e) = enclosure_of(attr)? {
                        out.push(e);
                    }
                }
            }
        }
        JsValue::Obj(_) => {
            let attr = prop(link, "attr")?;
            if *prop(attr, "@_rel")? != JsValue::str("enclosure") {
                return Ok(None);
            }
            match enclosure_of(attr)? {
                Some(e) => out.push(e),
                None => return Ok(None),
            }
        }
        _ => {}
    }
    Ok(Some(out))
}

pub fn find_alternate_links(entry: &JsValue) -> Result<Option<Vec<JsString>>, Stop> {
    let link = prop(entry, "link")?;
    let one = |attr: &JsValue| -> Result<Option<JsString>, Stop> {
        match prop(attr, "@_href")? {
            JsValue::Str(h) if !h.is_empty() => Ok(Some(h.clone())),
            _ => Ok(None),
        }
    };
    let mut out = Vec::new();
    match link {
        JsValue::Arr(items) => {
            for item in items {
                let attr = prop(item, "attr")?;
                if attr.type_of() != "object" {
                    continue;
                }
                if let JsValue::Str(rel) = prop(attr, "@_rel")? {
                    if rel.as_str() != Some("alternate") {
                        continue;
                    }
                    if let Some(h) = one(attr)? {
                        out.push(h);
                    }
                }
            }
        }
        JsValue::Obj(_) => {
            let attr = prop(link, "attr")?;
            if attr.type_of() != "object" {
                return Ok(None);
            }
            if let JsValue::Str(rel) = prop(attr, "@_rel")? {
                if rel.as_str() != Some("alternate") {
                    return Ok(None);
                }
                match one(attr)? {
                    Some(h) => out.push(h),
                    None => return Ok(None),
                }
            }
        }
        _ => {}
    }
    Ok(Some(out))
}
