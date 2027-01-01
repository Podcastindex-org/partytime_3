//! `<podcast:value>` on an item: the block as for the channel (`tags/channel/value.rs`), every recipient
//! field appended to the item-content string (absent ones as "undefined"), then its
//! `<podcast:valueTimeSplit startTime duration remoteStartTime remotePercentage>`s with an optional
//! `<podcast:remoteItem>` (a remote item without attributes throws, as in the JS).

use super::ItemCtx;
use crate::emit::batches::id;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::channel::podroll::remote_item;
use crate::tags::channel::value::{block, json};
use crate::tags::item::soundbite::rounded;

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let Some(b) = block(prop(item, "podcast:value")?)? else {
        return Ok(());
    };
    for d in &b.destinations {
        for k in ["name", "type", "address", "split", "customKey", "customValue", "fee"] {
            ctx.capture(d.get(k).unwrap_or(&JsValue::Undefined));
        }
    }
    let mut splits = Vec::new();
    let raw = prop(&b.element, "podcast:valueTimeSplit")?;
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        JsValue::Undefined => Vec::new(),
        one => vec![one],
    };
    for vts in list {
        let attr = prop(vts, "attr")?;
        if attr.type_of() != "object" {
            continue;
        }
        let (start, duration) = (prop(attr, "@_startTime")?, prop(attr, "@_duration")?);
        if matches!(start, JsValue::Undefined) || matches!(duration, JsValue::Undefined) {
            continue;
        }
        let mut row = vec![rounded(start), rounded(duration), JsValue::Num(0.0), JsValue::Num(0.0)];
        for (slot, key) in [(2, "@_remoteStartTime"), (3, "@_remotePercentage")] {
            let v = prop(attr, key)?;
            if !matches!(v, JsValue::Undefined) {
                row[slot] = rounded(v);
            }
        }
        let ri = prop(vts, "podcast:remoteItem")?;
        let remote = if matches!(ri, JsValue::Undefined) {
            Default::default()
        } else {
            remote_item(ri)?
        };
        let remote: [JsValue; 4] = remote.map(|v| {
            if matches!(v, JsValue::Undefined) {
                JsValue::str("")
            } else {
                v
            }
        });
        row.extend(remote);
        ctx.capture(start);
        ctx.capture(duration);
        splits.push(row);
    }
    rec.children.push(
        id::VALUE_ITEM,
        vec![json(&b.value), JsValue::Num(b.kind), JsValue::Num(ctx.now_secs)],
    );
    for row in splits {
        rec.children.push(id::VALUE_TIME_SPLIT, row);
    }
    Ok(())
}
