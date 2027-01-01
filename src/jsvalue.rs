//! The JavaScript values partytime2.js computes with (the output shape of fast-xml-parser and of
//! the helpers). Objects keep JS property order: array-index keys ascending, then insertion order.

use crate::jscompat::string::JsString;

/// `Default` is `undefined`.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum JsValue {
    #[default]
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(JsString),
    Arr(Vec<JsValue>),
    Obj(JsObject),
}

impl JsValue {
    pub fn str(s: &str) -> JsValue {
        JsValue::Str(JsString::from(s))
    }

    /// JS `typeof`.
    pub fn type_of(&self) -> &'static str {
        match self {
            JsValue::Undefined => "undefined",
            JsValue::Null | JsValue::Arr(_) | JsValue::Obj(_) => "object",
            JsValue::Bool(_) => "boolean",
            JsValue::Num(_) => "number",
            JsValue::Str(_) => "string",
        }
    }

    pub fn as_js_str(&self) -> Option<&JsString> {
        match self {
            JsValue::Str(s) => Some(s),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct JsObject {
    entries: Vec<(JsString, JsValue)>,
}

impl JsObject {
    pub fn new() -> Self {
        JsObject { entries: Vec::new() }
    }

    pub fn get(&self, key: &str) -> Option<&JsValue> {
        let k = JsString::from(key);
        self.entries.iter().find(|(ek, _)| *ek == k).map(|(_, v)| v)
    }

    pub fn get_mut(&mut self, key: &str) -> Option<&mut JsValue> {
        let k = JsString::from(key);
        self.entries.iter_mut().find(|(ek, _)| *ek == k).map(|(_, v)| v)
    }

    /// `obj[key] = value`: replaces in place, otherwise inserts at the JS property-order position.
    pub fn set(&mut self, key: JsString, value: JsValue) {
        if let Some(slot) = self.entries.iter_mut().find(|(k, _)| *k == key) {
            slot.1 = value;
            return;
        }
        match array_index(&key) {
            Some(idx) => {
                let pos = self
                    .entries
                    .iter()
                    .position(|(k, _)| array_index(k).is_none_or(|i| i > idx))
                    .unwrap_or(self.entries.len());
                self.entries.insert(pos, (key, value));
            }
            None => self.entries.push((key, value)),
        }
    }

    pub fn remove(&mut self, key: &str) -> Option<JsValue> {
        let k = JsString::from(key);
        let pos = self.entries.iter().position(|(ek, _)| *ek == k)?;
        Some(self.entries.remove(pos).1)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&JsString, &JsValue)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// A canonical array index ("0", "1", … "4294967294") sorts before other keys in JS objects.
pub fn array_index(key: &JsString) -> Option<u32> {
    let s = key.as_str()?;
    if s.is_empty() || s.len() > 10 || (s.len() > 1 && s.starts_with('0')) || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let n: u64 = s.parse().ok()?;
    if n < 4_294_967_295 {
        Some(n as u32)
    } else {
        None
    }
}

/// A thrown JS error, e.g. `URIError: URI malformed`.
#[derive(Clone, Debug, PartialEq)]
pub struct JsError {
    pub name: &'static str,
    pub message: String,
}

impl JsError {
    pub fn uri_malformed() -> JsError {
        JsError {
            name: "URIError",
            message: "URI malformed".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn array_index_keys_come_first_in_ascending_order() {
        let mut o = JsObject::new();
        for k in ["b", "10", "a", "2", "01", "4294967295", "0"] {
            o.set(JsString::from(k), JsValue::Null);
        }
        let keys: Vec<String> = o.iter().map(|(k, _)| k.as_str().unwrap().to_string()).collect();
        assert_eq!(keys, ["0", "2", "10", "b", "a", "01", "4294967295"]);
    }

    #[test]
    fn setting_an_existing_key_keeps_its_position() {
        let mut o = JsObject::new();
        o.set(JsString::from("x"), JsValue::Num(1.0));
        o.set(JsString::from("y"), JsValue::Num(2.0));
        o.set(JsString::from("x"), JsValue::Num(3.0));
        assert_eq!(o.iter().next().unwrap().1, &JsValue::Num(3.0));
    }
}
