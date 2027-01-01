//! `<podcast:soundbite startTime duration>title</podcast:soundbite>` (one, or the first 5 of several): kept
//! with both attributes; times are `truncateInt(Math.round(…))`, the title truncated to 128.

use super::ItemCtx;
use crate::emit::batches::id;
use crate::jscompat::convert::to_number;
use crate::jscompat::number::math_round;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::{truncate_int, truncate_string};

/// `truncateInt(Math.round(v))`.
pub fn rounded(v: &JsValue) -> JsValue {
    JsValue::Num(truncate_int(&JsValue::Num(math_round(to_number(v)))))
}

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let raw = prop(item, "podcast:soundbite")?;
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().take(5).collect(),
        JsValue::Undefined => Vec::new(),
        one => vec![one],
    };
    for sb in list {
        let attr = prop(sb, "attr")?;
        if attr.type_of() != "object" {
            continue;
        }
        let (start, duration) = (prop(attr, "@_startTime")?, prop(attr, "@_duration")?);
        if matches!(start, JsValue::Undefined) || matches!(duration, JsValue::Undefined) {
            continue;
        }
        let title = JsValue::Str(truncate_string(prop(sb, "#text")?, &JsValue::Num(128.0)));
        ctx.capture(start);
        ctx.capture(duration);
        ctx.capture(&title);
        rec.children
            .push(id::SOUNDBITES, vec![title, rounded(start), rounded(duration)]);
    }
    Ok(())
}
