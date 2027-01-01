//! `<podcast:medium>` (first of several, or an object's string text) through `fixMediumValue`: an
//! nfmediums row when the medium is one it recognises.

use super::guid::text_value;
use crate::emit::batches::id;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::fix_medium_value;

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let m = text_value(prop(channel, "podcast:medium")?)?;
    if let JsValue::Str(_) = m {
        let (declared, medium) = fix_medium_value(&m);
        feed.podcast_medium = JsValue::str(medium);
        if declared {
            feed.channel_rows
                .push((id::MEDIUM, vec![feed.id.clone(), JsValue::str(medium)]));
        }
    }
    Ok(())
}
