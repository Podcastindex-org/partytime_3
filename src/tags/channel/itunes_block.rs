//! `<itunes:block>`: a string, or an object's string text; otherwise "no". The feed UPDATE marks the feed
//! dead on "yes"/"true".

use super::super::is_object;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let block = prop(channel, "itunes:block")?;
    feed.itunes_block = match block {
        JsValue::Str(_) => block.clone(),
        b if is_object(b) && matches!(prop(b, "#text")?, JsValue::Str(_)) => prop(b, "#text")?.clone(),
        _ => JsValue::str("no"),
    };
    Ok(())
}
