//! `<podcast:socialInteract uri protocol accountId accountUrl priority>` (one or several): kept with a uri and
//! a protocol; the protocol through `fixSocialInteractProtocol`, the priority through `truncateInt`.

use super::ItemCtx;
use crate::emit::batches::id;
use crate::jscompat::ops::prop;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::{fix_social_interact_protocol, truncate_int, truncate_string};

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let raw = prop(item, "podcast:socialInteract")?;
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        JsValue::Undefined => Vec::new(),
        one => vec![one],
    };
    let t = |v: &JsValue, n: f64| JsValue::Str(truncate_string(v, &JsValue::Num(n)));
    for si in list {
        let attr = prop(si, "attr")?;
        if attr.type_of() != "object" {
            continue;
        }
        let (uri, protocol) = (prop(attr, "@_uri")?, prop(attr, "@_protocol")?);
        if matches!(uri, JsValue::Undefined) || matches!(protocol, JsValue::Undefined) {
            continue;
        }
        let uri = t(uri, 760.0);
        let protocol = JsValue::Num(fix_social_interact_protocol(protocol) as f64);
        let priority = JsValue::Num(truncate_int(prop(attr, "@_priority")?));
        let (mut account_id, mut account_url) = (JsValue::str(""), JsValue::str(""));
        if let v @ JsValue::Str(_) = prop(attr, "@_accountId")? {
            account_id = t(v, 128.0);
            ctx.capture(&account_id);
        }
        if let v @ JsValue::Str(_) = prop(attr, "@_accountUrl")? {
            account_url = t(v, 768.0);
            ctx.capture(&account_url);
        }
        rec.children.push(
            id::SOCIAL_INTERACT,
            vec![uri, protocol, account_id, account_url, priority],
        );
    }
    Ok(())
}
