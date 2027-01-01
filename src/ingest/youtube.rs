//! partytime2's `youTubeConvertToRSS(xml, ytUrl)`: rewrites a YouTube channel Atom feed into RSS with
//! regular expressions (no XML parser), byte for byte.

use crate::jscompat::v8date;
use regex::Regex;
use std::sync::OnceLock;

/// `matchTagContent`: the text between the first `<tag>` and the next `</tag>` (dotall, lazy).
fn match_tag_content<'a>(xml: &'a str, tag: &str) -> &'a str {
    let open = format!("<{}>", tag);
    let close = format!("</{}>", tag);
    if let Some(start) = xml.find(&open) {
        let from = start + open.len();
        if let Some(len) = xml[from..].find(&close) {
            return &xml[from..from + len];
        }
    }
    ""
}

/// `matchAttribute`: `new RegExp('<' + tag + '[^>]*?' + attribute + '="(.*?)"', 's')`.
fn match_attribute(xml: &str, tag: &str, attribute: &str) -> String {
    let re = Regex::new(&format!(
        r#"(?s)<{}[^>]*?{}="(.*?)""#,
        regex::escape(tag),
        regex::escape(attribute)
    ))
    .unwrap();
    re.captures(xml).map(|c| c[1].to_string()).unwrap_or_default()
}

fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

pub fn youtube_convert_to_rss(xml: &str, yt_url: &str) -> String {
    static ENTRY: OnceLock<Regex> = OnceLock::new();
    let entry_re = ENTRY.get_or_init(|| Regex::new(r"<entry>[\s\S]*?</entry>").unwrap());
    let feed_title = match_tag_content(xml, "title");
    let feed_author = match_tag_content(xml, "name");
    let feed_image = match_attribute(xml, "media:thumbnail", "url");

    let mut out = format!(
        "\n<rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\">\n  <channel>\n    <title>{}</title>\n    <link>{}</link>\n    <image>\n      <url>{}</url>\n    </image>\n    <itunes:image href=\"{}\"/>\n    <itunes:author>{}</itunes:author>\n    <description>This is an auto-generated podcast feed from YouTube.</description>\n",
        escape_xml(feed_title),
        escape_xml(yt_url),
        escape_xml(&feed_image),
        escape_xml(&feed_image),
        escape_xml(feed_author),
    );
    for m in entry_re.find_iter(xml) {
        let entry = m.as_str();
        let title = match_tag_content(entry, "title");
        let video_id = match_tag_content(entry, "yt:videoId");
        let published = match_tag_content(entry, "published");
        let media_content = match_attribute(entry, "media:content", "url");
        let media_thumbnail = match_attribute(entry, "media:thumbnail", "url");
        let description = match_tag_content(entry, "media:description");
        let embed_link = format!("https://www.youtube.com/embed/{}", video_id);
        let pub_date = v8date::to_utc_string(v8date::parse_date_str(published));
        out.push_str(&format!(
            "\n    <item>\n      <title>{}</title>\n      <description>{}</description>\n      <itunes:image href=\"{}\"/>\n      <link>{}</link>\n      <guid>{}</guid>\n      <pubDate>{}</pubDate>\n      <enclosure url=\"{}\" type=\"video/youtube-embed\" />\n    </item>",
            escape_xml(title),
            escape_xml(description),
            escape_xml(&media_thumbnail),
            escape_xml(&embed_link),
            escape_xml(&embed_link),
            pub_date,
            escape_xml(&media_content),
        ));
    }
    out.push_str("\n  </channel>\n</rss>");
    out
}
