//! partytime2.js's value helpers, ported one to one (same names in snake_case).

use crate::jscompat::convert::{to_js_string, to_number};
use crate::jscompat::number::{self, math_round, parse_int};
use crate::jscompat::string::{push_code_point, push_utf16, JsString};
use crate::jscompat::uri::encode_uri;
use crate::jscompat::v8date;
use crate::jsvalue::{JsError, JsObject, JsValue};

/// `pubDateToTimestamp(pubDate)`.
pub fn pub_date_to_timestamp(v: &JsValue) -> f64 {
    if let JsValue::Num(n) = v {
        return *n;
    }
    let fixed;
    let v = match v {
        JsValue::Str(s) => {
            // pubDate.replace(" CEST", " +0200") on UTF-16 code units (the string may hold a lone surrogate).
            let units = s.to_utf16();
            let pat: Vec<u16> = " CEST".encode_utf16().collect();
            match units.windows(pat.len()).position(|w| w == pat.as_slice()) {
                Some(at) => {
                    let mut out = units[..at].to_vec();
                    out.extend(" +0200".encode_utf16());
                    out.extend_from_slice(&units[at + pat.len()..]);
                    fixed = JsValue::Str(JsString::from_utf16(&out));
                    &fixed
                }
                None => v,
            }
        }
        other => other,
    };
    let parsed = math_round(v8date::date_value(v) / 1000.0);
    if parsed.is_nan() {
        0.0
    } else {
        parsed
    }
}

/// D-004: a `podcast:person` `img`/`href` value that latin1 cannot hold, made storable by percent-encoding.
/// Code points up to U+00FF pass through unchanged (an existing `%` too, so nothing is encoded twice); a code
/// point above U+00FF becomes the uppercase `%XX` form of each of its UTF-8 bytes; a lone surrogate becomes
/// `%EF%BF%BD` (U+FFFD). Not in partytime2, which bound the raw value and lost the row (1366).
pub fn latin1_url(s: &JsString) -> JsString {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    let mut out: Vec<u16> = Vec::with_capacity(s.utf16_len());
    let mut bytes: Vec<u8> = Vec::with_capacity(4);
    for c in s.code_points() {
        if c <= 0xFF {
            push_utf16(&mut out, c);
            continue;
        }
        bytes.clear();
        if (0xD800..=0xDFFF).contains(&c) {
            bytes.extend_from_slice(&[0xEF, 0xBF, 0xBD]);
        } else {
            push_code_point(&mut bytes, c);
        }
        for b in &bytes {
            out.push(u16::from(b'%'));
            out.push(u16::from(HEX[usize::from(b >> 4)]));
            out.push(u16::from(HEX[usize::from(b & 0x0F)]));
        }
    }
    JsString::from_utf16(&out)
}

/// `guessEnclosureType(url)`.
pub fn guess_enclosure_type(url: &str) -> &'static str {
    const TYPES: [(&str, &str); 9] = [
        (".m4v", "video/mp4"),
        (".mp4", "video/mp4"),
        (".avi", "video/avi"),
        (".mov", "video/quicktime"),
        (".mp3", "audio/mpeg"),
        (".m4a", "audio/mp4"),
        (".wav", "audio/wav"),
        (".ogg", "audio/ogg"),
        (".wmv", "video/x-ms-wmv"),
    ];
    TYPES.iter().find(|(ext, _)| url.contains(ext)).map_or("", |(_, t)| t)
}

/// `containsNonLatinCodepoints(s)`: any UTF-16 code unit above 0x80.
fn contains_non_latin(s: &JsString) -> bool {
    s.code_points().any(|c| c > 0x80)
}

/// `s.substring(0, n)` for a non-negative integer n.
fn substring_to(s: &JsString, n: usize) -> JsString {
    let len = s.utf16_len();
    s.slice_utf16(0, n.min(len))
}

/// `sanitizeUrl(url)`.
pub fn sanitize_url(v: &JsValue) -> Result<JsString, JsError> {
    let url = match v {
        JsValue::Str(s) => s,
        _ => return Ok(JsString::new()),
    };
    if contains_non_latin(url) {
        let encoded = substring_to(&encode_uri(url)?, 768);
        let cleaned = if contains_non_latin(&encoded) {
            JsString::from_utf16(
                &encoded
                    .to_utf16()
                    .iter()
                    .map(|&u| if u > 0x80 { 0x20 } else { u })
                    .collect::<Vec<_>>(),
            )
        } else {
            encoded
        };
        return Ok(substring_to(&cleaned, 768));
    }
    Ok(substring_to(url, 768))
}

/// `truncateString(s, length)`: `s.substring(0, length)` for strings, "" otherwise.
pub fn truncate_string(s: &JsValue, length: &JsValue) -> JsString {
    let s = match s {
        JsValue::Str(s) => s,
        _ => return JsString::new(),
    };
    let len = s.utf16_len();
    let end = match length {
        JsValue::Undefined => len,
        other => {
            let n = to_number(other);
            if n.is_nan() || n <= 0.0 {
                0
            } else if n >= len as f64 {
                len
            } else {
                n.trunc() as usize
            }
        }
    };
    s.slice_utf16(0, end)
}

/// `truncateInt(number)`.
pub fn truncate_int(v: &JsValue) -> f64 {
    // A lone surrogate reads as U+FFFD: neither a digit nor whitespace, so the parsed prefix is unchanged.
    let n = parse_int(&to_js_string(v).to_utf8_lossy());
    if n > 2147483647.0 {
        return 2147483647.0;
    }
    if n < -2147483647.0 {
        return -2147483647.0;
    }
    if n.is_nan() {
        return 0.0;
    }
    n
}

/// `timeToSeconds(timeString)`: a number, or the input string itself when it has no ':' and is numeric.
pub fn time_to_seconds(time_string: &str) -> JsValue {
    let a: Vec<&str> = time_string.split(':').collect();
    let n = |s: &str| number::string_to_number(s);
    let seconds = match a.len() - 1 {
        1 => JsValue::Num(n(a[0]) * 60.0 + n(a[1])),
        2 => JsValue::Num(n(a[0]) * 60.0 * 60.0 + n(a[1]) * 60.0 + n(a[2])),
        _ => {
            if !time_string.is_empty() {
                JsValue::str(time_string)
            } else {
                JsValue::Num(0.0)
            }
        }
    };
    if to_number(&seconds).is_nan() {
        return JsValue::Num(30.0 * 60.0);
    }
    seconds
}

/// The `switch (true)` pattern shared by the fix* helpers: first case whose keyword occurs in the
/// trimmed, lower-cased value wins; empty or non-string values get the default.
fn classify<T: Copy>(v: &JsValue, empty: T, cases: &[(&str, T)], default: T) -> T {
    let s = match v {
        JsValue::Str(s) => s,
        _ => return empty,
    };
    let t = crate::jscompat::string::js_trim(s);
    if t.is_empty() {
        return empty;
    }
    let lower = crate::jscompat::string::to_lower(&t);
    let lower = lower.to_utf8_lossy();
    cases
        .iter()
        .find(|(k, _)| lower.contains(k))
        .map_or(default, |(_, r)| *r)
}

/// `fixItunesEpisodeType(episodeType)`.
pub fn fix_itunes_episode_type(v: &JsValue) -> &'static str {
    classify(
        v,
        "full",
        &[("full", "full"), ("trailer", "trailer"), ("bonus", "bonus")],
        "full",
    )
}

/// `fixItunesType(itType)`.
pub fn fix_itunes_type(v: &JsValue) -> &'static str {
    classify(
        v,
        "episodic",
        &[("episodic", "episodic"), ("serial", "serial")],
        "episodic",
    )
}

/// `fixMediumValue(reportedMedium)`: `{declared, medium}`.
pub fn fix_medium_value(v: &JsValue) -> (bool, &'static str) {
    classify(
        v,
        (false, "podcast"),
        &[
            ("podcast", (true, "podcast")),
            ("musicl", (true, "musicL")),
            ("music", (true, "music")),
            ("video", (true, "video")),
            ("film", (true, "film")),
            ("radio", (true, "radio")),
            ("course", (true, "course")),
            ("audiobook", (true, "audiobook")),
            ("publisher", (true, "publisher")),
        ],
        (false, "podcast"),
    )
}

pub fn medium_object(declared: bool, medium: &str) -> JsValue {
    let mut o = JsObject::new();
    o.set(JsString::from("declared"), JsValue::Bool(declared));
    o.set(JsString::from("medium"), JsValue::str(medium));
    JsValue::Obj(o)
}

/// `fixLiveItemStatusValue(liveItemStatus)`: 0 pending, 1 live, 2 ended.
pub fn fix_live_item_status_value(v: &JsValue) -> i32 {
    classify(
        v,
        2,
        &[
            ("live", 1),
            ("start", 1),
            ("yes", 1),
            ("true", 1),
            ("end", 2),
            ("no", 2),
            ("pend", 0),
        ],
        2,
    )
}

/// `fixSocialInteractProtocol(workValue)`: 0 disabled, 1 activitypub, 2 twitter, 3 lightning.
pub fn fix_social_interact_protocol(v: &JsValue) -> i32 {
    classify(
        v,
        0,
        &[
            ("activitypub", 1),
            ("activity pub", 1),
            ("twitter", 2),
            ("lightning", 3),
        ],
        0,
    )
}

/// `isNonzeroPositiveInteger(str)`.
pub fn is_nonzero_positive_integer(s: &str) -> bool {
    let n = number::string_to_number(s).floor();
    n != f64::INFINITY && number::to_string(n) == s && n > 0.0
}

/// Category splitting: `s.toLowerCase().replace('&amp;', '').split(/[ ]+/)`.
pub fn category_words(s: &str) -> Vec<String> {
    static SPACES: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let lower = crate::jscompat::string::to_lower(&JsString::from(s))
        .to_utf8_lossy()
        .replacen("&amp;", "", 1);
    SPACES
        .get_or_init(|| regex::Regex::new(" +").unwrap())
        .split(&lower)
        .map(str::to_string)
        .collect()
}

/// Episode number digits: `s.replace(/\D/g, '')`, then `parseInt` unless empty.
pub fn episode_digits(s: &str) -> JsValue {
    let digits: String = s.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        JsValue::str("")
    } else {
        JsValue::Num(parse_int(&digits))
    }
}

#[cfg(test)]
mod tests {
    use super::latin1_url;
    use crate::jscompat::string::JsString;

    #[test]
    fn code_points_above_latin1_are_percent_encoded_as_utf8() {
        let s = JsString::from("https://e.com/a\u{2060}b\u{2069}c\u{1F406}");
        assert_eq!(
            latin1_url(&s).to_utf8_lossy(),
            "https://e.com/a%E2%81%A0b%E2%81%A9c%F0%9F%90%86"
        );
    }

    #[test]
    fn percent_and_latin1_pass_through() {
        let s = JsString::from("https://e.com/%20caf\u{e9}?x=1&y=\u{ff}");
        assert_eq!(
            latin1_url(&s).to_utf8_lossy(),
            "https://e.com/%20caf\u{e9}?x=1&y=\u{ff}"
        );
    }

    #[test]
    fn a_lone_surrogate_becomes_the_replacement_character() {
        let s = JsString::from_utf16(&[0x61, 0xD83D, 0x62]);
        assert_eq!(latin1_url(&s).to_utf8_lossy(), "a%EF%BF%BDb");
    }

    #[test]
    fn an_href_that_is_not_a_url_is_still_encoded() {
        let s = JsString::from("\u{202a}@guest.example\u{202c}");
        assert_eq!(latin1_url(&s).to_utf8_lossy(), "%E2%80%AA@guest.example%E2%80%AC");
    }
}
