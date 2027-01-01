//! partytime2's `readFeedFile200`: the aggrivator feed file is four header lines (Last-Modified, ETag, URL,
//! check date) and the body. Empty lines are dropped everywhere (`split('\n').filter(Boolean)`), and the
//! body is re-joined with "\n" after every line.

use crate::jscompat::string::JsString;
use crate::jsvalue::JsValue;
use crate::tags::util::{truncate_int, truncate_string};

#[derive(Clone, Debug, PartialEq)]
pub struct FeedFile {
    pub last_modified_date: f64,
    pub etag: JsString,
    pub url: JsString,
    pub last_check_date: f64,
    pub data: String,
}

/// `readFeedFile200(feedId)` given the file's bytes (read as UTF-8, invalid bytes becoming U+FFFD).
pub fn read_feed_file_200(bytes: &[u8]) -> FeedFile {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.split('\n').filter(|l| !l.is_empty()).collect();
    let line = |k: usize| lines.get(k).map_or(JsValue::Undefined, |l| JsValue::str(l));
    let mut etag = truncate_string(&line(1), &JsValue::Num(8096.0));
    if etag.as_str() == Some("[[NO_ETAG]]") {
        etag = JsString::new();
    }
    let mut data = String::new();
    for l in lines.iter().skip(4) {
        data.push_str(l);
        data.push('\n');
    }
    FeedFile {
        last_modified_date: truncate_int(&line(0)),
        etag,
        url: truncate_string(&line(2), &JsValue::Num(768.0)),
        last_check_date: truncate_int(&line(3)),
        data,
    }
}
