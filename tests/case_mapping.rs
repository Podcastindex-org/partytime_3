//! toLowerCase/toUpperCase agree with Node 16 (ICU 70.1, Unicode 14.0) for every code point.
//! tests/prims/case-map.json lists [codePoint, lower, upper] for every code point Node maps; all others
//! must map to themselves. Regenerated from Node 16.14.2 when the pinned Node changes.

use partytime3::jscompat::string::{to_lower, to_upper, JsString};
use std::collections::HashMap;

#[test]
fn case_mapping_matches_node16_for_every_code_point() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/prims/case-map.json")).unwrap();
    let rows: Vec<(u32, String, String)> = serde_json::from_str(&text).unwrap();
    let node: HashMap<u32, (String, String)> = rows.into_iter().map(|(c, l, u)| (c, (l, u))).collect();
    let mut bad = Vec::new();
    for c in 0..=0x10FFFFu32 {
        let Some(ch) = char::from_u32(c) else { continue };
        let s = JsString::from(ch.to_string());
        let (want_l, want_u) = node
            .get(&c)
            .cloned()
            .unwrap_or_else(|| (ch.to_string(), ch.to_string()));
        let (got_l, got_u) = (to_lower(&s), to_upper(&s));
        if got_l.as_str() != Some(want_l.as_str()) || got_u.as_str() != Some(want_u.as_str()) {
            bad.push(format!(
                "U+{c:04X}: want {want_l:?}/{want_u:?}, got {got_l:?}/{got_u:?}"
            ));
        }
    }
    assert!(
        bad.is_empty(),
        "{} code points differ from Node 16:\n{}",
        bad.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}

/// Final sigma follows Unicode 14's Cased / Case_Ignorable properties, whatever Rust's tables say.
/// tests/prims/sigma-classes.json records how Node classifies each code point.
#[test]
fn final_sigma_context_matches_node16_for_every_code_point() {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/prims/sigma-classes.json")).unwrap();
    let ranges: Vec<(u32, u32, String)> = serde_json::from_str(&text).unwrap();
    let class = |c: u32| {
        ranges
            .iter()
            .find(|(a, b, _)| *a <= c && c <= *b)
            .map_or("N", |(_, _, k)| k.as_str())
    };
    let mut bad = Vec::new();
    for c in 0..=0x10FFFFu32 {
        let Some(ch) = char::from_u32(c) else { continue };
        let k = class(c);
        let after = to_lower(&JsString::from(format!("A{ch}\u{3A3}")));
        let before = to_lower(&JsString::from(format!("A\u{3A3}{ch}")));
        let after_final = after.as_str().unwrap().ends_with('\u{3C2}');
        let before_medial = before.as_str().unwrap().chars().nth(1) == Some('\u{3C3}');
        if after_final != (k != "N") || before_medial != (k == "C") {
            bad.push(format!("U+{c:04X} (Node class {k}): {after:?} / {before:?}"));
        }
    }
    assert!(
        bad.is_empty(),
        "{} code points differ from Node 16:\n{}",
        bad.len(),
        bad.iter().take(30).cloned().collect::<Vec<_>>().join("\n")
    );
}
