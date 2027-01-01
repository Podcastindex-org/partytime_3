//! `<title>`: first of several, trimmed with line breaks removed; numbers become strings; anything else "".

use super::super::{is_str, strip_line_breaks};
use crate::jscompat::convert::to_js_string;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jscompat::string::js_trim;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let mut title = first_if_array(prop(channel, "title")?);
    match &title {
        JsValue::Str(s) => title = JsValue::Str(strip_line_breaks(&js_trim(s))),
        JsValue::Num(_) => title = JsValue::Str(to_js_string(&title)),
        _ => {}
    }
    if !is_str(&title) {
        title = JsValue::str("");
    }
    feed.title = title;
    Ok(())
}
