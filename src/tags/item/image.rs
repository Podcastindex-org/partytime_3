//! `<itunes:image>` and `<image><url>`, as for the channel.

use super::ItemCtx;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::channel::image::images;

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let (itunes, image) = images(item)?;
    ctx.capture(&itunes);
    ctx.capture(&image);
    let (JsValue::Str(itunes), JsValue::Str(image)) = (itunes, image) else {
        unreachable!("sanitized")
    };
    rec.itunes_image = itunes;
    rec.image = JsValue::Str(image);
    Ok(())
}
