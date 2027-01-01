//! `<itunes:episodeType>`: first of several, or an object's string text; raw (fixed at INSERT time).

use super::ItemCtx;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::is_object;

/// First of several, then an object's string `#text` (also used by itunes:season).
pub fn first_text(v: &JsValue) -> Result<JsValue, Stop> {
    let v = first_if_array(v);
    if is_object(&v) {
        if let JsValue::Str(_) = prop(&v, "#text")? {
            return Ok(prop(&v, "#text")?.clone());
        }
    }
    Ok(v)
}

pub fn apply(_item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    rec.itunes_episode_type = first_text(&rec.itunes_episode_type)?;
    ctx.capture(&rec.itunes_episode_type);
    Ok(())
}
