//! `<podcast:guid>` (first of several, or an object's string text): an nfguids row for a non-empty guid of
//! at most 36 UTF-16 units.

use super::super::is_object;
use crate::emit::batches::id;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

/// `x = first of several; if (typeof x['#text'] === "string") x = x['#text']` for an object `x`.
pub fn text_value(raw: &JsValue) -> Result<JsValue, Stop> {
    if !is_object(raw) {
        return Ok(raw.clone());
    }
    let v = first_if_array(raw);
    if let JsValue::Str(_) = prop(&v, "#text")? {
        return Ok(prop(&v, "#text")?.clone());
    }
    Ok(v)
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    if let JsValue::Str(g) = text_value(prop(channel, "podcast:guid")?)? {
        if !g.is_empty() {
            feed.podcast_guid = JsValue::Str(g.clone());
            if g.utf16_len() <= 36 {
                feed.channel_rows
                    .push((id::GUID, vec![feed.id.clone(), JsValue::Str(g)]));
            }
        }
    }
    Ok(())
}
