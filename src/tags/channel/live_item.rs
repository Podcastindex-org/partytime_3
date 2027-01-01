//! `<podcast:liveItem status start end>` (one or several): the item gate, then an nfliveitems row for a
//! pending or live item, or an ended one whose end is under a day old or missing. Every live item that passes
//! the gate appends its enclosure url to the item-content string (no 9-item cap).

use crate::emit::batches::id;
use crate::jscompat::ops::{add, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::item::gate;
use crate::tags::util::{fix_live_item_status_value, pub_date_to_timestamp, truncate_int, truncate_string};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "podcast:liveItem")?;
    if matches!(raw, JsValue::Undefined) {
        return Ok(());
    }
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        one => vec![one],
    };
    let t = |v: &JsValue, n: f64| JsValue::Str(truncate_string(v, &JsValue::Num(n)));
    for item in list {
        feed.live_item_count += 1.0;
        let Some((attr, url, guid)) = gate(item)? else { continue };
        let url_v = JsValue::Str(url);
        let enclosure_url = t(&url_v, 767.0);
        feed.item_content = add(&feed.item_content, &enclosure_url);
        let mut status = 2.0;
        let (mut start, mut end) = (0.0, 0.0);
        let item_attr = prop(item, "attr")?;
        if item_attr.type_of() == "object" {
            if let s @ JsValue::Str(_) = prop(item_attr, "@_status")? {
                status = fix_live_item_status_value(s) as f64;
            }
            if let s @ JsValue::Str(_) = prop(item_attr, "@_start")? {
                start = pub_date_to_timestamp(s);
            }
            if let e @ JsValue::Str(_) = prop(item_attr, "@_end")? {
                end = pub_date_to_timestamp(e);
            }
        }
        let description = match prop(item, "description")? {
            d @ JsValue::Str(_) => t(d, 3000.0),
            _ => JsValue::str(""),
        };
        if status <= 2.0 && (end > feed.timestarted - 86400.0 || end == 0.0) {
            let row = vec![
                feed.id.clone(),
                t(prop(item, "title")?, 1023.0),
                t(prop(item, "link")?, 767.0),
                description,
                t(&JsValue::Str(guid), 739.0),
                JsValue::Num(feed.timestarted),
                JsValue::Num(feed.timestarted),
                enclosure_url,
                JsValue::Num(truncate_int(prop(&attr, "@_length")?)),
                t(prop(&attr, "@_type")?, 127.0),
                JsValue::Num(0.0),
                JsValue::str(""),
                JsValue::Num(start),
                JsValue::Num(end),
                JsValue::Num(status),
                JsValue::str(""),
            ];
            feed.channel_rows.push((id::LIVE_ITEM, row));
        }
    }
    Ok(())
}
