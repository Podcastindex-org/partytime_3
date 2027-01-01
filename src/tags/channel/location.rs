//! `<podcast:location rel geo osm country>locale</podcast:location>` (one or several): the first location of
//! each rel ("creator", else "subject") that has a locale, osm or geo becomes an nflocations row.

use super::super::is_undefined;
use crate::emit::batches::id;
use crate::jscompat::ops::prop;
use crate::jscompat::string::{to_lower, to_upper, JsString};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::util::truncate_string;

/// `s.replace(/^geo:/i, "")`.
fn strip_geo(s: &JsString) -> JsString {
    let u = s.to_utf16();
    let prefix = u.len() >= 4
        && u[..4]
            .iter()
            .zip(b"geo:")
            .all(|(&a, &b)| a < 128 && (a as u8).eq_ignore_ascii_case(&b));
    if prefix {
        JsString::from_utf16(&u[4..])
    } else {
        s.clone()
    }
}

/// `/^[A-Za-z]{2}$/`.
fn two_letters(s: &JsString) -> bool {
    let u = s.to_utf16();
    u.len() == 2 && u.iter().all(|&c| c < 128 && (c as u8).is_ascii_alphabetic())
}

pub fn apply(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    let raw = prop(channel, "podcast:location")?;
    if is_undefined(raw) {
        return Ok(());
    }
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        one => vec![one],
    };
    let mut seen: Vec<&'static str> = Vec::new();
    for loc in list {
        let mut rel = "subject";
        let (mut locale, mut osm, mut country, mut latlon) =
            (JsString::new(), JsString::new(), JsString::new(), JsString::new());
        match loc {
            JsValue::Str(s) => locale = s.clone(),
            JsValue::Obj(_) | JsValue::Arr(_) => {
                if let JsValue::Str(t) = prop(loc, "#text")? {
                    locale = t.clone();
                }
                let attr = prop(loc, "attr")?;
                if !is_undefined(attr) {
                    if let JsValue::Str(r) = prop(attr, "@_rel")? {
                        if to_lower(r).as_str() == Some("creator") {
                            rel = "creator";
                        }
                    }
                    if let JsValue::Str(o) = prop(attr, "@_osm")? {
                        osm = o.clone();
                    }
                    if let JsValue::Str(c) = prop(attr, "@_country")? {
                        if two_letters(c) {
                            country = to_upper(c);
                        }
                    }
                    if let JsValue::Str(g) = prop(attr, "@_geo")? {
                        latlon = strip_geo(g);
                    }
                }
            }
            _ => {}
        }
        if !seen.contains(&rel) && (!locale.is_empty() || !osm.is_empty() || !latlon.is_empty()) {
            seen.push(rel);
            let t = |s: JsString, n: f64| JsValue::Str(truncate_string(&JsValue::Str(s), &JsValue::Num(n)));
            let row = vec![
                feed.id.clone(),
                JsValue::str(rel),
                t(locale, 255.0),
                t(osm, 128.0),
                t(country, 2.0),
                t(latlon, 128.0),
            ];
            feed.channel_rows.push((id::LOCATION, row));
        }
    }
    Ok(())
}
