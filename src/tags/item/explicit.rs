//! `<itunes:explicit>`: 1 for "yes"/"true" or a parsed `true` (no first-of-several step for items).

use super::ItemCtx;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::channel::explicit::explicit_flag;

pub fn apply(item: &JsValue, rec: &mut ItemRecord, _ctx: &mut ItemCtx) -> Result<(), Stop> {
    rec.itunes_explicit = explicit_flag(prop(item, "itunes:explicit")?);
    Ok(())
}
