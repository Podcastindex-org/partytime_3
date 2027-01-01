//! `<itunes:author>` (first of several; an object gives its text) and `<itunes:owner>`'s email and name.
//! Non-strings end up "".

use super::super::{is_object, is_str, is_undefined};
use crate::jscompat::ops::{first_if_array, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let author = prop(channel, "itunes:author")?;
    if !is_undefined(author) {
        let mut a = first_if_array(author);
        if is_object(&a) {
            let text = prop(&a, "#text")?;
            if !is_undefined(text) {
                a = text.clone();
            }
        }
        feed.itunes_author = a;
    }
    let owner = prop(channel, "itunes:owner")?;
    if !is_undefined(owner) {
        let email = prop(owner, "itunes:email")?;
        if !is_undefined(email) {
            feed.itunes_owner_email = email.clone();
        }
        let name = prop(owner, "itunes:name")?;
        if !is_undefined(name) {
            feed.itunes_owner_name = name.clone();
        }
    }
    for v in [
        &mut feed.itunes_author,
        &mut feed.itunes_owner_email,
        &mut feed.itunes_owner_name,
    ] {
        if !is_str(v) {
            *v = JsValue::str("");
        }
    }
    Ok(())
}
