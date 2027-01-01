//! The streaming parser checked against the tree parser: `stream_as_tree` runs `parse_streaming`, collects
//! the items it hands over and puts them back where `parse` leaves them (`rss.channel.item`: the one value,
//! or an array of several).

use partytime3::fxp::parser::{parse, parse_streaming, ItemSink, ParseOptions, StreamedTree};
use partytime3::jscompat::json::typed_json;
use partytime3::jsvalue::{JsError, JsValue};

#[derive(Default)]
pub struct Collect(pub Vec<JsValue>);

impl ItemSink for Collect {
    fn item(&mut self, value: &JsValue) {
        self.0.push(value.clone());
    }
}

/// The tree `parse` returns, rebuilt from a streamed parse; `None` when the feed driver parses the document
/// again as a tree (the placeholder cannot stand for its items, as `feed.rs` decides).
pub fn reassemble(st: StreamedTree, items: Vec<JsValue>) -> Option<JsValue> {
    assert_eq!(st.items, items.len(), "every streamed item reaches the sink");
    if st.items == 0 {
        return Some(st.tree);
    }
    if st.fallback {
        return None;
    }
    let mut tree = st.tree;
    let JsValue::Obj(root) = &mut tree else {
        return None;
    };
    let Some(JsValue::Obj(rss)) = root.get_mut("rss") else {
        return None;
    };
    let Some(JsValue::Obj(channel)) = rss.get_mut("channel") else {
        return None;
    };
    let slot = channel.get_mut("item").expect("the streamed items' placeholder");
    assert_eq!(*slot, JsValue::Null, "the placeholder is null");
    *slot = if items.len() == 1 {
        items.into_iter().next().unwrap()
    } else {
        JsValue::Arr(items)
    };
    Some(tree)
}

/// `parse_streaming` + `reassemble`.
pub fn stream_as_tree(units: &[u16], opts: &ParseOptions) -> Result<Option<JsValue>, JsError> {
    let mut items = Collect::default();
    let st = parse_streaming(units.to_vec(), opts, &mut items)?;
    Ok(reassemble(st, items.0))
}

/// `parse`, checked against the streaming parser: when they disagree (a different object, or a different
/// exception) the result is a `StreamMismatch` error, which fails any table row.
pub fn checked_parse(xml: &str, opts: &ParseOptions) -> Result<JsValue, JsError> {
    let units: Vec<u16> = xml.encode_utf16().collect();
    let tree = parse(&units, opts);
    let agree = match (&tree, stream_as_tree(&units, opts)) {
        (Ok(t), Ok(Some(s))) => typed_json(t) == typed_json(&s),
        (Ok(_), Ok(None)) => true, // parsed again as a tree by the driver
        (Err(a), Err(b)) => *a == b,
        _ => false,
    };
    if agree {
        tree
    } else {
        Err(JsError {
            name: "StreamMismatch",
            message: "parse_streaming disagrees with parse".to_string(),
        })
    }
}
