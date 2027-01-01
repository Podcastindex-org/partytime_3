//! partytime2's single-row statements, as the JS concatenates them before `mysql.format` fills the `?`s.
//! Arguments that the JS concatenates (table names from global.conf, the purge host id, clauses) arrive as
//! the already-stringified JS values (`'' + v`, so a missing config key reads "undefined").

/// The feed-list SELECT (`feedIdClause` is "(feeds.id = 1 OR …)" or " TRUE=FALSE ").
pub fn select_feed_list(feeds_table: &str, feed_id_clause: &str, limit: u32) -> String {
    format!(
        "SELECT feeds.id, feeds.title, feeds.url, feeds.content, feeds.newest_item_pubdate, feeds.update_frequency, \
         feeds.podcast_owner, feeds.parsenow, feeds.dead, feeds.priority, MIN(apple.itunes_id) AS apple_itunes_id, \
         feeds.itunes_id AS itunes_id, feeds.chash, COUNT(nfitems.id) AS itemcount, guids.guid AS podcastguid, \
         feeds.podcast_chapters AS item_content_hash FROM {feeds_table} AS feeds \
         LEFT JOIN directory_apple AS apple ON feeds.url = apple.feed_url \
         LEFT JOIN nfitems AS nfitems ON feeds.id = nfitems.feedid \
         LEFT JOIN nfguids AS guids ON feeds.id = guids.feedid \
         WHERE {feed_id_clause} GROUP BY feeds.id ORDER BY feeds.id ASC LIMIT {limit}"
    )
}

/// The `checkone` SELECT. The URL is interpolated unescaped, as partytime2 did: a `"` in it ends the literal and
/// breaks the statement. It comes from the command line, never from a feed. Escape it if URLs ever come from
/// anywhere else.
pub fn select_checkone(feeds_table: &str, url: &str, limit: u32) -> String {
    format!(
        "SELECT feeds.id, feeds.url, feeds.content, apple.itunes_id FROM {feeds_table} AS feeds \
         LEFT JOIN directory_apple AS apple ON feeds.url = apple.feed_url \
         WHERE feeds.url = \"{url}\" ORDER BY feeds.id ASC LIMIT {limit}"
    )
}

/// `updateErrorFeeds`: one per 4xx/5xx/other file. Binds: now, status, id.
pub fn error_feed_update(feeds_table: &str) -> String {
    format!("UPDATE {feeds_table} SET lastcheck=?,lasthttpstatus=?,updated=0, pullnow=0, parsenow=0 WHERE id=?")
}

/// `updateUnchangedFeeds`: one for all 304/429/201 files. Binds: now, then each id.
pub fn unchanged_update(feeds_table: &str, where_clause: &str) -> String {
    format!("UPDATE {feeds_table} SET lastcheck=?,updated=0, pullnow=0, parsenow=0 WHERE {where_clause}")
}

/// `markFeedAsUnparseable`. Binds: etag, type, lastCheckDate, id.
pub fn unparseable(feeds_table: &str) -> String {
    format!(
        "UPDATE {feeds_table} SET content=?,type=?,lastcheck=?,generator=\"\",title=\"\",link=\"\",description=\"\",\
         itunes_author=\"\",itunes_owner_name=\"\",itunes_owner_email=\"\",itunes_new_feed_url=\"\",explicit=0,image=\"\",\
         itunes_type=\"\",lasthttpstatus=200,updated=0, pullnow=0, parsenow=0 WHERE id=?"
    )
}

/// `markFeedAsOversized`. Binds: now, id.
pub fn oversized(feeds_table: &str) -> String {
    format!("UPDATE {feeds_table} SET lastcheck=?,lasthttpstatus=200,updated=0, pullnow=0, parsenow=0 WHERE id=?")
}

/// The parse-error path. Binds: itunesId, lastCheckDate, id.
pub fn error_path_update(feeds_table: &str, last_http_status: u32) -> String {
    format!(
        "UPDATE {feeds_table} SET itunes_id=?,updated=0,lastcheck=?,lasthttpstatus={last_http_status},\
         parse_errors=parse_errors+1,pullnow=0,parsenow=0 WHERE id=?"
    )
}

/// The parsenow=2 purge. Binds: feed id.
pub fn purge(items_table: &str, host_id: &str) -> String {
    format!("UPDATE {items_table} SET `purge`={host_id} WHERE feedid=?")
}

/// The item INSERT, with the ON DUPLICATE KEY UPDATE tail when `odku`. 15 binds.
pub fn item_insert(items_table: &str, odku: bool) -> String {
    let mut s = format!(
        "INSERT INTO {items_table} (feedid,title,link,description,guid,timestamp,timeadded,enclosure_url,\
         enclosure_length,enclosure_type,itunes_episode,itunes_episode_type,itunes_explicit,itunes_duration,\
         itunes_season,`purge`,image) VALUES (?,?,?,?,?,?,UNIX_TIMESTAMP(now()),?,?,?,?,?,?,?,?,0,?)"
    );
    if odku {
        s.push_str(
            " ON DUPLICATE KEY UPDATE title = VALUES(title), link = VALUES(link), timestamp = VALUES(timestamp), \
             timeadded = VALUES(timeadded), description = VALUES(description), enclosure_url = VALUES(enclosure_url), \
             enclosure_length = VALUES(enclosure_length), enclosure_type = VALUES(enclosure_type), \
             itunes_episode = VALUES(itunes_episode), itunes_episode_type = VALUES(itunes_episode_type), \
             itunes_explicit = VALUES(itunes_explicit), itunes_duration = VALUES(itunes_duration), \
             itunes_season = VALUES(itunes_season), image = VALUES(image), id = LAST_INSERT_ID(id) ",
        );
    }
    s
}

/// The feed UPDATE after a good parse (`lastupdate_clause` is "" or "lastupdate=N,"). 30 binds.
pub fn feed_update(feeds_table: &str, lastupdate_clause: &str) -> String {
    format!(
        "UPDATE {feeds_table} SET type=?,generator=?,title=?,{lastupdate_clause}lastmod=?,lastcheck=?,content=?,link=?,\
         description=?,itunes_author=?,itunes_owner_name=?,itunes_owner_email=?,itunes_new_feed_url=?,explicit=?,\
         image=?,artwork_url_600=?,itunes_type=?,itunes_id=?,dead=?,parse_errors=0,errors=0,updated=0,pubdate=?,\
         lasthttpstatus=200,lastgoodhttpstatus=?,lastparse=UNIX_TIMESTAMP(now()), pullnow=0,parsenow=0,\
         newest_item_pubdate=?,update_frequency=?,language=?,chash=?,oldest_item_pubdate=?,item_count=?,\
         podcast_chapters=?,podcast_locked=?,podcast_owner=? WHERE id=? LIMIT 1"
    )
}

#[cfg(test)]
mod tests {
    use super::item_insert;

    #[test]
    fn the_odku_item_insert_asks_mysql_for_the_updated_rows_id() {
        let s = item_insert("nfitems", true);
        assert!(s.ends_with("image = VALUES(image), id = LAST_INSERT_ID(id) "), "{s}");
        assert_eq!(s.matches("LAST_INSERT_ID").count(), 1);
    }

    #[test]
    fn the_plain_item_insert_is_unchanged() {
        let s = item_insert("nfitems", false);
        assert!(!s.contains("ON DUPLICATE") && !s.contains("LAST_INSERT_ID"), "{s}");
        assert!(s.ends_with("0,?)"), "{s}");
    }
}
