//! partytime2's feed-file listings: which `{id}_{status}.txt` files are parsed (200), marked as retrieval
//! errors (any status not otherwise handled), or marked unchanged (201, 304, 429). Names are handled as
//! UTF-16 strings with JS `indexOf`/`substring`/`parseInt` and Node's `path.extname`.

use crate::jscompat::number::{parse_int, to_string};
use crate::jscompat::string::{trim, JsString};
use crate::jsvalue::JsValue;
use crate::tags::util::{is_nonzero_positive_integer, truncate_int};

/// `unchangedStatuses`.
pub const UNCHANGED_STATUSES: [f64; 3] = [201.0, 304.0, 429.0];

fn units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

fn index_of(hay: &[u16], pat: &str) -> isize {
    let p = units(pat);
    hay.windows(p.len())
        .position(|w| w == p.as_slice())
        .map_or(-1, |i| i as isize)
}

/// `s.substring(start, end)`: both clamped to [0, length], swapped when start > end.
pub fn substring(s: &[u16], start: isize, end: isize) -> String {
    let len = s.len() as isize;
    let (a, b) = (start.clamp(0, len), end.clamp(0, len));
    let (a, b) = (a.min(b) as usize, a.max(b) as usize);
    String::from_utf16_lossy(&s[a..b])
}

/// Node 16 `path.posix.extname`.
pub fn extname(path: &str) -> String {
    let p = units(path);
    let (mut start_dot, mut start_part, mut end) = (-1isize, 0isize, -1isize);
    let mut matched_slash = true;
    let mut pre_dot_state = 0;
    for i in (0..p.len() as isize).rev() {
        let code = p[i as usize];
        if code == b'/' as u16 {
            if !matched_slash {
                start_part = i + 1;
                break;
            }
            continue;
        }
        if end == -1 {
            matched_slash = false;
            end = i + 1;
        }
        if code == b'.' as u16 {
            if start_dot == -1 {
                start_dot = i;
            } else if pre_dot_state != 1 {
                pre_dot_state = 1;
            }
        } else if start_dot != -1 {
            pre_dot_state = -1;
        }
    }
    if start_dot == -1
        || end == -1
        || pre_dot_state == 0
        || (pre_dot_state == 1 && start_dot == end - 1 && start_dot == start_part + 1)
    {
        return String::new();
    }
    substring(&p, start_dot, end)
}

/// `feedFileListing`: `.txt` files whose name contains `_200` after the first character.
pub fn feed_file_listing(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|f| extname(f) == ".txt" && index_of(&units(f), "_200") > 0)
        .cloned()
        .collect()
}

/// `feedFileIds`: the trimmed text before `_200`, when it is a canonical positive integer.
pub fn feed_file_ids(names: &[String]) -> Vec<String> {
    names
        .iter()
        .filter_map(|f| {
            let u = units(f);
            let id = substring(&u, 0, index_of(&u, "_200"));
            let id = trim(&id).to_string();
            is_nonzero_positive_integer(&id).then_some(id)
        })
        .collect()
}

/// `parseInt(file.substring(file.indexOf('_') + 1, file.indexOf('.txt')))` for a `.txt` name with an
/// underscore after the first character; `None` otherwise.
fn listed_status(f: &str) -> Option<f64> {
    let u = units(f);
    if extname(f) != ".txt" || index_of(&u, "_") < 1 {
        return None;
    }
    Some(parse_int(&substring(&u, index_of(&u, "_") + 1, index_of(&u, ".txt"))))
}

/// `feedErrorFileListing`: every other status except 200, 301, 308, 408 and the unchanged ones.
pub fn feed_error_file_listing(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|f| match listed_status(f) {
            Some(s) if !s.is_nan() => ![200.0, 301.0, 308.0, 408.0].contains(&s) && !UNCHANGED_STATUSES.contains(&s),
            _ => false,
        })
        .cloned()
        .collect()
}

/// `feedUnchangedFileListing`.
pub fn feed_unchanged_file_listing(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter(|f| listed_status(f).is_some_and(|s| UNCHANGED_STATUSES.contains(&s)))
        .cloned()
        .collect()
}

/// A `{id, status}` from `feedFileParseNames`.
#[derive(Clone, Debug, PartialEq)]
pub struct FileInfo {
    pub id: f64,
    pub status: f64,
}

/// `feedFileParseNames`: `parseInt` of the text before the first `_` and `truncateInt` of the text up to
/// the first `.txt`, kept when both are canonical positive integers.
pub fn feed_file_parse_names(names: &[String]) -> Vec<FileInfo> {
    names
        .iter()
        .filter_map(|f| {
            let u = units(f);
            let sep = index_of(&u, "_");
            let dot = index_of(&u, ".txt");
            let id = parse_int(trim(&substring(&u, 0, sep)));
            let status = truncate_int(&JsValue::Str(JsString::from(trim(&substring(&u, sep + 1, dot)))));
            (is_nonzero_positive_integer(&to_string(id)) && is_nonzero_positive_integer(&to_string(status)))
                .then_some(FileInfo { id, status })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extname_matches_node() {
        for (p, e) in [
            ("a.txt", ".txt"),
            (".txt", ""),
            ("..txt", ".txt"),
            ("a.", "."),
            ("a", ""),
            ("a.b.txt", ".txt"),
            ("..", ""),
            ("...", "."),
            ("a..", "."),
        ] {
            assert_eq!(extname(p), e, "{p}");
        }
    }

    #[test]
    fn substring_clamps_and_swaps() {
        let u = units("abcdef");
        assert_eq!(substring(&u, 4, 1), "bcd");
        assert_eq!(substring(&u, -3, 2), "ab");
        assert_eq!(substring(&u, 2, -1), "ab");
    }

    /// Node 16 on the pinned partytime2.js listing functions, for these names in readdir (byte) order.
    #[test]
    fn listings_match_the_oracle_on_odd_names() {
        let files: Vec<String> = [
            " 21_404.txt",
            " 8_200.txt",
            ".txt",
            "007_200.txt",
            "10_2000.txt",
            "12_200_extra.txt",
            "15_404.TXT",
            "16_1e3.txt",
            "17_-5.txt",
            "18_404.txt.txt",
            "19_404é.txt",
            "20_\u{1F600}.txt",
            "22_304.txt",
            "23_429.txt",
            "24_201.txt",
            "25_301.txt",
            "26_408.txt",
            "27_0.txt",
            "28_ 404 .txt",
            "29_500",
            "7_200.txt",
            "9_200.txt.bak",
            "_200.txt",
            "a.txt_404.txt",
            "abc_200.txt",
            "x.txt",
            "é_404.txt",
        ]
        .map(String::from)
        .to_vec();
        let ok = feed_file_listing(&files);
        assert_eq!(
            ok,
            [
                " 8_200.txt",
                "007_200.txt",
                "10_2000.txt",
                "12_200_extra.txt",
                "7_200.txt",
                "abc_200.txt"
            ]
        );
        assert_eq!(feed_file_ids(&ok), ["8", "10", "12", "7"]);
        let info = |v: &[(f64, f64)]| {
            v.iter()
                .map(|&(id, status)| FileInfo { id, status })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            feed_file_parse_names(&feed_error_file_listing(&files)),
            info(&[
                (21.0, 404.0),
                (10.0, 2000.0),
                (16.0, 1.0),
                (18.0, 404.0),
                (19.0, 404.0),
                (28.0, 404.0)
            ])
        );
        assert_eq!(
            feed_file_parse_names(&feed_unchanged_file_listing(&files)),
            info(&[(22.0, 304.0), (23.0, 429.0), (24.0, 201.0)])
        );
    }
}
