//! The enclosure fix-ups: a NaN length becomes 0; a missing or empty type is guessed from the url.

use super::ItemCtx;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::guess_enclosure_type;

pub fn apply(_item: &JsValue, rec: &mut ItemRecord, _ctx: &mut ItemCtx) -> Result<(), Stop> {
    if rec.enclosure_length.is_nan() {
        rec.enclosure_length = 0.0;
    }
    if matches!(&rec.enclosure_type, JsValue::Undefined | JsValue::Null) || rec.enclosure_type == JsValue::str("") {
        rec.enclosure_type = JsValue::str(guess_enclosure_type(&rec.enclosure_url.to_utf8_lossy()));
    }
    Ok(())
}
