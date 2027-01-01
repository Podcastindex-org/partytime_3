//! `<podcast:person role group img href>name</podcast:person>` (one or several): role defaults to "host",
//! group to "cast" (both lower-cased); a person with a non-blank name becomes an nfpersons row; img and href are
//! percent-encoded where latin1 cannot hold them (D-004).

use super::super::is_undefined;
use crate::emit::batches::id;
use crate::jscompat::convert::to_js_string;
use crate::jscompat::ops::prop;
use crate::jscompat::string::{js_trim, to_lower, JsString};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::{latin1_url, truncate_string};

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "podcast:person")?;
    if is_undefined(raw) {
        return Ok(());
    }
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        one => vec![one],
    };
    for person in list {
        let mut name = JsString::new();
        let (mut role, mut group) = (JsString::from("host"), JsString::from("cast"));
        let (mut img, mut href) = (JsString::new(), JsString::new());
        match person {
            JsValue::Str(s) => name = s.clone(),
            JsValue::Obj(_) | JsValue::Arr(_) => {
                let text = prop(person, "#text")?;
                if !is_undefined(text) {
                    name = to_js_string(text);
                }
                let attr = prop(person, "attr")?;
                if attr.type_of() == "object" {
                    if let JsValue::Str(r) = prop(attr, "@_role")? {
                        if !r.is_empty() {
                            role = to_lower(r);
                        }
                    }
                    if let JsValue::Str(g) = prop(attr, "@_group")? {
                        if !g.is_empty() {
                            group = to_lower(g);
                        }
                    }
                    if let JsValue::Str(i) = prop(attr, "@_img")? {
                        img = i.clone();
                    }
                    if let JsValue::Str(h) = prop(attr, "@_href")? {
                        href = h.clone();
                    }
                }
            }
            _ => {}
        }
        let t = |s: &JsString, n: f64| truncate_string(&JsValue::Str(s.clone()), &JsValue::Num(n));
        let name = t(&js_trim(&name), 128.0);
        if !name.is_empty() {
            let row = vec![
                feed.id.clone(),
                JsValue::Str(name),
                JsValue::Str(t(&role, 128.0)),
                JsValue::Str(t(&group, 128.0)),
                JsValue::Str(t(&latin1_url(&img), 768.0)), // D-004: percent-encoded for latin1
                JsValue::Str(t(&latin1_url(&href), 768.0)),
            ];
            feed.channel_rows.push((id::FEED_PERSONS, row));
        }
    }
    Ok(())
}
