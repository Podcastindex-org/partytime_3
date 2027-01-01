//! `<itunes:category text="…">` and one nested sub-category per category: lower-cased, the first "&amp;"
//! removed, split on runs of spaces, flattened and de-duplicated in first-seen order.

use super::super::{is_object, is_undefined};
use crate::jscompat::ops::prop;
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::category_words;

/// `obj.attr['@_text']` when `obj` is an object with an `attr` and a string `@_text`.
fn text_of(obj: &JsValue) -> Result<Option<String>, Stop> {
    if !is_object(obj) {
        return Ok(None);
    }
    let attr = prop(obj, "attr")?;
    if is_undefined(attr) {
        return Ok(None);
    }
    Ok(prop(attr, "@_text")?
        .as_js_str()
        .map(|s| s.to_utf8_lossy().into_owned()))
}

fn one(cat: &JsValue, out: &mut Vec<Vec<String>>) -> Result<(), Stop> {
    if let Some(t) = text_of(cat)? {
        out.push(category_words(&t));
        if let Some(sub) = text_of(prop(cat, "itunes:category")?)? {
            out.push(category_words(&sub));
        }
    }
    Ok(())
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "itunes:category")?;
    let mut groups = Vec::new();
    match raw {
        JsValue::Arr(items) => {
            for item in items {
                one(item, &mut groups)?;
            }
        }
        other => one(other, &mut groups)?,
    }
    let mut seen: Vec<String> = Vec::new();
    for w in groups.into_iter().flatten() {
        if !seen.contains(&w) {
            seen.push(w);
        }
    }
    feed.categories = seen.into_iter().map(JsString::from).collect();
    Ok(())
}
