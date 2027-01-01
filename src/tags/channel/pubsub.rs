//! `findPubSubLinks`: `rel="hub"` and `rel="self"` hrefs from a `<link>` array, then an `<atom:link>` array
//! (a single element of either is ignored); the last non-empty href of each wins.

use crate::jscompat::ops::prop;
use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

fn scan(links: &JsValue, hub: &mut JsString, this: &mut JsString) -> Result<(), Stop> {
    let JsValue::Arr(items) = links else { return Ok(()) };
    for item in items {
        let attr = prop(item, "attr")?;
        if attr.type_of() != "object" {
            continue;
        }
        let Some(rel) = prop(attr, "@_rel")?.as_js_str() else {
            continue;
        };
        let href = match prop(attr, "@_href")? {
            JsValue::Str(h) if !h.is_empty() => Some(h),
            _ => None,
        };
        if rel.as_str() == Some("hub") {
            match href {
                Some(h) => *hub = h.clone(),
                None => continue,
            }
        }
        if rel.as_str() == Some("self") {
            if let Some(h) = href {
                *this = h.clone();
            }
        }
    }
    Ok(())
}

pub fn find_pub_sub_links(channel: &JsValue) -> Result<Option<(JsString, JsString)>, Stop> {
    let (mut hub, mut this) = (JsString::new(), JsString::new());
    scan(prop(channel, "link")?, &mut hub, &mut this)?;
    scan(prop(channel, "atom:link")?, &mut hub, &mut this)?;
    Ok((!hub.is_empty() && !this.is_empty()).then_some((hub, this)))
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    feed.pubsub = find_pub_sub_links(channel)?;
    Ok(())
}
