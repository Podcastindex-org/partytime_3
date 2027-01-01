//! One `<entry>`: skipped without an id (or an id `== ""`) or without an enclosure link; otherwise an item
//! with the first enclosure, the first alternate link, the title (text, `itunes:title`, trimmed), the
//! description (`itunes:summary`, `description`, then the content's text, trimmed), `itunes:explicit`, a
//! string `itunes:duration` and `itunes:episode`. The guid is the raw id; the image is the feed's.

use super::links::{find_alternate_links, find_enclosures};
use crate::jscompat::convert::to_js_string;
use crate::jscompat::ops::{first_if_array, is_nan, loose_eq, prop};
use crate::jscompat::string::js_trim;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::channel::explicit::explicit_flag;
use crate::tags::util::{episode_digits, pub_date_to_timestamp, time_to_seconds, truncate_string};
use crate::tags::{is_object, is_undefined, ne_empty};

pub fn entry(e: &JsValue, image: &JsValue) -> Result<Option<ItemRecord>, Stop> {
    let id = prop(e, "id")?;
    if is_undefined(id) || loose_eq(id, &JsValue::str("")) {
        return Ok(None);
    }
    let enclosures = match find_enclosures(e)? {
        Some(list) if !list.is_empty() => list,
        _ => return Ok(None),
    };
    let (url, length, kind) = enclosures[0].clone();
    let n4000 = JsValue::Num(4000.0);

    let mut title = first_if_array(prop(e, "title")?);
    if is_object(&title) {
        let text = prop(&title, "#text")?;
        if !is_undefined(text) {
            title = text.clone();
        }
    }
    let mut title = match title {
        JsValue::Str(s) => s,
        _ => Default::default(),
    };
    if let JsValue::Str(t) = prop(e, "itunes:title")? {
        if !t.is_empty() {
            title = t.clone();
        }
    }
    let title = js_trim(&title);

    let mut link = JsValue::str("");
    if let Some(links) = find_alternate_links(e)? {
        if let Some(first) = links.first() {
            link = JsValue::Str(first.clone());
        }
    }

    let mut desc = prop(e, "content")?.clone();
    let summary = prop(e, "itunes:summary")?;
    if matches!(summary, JsValue::Str(_)) && ne_empty(summary) {
        desc = JsValue::Str(truncate_string(summary, &n4000));
    }
    let d = prop(e, "description")?;
    if !is_undefined(d) && ne_empty(d) {
        let ce = prop(d, "content:encoded")?;
        desc = JsValue::Str(truncate_string(
            if matches!(ce, JsValue::Str(_)) { ce } else { d },
            &n4000,
        ));
    }
    let content = first_if_array(prop(e, "content")?);
    if is_object(&content) {
        if let t @ JsValue::Str(_) = prop(&content, "#text")? {
            desc = JsValue::Str(truncate_string(t, &n4000));
        }
    }
    let desc = match &desc {
        JsValue::Str(s) => js_trim(s),
        _ => Default::default(),
    };

    let duration = match prop(e, "itunes:duration")? {
        JsValue::Str(s) => {
            let d = time_to_seconds(&s.to_utf8_lossy());
            if is_nan(&d) {
                JsValue::Num(0.0)
            } else {
                d
            }
        }
        _ => JsValue::Num(0.0),
    };
    let mut episode = prop(e, "itunes:episode")?.clone();
    if let JsValue::Str(s) = &episode {
        episode = episode_digits(&to_js_string(&JsValue::Str(s.clone())).to_utf8_lossy());
    }
    if !matches!(episode, JsValue::Num(_)) {
        episode = JsValue::Undefined;
    }

    Ok(Some(ItemRecord {
        title: JsValue::Str(title),
        link,
        itunes_episode: episode,
        itunes_episode_type: prop(e, "itunes:episodeType")?.clone(),
        itunes_explicit: explicit_flag(prop(e, "itunes:explicit")?),
        itunes_duration: duration,
        enclosure_url: url,
        enclosure_length: length,
        enclosure_type: kind,
        pub_date: pub_date_to_timestamp(prop(e, "updated")?),
        guid: id.clone(),
        description: JsValue::Str(desc),
        image: image.clone(),
        ..Default::default()
    }))
}
