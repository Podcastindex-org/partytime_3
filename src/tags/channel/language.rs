//! `<language>`: the raw value (first of several); the feed UPDATE truncates it and the identity hash
//! stringifies it.

use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    feed.language = first_if_array(prop(channel, "language")?);
    Ok(())
}
