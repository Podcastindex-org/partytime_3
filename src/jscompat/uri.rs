//! `encodeURI`.

use crate::jscompat::string::JsString;
use crate::jsvalue::JsError;

const URI_UNESCAPED: &[u8] = b"-_.!~*'();/?:@&=+$,#";

pub fn encode_uri(s: &JsString) -> Result<JsString, JsError> {
    let mut out = String::with_capacity(s.as_wtf8().len());
    for c in s.code_points() {
        if (0xD800..=0xDFFF).contains(&c) {
            return Err(JsError::uri_malformed());
        }
        let ch = char::from_u32(c).unwrap();
        if ch.is_ascii_alphanumeric() || (ch.is_ascii() && URI_UNESCAPED.contains(&(ch as u8))) {
            out.push(ch);
        } else {
            let mut buf = [0u8; 4];
            for b in ch.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{:02X}", b));
            }
        }
    }
    Ok(JsString::from(out))
}
