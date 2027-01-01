//! Feed-file text adapters that run before XML parsing.

pub mod feed_file;
pub mod listing;
pub mod youtube;

use regex::Regex;
use std::sync::OnceLock;

/// `xml.replace(/<\?xml-stylesheet.*?\?>/gs, '')`.
pub fn strip_stylesheets(xml: &str) -> String {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(?s)<\?xml-stylesheet.*?\?>").unwrap())
        .replace_all(xml, "")
        .into_owned()
}

/// partytime2's body preparation before validation: `data.trim()`, the YouTube conversion (by the feed's
/// URL from the database row), then the stylesheet strip.
pub fn prepare_body(data: &str, feed_url: &str) -> String {
    let mut content = crate::jscompat::string::trim(data).to_string();
    if feed_url.contains("https://youtube.com/feeds/videos.xml")
        || feed_url.contains("https://www.youtube.com/feeds/videos.xml")
    {
        content = youtube::youtube_convert_to_rss(&content, feed_url);
    }
    strip_stylesheets(&content)
}
