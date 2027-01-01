//! RSS `<item>` tag families, in partytime2.js's order. `start` is the gate every item passes first
//! (an `http` enclosure and a guid); the families then fill the `ItemRecord` and append to the feed's
//! item-content string, which is hashed to detect metadata changes (first 9 kept items only). The appends
//! are recorded, not applied: the string starts with what the channel families (live items) appended, and
//! the streaming driver runs items before the channel families (`feed.rs` applies them in JS order).

pub mod chapters;
pub mod description;
pub mod duration;
pub mod enclosure;
pub mod episode;
pub mod episode_type;
pub mod explicit;
pub mod image;
pub mod link;
pub mod person;
pub mod season;
pub mod social_interact;
pub mod soundbite;
pub mod title;
pub mod transcript;
pub mod value;

use crate::jscompat::convert::to_js_string;
use crate::jscompat::number::parse_int;
use crate::jscompat::ops::{first_if_array, index_of, prop};
use crate::jscompat::string::{to_lower, JsString};
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::{pub_date_to_timestamp, truncate_string};

/// `itemContentHashMaxCapture`: items 0..=8 feed the item-content hash.
pub const ITEM_CONTENT_HASH_MAX_CAPTURE: usize = 8;

/// What a family may append to `feedObj.itemContent`.
pub struct ItemCtx<'a> {
    /// `i <= itemContentHashMaxCapture`.
    pub capture: bool,
    /// The values appended to `feedObj.itemContent`, in order.
    pub captured: &'a mut Vec<JsValue>,
    /// `Math.floor(Date.now() / 1000)` (the item value row's `createdon`).
    pub now_secs: f64,
}

impl ItemCtx<'_> {
    /// `if (i <= itemContentHashMaxCapture) feedObj.itemContent += v;`
    pub fn capture(&mut self, v: &JsValue) {
        if self.capture {
            self.captured.push(v.clone());
        }
    }
}

pub type ItemFn = fn(&JsValue, &mut ItemRecord, &mut ItemCtx) -> Result<(), Stop>;

/// (the element the family reads, its function), in JS execution order.
pub const REGISTRY: &[(&str, ItemFn)] = &[
    ("title", title::apply),
    ("link", link::apply),
    ("itunes:image", image::apply),
    ("itunes:explicit", explicit::apply),
    ("itunes:duration", duration::apply),
    ("itunes:episode", episode::apply),
    ("itunes:episodeType", episode_type::apply),
    ("itunes:season", season::apply),
    ("description", description::apply),
    ("enclosure", enclosure::apply),
    ("podcast:transcript", transcript::apply),
    ("podcast:chapters", chapters::apply),
    ("podcast:soundbite", soundbite::apply),
    ("podcast:person", person::apply),
    ("podcast:socialInteract", social_interact::apply),
    ("podcast:value", value::apply),
    // The JS then repeats the itunes:episode block, which changes nothing the second time.
];

/// The gate items and live items share: an object enclosure (first of several) whose `url` attribute
/// starts with "http" (any case), and a guid (`guid + ''`, or its string/number text), else the url when it
/// is longer than 10 characters (truncated to 738). `None` skips the item. Returns (enclosure attributes,
/// url, guid).
pub fn gate(item: &JsValue) -> Result<Option<(JsValue, JsString, JsString)>, Stop> {
    let enclosure = prop(item, "enclosure")?;
    if enclosure.type_of() != "object" {
        return Ok(None);
    }
    let enclosure = first_if_array(enclosure);
    let attr = prop(&enclosure, "attr")?;
    if matches!(attr, JsValue::Undefined) {
        return Ok(None);
    }
    let url = match prop(attr, "@_url")? {
        JsValue::Str(u) if index_of(&to_lower(u), "http") == 0 => u.clone(),
        _ => return Ok(None),
    };
    let mut guid = JsString::new();
    let g = prop(item, "guid")?;
    if !matches!(g, JsValue::Undefined) {
        guid = to_js_string(g);
        match prop(g, "#text")? {
            JsValue::Str(t) => guid = t.clone(),
            n @ JsValue::Num(_) => guid = to_js_string(n),
            _ => {}
        }
    }
    if guid.is_empty() {
        if url.utf16_len() > 10 {
            guid = truncate_string(&JsValue::Str(url.clone()), &JsValue::Num(738.0));
        } else {
            return Ok(None);
        }
    }
    Ok(Some((attr.clone(), url, guid)))
}

/// The gate and the new `feedObj.items[i]`: `None` when the item is skipped.
pub fn start(item: &JsValue, ctx: &mut ItemCtx) -> Result<Option<ItemRecord>, Stop> {
    let Some((attr, url, guid)) = gate(item)? else {
        return Ok(None);
    };
    let length = to_js_string(prop(&attr, "@_length")?);
    let rec = ItemRecord {
        title: prop(item, "title")?.clone(),
        link: prop(item, "link")?.clone(),
        itunes_episode: prop(item, "itunes:episode")?.clone(),
        itunes_episode_type: prop(item, "itunes:episodeType")?.clone(),
        itunes_season: prop(item, "itunes:season")?.clone(),
        itunes_explicit: 0.0,
        enclosure_url: url.clone(),
        enclosure_length: parse_int(&length.to_utf8_lossy()),
        enclosure_type: prop(&attr, "@_type")?.clone(),
        pub_date: pub_date_to_timestamp(prop(item, "pubDate")?),
        guid: JsValue::Str(guid),
        description: JsValue::str(""),
        ..Default::default()
    };
    ctx.capture(&JsValue::Str(url));
    Ok(Some(rec))
}

/// Runs every item family on a kept item.
pub fn apply_all(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    for (_, f) in REGISTRY {
        f(item, rec, ctx)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fxp::parser::{parse_str, ParseOptions};
    use crate::jscompat::ops::{add, path};

    /// The first item of a one-item channel through the gate and every family.
    fn run(inner: &str) -> Result<Option<ItemRecord>, Stop> {
        let xml =
            format!(r#"<rss><channel><item><enclosure url="https://e.com/a.mp3"/>{inner}</item></channel></rss>"#);
        let tree = parse_str(&xml, &ParseOptions::prod()).unwrap();
        let item = path(&tree, &["rss", "channel", "item"]).unwrap().clone();
        let mut content = Vec::new();
        let mut ctx = ItemCtx {
            capture: true,
            captured: &mut content,
            now_secs: 0.0,
        };
        let Some(mut rec) = start(&item, &mut ctx)? else {
            return Ok(None);
        };
        apply_all(&item, &mut rec, &mut ctx)?;
        Ok(Some(rec))
    }

    #[test]
    fn a_link_with_attributes_takes_the_href_even_when_there_is_none() {
        assert_eq!(run(r#"<link rel="x"/>"#).unwrap().unwrap().link, JsValue::str(""));
        assert_eq!(
            run(r#"<link rel="x">t</link>"#).unwrap().unwrap().link,
            JsValue::str("t")
        );
    }

    #[test]
    fn the_guid_falls_back_to_a_long_enough_enclosure_url() {
        assert_eq!(run("").unwrap().unwrap().guid, JsValue::str("https://e.com/a.mp3"));
        assert_eq!(run("<guid>7</guid>").unwrap().unwrap().guid, JsValue::str("7"));
    }

    #[test]
    fn later_transcript_type_checks_win() {
        let rec =
            run(r#"<podcast:transcript url="u1" type="srt+json"/><podcast:transcript url="u2" type="vtt json"/>"#)
                .unwrap()
                .unwrap();
        let rows: Vec<_> = rec.children.rows.iter().map(|(b, v)| (*b, v.clone())).collect();
        let t = crate::emit::batches::id::TRANSCRIPTS;
        assert_eq!(
            rows,
            vec![
                (t, vec![JsValue::str("u1"), JsValue::Num(2.0)]),
                (t, vec![JsValue::str("u2"), JsValue::Num(3.0)])
            ]
        );
    }

    fn content_of(inner: &str) -> JsValue {
        let xml =
            format!(r#"<rss><channel><item><enclosure url="https://e.com/a.mp3"/>{inner}</item></channel></rss>"#);
        let tree = parse_str(&xml, &ParseOptions::prod()).unwrap();
        let item = path(&tree, &["rss", "channel", "item"]).unwrap().clone();
        let mut content = Vec::new();
        let mut ctx = ItemCtx {
            capture: true,
            captured: &mut content,
            now_secs: 9.0,
        };
        let mut rec = start(&item, &mut ctx).unwrap().unwrap();
        apply_all(&item, &mut rec, &mut ctx).unwrap();
        content.iter().fold(JsValue::Null, |acc, v| add(&acc, v))
    }

    fn batch_rows(rec: &ItemRecord, batch: usize) -> Vec<Vec<JsValue>> {
        rec.children
            .rows
            .iter()
            .filter(|(b, _)| *b == batch)
            .map(|(_, v)| v.clone())
            .collect()
    }

    #[test]
    fn the_first_five_soundbites_are_kept_rounded() {
        let sb = r#"<podcast:soundbite startTime="1.5" duration="2.4">t</podcast:soundbite>"#.repeat(6);
        let rows = batch_rows(&run(&sb).unwrap().unwrap(), crate::emit::batches::id::SOUNDBITES);
        assert_eq!(
            rows,
            vec![vec![JsValue::str("t"), JsValue::Num(2.0), JsValue::Num(2.0)]; 5]
        );
    }

    #[test]
    fn an_item_value_block_appends_absent_recipient_fields_as_undefined() {
        let xml = r#"<podcast:value type="bitcoin"><podcast:valueRecipient name="n"/><podcast:valueTimeSplit startTime="3" duration="4"><podcast:remoteItem feedGuid="fg"/></podcast:valueTimeSplit></podcast:value>"#;
        let rec = run(xml).unwrap().unwrap();
        let id = crate::emit::batches::id::VALUE_ITEM;
        let json = r#"{"model":{"type":"bitcoin"},"destinations":[{"name":"n"}]}"#;
        assert_eq!(
            batch_rows(&rec, id),
            vec![vec![JsValue::str(json), JsValue::Num(2.0), JsValue::Num(0.0)]]
        );
        let vts = crate::emit::batches::id::VALUE_TIME_SPLIT;
        let s = JsValue::str;
        assert_eq!(
            batch_rows(&rec, vts),
            vec![vec![
                JsValue::Num(3.0),
                JsValue::Num(4.0),
                JsValue::Num(0.0),
                JsValue::Num(0.0),
                s("fg"),
                s(""),
                s(""),
                s("")
            ]]
        );
        let JsValue::Str(c) = content_of(xml) else {
            panic!("string content")
        };
        assert!(c
            .to_utf8_lossy()
            .ends_with("nundefinedundefinedundefinedundefinedundefinedundefined34"));
    }

    #[test]
    fn item_persons_need_attributes_and_have_no_defaults() {
        let id = crate::emit::batches::id::PERSONS;
        assert!(batch_rows(&run("<podcast:person>Jane</podcast:person>").unwrap().unwrap(), id).is_empty());
        let rec = run(r#"<podcast:person role="Host">Jane</podcast:person>"#)
            .unwrap()
            .unwrap();
        let s = JsValue::str;
        assert_eq!(
            batch_rows(&rec, id),
            vec![vec![s("Jane"), s("host"), s(""), s(""), s("")]]
        );
    }
}
