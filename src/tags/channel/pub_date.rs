//! `<pubDate>` (first of several) and `<lastBuildDate>`, raw; `feed::rss` settles the final pubdate after the
//! items.

use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    feed.pub_date = first_if_array(prop(channel, "pubDate")?);
    feed.last_build_date = prop(channel, "lastBuildDate")?.clone();
    Ok(())
}
