//! `crypto.createHash('md5').update(str).digest('hex')`: the string is hashed as UTF-8, with each
//! unpaired surrogate written as U+FFFD (Node's string encoding).

use crate::jscompat::string::JsString;
use md5::{Digest, Md5};

pub fn md5_hex(s: &JsString) -> String {
    let digest = Md5::digest(s.to_utf8_lossy().as_bytes());
    digest.iter().map(|b| format!("{:02x}", b)).collect()
}
