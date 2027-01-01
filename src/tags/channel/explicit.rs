//! `<itunes:explicit>`: 1 for "yes"/"true" (any case, first of several) or a parsed `true`.

use super::super::lower_is;
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

/// 1 for a "yes"/"true" string or boolean `true`, else 0.
pub fn explicit_flag(v: &JsValue) -> f64 {
    match v {
        JsValue::Str(s) if lower_is(s, &["yes", "true"]) => 1.0,
        JsValue::Bool(true) => 1.0,
        _ => 0.0,
    }
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    feed.explicit = explicit_flag(&first_if_array(prop(channel, "itunes:explicit")?));
    Ok(())
}
