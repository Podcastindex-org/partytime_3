//! partytime2's per-feed working state: `feedObj` (`FeedState`) and its `items[]` (`ItemRecord`). Fields
//! that the JS fills with whatever the database row or the parse holds stay `JsValue`s, so later JS
//! operators (`==`, `+`, `typeof`) see the same values.

use crate::jscompat::string::JsString;
use crate::jsvalue::{JsError, JsValue};

/// Why processing stopped early.
#[derive(Clone, Debug, PartialEq)]
pub enum Stop {
    /// An uncaught JS exception: the process exits with code 1.
    Throw(JsError),
}

impl From<JsError> for Stop {
    fn from(e: JsError) -> Stop {
        Stop::Throw(e)
    }
}

impl Stop {
    pub fn type_error(message: &str) -> Stop {
        Stop::Throw(JsError {
            name: "TypeError",
            message: message.to_string(),
        })
    }
    pub fn reference_error(name: &str) -> Stop {
        Stop::Throw(JsError {
            name: "ReferenceError",
            message: format!("{name} is not defined"),
        })
    }
}

/// `feedObj`.
#[derive(Clone, Debug, Default)]
pub struct FeedState {
    pub id: JsValue,
    pub itunes_id: JsValue,
    pub podcast_guid: JsValue,
    pub podcast_medium: JsValue,
    pub url: JsValue,
    /// 0 RSS, 1 Atom, 9 unsupported.
    pub type_: f64,
    pub language: JsValue,
    pub last_item_update_time: JsValue,
    pub newest_item_pub_date: f64,
    pub oldest_item_pub_date: f64,
    pub item_count: f64,
    pub live_item_count: f64,
    pub update_frequency: f64,
    pub dead: JsValue,
    pub priority: JsValue,
    /// `findPubSubLinks`: `false`, or the hub and self hrefs (both non-empty strings).
    pub pubsub: Option<(JsString, JsString)>,
    pub podcast_locked: f64,
    pub podcast_owner: JsValue,
    /// Starts as `null`; `+=` turns it into a string.
    pub item_content: JsValue,
    pub item_content_hash: JsValue,
    /// Whether the RSS item branch replaced `item_content_hash`; until then it is the very same value as
    /// `old_item_content_hash` (both read `feed.item_content_hash`).
    pub item_content_hash_replaced: bool,
    pub old_item_content_hash: JsValue,

    // From the feed file header.
    pub feed_size: f64,
    pub last_modified_date: f64,
    pub etag: JsString,
    pub last_check_date: f64,
    /// `feed.hiddenGenerator`, sniffed from the body.
    pub hidden_generator: Option<&'static str>,

    // Channel values.
    pub title: JsValue,
    pub link: JsValue,
    pub generator: JsValue,
    pub pub_date: JsValue,
    pub last_build_date: JsValue,
    pub itunes_type: JsValue,
    pub itunes_new_feed_url: JsValue,
    pub itunes_block: JsValue,
    pub categories: Vec<JsString>,
    pub itunes_author: JsValue,
    pub itunes_owner_email: JsValue,
    pub itunes_owner_name: JsValue,
    pub itunes_image: JsValue,
    pub image: JsValue,
    pub explicit: f64,
    pub description: JsValue,

    pub items: Vec<ItemRecord>,
    /// Rows for the channel-level batches (value, funding, guid, medium, podroll, location, persons, live
    /// items), in the order the families add them: (batch id, values).
    pub channel_rows: Vec<(usize, Vec<JsValue>)>,
    /// `timestarted` and `Math.floor(Date.now() / 1000)` (one frozen clock per run).
    pub timestarted: f64,
    pub now_secs: f64,
    /// `feedObj.lastUpdate`, set when an item INSERT is issued.
    pub last_update: Option<f64>,
}

/// One entry of `feedObj.items`.
#[derive(Clone, Debug, Default)]
pub struct ItemRecord {
    pub title: JsValue,
    pub link: JsValue,
    pub itunes_episode: JsValue,
    pub itunes_episode_type: JsValue,
    pub itunes_season: JsValue,
    pub itunes_explicit: f64,
    pub itunes_duration: JsValue,
    pub enclosure_url: JsString,
    pub enclosure_length: f64,
    pub enclosure_type: JsValue,
    pub pub_date: f64,
    /// A string for RSS; for Atom the entry's raw `id`.
    pub guid: JsValue,
    pub description: JsValue,
    pub itunes_image: JsString,
    /// A string for RSS; for Atom the feed's raw `image.url` (or "").
    pub image: JsValue,
    pub children: ItemChildren,
}

/// The child rows an item's INSERT callback adds, keyed by the reply's `insertId`. The callback adds
/// transcripts, chapters, soundbites, persons, social interacts, the value block and its time splits, in
/// that order, which is also the order the item families run in; so each family appends its rows here.
#[derive(Clone, Debug, Default)]
pub struct ItemChildren {
    /// (batch id, the values after `itemid`).
    pub rows: Vec<(usize, Vec<JsValue>)>,
}

impl ItemChildren {
    pub fn push(&mut self, batch: usize, values: Vec<JsValue>) {
        self.rows.push((batch, values));
    }
}
