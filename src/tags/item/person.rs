//! `<podcast:person role group img href>name</podcast:person>` on an item (one or several): kept with
//! attributes and a text; role and group lower-cased, no defaults (unlike the channel family). img and href are
//! percent-encoded where latin1 cannot hold them (D-004).

use super::ItemCtx;
use crate::emit::batches::id;
use crate::jscompat::ops::prop;
use crate::jscompat::string::to_lower;
use crate::jsvalue::JsValue;
use crate::model::{ItemRecord, Stop};
use crate::tags::util::{latin1_url, truncate_string};

pub fn apply(item: &JsValue, rec: &mut ItemRecord, ctx: &mut ItemCtx) -> Result<(), Stop> {
    let raw = prop(item, "podcast:person")?;
    let list: Vec<&JsValue> = match raw {
        JsValue::Arr(items) => items.iter().collect(),
        JsValue::Undefined => Vec::new(),
        one => vec![one],
    };
    let t = |v: &JsValue, n: f64| JsValue::Str(truncate_string(v, &JsValue::Num(n)));
    for person in list {
        let attr = prop(person, "attr")?;
        let text = prop(person, "#text")?;
        if attr.type_of() != "object" || matches!(text, JsValue::Undefined) {
            continue;
        }
        let name = t(text, 128.0);
        let (mut role, mut group, mut img, mut href) =
            (JsValue::str(""), JsValue::str(""), JsValue::str(""), JsValue::str(""));
        // D-004: the captured text is the raw value as before; the row gets the latin1-storable form.
        if let JsValue::Str(s) = prop(attr, "@_img")? {
            let raw = t(&JsValue::Str(s.clone()), 768.0);
            ctx.capture(&raw);
            img = t(&JsValue::Str(latin1_url(s)), 768.0);
        }
        if let JsValue::Str(s) = prop(attr, "@_href")? {
            let raw = t(&JsValue::Str(s.clone()), 768.0);
            ctx.capture(&raw);
            href = t(&JsValue::Str(latin1_url(s)), 768.0);
        }
        if let JsValue::Str(v) = prop(attr, "@_role")? {
            role = t(&JsValue::Str(to_lower(v)), 128.0);
            ctx.capture(&role);
        }
        if let JsValue::Str(v) = prop(attr, "@_group")? {
            group = t(&JsValue::Str(to_lower(v)), 128.0);
            ctx.capture(&group);
        }
        rec.children.push(id::PERSONS, vec![name, role, group, img, href]);
    }
    Ok(())
}
