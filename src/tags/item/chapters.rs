//! `<podcast:chapters url="…">` (a single element; several are ignored): an nfitem_chapters row, type 0.

use super::ItemCtx;
use crate::emit::batches::id;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let ch = prop(item, "podcast:chapters")?;
    if matches!(ch, JsValue::Undefined) {
        return Ok(());
    }
    let attr = prop(ch, "attr")?;
    if attr.type_of() != "object" {
        return Ok(());
    }
    if let u @ JsValue::Str(_) = prop(attr, "@_url")? {
        ctx.capture(u);
        rec.children.push(id::CHAPTERS, vec![u.clone(), JsValue::Num(0.0)]);
    }
    Ok(())
}
