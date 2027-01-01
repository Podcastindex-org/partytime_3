//! `<title>` trimmed (numbers stringified, others ""), replaced by a non-empty `<itunes:title>` of any type.

use super::ItemCtx;
use crate::jscompat::convert::to_js_string;
use crate::jscompat::ops::prop;
use crate::jscompat::string::js_trim;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::{is_undefined, ne_empty};

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    rec.title = match &rec.title {
        JsValue::Str(s) => JsValue::Str(js_trim(s)),
        n @ JsValue::Num(_) => JsValue::Str(to_js_string(n)),
        _ => JsValue::str(""),
    };
    let it = prop(item, "itunes:title")?;
    if !is_undefined(it) && ne_empty(it) {
        rec.title = it.clone();
    }
    ctx.capture(&rec.title);
    Ok(())
}
