//! Tag modules: one file per channel or item tag family, run in partytime2.js's execution order by the
//! registries in `channel/mod.rs` and `item/mod.rs`. A module reads
//! its element from the parsed channel or item and writes `FeedState` or `ItemRecord`; it never sees the
//! parser or SQL: rows for child tables go into `FeedState::channel_rows` or `ItemRecord::children`, and
//! `feed.rs`/`run.rs` add them to the batches. Atom feeds have their own module (`atom/`).

pub mod atom;
pub mod channel;
pub mod item;
pub mod util;

use crate::jscompat::string::{js_trim, to_lower, JsString};
use crate::jsvalue::JsValue;

/// `s.replace(/(\r\n|\n|\r)/gm, "")`.
pub fn strip_line_breaks(s: &JsString) -> JsString {
    s.map_str(|x| x.replace(['\r', '\n'], ""))
}

/// `s.toLowerCase()` compared with each of `words` (the "yes"/"true" checks).
pub fn lower_is(s: &JsString, words: &[&str]) -> bool {
    let l = to_lower(s);
    words.iter().any(|w| l.as_str() == Some(w))
}

/// `s.trim().toLowerCase()`.
pub fn trim_lower(s: &JsString) -> JsString {
    to_lower(&js_trim(s))
}

pub fn is_str(v: &JsValue) -> bool {
    matches!(v, JsValue::Str(_))
}

/// `typeof v === "object"` (arrays and objects; parses never hold `null`).
pub fn is_object(v: &JsValue) -> bool {
    v.type_of() == "object"
}

pub fn is_undefined(v: &JsValue) -> bool {
    matches!(v, JsValue::Undefined)
}

/// `v != ""`.
pub fn ne_empty(v: &JsValue) -> bool {
    !crate::jscompat::ops::loose_eq(v, &JsValue::str(""))
}
