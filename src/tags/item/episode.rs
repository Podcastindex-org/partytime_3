//! `<itunes:episode>`: a string keeps its digits and becomes `parseInt` of them; anything but a number is
//! then deleted (undefined, bound as NULL).

use super::ItemCtx;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::episode_digits;

pub fn apply(_item: &JsValue, rec: &mut ItemRecord, _ctx: &mut ItemCtx) -> Result<(), Stop> {
    if let JsValue::Str(s) = &rec.itunes_episode {
        rec.itunes_episode = episode_digits(&s.to_utf8_lossy());
    }
    if !matches!(rec.itunes_episode, JsValue::Num(_)) {
        rec.itunes_episode = JsValue::Undefined;
    }
    Ok(())
}
