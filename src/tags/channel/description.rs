//! `<description>`, replaced by a non-empty `<itunes:summary>` (first of several, or an object's text),
//! then by a longer `<content:encoded>`.

use super::super::{is_object, is_str, is_undefined, ne_empty};
use crate::jscompat::ops::{first, first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let mut d = prop(channel, "description")?.clone();
    let summary = prop(channel, "itunes:summary")?;
    if !is_undefined(summary) && ne_empty(summary) {
        d = summary.clone();
        if matches!(summary, JsValue::Arr(_)) {
            d = first(summary);
        }
        if is_object(summary) {
            let text = prop(summary, "#text")?;
            if !is_undefined(text) {
                d = text.clone();
            }
        }
    }
    if !is_str(&d) {
        d = JsValue::str("");
    }
    feed.description = longer(d, channel)?;
    Ok(())
}

/// A string `<content:encoded>` (first of several) longer than `desc` replaces it.
fn longer(desc: JsValue, channel: &JsValue) -> Result<JsValue, Stop> {
    let ce = first_if_array(prop(channel, "content:encoded")?);
    if let (JsValue::Str(c), JsValue::Str(d)) = (&ce, &desc) {
        if c.utf16_len() > d.utf16_len() {
            return Ok(ce.clone());
        }
    }
    Ok(desc)
}
