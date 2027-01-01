//! fast-xml-parser 4.0.6 `new XMLParser(options).parse(xml)` with partytime2's options: OrderedObjParser
//! (xmlparser/OrderedObjParser.js) builds an ordered node tree, node2json.js `prettify` compresses it
//! into the JS object partytime2 reads. Scanning is on UTF-16 code units, exactly like the JS; errors
//! are the ones the JS throws (message text included).
//!
//! The streaming driver (`parse_streaming`) runs the same scanner but hands each `<item>` of the document's
//! `rss > channel` to an [`ItemSink`] as soon as it closes, compressed exactly as `prettify` would, and frees
//! its nodes; the tree keeps a placeholder (`item: null`) in the channel so the channel compresses as before.
//!
//! Not supported (never seen in real feeds, documented in docs/parser.md): tag names that are
//! Object.prototype properties (`constructor`, `toString`, …) or `__proto__`, and DOCTYPE entity names
//! containing a RegExp metacharacter.

use super::doctype::read_doc_type;
use super::value::{attr_value_in, parse_text_data, ValueCtx};
use crate::jscompat::convert::to_js_string;
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsError, JsObject, JsValue};

/// The per-feed XMLParser options that partytime2 varies.
#[derive(Clone, Debug, PartialEq)]
pub struct ParseOptions {
    pub parse_tag_value: bool,
    pub stop_nodes: Vec<String>,
}

impl ParseOptions {
    /// partytime2's options for a feed with no special case.
    pub fn prod() -> Self {
        ParseOptions {
            parse_tag_value: true,
            stop_nodes: vec!["parse-me-as-string".to_string()],
        }
    }
}

/// Element nesting deeper than this makes `prettify` throw like V8's stack overflow does. Node 16's real limit
/// depends on JIT state (measured: always fine at 5,000, always failing at 6,500); see docs/parser.md.
pub const MAX_DEPTH: usize = 5000;

const TEXT: &str = "#text";

fn error(message: impl Into<String>) -> JsError {
    JsError {
        name: "Error",
        message: message.into(),
    }
}

fn type_error(prop: &str) -> JsError {
    JsError {
        name: "TypeError",
        message: format!("Cannot read properties of undefined (reading '{prop}')"),
    }
}

/// One element of an ordered node's `child` array: `{[key]: value, ':@'?: attrs}`.
enum Entry {
    /// `node.add(key, value)`: text (key "#text").
    Value(String, JsValue),
    /// `node.addChild(child)`: key is the child's tag name; the child's `child` array is shared, so it is
    /// stored by index into the arena and read when compressing.
    Node(String, usize, Option<JsObject>),
    /// An `<item>` of `rss > channel` already handed to the sink (streaming driver).
    Streamed,
}

/// Receives the items of `rss > channel` in document order, each as the value `prettify` gives it.
pub trait ItemSink {
    fn item(&mut self, value: &JsValue);
}

/// What `parse_streaming` returns besides the items it streamed.
#[derive(Debug)]
pub struct StreamedTree {
    /// The parsed object; `rss.channel.item` is `null` when items were streamed.
    pub tree: JsValue,
    /// Items handed to the sink.
    pub items: usize,
    /// The document has a shape the placeholder cannot stand in for (an unclosed or stop-node item, or an
    /// item whose value is an array); the caller parses it again with `parse`.
    pub fallback: bool,
}

struct Node {
    tagname: String,
    child: Vec<Entry>,
    /// `node[':@']`: the `{attr: {...}}` map from buildAttributesMap, or `None` (undefined / empty).
    attrs: Option<JsObject>,
}

struct Parser<'a> {
    s: &'a [u16],
    opts: &'a ParseOptions,
    ctx: ValueCtx,
    nodes: Vec<Node>,
    sink: Option<&'a mut dyn ItemSink>,
    /// The streamed `<item>` currently open.
    open_item: Option<usize>,
    streamed: usize,
    fallback: bool,
    /// A streamed item was nested too deeply: `prettify` throws once the scan is done.
    range_error: bool,
}

fn is_js_space(c: u16) -> bool {
    crate::jscompat::string::is_js_whitespace(c as u32)
}

fn text_of(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

fn js_trim_units(s: &[u16]) -> &[u16] {
    let mut a = 0;
    let mut b = s.len();
    while a < b && is_js_space(s[a]) {
        a += 1;
    }
    while b > a && is_js_space(s[b - 1]) {
        b -= 1;
    }
    &s[a..b]
}

/// JS `substring(a, b)`: clamps and swaps.
fn substring(s: &[u16], a: usize, b: usize) -> &[u16] {
    let (a, b) = (a.min(s.len()), b.min(s.len()));
    if a <= b {
        &s[a..b]
    } else {
        &s[b..a]
    }
}

fn index_of(s: &[u16], pat: &str, from: usize) -> Option<usize> {
    if from > s.len() {
        return None;
    }
    if pat.len() == 1 {
        let c = pat.as_bytes()[0] as u16;
        return s[from..].iter().position(|&x| x == c).map(|k| k + from);
    }
    let p: Vec<u16> = pat.encode_utf16().collect();
    s[from..]
        .windows(p.len())
        .position(|w| w == p.as_slice())
        .map(|k| k + from)
}

/// findClosingIndex: index of the last character of `pat` found from `from`, or the given error.
fn find_closing_index(s: &[u16], pat: &str, from: usize, msg: &str) -> Result<usize, JsError> {
    match index_of(s, pat, from) {
        Some(k) => Ok(k + pat.encode_utf16().count() - 1),
        None => Err(error(msg)),
    }
}

struct TagExp {
    tag_name: Vec<u16>,
    tag_exp: Vec<u16>,
    close_index: usize,
    attr_exp_present: bool,
}

/// tagExpWithClosingIndex + readTagExp (removeNSPrefix false). `None` when the tag never closes.
fn read_tag_exp(s: &[u16], i: usize, closing: &str) -> Option<TagExp> {
    let closing: Vec<u16> = closing.encode_utf16().collect();
    let mut boundary: u16 = 0;
    let mut exp: Vec<u16> = Vec::new();
    let mut index = i + 1;
    let mut close = None;
    while index < s.len() {
        let mut ch = s[index];
        if boundary != 0 {
            if ch == boundary {
                boundary = 0;
            }
        } else if ch == b'"' as u16 || ch == b'\'' as u16 {
            boundary = ch;
        } else if ch == closing[0] {
            if closing.len() > 1 {
                if s.get(index + 1) == Some(&closing[1]) {
                    close = Some(index);
                    break;
                }
            } else {
                close = Some(index);
                break;
            }
        } else if ch == b'\t' as u16 {
            ch = b' ' as u16;
        }
        exp.push(ch);
        index += 1;
    }
    let close_index = close?;
    let mut tag_name = exp.clone();
    let mut tag_exp = exp;
    if let Some(sep) = tag_exp.iter().position(|&c| is_js_space(c)) {
        tag_name = tag_exp[..sep].to_vec();
        while tag_name.last().is_some_and(|&c| is_js_space(c)) {
            tag_name.pop();
        }
        tag_exp = tag_exp[sep + 1..].to_vec();
    }
    Some(TagExp {
        tag_name,
        tag_exp,
        close_index,
        attr_exp_present: true,
    })
}

/// `([^\s=]+)\s*(=\s*(['"])([\s\S]*?)\3)?` (global), as (name, value) — value `None` for a bare name.
fn attr_pairs(s: &[u16]) -> Vec<(Vec<u16>, Option<Vec<u16>>)> {
    let name_char = |c: u16| !is_js_space(c) && c != b'=' as u16;
    let mut out = Vec::new();
    let mut p = 0;
    while p < s.len() {
        let q = match (p..s.len()).find(|&k| name_char(s[k])) {
            Some(q) => q,
            None => break,
        };
        let mut r = q;
        while r < s.len() && name_char(s[r]) {
            r += 1;
        }
        let name = s[q..r].to_vec();
        let mut t = r;
        while t < s.len() && is_js_space(s[t]) {
            t += 1;
        }
        let mut end = t; // `\s*` is consumed even when the optional group fails
        let mut value = None;
        if t < s.len() && s[t] == b'=' as u16 {
            let mut v = t + 1;
            while v < s.len() && is_js_space(s[v]) {
                v += 1;
            }
            if v < s.len() && (s[v] == b'"' as u16 || s[v] == b'\'' as u16) {
                if let Some(k) = s[v + 1..].iter().position(|&c| c == s[v]) {
                    value = Some(s[v + 1..v + 1 + k].to_vec());
                    end = v + 1 + k + 1;
                }
            }
        }
        out.push((name, value));
        p = end.max(r);
    }
    out
}

impl Parser<'_> {
    fn new_node(&mut self, tagname: String) -> usize {
        self.nodes.push(Node {
            tagname,
            child: Vec::new(),
            attrs: None,
        });
        self.nodes.len() - 1
    }

    /// `current` is the `channel` of `rss` at the document root (the root node is index 0).
    fn under_channel(&self, current: Option<usize>, stack: &[Option<usize>]) -> bool {
        self.sink.is_some()
            && matches!(stack, [Some(0), Some(r)] if self.nodes[*r].tagname == "rss")
            && current.is_some_and(|c| self.nodes[c].tagname == "channel")
    }

    /// Hands the channel's last child (an item) to the sink, leaves a placeholder and frees its nodes, which
    /// are the last in the arena.
    fn stream_last_child(&mut self, channel: usize) {
        let Some(Entry::Node(_, idx, attrs)) = self.nodes[channel].child.pop() else {
            unreachable!("the channel's last child is the item");
        };
        self.nodes[channel].child.push(Entry::Streamed);
        self.streamed += 1;
        if !self.range_error {
            // rss is compressed at depth 1, channel at 2, the item's children at 3.
            match self.node_value(idx, attrs.as_ref(), 3) {
                Ok(v) => {
                    // An array value (an item holding a tag named "#text") absorbs the later items in
                    // prettify: only the tree has that shape.
                    if matches!(v, JsValue::Arr(_)) {
                        self.fallback = true;
                    }
                    if let Some(sink) = self.sink.as_mut() {
                        sink.item(&v);
                    }
                }
                Err(_) => self.range_error = true,
            }
        }
        self.nodes.truncate(idx);
    }

    fn add_child(&mut self, parent: usize, child: usize) {
        let attrs = self.nodes[child].attrs.clone().filter(|a| !a.is_empty());
        let name = self.nodes[child].tagname.clone();
        self.nodes[parent].child.push(Entry::Node(name, child, attrs));
    }

    /// buildAttributesMap: `Some({attr: {...}})`, or `None` when no attribute was kept.
    fn build_attributes_map(&self, attr_str: &[u16]) -> Option<JsObject> {
        let mut attrs = JsObject::new();
        for (name, value) in attr_pairs(attr_str) {
            if name.is_empty() {
                continue;
            }
            let key = JsString::from(format!("@_{}", text_of(&name)));
            match value {
                Some(v) => attrs.set(key, attr_value_in(&text_of(&v), &self.ctx)),
                None => attrs.set(key, JsValue::Bool(true)), // allowBooleanAttributes
            }
        }
        if attrs.is_empty() {
            return None;
        }
        let mut group = JsObject::new();
        group.set(JsString::from("attr"), JsValue::Obj(attrs));
        Some(group)
    }

    /// saveTextToParentTag. `current` is `None` when the JS `currentNode` is undefined.
    fn save_text(&mut self, text: &mut Vec<u16>, current: Option<usize>, is_leaf_known: bool) -> Result<(), JsError> {
        if text.is_empty() {
            return Ok(());
        }
        let cur = match current {
            Some(c) => c,
            None => return Err(type_error(if is_leaf_known { "tagname" } else { "child" })),
        };
        let raw = text_of(text);
        if let Some(v) = parse_text_data(&raw, &self.ctx, false, false) {
            if !matches!(&v, JsValue::Str(s) if s.is_empty()) {
                self.nodes[cur].child.push(Entry::Value(TEXT.to_string(), v));
            }
        }
        text.clear();
        Ok(())
    }

    fn is_stop_node(&self, jpath: &str, tag: &str) -> bool {
        let all = format!("*.{tag}");
        self.opts.stop_nodes.iter().any(|e| *e == all || jpath == e)
    }

    /// readStopNodeData: content up to the matching closing tag, and the index of its '>'.
    fn read_stop_node_data(&self, tag: &str, start: usize) -> Result<Option<(Vec<u16>, usize)>, JsError> {
        let s = self.s;
        let mut i = start;
        while i < s.len() {
            if s[i] == b'<' as u16 && s.get(i + 1) == Some(&(b'/' as u16)) {
                let close = find_closing_index(s, ">", i, &format!("{tag} is not closed"))?;
                let name = js_trim_units(substring(s, i + 2, close));
                if text_of(name) == tag {
                    return Ok(Some((substring(s, start, i).to_vec(), close)));
                }
                i = close;
            }
            i += 1;
        }
        Ok(None)
    }

    /// OrderedObjParser.parseXml: returns the root node index.
    fn parse_xml(&mut self) -> Result<usize, JsError> {
        let s = self.s;
        let root = self.new_node("!xml".to_string());
        let mut current: Option<usize> = Some(root);
        let mut stack: Vec<Option<usize>> = Vec::new();
        let mut text: Vec<u16> = Vec::new();
        let mut jpath = String::new();
        let pop_jpath = |jpath: &mut String| {
            let cut = jpath.rfind('.').unwrap_or(0);
            jpath.truncate(cut);
        };
        let mut i = 0;
        while i < s.len() {
            if s[i] != b'<' as u16 {
                // Text up to the next '<' (the JS appends it one character at a time).
                let end = s[i..].iter().position(|&c| c == b'<' as u16).map_or(s.len(), |k| i + k);
                text.extend_from_slice(&s[i..end]);
                i = end;
                continue;
            }
            let next = s.get(i + 1).copied().unwrap_or(0);
            if next == b'/' as u16 {
                // closing tag
                let close = find_closing_index(s, ">", i, "Closing Tag is not closed.")?;
                if current.is_some() {
                    self.save_text(&mut text, current, false)?;
                }
                pop_jpath(&mut jpath);
                let closed = current;
                current = stack.pop().flatten();
                if closed.is_some() && closed == self.open_item {
                    self.open_item = None;
                    self.stream_last_child(current.expect("an item's parent is the channel"));
                }
                text.clear();
                i = close;
            } else if next == b'?' as u16 {
                let tag = read_tag_exp(s, i, "?>").ok_or_else(|| error("Pi Tag is not closed."))?;
                self.save_text(&mut text, current, false)?;
                let name = text_of(&tag.tag_name);
                let child = self.new_node(name);
                self.nodes[child]
                    .child
                    .push(Entry::Value(TEXT.to_string(), JsValue::str("")));
                if tag.tag_name != tag.tag_exp && tag.attr_exp_present {
                    self.nodes[child].attrs = self.build_attributes_map(&tag.tag_exp);
                }
                let cur = current.ok_or_else(|| type_error("addChild"))?;
                self.add_child(cur, child);
                i = tag.close_index + 1;
            } else if substring(s, i + 1, i + 4) == [b'!' as u16, b'-' as u16, b'-' as u16] {
                i = find_closing_index(s, "-->", i + 4, "Comment is not closed.")?;
            } else if substring(s, i + 1, i + 3) == [b'!' as u16, b'D' as u16] {
                let (entities, end) = read_doc_type(s, i)?;
                self.ctx.doc_entities = entities;
                i = end;
            } else if substring(s, i + 1, i + 3) == [b'!' as u16, b'[' as u16] {
                let close = find_closing_index(s, "]]>", i, "CDATA is not closed.")? - 2;
                // The slice starts at a fixed offset for any "<![", so a malformed section can split a
                // surrogate pair: keep the halves (JsString) instead of assuming well-formed text.
                let content = JsString::from_utf16(substring(s, i + 9, close));
                self.save_text(&mut text, current, false)?;
                let cur = current.ok_or_else(|| type_error("tagname"))?;
                let converted = match content.as_str() {
                    Some(c) => parse_text_data(c, &self.ctx, true, false),
                    // Entities are ASCII runs and strnum/true/false never match a surrogate: convert each
                    // well-formed piece; the result is always the decoded string.
                    None => Some(JsValue::Str(content.map_str(|piece| {
                        super::entities::decode_str(&super::value::replace_entities(piece, &self.ctx), false)
                    }))),
                };
                let val = match converted {
                    Some(v) if truthy(&v) => v,
                    _ => JsValue::str(""), // `if(!val) val = ""`
                };
                self.nodes[cur].child.push(Entry::Value(TEXT.to_string(), val));
                i = close + 2;
            } else {
                // opening tag
                let tag = read_tag_exp(s, i, ">").ok_or_else(|| type_error("tagName"))?;
                let mut tag_name = tag.tag_name.clone();
                let mut tag_exp = tag.tag_exp.clone();
                if let Some(cur) = current {
                    if !text.is_empty() && self.nodes[cur].tagname != "!xml" {
                        self.save_text(&mut text, current, true)?;
                    }
                }
                let name = text_of(&tag_name);
                if name != "!xml" {
                    if jpath.is_empty() {
                        jpath = name.clone();
                    } else {
                        jpath = format!("{jpath}.{name}");
                    }
                }
                let self_closing = !tag_exp.is_empty() && tag_exp.last() == Some(&(b'/' as u16));
                if self.is_stop_node(&jpath, &name) {
                    if name == "item" && self.under_channel(current, &stack) {
                        self.fallback = true;
                    }
                    let mut content: Vec<u16> = Vec::new();
                    if self_closing {
                        i = tag.close_index;
                    } else {
                        match self.read_stop_node_data(&name, tag.close_index + 1)? {
                            Some((c, end)) => {
                                content = c;
                                i = end;
                            }
                            None => return Err(error(format!("Unexpected end of {name}"))),
                        }
                    }
                    let child = self.new_node(name.clone());
                    if tag_name != tag_exp && tag.attr_exp_present {
                        self.nodes[child].attrs = self.build_attributes_map(&tag_exp);
                    }
                    let content_val = if content.is_empty() {
                        JsValue::str("")
                    } else {
                        parse_text_data(&text_of(&content), &self.ctx, true, true).unwrap_or(JsValue::Undefined)
                    };
                    pop_jpath(&mut jpath);
                    self.nodes[child]
                        .child
                        .push(Entry::Value(TEXT.to_string(), content_val));
                    let cur = current.ok_or_else(|| type_error("addChild"))?;
                    self.add_child(cur, child);
                } else {
                    if self_closing {
                        if tag_name.last() == Some(&(b'/' as u16)) {
                            tag_name.pop();
                            tag_exp = tag_name.clone();
                        } else {
                            tag_exp.pop();
                        }
                        let child = self.new_node(text_of(&tag_name));
                        if tag_name != tag_exp && tag.attr_exp_present {
                            self.nodes[child].attrs = self.build_attributes_map(&tag_exp);
                        }
                        pop_jpath(&mut jpath);
                        let cur = current.ok_or_else(|| type_error("addChild"))?;
                        self.add_child(cur, child);
                        if tag_name == [b'i' as u16, b't' as u16, b'e' as u16, b'm' as u16]
                            && self.under_channel(current, &stack)
                        {
                            self.stream_last_child(cur);
                        }
                    } else {
                        let streams = name == "item" && self.under_channel(current, &stack);
                        let child = self.new_node(name);
                        stack.push(current);
                        if tag_name != tag_exp && tag.attr_exp_present {
                            self.nodes[child].attrs = self.build_attributes_map(&tag_exp);
                        }
                        let cur = current.ok_or_else(|| type_error("addChild"))?;
                        self.add_child(cur, child);
                        current = Some(child);
                        if streams {
                            self.open_item = Some(child);
                        }
                    }
                    text.clear();
                    i = tag.close_index;
                }
            }
            i += 1;
        }
        if self.open_item.is_some() {
            self.fallback = true;
        }
        Ok(root)
    }

    /// One child node's value in `compress`: its compressed children with its attributes, or the text / ""
    /// it collapses to.
    fn node_value(&self, idx: usize, attrs: Option<&JsObject>, depth: usize) -> Result<JsValue, JsError> {
        let mut val = JsValue::Obj(self.compress(&self.nodes[idx].child, depth)?);
        if let (Some(a), JsValue::Obj(o)) = (attrs, &mut val) {
            for (k, v) in a.iter() {
                o.set(k.clone(), v.clone());
            }
        } else if let JsValue::Obj(o) = &val {
            if o.len() == 1 && o.get(TEXT).is_some_and(|t| *t != JsValue::Undefined) {
                val = o.get(TEXT).unwrap().clone();
            } else if o.is_empty() {
                val = JsValue::str("");
            }
        }
        Ok(val)
    }

    /// node2json compress.
    fn compress(&self, entries: &[Entry], depth: usize) -> Result<JsObject, JsError> {
        if depth > MAX_DEPTH {
            return Err(JsError {
                name: "RangeError",
                message: "Maximum call stack size exceeded".to_string(),
            });
        }
        let mut text: Option<JsValue> = None;
        let mut obj = JsObject::new();
        for e in entries {
            match e {
                Entry::Value(key, v) if key == TEXT => append_text(&mut text, v.clone()),
                Entry::Node(key, idx, attrs) => {
                    if key == ":@" {
                        continue; // propName finds no key but ':@'
                    }
                    if key == TEXT {
                        // A tag literally named "#text": its raw child array is the "text".
                        append_text(&mut text, self.raw_children(*idx));
                        continue;
                    }
                    let val = self.node_value(*idx, attrs.as_ref(), depth + 1)?;
                    if key == "__proto__" {
                        continue; // sets the prototype in JS: not an own property (see module docs)
                    }
                    match obj.get_mut(key) {
                        Some(JsValue::Arr(items)) => items.push(val),
                        Some(existing) if *existing != JsValue::Undefined => {
                            let first = std::mem::replace(existing, JsValue::Undefined);
                            *existing = JsValue::Arr(vec![first, val]);
                        }
                        _ => obj.set(JsString::from(key.as_str()), val),
                    }
                }
                Entry::Streamed => {
                    if obj.get("item").is_none() {
                        obj.set(JsString::from("item"), JsValue::Null);
                    }
                }
                Entry::Value(_, _) => {}
            }
        }
        match text {
            Some(JsValue::Str(s)) => {
                if !s.is_empty() {
                    obj.set(JsString::from(TEXT), JsValue::Str(s));
                }
            }
            Some(JsValue::Undefined) | None => {}
            Some(other) => obj.set(JsString::from(TEXT), other),
        }
        Ok(obj)
    }

    /// The ordered `child` array of a node as the JS objects it holds (`[{tag: [...], ':@': {...}}, …]`).
    fn raw_children(&self, idx: usize) -> JsValue {
        JsValue::Arr(
            self.nodes[idx]
                .child
                .iter()
                .map(|e| {
                    let mut o = JsObject::new();
                    match e {
                        Entry::Value(k, v) => o.set(JsString::from(k.as_str()), v.clone()),
                        Entry::Node(k, i, attrs) => {
                            o.set(JsString::from(k.as_str()), self.raw_children(*i));
                            if let Some(a) = attrs {
                                o.set(JsString::from(":@"), JsValue::Obj(a.clone()));
                            }
                        }
                        Entry::Streamed => unreachable!("items stream only from rss > channel"),
                    }
                    JsValue::Obj(o)
                })
                .collect(),
        )
    }
}

fn truthy(v: &JsValue) -> bool {
    match v {
        JsValue::Undefined | JsValue::Null => false,
        JsValue::Bool(b) => *b,
        JsValue::Num(n) => *n != 0.0 && !n.is_nan(),
        JsValue::Str(s) => !s.is_empty(),
        JsValue::Arr(_) | JsValue::Obj(_) => true,
    }
}

/// `if(text === undefined) text = v; else text += "" + v;`
fn append_text(text: &mut Option<JsValue>, v: JsValue) {
    *text = Some(match text.take() {
        None => v,
        Some(prev) => {
            let mut s = to_js_string(&prev);
            s.push_js(&to_js_string(&v));
            JsValue::Str(s)
        }
    });
}

/// parseXml normalizes line ends first: `xmlData.replace(/\r\n?/g, "\n")` (in place: never longer).
fn normalize_line_ends(mut xml: Vec<u16>) -> Vec<u16> {
    let mut w = 0;
    let mut k = 0;
    while k < xml.len() {
        if xml[k] == b'\r' as u16 {
            xml[w] = b'\n' as u16;
            if xml.get(k + 1) == Some(&(b'\n' as u16)) {
                k += 1;
            }
        } else {
            xml[w] = xml[k];
        }
        w += 1;
        k += 1;
    }
    xml.truncate(w);
    xml
}

fn parser<'a>(s: &'a [u16], opts: &'a ParseOptions, sink: Option<&'a mut dyn ItemSink>) -> Parser<'a> {
    Parser {
        s,
        opts,
        ctx: ValueCtx {
            doc_entities: Vec::new(),
            parse_tag_value: opts.parse_tag_value,
        },
        nodes: Vec::new(),
        sink,
        open_item: None,
        streamed: 0,
        fallback: false,
        range_error: false,
    }
}

/// `new XMLParser(options).parse(xml)`: the parsed object, or what the JS throws.
pub fn parse(xml: &[u16], opts: &ParseOptions) -> Result<JsValue, JsError> {
    let norm = normalize_line_ends(xml.to_vec());
    let mut p = parser(&norm, opts, None);
    let root = p.parse_xml()?;
    Ok(JsValue::Obj(p.compress(&p.nodes[root].child, 0)?))
}

/// `parse` that streams the items of `rss > channel` to `sink` (see the module docs). Throws what `parse`
/// throws: a scan error first, then prettify's (the only one it has is the nesting RangeError).
pub fn parse_streaming(xml: Vec<u16>, opts: &ParseOptions, sink: &mut dyn ItemSink) -> Result<StreamedTree, JsError> {
    let norm = normalize_line_ends(xml);
    let mut p = parser(&norm, opts, Some(sink));
    let root = p.parse_xml()?;
    let tree = JsValue::Obj(p.compress(&p.nodes[root].child, 0)?);
    if p.range_error {
        return Err(JsError {
            name: "RangeError",
            message: "Maximum call stack size exceeded".to_string(),
        });
    }
    Ok(StreamedTree {
        tree,
        items: p.streamed,
        fallback: p.fallback,
    })
}

/// `parse` for a Rust string.
pub fn parse_str(xml: &str, opts: &ParseOptions) -> Result<JsValue, JsError> {
    let units: Vec<u16> = xml.encode_utf16().collect();
    parse(&units, opts)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn nested(depth: usize) -> String {
        format!("{}x{}", "<a>".repeat(depth), "</a>".repeat(depth))
    }

    #[test]
    fn nesting_up_to_max_depth_parses_and_deeper_throws_range_error() {
        let big = std::thread::Builder::new().stack_size(64 << 20);
        let r = big
            .spawn(|| {
                (
                    parse_str(&nested(MAX_DEPTH), &ParseOptions::prod()).is_ok(),
                    parse_str(&nested(MAX_DEPTH + 1), &ParseOptions::prod()),
                )
            })
            .unwrap()
            .join()
            .unwrap();
        assert!(r.0);
        let e = r.1.unwrap_err();
        assert_eq!(
            (e.name, e.message.as_str()),
            ("RangeError", "Maximum call stack size exceeded")
        );
    }

    #[derive(Default)]
    struct Collect(Vec<JsValue>);

    impl ItemSink for Collect {
        fn item(&mut self, value: &JsValue) {
            self.0.push(value.clone());
        }
    }

    fn stream(xml: &str) -> (Result<StreamedTree, JsError>, Vec<JsValue>) {
        let mut items = Collect::default();
        let r = parse_streaming(xml.encode_utf16().collect(), &ParseOptions::prod(), &mut items);
        (r, items.0)
    }

    fn at<'a>(v: &'a JsValue, keys: &[&str]) -> &'a JsValue {
        crate::jscompat::ops::path(v, keys).unwrap()
    }

    #[test]
    fn items_of_the_rss_channel_stream_in_order_as_the_tree_has_them_and_leave_a_null() {
        let xml = r#"<rss><channel>t<item a="1"/><title>x</title><item>2</item><item><b>3</b>c</item></channel></rss>"#;
        let (r, items) = stream(xml);
        let st = r.unwrap();
        assert_eq!((st.items, st.fallback), (3, false));
        let tree = parse_str(xml, &ParseOptions::prod()).unwrap();
        assert_eq!(&JsValue::Arr(items), at(&tree, &["rss", "channel", "item"]));
        assert_eq!(at(&st.tree, &["rss", "channel", "item"]), &JsValue::Null);
        assert_eq!(at(&st.tree, &["rss", "channel", "title"]), &JsValue::str("x"));
        assert_eq!(at(&st.tree, &["rss", "channel", "#text"]), &JsValue::str("t"));
    }

    #[test]
    fn a_channel_of_only_items_or_text_and_items_stays_an_object() {
        for xml in [
            "<rss><channel><item>1</item></channel></rss>",
            "<rss><channel>t<item>1</item></channel></rss>",
        ] {
            let (r, items) = stream(xml);
            assert_eq!(items, vec![JsValue::Num(1.0)], "{xml}");
            let ch = at(&r.unwrap().tree, &["rss", "channel"]).clone();
            assert!(
                matches!(ch, JsValue::Obj(ref o) if o.get("item") == Some(&JsValue::Null)),
                "{xml}"
            );
        }
    }

    #[test]
    fn only_items_of_rss_channel_at_the_document_root_stream() {
        for xml in [
            "<rss><item>1</item></rss>",
            "<channel><item>1</item></channel>",
            "<x><channel><item>1</item></channel></x>",
            "<w><rss><channel><item>1</item></channel></rss></w>",
            "<rss><channel><x><item>1</item></x></channel></rss>",
        ] {
            let (r, items) = stream(xml);
            assert_eq!((r.as_ref().unwrap().items, items.len()), (0, 0), "{xml}");
            assert_eq!(r.unwrap().tree, parse_str(xml, &ParseOptions::prod()).unwrap(), "{xml}");
        }
    }

    #[test]
    fn an_item_whose_value_is_an_array_asks_for_the_tree() {
        // A tag named "#text" makes the item's value its raw child array, and prettify then pushes the
        // later items into that array.
        let (r, items) = stream("<rss><channel><item><#text></#text></item><item>2</item></channel></rss>");
        assert_eq!(items.len(), 2);
        assert!(r.unwrap().fallback);
    }

    #[test]
    fn an_item_left_open_at_the_end_asks_for_the_tree() {
        let (r, items) = stream("<rss><channel><item>1</item><item>2");
        assert_eq!(items.len(), 1);
        assert!(r.unwrap().fallback);
    }

    #[test]
    fn a_streamed_item_nested_too_deep_throws_what_the_tree_throws() {
        let big = std::thread::Builder::new().stack_size(64 << 20);
        big.spawn(|| {
            // The item's children are compressed at depth 3: MAX_DEPTH - 3 levels inside it still fit.
            for (inner, fits) in [(MAX_DEPTH - 3, true), (MAX_DEPTH - 2, false)] {
                let xml = format!("<rss><channel><item>{}</item></channel></rss>", nested(inner));
                let (r, items) = stream(&xml);
                assert_eq!((r.is_ok(), items.len()), (fits, usize::from(fits)));
                assert_eq!(r.err(), parse_str(&xml, &ParseOptions::prod()).err());
            }
            let deep = format!("<rss><channel><item>{}</item>", nested(MAX_DEPTH));
            // prettify's RangeError, raised after the scan; a scan error later in the document comes first.
            for xml in [format!("{deep}</channel></rss>"), format!("{deep}</channel></rss></")] {
                let (r, items) = stream(&xml);
                assert!(items.is_empty());
                assert_eq!(r.unwrap_err(), parse_str(&xml, &ParseOptions::prod()).unwrap_err());
            }
        })
        .unwrap()
        .join()
        .unwrap();
    }
}
