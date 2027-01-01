//! `<itunes:image>` (its `url` child or `href` attribute, or a string) and `<image><url>`; the image falls
//! back to the iTunes image. Both are sanitized.

use super::super::{is_object, is_undefined};
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::sanitize_url;

/// The image pair of a channel or an item: (iTunes image, image), both sanitized.
pub fn images(parent: &JsValue) -> Result<(JsValue, JsValue), Stop> {
    let mut itunes = JsValue::str("");
    let ii = prop(parent, "itunes:image")?;
    if is_object(ii) {
        if let JsValue::Str(_) = prop(ii, "url")? {
            itunes = prop(ii, "url")?.clone();
        }
        let attr = prop(ii, "attr")?;
        if !is_undefined(attr) {
            if let JsValue::Str(_) = prop(attr, "@_href")? {
                itunes = prop(attr, "@_href")?.clone();
            }
        }
    }
    if let JsValue::Str(_) = ii {
        itunes = ii.clone();
    }
    let itunes = JsValue::Str(sanitize_url(&itunes)?);
    let mut image = JsValue::str("");
    let im = prop(parent, "image")?;
    if !is_undefined(im) {
        if let JsValue::Str(_) = prop(im, "url")? {
            image = prop(im, "url")?.clone();
        }
    }
    if image == JsValue::str("") && itunes != JsValue::str("") {
        image = itunes.clone();
    }
    let image = JsValue::Str(sanitize_url(&image)?);
    Ok((itunes, image))
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let (itunes, image) = images(channel)?;
    feed.itunes_image = itunes;
    feed.image = image;
    Ok(())
}
