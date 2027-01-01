//! The multi-row child statements partytime2 accumulates during the run (`insertsX` strings and
//! `insertsXBind` arrays) and issues at the end, in its fixed flush order. Channel-level rows are added
//! while a feed is processed; item-level rows are added in the item INSERT callbacks, keyed by the reply's
//! `insertId`.

use crate::jsvalue::JsValue;

/// One row of a batch: its placeholder group as partytime2 appends it (`" (?,?,?),"`, or the inlined
/// `"(101,1,0,…),"` of nfcategories) and the bind values that fill it (none for nfcategories).
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub placeholders: String,
    pub binds: Vec<JsValue>,
}

/// One `INSERT … VALUES <rows> ON DUPLICATE KEY UPDATE …` batch. The rows are kept apart so that D-002 can issue
/// any one of them alone (`row_statement`); the flush statement is still `pre` + every row + `post`, byte for
/// byte what partytime2 builds from its `insertsX` string.
#[derive(Clone, Debug)]
pub struct Batch {
    pub table: &'static str,
    pub pre: &'static str,
    pub post: &'static str,
    pub rows: Vec<Row>,
    /// False for nfcategories, whose values are written into the row text and which is issued without binds.
    with_binds: bool,
}

impl Batch {
    fn new(table: &'static str, pre: &'static str, post: &'static str, with_binds: bool) -> Batch {
        Batch {
            table,
            pre,
            post,
            rows: Vec::new(),
            with_binds,
        }
    }

    /// Adds one row: its placeholder group and its bind values.
    pub fn push(&mut self, placeholders: &str, values: Vec<JsValue>) {
        assert!(self.with_binds, "batch has binds");
        self.rows.push(Row {
            placeholders: placeholders.to_string(),
            binds: values,
        });
    }

    /// Adds one row of `values.len()` placeholders (`" (?,?,…),"`, every batch but nfcategories).
    pub fn push_values(&mut self, values: Vec<JsValue>) {
        let placeholders = format!(" ({}),", vec!["?"; values.len()].join(","));
        self.push(&placeholders, values);
    }

    /// Adds one row whose values are already in the text (nfcategories): no binds.
    pub fn push_raw(&mut self, row: &str) {
        assert!(!self.with_binds, "batch has no binds");
        self.rows.push(Row {
            placeholders: row.to_string(),
            binds: Vec::new(),
        });
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    pub fn clear(&mut self) {
        self.rows.clear();
    }

    /// partytime2's accumulated `insertsX` string: every row's placeholder group, in order.
    pub fn inserts(&self) -> String {
        self.rows.iter().map(|r| r.placeholders.as_str()).collect()
    }

    /// partytime2's `insertsXBind` array: every row's binds, in order; `None` for a batch issued without binds.
    pub fn binds(&self) -> Option<Vec<JsValue>> {
        self.with_binds
            .then(|| self.rows.iter().flat_map(|r| r.binds.iter().cloned()).collect())
    }

    /// The flush statement: the trailing comma dropped, pre + rows + post.
    pub fn statement(&self) -> String {
        self.wrap(&self.inserts())
    }

    /// D-002: the statement for row `i` (0-based) alone, built exactly as the whole batch is.
    pub fn row_statement(&self, i: usize) -> String {
        self.wrap(&self.rows[i].placeholders)
    }

    /// D-002: the binds of row `i` alone; `None` for a batch issued without binds.
    pub fn row_binds(&self, i: usize) -> Option<Vec<JsValue>> {
        self.with_binds.then(|| self.rows[i].binds.clone())
    }

    fn wrap(&self, rows: &str) -> String {
        let rows = rows.strip_suffix(',').unwrap_or(rows);
        format!("{}{}{}", self.pre, rows, self.post)
    }
}

/// Index of each batch in [`Batches::list`], which is the flush order.
pub mod id {
    pub const CATMAP: usize = 0;
    pub const PUBSUB: usize = 1;
    pub const CHAPTERS: usize = 2;
    pub const SOUNDBITES: usize = 3;
    pub const PERSONS: usize = 4;
    pub const SOCIAL_INTERACT: usize = 5;
    pub const TRANSCRIPTS: usize = 6;
    pub const VALUE_ITEM: usize = 7;
    pub const VALUE_TIME_SPLIT: usize = 8;
    pub const VALUE: usize = 9;
    pub const FUNDING: usize = 10;
    pub const GUID: usize = 11;
    pub const MEDIUM: usize = 12;
    pub const PODROLL: usize = 13;
    pub const LOCATION: usize = 14;
    pub const FEED_PERSONS: usize = 15;
    pub const LIVE_ITEM: usize = 16;
}

pub struct Batches {
    pub list: Vec<Batch>,
}

impl Default for Batches {
    fn default() -> Self {
        Self::new()
    }
}

impl Batches {
    /// The statements exactly as partytime2.js declares them (`stmtPre*`/`stmtPost*`), in flush order.
    pub fn new() -> Batches {
        let b = Batch::new;
        Batches {
            list: vec![
                b("nfcategories",
                  "INSERT INTO `nfcategories` (`feedid`, `catid1`, `catid2`, `catid3`, `catid4`, `catid5`, `catid6`, `catid7`, `catid8`, `catid9`, `catid10`) VALUES ",
                  " ON DUPLICATE KEY UPDATE catid1 = VALUES(catid1),catid2 = VALUES(catid2),catid3 = VALUES(catid3),catid4 = VALUES(catid4),catid5 = VALUES(catid5),catid6 = VALUES(catid6),catid7 = VALUES(catid7),catid8 = VALUES(catid8),catid9 = VALUES(catid9),catid10 = VALUES(catid10) ",
                  false),
                b("pubsub",
                  "INSERT INTO `pubsub` (`feedid`, `hub_url`, `self_url`) VALUES ",
                  " ON DUPLICATE KEY UPDATE hub_url = VALUES(hub_url),self_url = VALUES(self_url) ",
                  true),
                b("nfitem_chapters",
                  "INSERT INTO `nfitem_chapters` (`itemid`, `url`, `type`) VALUES ",
                  " ON DUPLICATE KEY UPDATE url = VALUES(url), type = VALUES(type) ",
                  true),
                b("nfitem_soundbites",
                  "INSERT INTO `nfitem_soundbites` (`itemid`, `title`, `start_time`, `duration`) VALUES ",
                  " ON DUPLICATE KEY UPDATE title = VALUES(title) ",
                  true),
                b("nfitem_persons",
                  "INSERT INTO `nfitem_persons` (`itemid`, `name`, `role`, `grp`, `img`, `href`) VALUES ",
                  " ON DUPLICATE KEY UPDATE name = VALUES(name), role = VALUES(role), grp = VALUES(grp), img = VALUES(img), href = VALUES(href) ",
                  true),
                b("nfitem_socialinteract",
                  "INSERT INTO `nfitem_socialinteract` (`itemid`, `uri`, `protocol`, `accountId`, `accountUrl`, `priority`) VALUES ",
                  " ON DUPLICATE KEY UPDATE protocol = VALUES(protocol), accountId = VALUES(accountId), accountUrl = VALUES(accountUrl), priority = VALUES(priority) ",
                  true),
                b("nfitem_transcripts",
                  "INSERT INTO `nfitem_transcripts` (`itemid`, `url`, `type`) VALUES ",
                  " ON DUPLICATE KEY UPDATE url = VALUES(url), type = VALUES(type) ",
                  true),
                b("nfitem_value",
                  "INSERT INTO `nfitem_value` (`itemid`, `value_block`, `type`, `createdon`) VALUES ",
                  " ON DUPLICATE KEY UPDATE value_block = VALUES(value_block), type = VALUES(type) ",
                  true),
                b("nfitem_valuetimesplits",
                  "INSERT INTO `nfitem_valuetimesplits` (`itemid`, `start_time`, `duration`, `remote_start_time`, `remote_percentage`, `feed_guid`, `feed_url`, `item_guid`, `medium`) VALUES ",
                  " ON DUPLICATE KEY UPDATE remote_start_time = VALUES(remote_start_time), remote_percentage = VALUES(remote_percentage), feed_guid = VALUES(feed_guid), feed_url = VALUES(feed_url), item_guid = VALUES(item_guid), `medium` = VALUES(`medium`) ",
                  true),
                b("nfvalue",
                  "INSERT INTO `nfvalue` (`feedid`, `value_block`, `type`, `createdon`) VALUES ",
                  " ON DUPLICATE KEY UPDATE value_block = VALUES(value_block), type = VALUES(type) ",
                  true),
                b("nffunding",
                  "INSERT INTO `nffunding` (`feedid`, `url`, `message`) VALUES ",
                  " ON DUPLICATE KEY UPDATE url = VALUES(url), message = VALUES(message) ",
                  true),
                b("nfguids",
                  "INSERT INTO `nfguids` (`feedid`, `guid`) VALUES ",
                  " ON DUPLICATE KEY UPDATE guid = VALUES(guid) ",
                  true),
                b("nfmediums",
                  "INSERT INTO `nfmediums` (`feedid`, `medium`) VALUES ",
                  " ON DUPLICATE KEY UPDATE medium = VALUES(medium) ",
                  true),
                b("nfpodrolls",
                  "INSERT INTO `nfpodrolls` (`feedid`, `feed_guid`, `feed_url`, `item_guid`, `medium`) VALUES ",
                  " ON DUPLICATE KEY UPDATE feed_url = VALUES(feed_url), `medium` = VALUES(`medium`) ",
                  true),
                b("nflocations",
                  "INSERT INTO `nflocations` (`feedid`, `rel`, `locale`, `osm`, `country`, `latlon`) VALUES ",
                  " ON DUPLICATE KEY UPDATE locale = VALUES(locale), osm = VALUES(osm), country = VALUES(country), latlon = VALUES(latlon) ",
                  true),
                b("nfpersons",
                  "INSERT INTO `nfpersons` (`feedid`, `name`, `role`, `grp`, `img`, `href`) VALUES ",
                  " ON DUPLICATE KEY UPDATE role = VALUES(role), grp = VALUES(grp), img = VALUES(img) ",
                  true),
                b("nfliveitems",
                  "INSERT INTO `nfliveitems` (`feedid`, `title`, `link`, `description`, `guid`, `timestamp`, `timeadded`, `enclosure_url`, `enclosure_length`, `enclosure_type`, `itunes_explicit`, `image`, `start_time`, `end_time`, `status`, `content_link`) VALUES ",
                  " ON DUPLICATE KEY UPDATE title = VALUES(title), link = VALUES(link), timestamp = VALUES(timestamp), enclosure_url = VALUES(enclosure_url), enclosure_type = VALUES(enclosure_type), image = VALUES(image), start_time = VALUES(start_time), end_time = VALUES(end_time), status = VALUES(status) ",
                  true),
            ],
        }
    }

    pub fn get_mut(&mut self, id: usize) -> &mut Batch {
        &mut self.list[id]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_values_adds_one_placeholder_per_value() {
        let mut b = Batches::new();
        let chapters = b.get_mut(id::CHAPTERS);
        chapters.push_values(vec![JsValue::Num(1.0), JsValue::str("u"), JsValue::Num(0.0)]);
        chapters.push_values(vec![JsValue::Num(2.0), JsValue::str("v"), JsValue::Num(0.0)]);
        assert_eq!(chapters.inserts(), " (?,?,?), (?,?,?),");
        assert!(chapters.statement().contains("VALUES  (?,?,?), (?,?,?) ON DUPLICATE"));
    }

    #[test]
    fn a_row_statement_is_the_batch_with_one_row() {
        let mut b = Batches::new();
        let t = b.get_mut(id::TRANSCRIPTS);
        t.push_values(vec![JsValue::Num(1000.0), JsValue::str("u1"), JsValue::Num(3.0)]);
        t.push_values(vec![JsValue::Num(1001.0), JsValue::str("u2"), JsValue::Num(3.0)]);
        assert_eq!(t.len(), 2);
        assert_eq!(t.statement(), format!("{} (?,?,?), (?,?,?){}", t.pre, t.post));
        assert_eq!(t.row_statement(1), format!("{} (?,?,?){}", t.pre, t.post));
        assert_eq!(
            t.row_binds(1),
            Some(vec![JsValue::Num(1001.0), JsValue::str("u2"), JsValue::Num(3.0)])
        );
        assert_eq!(t.binds().unwrap().len(), 6);
        t.clear();
        assert!(t.is_empty());
    }

    #[test]
    fn a_no_binds_batch_splits_into_its_inlined_rows() {
        let mut b = Batches::new();
        let c = b.get_mut(id::CATMAP);
        c.push_raw("(101,1,0,0,0,0,0,0,0,0,0),");
        c.push_raw("(102,2,0,0,0,0,0,0,0,0,0),");
        assert_eq!(
            c.statement(),
            format!("{}(101,1,0,0,0,0,0,0,0,0,0),(102,2,0,0,0,0,0,0,0,0,0){}", c.pre, c.post)
        );
        assert_eq!(
            c.row_statement(0),
            format!("{}(101,1,0,0,0,0,0,0,0,0,0){}", c.pre, c.post)
        );
        assert_eq!(c.binds(), None);
        assert_eq!(c.row_binds(0), None);
    }
}
