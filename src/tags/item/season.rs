//! `<itunes:season>`: first of several, or an object's string text; `truncateInt` at INSERT time.

use super::episode_type::first_text;
use super::ItemCtx;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};

pub fn apply(_item: &JsValue, rec: &mut ItemRecord, _ctx: &mut ItemCtx) -> Result<(), Stop> {
    rec.itunes_season = first_text(&rec.itunes_season)?;
    Ok(())
}
