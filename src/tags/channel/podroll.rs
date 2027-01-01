//! `<podcast:podroll>` (first of several) with two or more `<podcast:remoteItem>`s (a single one is
//! ignored): one nfpodrolls row each. A remote item without attributes throws, as in the JS.

use super::super::is_object;
use crate::emit::batches::id;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::truncate_string;

/// A remote item's `feedGuid`, `feedUrl`, `itemGuid`, `medium` attributes, truncated (non-strings → "").
/// Reading them throws when the element has no attributes.
pub fn remote_item(ri: &JsValue) -> Result<[JsValue; 4], Stop> {
    let attr = prop(ri, "attr")?;
    let mut out: [JsValue; 4] = Default::default();
    for (slot, (key, len)) in out.iter_mut().zip([
        ("@_feedGuid", 40.0),
        ("@_feedUrl", 768.0),
        ("@_itemGuid", 740.0),
        ("@_medium", 36.0),
    ]) {
        let v = prop(attr, key)?;
        *slot = JsValue::Str(truncate_string(v, &JsValue::Num(len)));
    }
    Ok(out)
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "podcast:podroll")?;
    if !is_object(raw) {
        return Ok(());
    }
    let podroll = first_if_array(raw);
    if let JsValue::Arr(items) = prop(&podroll, "podcast:remoteItem")? {
        for ri in items {
            let [feed_guid, feed_url, item_guid, medium] = remote_item(ri)?;
            let row = vec![feed.id.clone(), feed_guid, feed_url, item_guid, medium];
            feed.channel_rows.push((id::PODROLL, row));
        }
    }
    Ok(())
}
