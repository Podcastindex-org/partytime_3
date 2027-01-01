//! `<itunes:new-feed-url>`: first of several, raw (the feed UPDATE sanitizes it).

use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    feed.itunes_new_feed_url = first_if_array(prop(channel, "itunes:new-feed-url")?);
    Ok(())
}
