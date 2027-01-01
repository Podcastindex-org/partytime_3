//! `<itunes:duration>`: a string through `timeToSeconds` (NaN → 0; it may stay a numeric string), a number
//! through `truncateInt`, absent → 0; other types leave it undefined.

use super::ItemCtx;
use crate::jscompat::ops::{is_nan, prop};
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::{time_to_seconds, truncate_int};

pub fn apply(item: &JsValue, rec: &mut ItemRecord, _ctx: &mut ItemCtx) -> Result<(), Stop> {
    rec.itunes_duration = match prop(item, "itunes:duration")? {
        JsValue::Undefined => JsValue::Num(0.0),
        JsValue::Str(s) => {
            let d = time_to_seconds(&s.to_utf8_lossy());
            if is_nan(&d) {
                JsValue::Num(0.0)
            } else {
                d
            }
        }
        n @ JsValue::Num(_) => JsValue::Num(truncate_int(n)),
        _ => JsValue::Undefined,
    };
    Ok(())
}
