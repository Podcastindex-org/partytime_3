//! JavaScript strings: sequences of UTF-16 code units.
//!
//! Stored as WTF-8 (UTF-8, plus unpaired surrogates encoded as their 3-byte sequences), so the
//! common case — valid UTF-8 read from a feed — costs nothing extra. Unpaired surrogates only appear
//! when JS code cuts a string in the middle of a surrogate pair (`substring` in `truncateString`).

use super::case_data::SIGMA_CLASSES;
use std::borrow::Cow;
use std::fmt;

#[derive(Clone, PartialEq, Eq, Hash, Default)]
pub struct JsString {
    bytes: Vec<u8>, // invariant: well-formed WTF-8
}

impl JsString {
    pub fn new() -> Self {
        JsString { bytes: Vec::new() }
    }

    pub fn from_utf16(units: &[u16]) -> Self {
        let mut s = JsString::new();
        let mut i = 0;
        while i < units.len() {
            let u = units[i] as u32;
            if (0xD800..0xDC00).contains(&u) && i + 1 < units.len() && (0xDC00..0xE000).contains(&(units[i + 1] as u32))
            {
                let c = 0x10000 + ((u - 0xD800) << 10) + (units[i + 1] as u32 - 0xDC00);
                push_code_point(&mut s.bytes, c);
                i += 2;
            } else {
                push_code_point(&mut s.bytes, u);
                i += 1;
            }
        }
        s
    }

    /// The string as `&str`, or `None` when it contains an unpaired surrogate.
    pub fn as_str(&self) -> Option<&str> {
        std::str::from_utf8(&self.bytes).ok()
    }

    /// UTF-8 with each unpaired surrogate replaced by U+FFFD: what Node writes for Buffer/crypto/sockets.
    pub fn to_utf8_lossy(&self) -> Cow<'_, str> {
        match self.as_str() {
            Some(s) => Cow::Borrowed(s),
            None => Cow::Owned(
                self.code_points()
                    .map(|c| char::from_u32(c).unwrap_or('\u{FFFD}'))
                    .collect(),
            ),
        }
    }

    /// Code points in order; unpaired surrogates appear as values in 0xD800..=0xDFFF.
    pub fn code_points(&self) -> CodePoints<'_> {
        CodePoints {
            bytes: &self.bytes,
            pos: 0,
        }
    }

    pub fn to_utf16(&self) -> Vec<u16> {
        let mut out = Vec::with_capacity(self.bytes.len());
        for c in self.code_points() {
            push_utf16(&mut out, c);
        }
        out
    }

    pub fn utf16_len(&self) -> usize {
        match self.as_str() {
            Some(s) if s.is_ascii() => s.len(),
            _ => self.code_points().map(|c| if c >= 0x10000 { 2 } else { 1 }).sum(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    pub fn as_wtf8(&self) -> &[u8] {
        &self.bytes
    }

    /// JS `s.substring(start, end)` with `start <= end <= length` already resolved by the caller.
    pub fn slice_utf16(&self, start: usize, end: usize) -> JsString {
        if let Some(s) = self.as_str() {
            if s.is_ascii() {
                return JsString::from(&s[start..end]);
            }
        }
        let units = self.to_utf16();
        JsString::from_utf16(&units[start..end])
    }

    pub fn push_str(&mut self, s: &str) {
        self.push_wtf8(s.as_bytes());
    }

    pub fn push_js(&mut self, s: &JsString) {
        self.push_wtf8(&s.bytes);
    }

    // Appending WTF-8 must join a trailing lead surrogate with a leading trail surrogate.
    fn push_wtf8(&mut self, other: &[u8]) {
        let n = self.bytes.len();
        if n >= 3
            && other.len() >= 3
            && self.bytes[n - 3] == 0xED
            && (0xA0..=0xAF).contains(&self.bytes[n - 2])
            && other[0] == 0xED
            && (0xB0..=0xBF).contains(&other[1])
        {
            let lead = decode3(&self.bytes[n - 3..]);
            let trail = decode3(&other[..3]);
            self.bytes.truncate(n - 3);
            push_code_point(&mut self.bytes, 0x10000 + ((lead - 0xD800) << 10) + (trail - 0xDC00));
            self.bytes.extend_from_slice(&other[3..]);
        } else {
            self.bytes.extend_from_slice(other);
        }
    }

    /// Map every well-formed run through `f`; unpaired surrogates are kept as they are.
    pub fn map_str(&self, f: impl Fn(&str) -> String) -> JsString {
        if let Some(s) = self.as_str() {
            return JsString::from(f(s));
        }
        let mut out = JsString::new();
        let mut run = String::new();
        for c in self.code_points() {
            match char::from_u32(c) {
                Some(ch) => run.push(ch),
                None => {
                    out.push_str(&f(&run));
                    run.clear();
                    push_code_point(&mut out.bytes, c);
                }
            }
        }
        out.push_str(&f(&run));
        out
    }
}

impl From<&str> for JsString {
    fn from(s: &str) -> Self {
        JsString {
            bytes: s.as_bytes().to_vec(),
        }
    }
}

impl From<String> for JsString {
    fn from(s: String) -> Self {
        JsString { bytes: s.into_bytes() }
    }
}

impl fmt::Debug for JsString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:?}", self.to_utf8_lossy())
    }
}

pub struct CodePoints<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Iterator for CodePoints<'_> {
    type Item = u32;
    fn next(&mut self) -> Option<u32> {
        let b = self.bytes;
        let i = self.pos;
        if i >= b.len() {
            return None;
        }
        let (c, n) = match b[i] {
            x if x < 0x80 => (x as u32, 1),
            x if x < 0xE0 => (((x as u32 & 0x1F) << 6) | (b[i + 1] as u32 & 0x3F), 2),
            x if x < 0xF0 => (decode3(&b[i..]), 3),
            x => (
                ((x as u32 & 0x07) << 18)
                    | ((b[i + 1] as u32 & 0x3F) << 12)
                    | ((b[i + 2] as u32 & 0x3F) << 6)
                    | (b[i + 3] as u32 & 0x3F),
                4,
            ),
        };
        self.pos += n;
        Some(c)
    }
}

fn decode3(b: &[u8]) -> u32 {
    ((b[0] as u32 & 0x0F) << 12) | ((b[1] as u32 & 0x3F) << 6) | (b[2] as u32 & 0x3F)
}

/// Encode one code point (surrogates allowed) as WTF-8.
pub fn push_code_point(out: &mut Vec<u8>, c: u32) {
    if c < 0x80 {
        out.push(c as u8);
    } else if c < 0x800 {
        out.extend_from_slice(&[0xC0 | (c >> 6) as u8, 0x80 | (c & 0x3F) as u8]);
    } else if c < 0x10000 {
        out.extend_from_slice(&[
            0xE0 | (c >> 12) as u8,
            0x80 | ((c >> 6) & 0x3F) as u8,
            0x80 | (c & 0x3F) as u8,
        ]);
    } else {
        out.extend_from_slice(&[
            0xF0 | (c >> 18) as u8,
            0x80 | ((c >> 12) & 0x3F) as u8,
            0x80 | ((c >> 6) & 0x3F) as u8,
            0x80 | (c & 0x3F) as u8,
        ]);
    }
}

pub fn push_utf16(out: &mut Vec<u16>, c: u32) {
    if c >= 0x10000 {
        let v = c - 0x10000;
        out.push(0xD800 | (v >> 10) as u16);
        out.push(0xDC00 | (v & 0x3FF) as u16);
    } else {
        out.push(c as u16);
    }
}

/// ECMAScript WhiteSpace + LineTerminator (what `String.prototype.trim` and number parsing strip).
pub fn is_js_whitespace(c: u32) -> bool {
    matches!(c, 0x09..=0x0D | 0x20 | 0xA0 | 0x1680 | 0x2000..=0x200A | 0x2028 | 0x2029 | 0x202F | 0x205F | 0x3000 | 0xFEFF)
}

/// `String.prototype.trim`.
pub fn trim(s: &str) -> &str {
    s.trim_matches(|c: char| is_js_whitespace(c as u32))
}

pub fn trim_start(s: &str) -> &str {
    s.trim_start_matches(|c: char| is_js_whitespace(c as u32))
}

pub fn js_trim(s: &JsString) -> JsString {
    match s.as_str() {
        Some(x) => JsString::from(trim(x)),
        None => {
            let u = s.to_utf16();
            let mut a = 0;
            let mut b = u.len();
            while a < b && is_js_whitespace(u[a] as u32) {
                a += 1;
            }
            while b > a && is_js_whitespace(u[b - 1] as u32) {
                b -= 1;
            }
            JsString::from_utf16(&u[a..b])
        }
    }
}

/// Code points that gained case mappings after Unicode 14.0. Node 16 (ICU 70.1, Unicode 14.0) leaves
/// them unchanged; Rust's newer tables would map them. Verified exhaustively by tests/case_mapping.rs
/// against the Node dump in tests/prims/case-map.json.
const NEWER_CASED: [(u32, u32); 10] = [
    (0x019B, 0x019B),
    (0x0264, 0x0264),
    (0x1C89, 0x1C8A),
    (0xA7CB, 0xA7CF),
    (0xA7D2, 0xA7D5),
    (0xA7DA, 0xA7DC),
    (0x10D50, 0x10D65),
    (0x10D70, 0x10D85),
    (0x16EA0, 0x16EB8),
    (0x16EBB, 0x16ED3),
];

fn is_newer_cased(c: char) -> bool {
    let u = c as u32;
    NEWER_CASED.iter().any(|&(a, b)| a <= u && u <= b)
}

/// Unicode 14 final-sigma class of `c`: b'C' cased, b'I' case-ignorable, 0 neither.
fn sigma_class(c: char) -> u8 {
    let u = c as u32;
    match SIGMA_CLASSES.binary_search_by(|&(a, b, _)| {
        if b < u {
            std::cmp::Ordering::Less
        } else if a > u {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    }) {
        Ok(k) => SIGMA_CLASSES[k].2,
        Err(_) => 0,
    }
}

/// After skipping case-ignorable characters, is the next one cased? (ICU's isFollowedByCasedLetter.)
fn next_is_cased(mut chars: impl Iterator<Item = char>) -> bool {
    chars
        .find(|&c| sigma_class(c) != b'I')
        .is_some_and(|c| sigma_class(c) == b'C')
}

fn lower_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for (i, c) in s.char_indices() {
        if c == '\u{3A3}' {
            // Final_Sigma: preceded by a cased letter and not followed by one (case-ignorables skipped).
            let is_final = next_is_cased(s[..i].chars().rev()) && !next_is_cased(s[i + 2..].chars());
            out.push(if is_final { '\u{3C2}' } else { '\u{3C3}' });
        } else if is_newer_cased(c) {
            out.push(c);
        } else {
            out.extend(c.to_lowercase());
        }
    }
    out
}

fn upper_str(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut out, c| {
        if is_newer_cased(c) {
            out.push(c);
        } else {
            out.extend(c.to_uppercase());
        }
        out
    })
}

/// `String.prototype.toLowerCase` (ICU full mappings, final-sigma aware).
pub fn to_lower(s: &JsString) -> JsString {
    s.map_str(lower_str)
}

/// `String.prototype.toUpperCase`.
pub fn to_upper(s: &JsString) -> JsString {
    s.map_str(upper_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lone_surrogates_round_trip_through_utf16() {
        let units = [0x68, 0xD83D, 0x69, 0xDE00, 0xD83D, 0xDE00];
        let s = JsString::from_utf16(&units);
        assert_eq!(s.to_utf16(), units);
        assert_eq!(s.utf16_len(), 6);
        assert!(s.as_str().is_none());
        assert_eq!(s.to_utf8_lossy(), "h\u{FFFD}i\u{FFFD}\u{1F600}");
    }

    #[test]
    fn substring_can_split_a_pair_and_concatenation_rejoins_it() {
        let s = JsString::from("a\u{1F600}b");
        let head = s.slice_utf16(0, 2);
        let tail = s.slice_utf16(2, 4);
        assert_eq!(head.to_utf16(), [0x61, 0xD83D]);
        let mut joined = head.clone();
        joined.push_js(&tail);
        assert_eq!(joined.as_str(), Some("a\u{1F600}b"));
    }

    #[test]
    fn trim_uses_the_js_whitespace_set() {
        assert_eq!(trim("\u{FEFF}\u{A0} x \u{2028}"), "x");
        assert_eq!(trim("\u{85}x"), "\u{85}x"); // NEL is not JS whitespace
    }
}
