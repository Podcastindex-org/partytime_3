//! `<link>`: a string is trimmed with line breaks removed; for several links the first is taken as is; an
//! object gives its text or its `href` (an object with neither text nor attributes throws, as in the JS).

use super::super::{is_object, is_str, is_undefined, strip_line_breaks};
use crate::jscompat::ops::{first, prop};
use crate::jscompat::string::js_trim;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "link")?;
    let mut link = raw.clone();
    if let JsValue::Str(s) = &link {
        link = JsValue::Str(strip_line_breaks(&js_trim(s)));
    }
    if matches!(raw, JsValue::Arr(_)) {
        link = first(raw);
    }
    if is_object(&link) {
        let text = prop(&link, "#text")?;
        if !is_undefined(text) {
            link = text.clone();
        } else {
            let href = prop(prop(&link, "attr")?, "@_href")?;
            if !is_undefined(href) {
                link = href.clone();
            } else if !is_undefined(&feed.url) && feed.url == JsValue::str("string") {
                // `feedObj.url === "string"`: compares the url with the word "string".
                link = feed.url.clone();
            }
        }
    }
    if !is_str(&link) {
        link = JsValue::str("");
    }
    feed.link = link;
    Ok(())
}
