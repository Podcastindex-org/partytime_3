//! `<generator>`: first of several; an object's text; non-strings "". A WordPress generator is replaced
//! by the generator hidden in a comment (Castos/SSP, Blubrry/PowerPress), when one was found.

use super::super::{is_object, is_str, is_undefined};
use crate::jscompat::ops::{first_if_array, index_of, prop};
use crate::jscompat::string::to_lower;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let mut g = first_if_array(prop(channel, "generator")?);
    if is_object(&g) {
        let text = prop(&g, "#text")?;
        if !is_undefined(text) {
            g = text.clone();
        }
    }
    if !is_str(&g) {
        g = JsValue::str("");
    }
    if let (Some(hidden), JsValue::Str(s)) = (feed.hidden_generator, &g) {
        if index_of(&to_lower(s), "wordpress.org") > -1 {
            g = JsValue::str(hidden);
        }
    }
    feed.generator = g;
    Ok(())
}
