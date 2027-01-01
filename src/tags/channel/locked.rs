//! `<podcast:locked owner="…" email="…">yes</podcast:locked>`: the lock flag and owner; an empty owner falls
//! back to the iTunes owner email.

use super::super::{is_object, is_undefined, ne_empty, trim_lower};
use crate::jscompat::ops::{loose_eq, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let locked = prop(channel, "podcast:locked")?;
    if is_object(locked) {
        if let JsValue::Str(t) = prop(locked, "#text")? {
            let t = trim_lower(t);
            if t.as_str() == Some("yes") || t.as_str() == Some("true") {
                feed.podcast_locked = 1.0;
            }
        }
        for key in ["@_owner", "@_email"] {
            let attr = prop(locked, "attr")?;
            if !is_undefined(attr) {
                if let JsValue::Str(v) = prop(attr, key)? {
                    if !v.is_empty() {
                        feed.podcast_owner = JsValue::Str(v.clone());
                    }
                }
            }
        }
    }
    if loose_eq(&feed.podcast_owner, &JsValue::str("")) && ne_empty(&feed.itunes_owner_email) {
        feed.podcast_owner = feed.itunes_owner_email.clone();
    }
    Ok(())
}
