//! One iteration of partytime2's feed loop: the database row → `feedObj`, the feed file, the validate/fix-up
//! ladder, the RSS tag families, the derived fields (identity hash, update frequency, insert gate) and the
//! statements: item INSERTs, the feed UPDATE, or the error / unparseable / oversized UPDATE.
//!
//! Streaming: the parser hands each `rss > channel > item` to the item families
//! as it closes (`ItemStream`) and keeps no tree of it. The JS runs the channel families before the items,
//! so an item's throw and its item-content appends wait until the channel families have run. A document
//! whose items the channel placeholder cannot stand for (two `rss` or `channel` elements, an unclosed
//! item) is parsed again as one tree.

use crate::emit::batches::id;
use crate::emit::effects::Effect;
use crate::emit::statements;
use crate::fxp::ladder::validate_and_stream;
use crate::fxp::parser::{parse, ItemSink};
use crate::ingest::feed_file::read_feed_file_200;
use crate::ingest::prepare_body;
use crate::jscompat::convert::to_js_string;
use crate::jscompat::number::to_string;
use crate::jscompat::ops::{add, greater_than, index_of, is_nan, loose_eq, path, prop};
use crate::jscompat::string::{js_trim, to_lower, trim, JsString};
use crate::jsvalue::JsValue;
use crate::model::{FeedState, ItemRecord, Stop};
use crate::quirks;
use crate::run::{Cont, Run};
use crate::tags::util::{fix_itunes_episode_type, pub_date_to_timestamp, sanitize_url, truncate_int, truncate_string};
use crate::tags::{atom, channel, is_str, item, ne_empty};
use sha2::{Digest, Sha256};

/// `lgMaxMemoryUsed`.
pub const LG_MAX_MEMORY_USED: f64 = 150_000_000.0;
/// `maxContentLength` was 35,000,000 in partytime2; D-005 raised it to aggrivator's `MAX_BODY_LENGTH` (70 MiB,
/// also a `>` test), so every body the fetcher files as `<id>_200.txt` is parsed.
pub const MAX_CONTENT_LENGTH: u64 = 73_400_320;

/// `insertCategories`' static lookup (index = category id).
const CATLOOKUP: [&str; 113] = [
    "",
    "arts",
    "books",
    "design",
    "fashion",
    "beauty",
    "food",
    "performing",
    "visual",
    "business",
    "careers",
    "entrepreneurship",
    "investing",
    "management",
    "marketing",
    "nonprofit",
    "comedy",
    "interviews",
    "improv",
    "standup",
    "education",
    "courses",
    "howto",
    "language",
    "learning",
    "selfimprovement",
    "fiction",
    "drama",
    "history",
    "health",
    "fitness",
    "alternative",
    "medicine",
    "mental",
    "nutrition",
    "sexuality",
    "kids",
    "family",
    "parenting",
    "pets",
    "animals",
    "stories",
    "leisure",
    "animation",
    "manga",
    "automotive",
    "aviation",
    "crafts",
    "games",
    "hobbies",
    "home",
    "garden",
    "videogames",
    "music",
    "commentary",
    "news",
    "daily",
    "entertainment",
    "government",
    "politics",
    "buddhism",
    "christianity",
    "hinduism",
    "islam",
    "judaism",
    "religion",
    "spirituality",
    "science",
    "astronomy",
    "chemistry",
    "earth",
    "life",
    "mathematics",
    "natural",
    "nature",
    "physics",
    "social",
    "society",
    "culture",
    "documentary",
    "personal",
    "journals",
    "philosophy",
    "places",
    "travel",
    "relationships",
    "sports",
    "baseball",
    "basketball",
    "cricket",
    "fantasy",
    "football",
    "golf",
    "hockey",
    "rugby",
    "running",
    "soccer",
    "swimming",
    "tennis",
    "volleyball",
    "wilderness",
    "wrestling",
    "technology",
    "truecrime",
    "tv",
    "film",
    "aftershows",
    "reviews",
    "climate",
    "weather",
    "tabletop",
    "role-playing",
    "cryptocurrency",
];

fn num(n: f64) -> JsValue {
    JsValue::Num(n)
}

fn trunc(v: &JsValue, n: f64) -> JsValue {
    JsValue::Str(truncate_string(v, &num(n)))
}

fn url(v: &JsValue) -> Result<JsValue, Stop> {
    Ok(JsValue::Str(sanitize_url(v)?))
}

/// `calculateUpdateFrequency(itemTimes)`.
fn update_frequency(times: &[f64], timestarted: f64) -> f64 {
    let ago = |days: f64| timestarted - 86400.0 * days;
    let newer = |days: f64| times.iter().filter(|&&t| t > ago(days)).count();
    if newer(400.0) == 0 {
        return 9.0;
    }
    if newer(200.0) == 0 {
        return 8.0;
    }
    if newer(100.0) == 0 {
        return 7.0;
    }
    for (days, f) in [
        (5.0, 1.0),
        (10.0, 2.0),
        (20.0, 3.0),
        (40.0, 4.0),
        (100.0, 5.0),
        (200.0, 6.0),
    ] {
        if newer(days) > 1 {
            return f;
        }
    }
    if newer(400.0) >= 1 {
        return 7.0;
    }
    0.0
}

/// `enclosureUrl.replace(/\&amp\;/gi, '&')`.
fn replace_amp_ci(s: &JsString) -> JsString {
    let u = s.to_utf16();
    let pat: Vec<u16> = "&amp;".encode_utf16().collect();
    let mut out = Vec::with_capacity(u.len());
    let mut i = 0;
    while i < u.len() {
        if i + pat.len() <= u.len()
            && u[i..i + pat.len()]
                .iter()
                .zip(&pat)
                .all(|(&a, &b)| a < 128 && (a as u8).eq_ignore_ascii_case(&(b as u8)))
        {
            out.push(b'&' as u16);
            i += pat.len();
        } else {
            out.push(u[i]);
            i += 1;
        }
    }
    JsString::from_utf16(&out)
}

/// One feed's items through the gate and the item families, in document order (at most 1,000, as
/// `item.slice(0, 1000)`). A throw is kept, and later items are skipped: it is raised after the channel
/// families, where the JS would have thrown.
struct ItemStream {
    now_secs: f64,
    seen: usize,
    count: f64,
    items: Vec<ItemRecord>,
    captured: Vec<JsValue>,
    stop: Option<Stop>,
}

impl ItemStream {
    fn new(now_secs: f64) -> Self {
        ItemStream {
            now_secs,
            seen: 0,
            count: 0.0,
            items: Vec::new(),
            captured: Vec::new(),
            stop: None,
        }
    }
}

impl ItemSink for ItemStream {
    fn item(&mut self, it: &JsValue) {
        self.seen += 1;
        if self.seen > 1000 || self.stop.is_some() {
            return;
        }
        self.count += 1.0;
        let mut ctx = item::ItemCtx {
            capture: self.items.len() <= item::ITEM_CONTENT_HASH_MAX_CAPTURE,
            captured: &mut self.captured,
            now_secs: self.now_secs,
        };
        let rec = item::start(it, &mut ctx).and_then(|rec| match rec {
            Some(mut rec) => item::apply_all(it, &mut rec, &mut ctx).map(|()| Some(rec)),
            None => Ok(None),
        });
        match rec {
            Ok(Some(rec)) => self.items.push(rec),
            Ok(None) => {}
            Err(stop) => self.stop = Some(stop),
        }
    }
}

/// The streamed items belong to `theFeed.rss.channel`: one `rss` object with one `channel` object.
fn streamed_channel(tree: &JsValue) -> bool {
    match prop(tree, "rss") {
        Ok(rss @ JsValue::Obj(_)) => matches!(prop(rss, "channel"), Ok(JsValue::Obj(_))),
        _ => false,
    }
}

impl Run<'_> {
    pub(crate) fn process_feed(&mut self, row: &JsValue) -> Result<(), Stop> {
        let feed = |k: &str| prop(row, k).cloned();
        feed("parsenow")?;
        let feed_id = feed("id")?;
        let opts = quirks::parse_options(&feed_id);

        let mut f = FeedState {
            id: feed_id.clone(),
            itunes_id: feed("itunes_id")?,
            podcast_guid: feed("podcastguid")?,
            podcast_medium: JsValue::str("podcast"),
            url: feed("url")?,
            language: JsValue::str("en"),
            last_item_update_time: feed("newest_item_pubdate")?,
            dead: feed("dead")?,
            priority: feed("priority")?,
            podcast_owner: feed("podcast_owner")?,
            item_content: JsValue::Null,
            timestarted: self.timestarted,
            now_secs: self.now_secs(),
            item_content_hash: feed("item_content_hash")?,
            old_item_content_hash: feed("item_content_hash")?,
            ..Default::default()
        };
        // contentLength: feed.content.length (throws for a null content).
        prop(&feed("content")?, "length")?;
        let apple = feed("apple_itunes_id")?;
        if let JsValue::Num(a) = apple {
            if a > 0.0 && (!matches!(f.itunes_id, JsValue::Num(_)) || f.itunes_id == num(0.0)) {
                f.itunes_id = apple.clone();
            }
        }

        let id_str = to_js_string(&feed_id).to_utf8_lossy().into_owned();
        let file200 = format!("/opt/aggrivator/feeds/{id_str}_200.txt");
        if quirks::saves_a_copy(&feed_id) {
            let to = format!("/opt/aggrivator/saved/{id_str}_200.txt");
            let ok = self.fs.copy(&file200, &to).is_ok();
            self.effects.push(Effect::Copy {
                from: file200.clone(),
                to,
                ok,
            });
        }
        if self.lg_current_working_size > LG_MAX_MEMORY_USED {
            return Ok(());
        }
        let size = self.fs.size(&file200).unwrap_or(0);
        if size > MAX_CONTENT_LENGTH {
            self.loggit(2, |_| {
                format!(
                    "Feed file too large ({size} bytes). Skipping feed: [{} | {}]",
                    to_js_string(&feed_id).to_utf8_lossy(),
                    to_js_string(&f.url).to_utf8_lossy()
                )
            })?;
            self.delete_feed_file(&feed_id, "200");
            let sql = statements::oversized(&self.conf("tables", "cg_table_newsfeeds")?);
            self.query(&sql, Some(vec![num(self.now_secs()), feed_id]), Cont::FeedRow);
            return Ok(());
        }

        // readFeedFile200 returns "" when the file cannot be read, and `"".data.trim()` throws.
        let bytes = self
            .fs
            .read(&file200)
            .map_err(|_| Stop::type_error("Cannot read properties of undefined (reading 'trim')"))?;
        let file = read_feed_file_200(&bytes);
        drop(bytes);
        let content = trim(&file.data);
        let data_len = file.data.encode_utf16().count() as f64;
        self.lg_current_working_size += data_len;
        f.feed_size = data_len;
        if content.contains("podcast_generator=\"SSP by Castos") {
            f.hidden_generator = Some("Castos/SSP");
        }
        if content.contains("podcast_generator=\"Blubrry PowerPress") {
            f.hidden_generator = Some("Blubrry/PowerPress");
        }
        f.last_modified_date = file.last_modified_date;
        f.etag = file.etag.clone();
        f.last_check_date = file.last_check_date;
        self.delete_feed_file(&feed_id, "200");

        let url_str = match &f.url {
            JsValue::Str(s) => s.to_utf8_lossy().into_owned(),
            _ => return Err(Stop::type_error("feed.url.indexOf is not a function")),
        };
        let body = prepare_body(content, &url_str);
        drop(file);
        let mut stream = ItemStream::new(f.now_secs);
        let ladder = validate_and_stream(body, &opts, &mut stream);
        let (the_feed, stream) = match ladder.parsed {
            Some(Ok(p)) if p.items == 0 => (p.tree, None),
            Some(Ok(p)) if !p.fallback && streamed_channel(&p.tree) => (p.tree, Some(stream)),
            Some(Ok(_)) => {
                let units: Vec<u16> = ladder.content.encode_utf16().collect();
                match parse(&units, &opts) {
                    Ok(tree) => (tree, None),
                    Err(_) => return self.error_path(&f, &ladder.content),
                }
            }
            _ => return self.error_path(&f, &ladder.content),
        };
        drop(ladder.content);

        let rss = prop(&the_feed, "rss")?;
        if rss.type_of() == "object" {
            let ch = prop(rss, "channel")?;
            if matches!(ch, JsValue::Undefined) {
                return self.unparseable(&f, 0.0);
            }
            let ch = ch.clone();
            self.rss(&ch, &mut f, stream)?;
        } else if prop(&the_feed, "feed")?.type_of() == "object" {
            let fe = prop(&the_feed, "feed")?.clone();
            atom::apply(&fe, &mut f)?;
        } else {
            return self.unparseable(&f, 9.0);
        }
        self.finish(row, &the_feed, f)
    }

    /// `markFeedAsUnparseable`: binds etag, type, lastCheckDate, id.
    fn unparseable(&mut self, f: &FeedState, type_: f64) -> Result<(), Stop> {
        let sql = statements::unparseable(&self.conf("tables", "cg_table_newsfeeds")?);
        let binds = vec![
            JsValue::Str(f.etag.clone()),
            num(type_),
            num(f.last_check_date),
            f.id.clone(),
        ];
        self.query(&sql, Some(binds), Cont::FeedRow);
        Ok(())
    }

    /// The parse-error path: save the (fixed-up) body, then count a parse error.
    fn error_path(&mut self, f: &FeedState, content: &str) -> Result<(), Stop> {
        let p = format!(
            "/opt/aggrivator/saved/{}_error.txt",
            to_js_string(&f.id).to_utf8_lossy()
        );
        let written = self.fs.write(&p, content.as_bytes()).ok().map(|()| {
            let sha: String = Sha256::digest(content.as_bytes())
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect();
            (sha, content.len())
        });
        self.effects.push(Effect::Write { path: p, written });
        let status = if content.contains("wait while your request is being verified") && content.contains("cloudflare")
        {
            986
        } else {
            200
        };
        let sql = statements::error_path_update(&self.conf("tables", "cg_table_newsfeeds")?, status);
        let binds = vec![f.itunes_id.clone(), num(f.last_check_date), f.id.clone()];
        self.query(&sql, Some(binds), Cont::FeedRow);
        // An else branch in partytime2, not a `continue`: the loop goes on to `feedWorkCount++`.
        self.feed_work_count += 1;
        Ok(())
    }

    /// The RSS branch: channel families, items, the item-content hash, newest/oldest item dates, pubDate.
    /// `streamed`: the items the parser already ran through `ItemStream`; `None` takes them from the tree.
    fn rss(&mut self, ch: &JsValue, f: &mut FeedState, streamed: Option<ItemStream>) -> Result<(), Stop> {
        channel::apply_all(ch, f)?;
        for (batch, values) in std::mem::take(&mut f.channel_rows) {
            self.batches.get_mut(batch).push_values(values);
        }
        f.items = Vec::new();
        let stream = match streamed {
            Some(s) => Some(s),
            None => match prop(ch, "item")? {
                JsValue::Undefined => None,
                items => {
                    let mut s = ItemStream::new(f.now_secs);
                    match items {
                        JsValue::Arr(a) => a.iter().for_each(|it| s.item(it)),
                        other => s.item(other),
                    }
                    Some(s)
                }
            },
        };
        if let Some(s) = stream {
            if let Some(stop) = s.stop {
                return Err(stop);
            }
            f.item_count += s.count;
            f.items = s.items;
            let mut item_content = std::mem::take(&mut f.item_content);
            for v in &s.captured {
                item_content = add(&item_content, v);
            }
            if !is_str(&item_content) {
                item_content = JsValue::str("");
            }
            f.item_content_hash = Run::md5(&item_content);
            f.item_content_hash_replaced = true;
            f.item_content = item_content;

            let mut newest = 0.0;
            for it in &f.items {
                let t = it.pub_date;
                if t > newest && t <= self.timestarted {
                    newest = t;
                }
            }
            f.newest_item_pub_date = newest;
            let mut oldest = newest;
            for it in &f.items {
                if it.pub_date < oldest && it.pub_date > 0.0 {
                    oldest = it.pub_date;
                }
            }
            f.oldest_item_pub_date = oldest;
        }

        let pd = &f.pub_date;
        if matches!(pd, JsValue::Undefined) || loose_eq(pd, &JsValue::str("")) || loose_eq(pd, &num(0.0)) || is_nan(pd)
        {
            f.pub_date = match &f.last_build_date {
                JsValue::Str(_) => f.last_build_date.clone(),
                _ => num(0.0),
            };
        }
        if is_str(&f.pub_date) {
            f.pub_date = num(pub_date_to_timestamp(&f.pub_date));
        }
        if !matches!(f.pub_date, JsValue::Num(_)) || loose_eq(&f.pub_date, &num(0.0)) {
            f.pub_date = num(f.newest_item_pub_date);
        }
        Ok(())
    }

    /// After the format branch: identity hash, update frequency, the insert gate with the item INSERTs,
    /// categories and pubsub, then the feed UPDATE.
    fn finish(&mut self, row: &JsValue, the_feed: &JsValue, mut f: FeedState) -> Result<(), Stop> {
        let feed = |k: &str| prop(row, k).cloned();
        let mut h = add(&f.title, &f.link);
        for v in [
            &f.language,
            &f.generator,
            &f.itunes_author,
            &f.itunes_owner_name,
            &f.itunes_owner_email,
        ] {
            h = add(&h, v);
        }
        let feed_hash = Run::md5(&h);
        let times: Vec<f64> = f.items.iter().map(|i| i.pub_date).collect();
        f.update_frequency = update_frequency(&times, self.timestarted);

        // Without <item>s both hashes are one value, and `x != x` is false even for an object.
        let hash_changed = f.item_content_hash_replaced
            && !loose_eq(&f.item_content_hash, &f.old_item_content_hash)
            && ne_empty(&f.old_item_content_hash);
        let parsenow = feed("parsenow")?;
        let gate = !loose_eq(&num(f.newest_item_pub_date), &f.last_item_update_time)
            || hash_changed
            || loose_eq(&feed("itemcount")?, &num(0.0))
            || greater_than(&parsenow, &num(0.0));
        if gate {
            if loose_eq(&parsenow, &num(2.0)) {
                let sql = statements::purge(
                    &self.conf("tables", "cg_table_newsfeed_items")?,
                    &self.conf("partytime", "cg_partytime_hostid")?,
                );
                self.query(&sql, Some(vec![feed("id")?]), Cont::Purge);
            }
            let items = std::mem::take(&mut f.items);
            let odku = loose_eq(&parsenow, &num(2.0)) || (hash_changed && items.len() < 1000);
            for it in items {
                self.insert_item(&mut f, it, odku)?;
            }
            if !f.categories.is_empty() {
                self.insert_categories(&f.id, &f.categories);
            }
            if let Some((hub, this)) = &f.pubsub {
                if index_of(hub, "http") == 0 && index_of(this, "http") == 0 {
                    let b = vec![f.id.clone(), JsValue::Str(hub.clone()), JsValue::Str(this.clone())];
                    self.batches.get_mut(id::PUBSUB).push(" (?,?,?),", b);
                }
            }
        }

        if quirks::reads_channel_title(&f.id) {
            path(the_feed, &["rss", "channel", "title"])?;
        }

        let lastupdate_clause = f
            .last_update
            .map_or(String::new(), |t| format!("lastupdate={},", to_string(t)));
        if let JsValue::Str(b) = &f.itunes_block {
            let b = js_trim(&to_lower(b));
            if !quirks::ignores_itunes_block(&f.id) && (b.as_str() == Some("yes") || b.as_str() == Some("true")) {
                f.dead = num(1.0);
            }
        }
        self.feed_work_count += 1;
        let sql = statements::feed_update(&self.conf("tables", "cg_table_newsfeeds")?, &lastupdate_clause);
        let binds = vec![
            num(f.type_),
            trunc(&f.generator, 127.0),
            trunc(&f.title, 768.0),
            num(f.last_modified_date),
            num(f.last_check_date),
            JsValue::Str(f.etag.clone()),
            url(&f.link)?,
            trunc(&f.description, 9000.0),
            trunc(&f.itunes_author, 2000.0),
            trunc(&f.itunes_owner_name, 1000.0),
            trunc(&f.itunes_owner_email, 1000.0),
            url(&f.itunes_new_feed_url)?,
            num(f.explicit),
            url(&f.image)?,
            url(&f.itunes_image)?,
            f.itunes_type.clone(),
            f.itunes_id.clone(),
            f.dead.clone(),
            num(truncate_int(&f.pub_date)),
            num(f.last_check_date),
            num(truncate_int(&num(f.newest_item_pub_date))),
            num(f.update_frequency),
            trunc(&f.language, 8.0),
            feed_hash,
            num(truncate_int(&num(f.oldest_item_pub_date))),
            num(truncate_int(&num(f.item_count))),
            f.item_content_hash.clone(),
            num(f.podcast_locked),
            trunc(&f.podcast_owner, 255.0),
            f.id.clone(),
        ];
        self.query(&sql, Some(binds), Cont::FeedRow);
        Ok(())
    }

    fn insert_item(&mut self, f: &mut FeedState, mut it: ItemRecord, odku: bool) -> Result<(), Stop> {
        self.item_queries_queued += 1;
        let mut enclosure_url = sanitize_url(&JsValue::Str(it.enclosure_url.clone()))?;
        if index_of(&to_lower(&enclosure_url), "&amp;") > -1 {
            enclosure_url = replace_amp_ci(&enclosure_url);
        }
        if index_of(&enclosure_url, "http") != 0 {
            return Ok(());
        }
        if greater_than(&it.itunes_episode, &num(1000000.0)) {
            it.itunes_episode = num(1000000.0);
        }
        if it.enclosure_length > 922337203685477580.0 {
            it.enclosure_length = 0.0;
        }
        f.last_update = Some(self.now_secs());
        let sql = statements::item_insert(&self.conf("tables", "cg_table_newsfeed_items")?, odku);
        let binds = vec![
            f.id.clone(),
            trunc(&it.title, 1024.0),
            url(&it.link)?,
            trunc(&it.description, 9000.0),
            trunc(&it.guid, 740.0),
            num(it.pub_date),
            JsValue::Str(enclosure_url),
            num(it.enclosure_length),
            trunc(&it.enclosure_type, 128.0),
            it.itunes_episode.clone(),
            JsValue::str(fix_itunes_episode_type(&it.itunes_episode_type)),
            num(it.itunes_explicit),
            num(truncate_int(&it.itunes_duration)),
            num(truncate_int(&it.itunes_season)),
            it.image.clone(),
        ];
        self.query(&sql, Some(binds), Cont::ItemInsert(it.children));
        Ok(())
    }

    /// `insertCategories`: compound categories, then up to 8 known ids into one nfcategories row.
    fn insert_categories(&mut self, feed_id: &JsValue, categories: &[JsString]) {
        let mut cats: Vec<String> = categories.iter().map(|c| c.to_utf8_lossy().into_owned()).collect();
        let has = |cats: &[String], w: &str| cats.iter().any(|c| c == w);
        for (a, b, both) in [
            ("video", "games", "videogames"),
            ("true", "crime", "truecrime"),
            ("after", "shows", "aftershows"),
            ("self", "improvement", "selfimprovement"),
            ("how", "to", "howto"),
        ] {
            if has(&cats, a) && has(&cats, b) {
                cats.push(both.to_string());
            }
        }
        let mut arr = [0usize; 13];
        let mut count = 0;
        for c in cats.iter().take(8) {
            let key = c.replacen(' ', "", 1).replacen('-', "", 1);
            if let Some(cat) = CATLOOKUP.iter().position(|&k| k == key) {
                if cat > 0 {
                    arr[count + 1] = cat;
                    count += 1;
                }
            }
        }
        if count > 0 {
            let ids: Vec<String> = arr[1..=10].iter().map(|n| n.to_string()).collect();
            let row = format!("({},{}),", to_js_string(feed_id).to_utf8_lossy(), ids.join(","));
            self.batches.get_mut(id::CATMAP).push_raw(&row);
        }
    }
}
