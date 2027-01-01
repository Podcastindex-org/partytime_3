//! `<podcast:transcript url="…" type="…">` (one or several): kept when both attributes are strings; the
//! type becomes 1 json, 2 srt/subrip, 3 vtt (later checks win), else 0.

use super::ItemCtx;
use crate::emit::batches::id;
use crate::jscompat::ops::{index_of, prop};
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};

fn one(t: &JsValue) -> Result<Option<(JsString, f64)>, Stop> {
    let attr = prop(t, "attr")?;
    if attr.type_of() != "object" {
        return Ok(None);
    }
    let (JsValue::Str(url), JsValue::Str(ty)) = (prop(attr, "@_url")?, prop(attr, "@_type")?) else {
        return Ok(None);
    };
    let mut kind = 0.0;
    if index_of(ty, "json") > -1 {
        kind = 1.0;
    }
    if index_of(ty, "srt") > -1 || index_of(ty, "subrip") > -1 {
        kind = 2.0;
    }
    if index_of(ty, "vtt") > -1 {
        kind = 3.0;
    }
    Ok(Some((url.clone(), kind)))
}

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let raw = prop(item, "podcast:transcript")?;
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        JsValue::Undefined => Vec::new(),
        other => vec![other],
    };
    for t in list {
        if let Some((url, kind)) = one(t)? {
            ctx.capture(&JsValue::Str(url.clone()));
            rec.children
                .push(id::TRANSCRIPTS, vec![JsValue::Str(url), JsValue::Num(kind)]);
        }
    }
    Ok(())
}
