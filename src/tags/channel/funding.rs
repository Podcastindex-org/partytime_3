//! `<podcast:funding url="…">message</podcast:funding>` (first of several): an nffunding row when the url
//! is a non-empty string.

use super::super::{is_object, is_undefined};
use crate::emit::batches::id;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "podcast:funding")?;
    if !is_object(raw) {
        return Ok(());
    }
    let funding = first_if_array(raw);
    let mut message = JsValue::str("");
    if let JsValue::Str(t) = prop(&funding, "#text")? {
        if !t.is_empty() {
            message = JsValue::Str(t.clone());
        }
    }
    let attr = prop(&funding, "attr")?;
    if !is_undefined(attr) {
        if let JsValue::Str(url) = prop(attr, "@_url")? {
            if !url.is_empty() {
                let row = vec![feed.id.clone(), JsValue::Str(url.clone()), message];
                feed.channel_rows.push((id::FUNDING, row));
            }
        }
    }
    Ok(())
}
