//! `<itunes:type>`: first of several; an object's string text or string `text` attribute; then
//! `fixItunesType` unless it is exactly "".

use super::super::{is_object, is_undefined};
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::fix_itunes_type;

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let mut t = first_if_array(prop(channel, "itunes:type")?);
    if is_object(&t) {
        if let JsValue::Str(_) = prop(&t, "#text")? {
            t = prop(&t, "#text")?.clone();
        }
    }
    if is_object(&t) {
        let attr = prop(&t, "attr")?;
        if !is_undefined(attr) {
            if let JsValue::Str(_) = prop(attr, "@_text")? {
                t = prop(attr, "@_text")?.clone();
            }
        }
    }
    if t != JsValue::str("") {
        t = JsValue::str(fix_itunes_type(&t));
    }
    feed.itunes_type = t;
    Ok(())
}
