//! `<podcast:value type method suggested>` and its `<podcast:valueRecipient>`s: of several blocks the last
//! lightning one (else the first); an nfvalue row holding the block as JSON, typed 1 HBD, 2 bitcoin, else 0.
//! The item family (`tags/item/value.rs`) shares the block and recipient parsing.

use super::super::{is_object, is_undefined, lower_is};
use crate::emit::batches::id;
use crate::jscompat::convert::to_js_string;
use crate::jscompat::json::stringify;
use crate::jscompat::number::parse_float;
use crate::jscompat::ops::prop;
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsObject, JsValue};
use crate::model::{FeedState, Stop};

/// Several blocks → the last whose `type` attribute is "lightning", else the first.
pub fn pick_block(v: &JsValue) -> Result<JsValue, Stop> {
    let JsValue::Arr(blocks) = v else { return Ok(v.clone()) };
    let mut found = 0;
    for (i, b) in blocks.iter().enumerate() {
        let attr = prop(b, "attr")?;
        if !is_undefined(attr) && *prop(attr, "@_type")? == JsValue::str("lightning") {
            found = i;
        }
    }
    Ok(blocks[found].clone())
}

/// One `valueRecipient` with attributes: name, type, address, split (`parseFloat`), customKey, customValue,
/// and `fee: true` for a "true"/"yes" fee, each only when present.
pub fn recipient(recp: &JsValue) -> Result<Option<JsObject>, Stop> {
    let attr = prop(recp, "attr")?;
    if is_undefined(attr) {
        return Ok(None);
    }
    let mut o = JsObject::new();
    for (key, name) in [
        ("@_name", "name"),
        ("@_type", "type"),
        ("@_address", "address"),
        ("@_split", "split"),
        ("@_customKey", "customKey"),
        ("@_customValue", "customValue"),
    ] {
        let v = prop(attr, key)?;
        if is_undefined(v) {
            continue;
        }
        let v = if name == "split" {
            JsValue::Num(parse_float(&to_js_string(v).to_utf8_lossy()))
        } else {
            v.clone()
        };
        o.set(JsString::from(name), v);
    }
    if let JsValue::Str(fee) = prop(attr, "@_fee")? {
        if lower_is(fee, &["true", "yes"]) {
            o.set(JsString::from("fee"), JsValue::Bool(true));
        }
    }
    Ok(Some(o))
}

/// A parsed value block: `{model: {type, method, suggested}, destinations: [...]}`, its batch type, and the
/// chosen block element (the item family reads its time splits).
pub struct Block {
    pub value: JsValue,
    pub kind: f64,
    pub element: JsValue,
    pub destinations: Vec<JsObject>,
}

/// The value block of a channel or item (`raw` is its `podcast:value`), when it has attributes.
pub fn block(raw: &JsValue) -> Result<Option<Block>, Stop> {
    let element = pick_block(raw)?;
    if is_undefined(&element) {
        return Ok(None);
    }
    let attr = prop(&element, "attr")?;
    if is_undefined(attr) {
        return Ok(None);
    }
    let mut model = JsObject::new();
    for (key, name) in [("@_type", "type"), ("@_method", "method"), ("@_suggested", "suggested")] {
        model.set(JsString::from(name), prop(attr, key)?.clone());
    }
    let kind = match model.get("type") {
        Some(JsValue::Str(t)) if t.as_str() == Some("HBD") => 1.0,
        Some(JsValue::Str(t)) if t.as_str() == Some("bitcoin") => 2.0,
        _ => 0.0,
    };
    let mut destinations = Vec::new();
    let recipients = prop(&element, "podcast:valueRecipient")?;
    if is_object(recipients) {
        let list: Vec<&JsValue> = match recipients {
            JsValue::Arr(rs) => rs.iter().collect(),
            one => vec![one],
        };
        for r in list {
            if let Some(o) = recipient(r)? {
                destinations.push(o);
            }
        }
    }
    let mut value = JsObject::new();
    value.set(JsString::from("model"), JsValue::Obj(model));
    value.set(
        JsString::from("destinations"),
        JsValue::Arr(destinations.iter().cloned().map(JsValue::Obj).collect()),
    );
    Ok(Some(Block {
        value: JsValue::Obj(value),
        kind,
        element,
        destinations,
    }))
}

/// `JSON.stringify(value)` of a block (always an object, so never undefined).
pub fn json(value: &JsValue) -> JsValue {
    JsValue::Str(stringify(value).expect("a value block is an object"))
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    if let Some(b) = block(prop(channel, "podcast:value")?)? {
        let row = vec![
            feed.id.clone(),
            json(&b.value),
            JsValue::Num(b.kind),
            JsValue::Num(feed.now_secs),
        ];
        feed.channel_rows.push((id::VALUE, row));
    }
    Ok(())
}
