//! RSS `<channel>` tag families, in the order partytime2.js runs them ("Key attributes" through the live
//! items). Families only read their own elements, except where noted, so each file is a direct port of its
//! JS block.

pub mod categories;
pub mod description;
pub mod explicit;
pub mod funding;
pub mod generator;
pub mod guid;
pub mod image;
pub mod itunes_block;
pub mod itunes_type;
pub mod language;
pub mod link;
pub mod live_item;
pub mod location;
pub mod locked;
pub mod medium;
pub mod new_feed_url;
pub mod owner;
pub mod persons;
pub mod podroll;
pub mod pub_date;
pub mod pubsub;
pub mod title;
pub mod value;

use crate::jsvalue::JsValue;
use crate::model::{FeedState, Stop};

pub type ChannelFn = fn(&JsValue, &mut FeedState) -> Result<(), Stop>;

/// (the element the family reads, its function), in JS execution order.
pub const REGISTRY: &[(&str, ChannelFn)] = &[
    ("atom:link", pubsub::apply),
    ("title", title::apply),
    ("itunes:category", categories::apply),
    ("itunes:author", owner::apply),
    ("pubDate", pub_date::apply),
    ("language", language::apply),
    ("itunes:block", itunes_block::apply),
    ("itunes:type", itunes_type::apply),
    ("itunes:new-feed-url", new_feed_url::apply),
    // Reads feed.hidden_generator (sniffed from the body before parsing).
    ("generator", generator::apply),
    ("itunes:image", image::apply),
    ("itunes:explicit", explicit::apply),
    ("description", description::apply),
    // The JS cleans a string link right after the title and settles the link here; nothing in between
    // reads it. Reads feed.url.
    ("link", link::apply),
    ("podcast:value", value::apply),
    // Reads feed.itunes_owner_email (itunes:author, above).
    ("podcast:locked", locked::apply),
    ("podcast:funding", funding::apply),
    ("podcast:guid", guid::apply),
    ("podcast:medium", medium::apply),
    ("podcast:podroll", podroll::apply),
    ("podcast:location", location::apply),
    ("podcast:person", persons::apply),
    ("podcast:liveItem", live_item::apply),
];

/// Runs every channel family on `channel` (`theFeed.rss.channel`).
pub fn apply_all(channel: &JsValue, feed: &mut FeedState) -> Result<(), Stop> {
    for (_, f) in REGISTRY {
        f(channel, feed)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::batches::id;
    use crate::fxp::parser::{parse_str, ParseOptions};
    use crate::jscompat::ops::path;

    fn channel(inner: &str) -> JsValue {
        let tree = parse_str(&format!("<rss><channel>{inner}</channel></rss>"), &ParseOptions::prod()).unwrap();
        path(&tree, &["rss", "channel"]).unwrap().clone()
    }

    fn run(inner: &str) -> Result<FeedState, Stop> {
        let mut f = FeedState {
            podcast_owner: JsValue::str(""),
            ..Default::default()
        };
        apply_all(&channel(inner), &mut f).map(|()| f)
    }

    #[test]
    fn the_title_is_trimmed_and_loses_its_line_breaks() {
        assert_eq!(run("<title>  A\r\n B  </title>").unwrap().title, JsValue::str("A B"));
        assert_eq!(run("<title>12</title>").unwrap().title, JsValue::str("12"));
        assert_eq!(run("<title><b>x</b></title>").unwrap().title, JsValue::str(""));
    }

    #[test]
    fn a_link_object_without_text_or_attributes_throws() {
        assert!(matches!(run("<link><a>x</a></link>"), Err(Stop::Throw(e)) if e.name == "TypeError"));
        assert_eq!(
            run(r#"<link href="h"><a>x</a></link>"#).unwrap().link,
            JsValue::str("h")
        );
    }

    #[test]
    fn a_nbsp_itunes_type_is_not_empty_and_becomes_episodic() {
        assert_eq!(
            run("<itunes:type>&#160;</itunes:type>").unwrap().itunes_type,
            JsValue::str("episodic")
        );
        assert_eq!(
            run("<itunes:type></itunes:type>").unwrap().itunes_type,
            JsValue::str("")
        );
    }

    /// The channel families' rows for one batch, with feed id 7 and the clock at 1758801600.
    fn rows(inner: &str, batch: usize) -> Result<Vec<Vec<JsValue>>, Stop> {
        let mut f = FeedState {
            id: JsValue::Num(7.0),
            podcast_owner: JsValue::str(""),
            timestarted: 1758801600.0,
            now_secs: 1758801600.0,
            item_content: JsValue::Null,
            ..Default::default()
        };
        apply_all(&channel(inner), &mut f)?;
        Ok(f.channel_rows
            .into_iter()
            .filter(|(b, _)| *b == batch)
            .map(|(_, v)| v)
            .collect())
    }

    fn s(x: &str) -> JsValue {
        JsValue::str(x)
    }

    fn n(x: f64) -> JsValue {
        JsValue::Num(x)
    }

    #[test]
    fn the_last_lightning_value_block_is_stored_as_json() {
        let xml = r#"<podcast:value type="lightning" method="a"/><podcast:value type="HBD"/><podcast:value type="lightning" method="b"><podcast:valueRecipient name="n" split="50" fee="Yes"/></podcast:value>"#;
        let json = r#"{"model":{"type":"lightning","method":"b"},"destinations":[{"name":"n","split":50,"fee":true}]}"#;
        assert_eq!(
            rows(xml, id::VALUE).unwrap(),
            vec![vec![n(7.0), s(json), n(0.0), n(1758801600.0)]]
        );
    }

    #[test]
    fn a_guid_is_stored_only_up_to_36_units() {
        let g36 = "a".repeat(36);
        assert_eq!(
            rows(&format!("<podcast:guid>{g36}</podcast:guid>"), id::GUID).unwrap(),
            vec![vec![n(7.0), s(&g36)]]
        );
        assert!(rows(&format!("<podcast:guid>{g36}b</podcast:guid>"), id::GUID)
            .unwrap()
            .is_empty());
    }

    #[test]
    fn the_first_location_of_each_rel_is_kept() {
        let xml = r#"<podcast:location geo="GEO:1,2" country="us">A</podcast:location><podcast:location>B</podcast:location><podcast:location rel="Creator">C</podcast:location>"#;
        assert_eq!(
            rows(xml, id::LOCATION).unwrap(),
            vec![
                vec![n(7.0), s("subject"), s("A"), s(""), s("US"), s("1,2")],
                vec![n(7.0), s("creator"), s("C"), s(""), s(""), s("")],
            ]
        );
    }

    #[test]
    fn persons_default_to_host_and_cast_and_need_a_name() {
        let xml = r#"<podcast:person>  Jane  </podcast:person><podcast:person role="Guest"> </podcast:person>"#;
        assert_eq!(
            rows(xml, id::FEED_PERSONS).unwrap(),
            vec![vec![n(7.0), s("Jane"), s("host"), s("cast"), s(""), s("")]]
        );
    }

    #[test]
    fn podroll_items_need_two_elements_and_attributes() {
        assert!(rows(
            r#"<podcast:podroll><podcast:remoteItem feedGuid="g"/></podcast:podroll>"#,
            id::PODROLL
        )
        .unwrap()
        .is_empty());
        let bad = r#"<podcast:podroll><podcast:remoteItem feedGuid="g"/><podcast:remoteItem/></podcast:podroll>"#;
        assert!(matches!(rows(bad, id::PODROLL), Err(Stop::Throw(e)) if e.name == "TypeError"));
    }

    #[test]
    fn funding_needs_a_url() {
        assert!(rows("<podcast:funding>Support</podcast:funding>", id::FUNDING)
            .unwrap()
            .is_empty());
        let xml = r#"<podcast:funding url="https://f.example">Support</podcast:funding>"#;
        assert_eq!(
            rows(xml, id::FUNDING).unwrap(),
            vec![vec![n(7.0), s("https://f.example"), s("Support")]]
        );
    }

    #[test]
    fn an_ended_live_item_is_kept_for_a_day_and_every_one_feeds_the_content_string() {
        let xml = r#"<podcast:liveItem status="ended" end="Thu, 25 Sep 2025 00:00:00 GMT"><enclosure url="https://e.com/l.mp3"/><guid>g1</guid></podcast:liveItem><podcast:liveItem status="ended" end="Mon, 01 Jan 2024 00:00:00 GMT"><enclosure url="https://e.com/m.mp3"/></podcast:liveItem>"#;
        let live = rows(xml, id::LIVE_ITEM).unwrap();
        assert_eq!(live.len(), 1);
        assert_eq!(
            (&live[0][4], &live[0][7], &live[0][14]),
            (&s("g1"), &s("https://e.com/l.mp3"), &n(2.0))
        );
        let mut f = FeedState {
            podcast_owner: s(""),
            item_content: JsValue::Null,
            ..Default::default()
        };
        apply_all(&channel(xml), &mut f).unwrap();
        assert_eq!(f.item_content, s("nullhttps://e.com/l.mp3https://e.com/m.mp3"));
    }
}
