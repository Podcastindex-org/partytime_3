//! `<link>`: an object gives its string text, then (always, the JS `||` is always true) its `href`
//! attribute when it has attributes; non-strings "".

use super::ItemCtx;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::{is_object, is_str, is_undefined};

pub fn apply(_item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    if is_object(&rec.link) {
        if let JsValue::Str(_) = prop(&rec.link, "#text")? {
            rec.link = prop(&rec.link, "#text")?.clone();
        }
        let attr = prop(&rec.link, "attr")?;
        if !is_undefined(attr) {
            rec.link = prop(attr, "@_href")?.clone();
        }
    }
    if !is_str(&rec.link) {
        rec.link = JsValue::str("");
    }
    ctx.capture(&rec.link);
    Ok(())
}
