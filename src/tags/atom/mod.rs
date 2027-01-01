//! Atom feeds (`<feed>` roots, type 1): the feed-level values, then every `<entry>` (no 1000-entry cap, no
//! item-content hash, no child rows). The JS reads each entry's pubdate back from `item.updated`, which the
//! items it built do not have, so the newest and oldest item dates stay 0; the feed pubdate is `updated`.

pub mod entry;
pub mod links;

use crate::jscompat::ops::{first, prop};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};
use crate::tags::channel::explicit::explicit_flag;
use crate::tags::channel::pubsub::find_pub_sub_links;
use crate::tags::util::pub_date_to_timestamp;
use crate::tags::{is_object, is_str, is_undefined};

/// `theFeed.feed` → `feedObj`.
pub fn apply(fe: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    feed.type_ = 1.0;
    let get = |k: &str| prop(fe, k).cloned();
    feed.title = get("title")?;
    feed.link = get("link")?;
    feed.description = get("subtitle")?;
    feed.language = get("language")?;
    feed.generator = get("generator")?;
    feed.pub_date = get("updated")?;
    feed.last_build_date = get("updated")?;
    feed.itunes_type = get("itunes:type")?;
    feed.itunes_new_feed_url = get("itunes:new-feed-url")?;
    let author = prop(fe, "author")?;
    if is_object(author) {
        if let n @ JsValue::Str(_) = prop(author, "name")? {
            feed.itunes_author = n.clone();
            feed.itunes_owner_name = n.clone();
        }
        if let m @ JsValue::Str(_) = prop(author, "email")? {
            feed.itunes_owner_email = m.clone();
        }
    }
    feed.pubsub = find_pub_sub_links(fe)?;

    // Title: first of several, an object's string text, else "".
    let t = prop(fe, "title")?;
    if matches!(t, JsValue::Arr(_)) {
        feed.title = first(t);
    }
    if is_object(&feed.title) {
        if let s @ JsValue::Str(_) = prop(&feed.title, "#text")? {
            feed.title = s.clone();
        }
    }
    if !is_str(&feed.title) {
        feed.title = JsValue::str("");
    }

    // Description (subtitle): first of several; an object's string text; an object with a string `#html`
    // takes its `#text` (whatever it is).
    if matches!(feed.description, JsValue::Arr(_)) {
        feed.description = first(&feed.description);
    }
    if is_object(&feed.description) {
        if let s @ JsValue::Str(_) = prop(&feed.description, "#text")? {
            feed.description = s.clone();
        }
        if let JsValue::Str(_) = prop(&feed.description, "#html")? {
            feed.description = prop(&feed.description, "#text")?.clone();
        }
    }
    if !is_str(&feed.description) {
        feed.description = JsValue::str("");
    }

    // Link: as for RSS (an object with neither text nor attributes throws).
    let l = prop(fe, "link")?;
    if matches!(l, JsValue::Arr(_)) {
        feed.link = first(l);
    }
    if is_object(&feed.link) {
        let text = prop(&feed.link, "#text")?;
        if !is_undefined(text) {
            feed.link = text.clone();
        } else {
            let href = prop(prop(&feed.link, "attr")?, "@_href")?;
            if !is_undefined(href) {
                feed.link = href.clone();
            } else if !is_undefined(&feed.url) && feed.url == JsValue::str("string") {
                feed.link = feed.url.clone();
            }
        }
    }
    if !is_str(&feed.link) {
        feed.link = JsValue::str("");
    }

    // Generator: first of several, an object's text, else "".
    let g = prop(fe, "generator")?;
    if matches!(g, JsValue::Arr(_)) {
        feed.generator = first(g);
    }
    if is_object(&feed.generator) {
        let text = prop(&feed.generator, "#text")?;
        if !is_undefined(text) {
            feed.generator = text.clone();
        }
    }
    if !is_str(&feed.generator) {
        feed.generator = JsValue::str("");
    }

    feed.explicit = explicit_flag(prop(fe, "itunes:explicit")?);

    // Images: the iTunes image's href (an object without attributes throws) or its raw value; the image is
    // `image.url` of any type, else "".
    let ii = prop(fe, "itunes:image")?;
    if !is_undefined(ii) {
        feed.itunes_image = if is_object(ii) {
            prop(prop(ii, "attr")?, "@_href")?.clone()
        } else {
            ii.clone()
        };
    }
    feed.image = JsValue::str("");
    let im = prop(fe, "image")?;
    if !is_undefined(im) {
        let u = prop(im, "url")?;
        if !is_undefined(u) {
            feed.image = u.clone();
        }
    }

    feed.items = Vec::new();
    let entries = prop(fe, "entry")?;
    if !is_undefined(entries) {
        let list: Vec<&JsValue> = match entries {
            JsValue::Arr(items) => items.iter().collect(),
            one => vec![one],
        };
        for e in list {
            feed.item_count += 1.0;
            if let Some(rec) = entry::entry(e, &feed.image)? {
                feed.items.push(rec);
            }
        }
        feed.newest_item_pub_date = 0.0;
        feed.oldest_item_pub_date = 0.0;
    }

    if is_undefined(&feed.pub_date) {
        feed.pub_date = if is_undefined(&feed.last_build_date) {
            JsValue::Num(0.0)
        } else {
            feed.last_build_date.clone()
        };
    }
    if let JsValue::Str(_) = feed.pub_date {
        feed.pub_date = JsValue::Num(pub_date_to_timestamp(&feed.pub_date));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fxp::parser::{parse_str, ParseOptions};
    use crate::jscompat::ops::path;

    fn run(inner: &str) -> Result<FeedState, Stop> {
        let tree = parse_str(&format!("<feed>{inner}</feed>"), &ParseOptions::prod()).unwrap();
        let mut f = FeedState::default();
        apply(path(&tree, &["feed"]).unwrap(), &mut f).map(|()| f)
    }

    #[test]
    fn an_entry_with_id_0_is_skipped_and_the_item_dates_stay_0() {
        let f = run(r#"<updated>2025-09-24T10:00:00Z</updated><entry><id>0</id><link rel="enclosure" href="https://e.com/a.mp3"/></entry><entry><id>e2</id><updated>2025-09-24T10:00:00Z</updated><link rel="enclosure" href="https://e.com/b.mp3"/></entry>"#).unwrap();
        assert_eq!((f.items.len(), f.item_count, f.newest_item_pub_date), (1, 2.0, 0.0));
        assert_eq!(f.items[0].pub_date, 1758708000.0);
        assert_eq!(f.pub_date, JsValue::Num(1758708000.0));
        assert_eq!(f.type_, 1.0);
    }

    #[test]
    fn a_single_link_without_attributes_throws_when_looking_for_an_enclosure() {
        assert!(
            matches!(run("<entry><id>e</id><link><x/></link></entry>"), Err(Stop::Throw(e)) if e.name == "TypeError")
        );
        assert!(run("<entry><id>e</id><link>t</link></entry>").unwrap().items.is_empty());
    }
}
