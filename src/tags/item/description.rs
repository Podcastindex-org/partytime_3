//! `<itunes:summary>`, then `<description>` (or its `content:encoded` child), each truncated to 4000 and
//! trimmed; then a longer `<content:encoded>` (first of several), truncated but not trimmed.

use super::ItemCtx;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jscompat::string::js_trim;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::truncate_string;
use crate::tags::{is_undefined, ne_empty};

pub fn apply(item: &JsValue, rec: &mut ItemRecord, _ctx: &mut ItemCtx) -> Result<(), Stop> {
    let n4000 = JsValue::Num(4000.0);
    let mut desc = match &rec.description {
        JsValue::Str(s) => s.clone(),
        _ => Default::default(),
    };
    let summary = prop(item, "itunes:summary")?;
    if !is_undefined(summary) && ne_empty(summary) {
        desc = truncate_string(summary, &n4000);
    }
    let d = prop(item, "description")?;
    if !is_undefined(d) && ne_empty(d) {
        let ce = prop(d, "content:encoded")?;
        desc = truncate_string(if is_undefined(ce) { d } else { ce }, &n4000);
    }
    desc = js_trim(&desc);
    let ce = first_if_array(prop(item, "content:encoded")?);
    if let JsValue::Str(c) = &ce {
        if c.utf16_len() > desc.utf16_len() {
            desc = truncate_string(&ce, &n4000);
        }
    }
    rec.description = JsValue::Str(desc);
    Ok(())
}
