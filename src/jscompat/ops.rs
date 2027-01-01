//! The JS operators partytime2 applies to database rows, config values and parsed feeds: property access
//! (`v.key`, a TypeError on `undefined`/`null`), `+`, `==`, `<`/`>` and `isNaN`. Objects and arrays reach
//! `==`/`<` only through ToPrimitive, which for these plain values is ToString.

use crate::jscompat::convert::{to_js_string, to_number};
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsError, JsValue};

static UNDEFINED: JsValue = JsValue::Undefined;

fn describe(v: &JsValue) -> &'static str {
    match v {
        JsValue::Null => "null",
        _ => "undefined",
    }
}

/// `v[key]` for a non-index key: an own property of an object, otherwise `undefined` (arrays, strings,
/// numbers and booleans have no such property). `undefined` and `null` throw, as in JS.
pub fn prop<'a>(v: &'a JsValue, key: &str) -> Result<&'a JsValue, JsError> {
    match v {
        JsValue::Undefined | JsValue::Null => Err(JsError {
            name: "TypeError",
            message: format!("Cannot read properties of {} (reading '{key}')", describe(v)),
        }),
        JsValue::Obj(o) => Ok(o.get(key).unwrap_or(&UNDEFINED)),
        _ => Ok(&UNDEFINED),
    }
}

/// `a.b.c…` as one chain of [`prop`] reads.
pub fn path<'a>(v: &'a JsValue, keys: &[&str]) -> Result<&'a JsValue, JsError> {
    let mut cur = v;
    for k in keys {
        cur = prop(cur, k)?;
    }
    Ok(cur)
}

/// `arr[0]` of an array value (`undefined` when empty).
pub fn first(v: &JsValue) -> JsValue {
    match v {
        JsValue::Arr(items) => items.first().cloned().unwrap_or(JsValue::Undefined),
        _ => JsValue::Undefined,
    }
}

/// `Array.isArray(v) ? v[0] : v`, the "duplicate tag" idiom.
pub fn first_if_array(v: &JsValue) -> JsValue {
    match v {
        JsValue::Arr(_) => first(v),
        other => other.clone(),
    }
}

pub fn is_nan(v: &JsValue) -> bool {
    to_number(v).is_nan()
}

/// JS truthiness.
pub fn truthy(v: &JsValue) -> bool {
    match v {
        JsValue::Undefined | JsValue::Null => false,
        JsValue::Bool(b) => *b,
        JsValue::Num(n) => !(n.is_nan() || *n == 0.0),
        JsValue::Str(s) => !s.is_empty(),
        JsValue::Arr(_) | JsValue::Obj(_) => true,
    }
}

fn is_objectish(v: &JsValue) -> bool {
    matches!(v, JsValue::Arr(_) | JsValue::Obj(_))
}

/// ToPrimitive for the plain objects and arrays a parse or a row can hold: their `toString()`.
fn to_primitive(v: &JsValue) -> JsValue {
    if is_objectish(v) {
        JsValue::Str(to_js_string(v))
    } else {
        v.clone()
    }
}

/// `a + b`: string concatenation when either primitive is a string, otherwise numeric addition.
pub fn add(a: &JsValue, b: &JsValue) -> JsValue {
    let (pa, pb) = (to_primitive(a), to_primitive(b));
    if matches!(pa, JsValue::Str(_)) || matches!(pb, JsValue::Str(_)) {
        let mut s = to_js_string(&pa);
        s.push_js(&to_js_string(&pb));
        JsValue::Str(s)
    } else {
        JsValue::Num(to_number(&pa) + to_number(&pb))
    }
}

/// `a == b` (IsLooselyEqual) of two values that are not the same reference: two objects are never equal.
/// Callers comparing one value with itself (`x == x`, true for every value but NaN) must say so themselves
/// (see `feed.rs`, the item-content hash).
pub fn loose_eq(a: &JsValue, b: &JsValue) -> bool {
    use JsValue::*;
    match (a, b) {
        (Undefined | Null, Undefined | Null) => true,
        (Undefined | Null, _) | (_, Undefined | Null) => false,
        (Num(x), Num(y)) => x == y,
        (Str(x), Str(y)) => x == y,
        (Bool(x), Bool(y)) => x == y,
        (Num(x), Str(_)) => *x == to_number(b),
        (Str(_), Num(y)) => to_number(a) == *y,
        (Bool(_), _) => loose_eq(&Num(to_number(a)), b),
        (_, Bool(_)) => loose_eq(a, &Num(to_number(b))),
        (Arr(_) | Obj(_), Arr(_) | Obj(_)) => false,
        (Arr(_) | Obj(_), _) => loose_eq(&to_primitive(a), b),
        (_, Arr(_) | Obj(_)) => loose_eq(a, &to_primitive(b)),
    }
}

/// `a < b` (IsLessThan with LeftFirst; `undefined` results are false).
pub fn less_than(a: &JsValue, b: &JsValue) -> bool {
    let (pa, pb) = (to_primitive(a), to_primitive(b));
    if let (JsValue::Str(x), JsValue::Str(y)) = (&pa, &pb) {
        return x.to_utf16() < y.to_utf16();
    }
    let (x, y) = (to_number(&pa), to_number(&pb));
    x < y
}

/// `a > b`.
pub fn greater_than(a: &JsValue, b: &JsValue) -> bool {
    less_than(b, a)
}

/// `s.indexOf(pat)` on UTF-16 code units (`-1` when absent).
pub fn index_of(s: &JsString, pat: &str) -> isize {
    let hay = s.to_utf16();
    let needle: Vec<u16> = pat.encode_utf16().collect();
    if needle.is_empty() {
        return 0;
    }
    hay.windows(needle.len())
        .position(|w| w == needle.as_slice())
        .map_or(-1, |p| p as isize)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(x: &str) -> JsValue {
        JsValue::str(x)
    }

    #[test]
    fn loose_equality_follows_the_js_table() {
        assert!(loose_eq(&JsValue::Null, &JsValue::Undefined));
        assert!(!loose_eq(&JsValue::Null, &s("")));
        assert!(!loose_eq(&JsValue::Null, &JsValue::Num(0.0)));
        assert!(loose_eq(&JsValue::Num(0.0), &s("")));
        assert!(loose_eq(&s("2"), &JsValue::Num(2.0)));
        assert!(loose_eq(&JsValue::Bool(false), &s("")));
        assert!(loose_eq(&JsValue::Arr(vec![s("")]), &s("")));
        assert!(!loose_eq(&JsValue::Obj(Default::default()), &s("")));
        assert!(!loose_eq(&JsValue::Num(f64::NAN), &JsValue::Num(f64::NAN)));
    }

    #[test]
    fn relational_compares_strings_by_code_units_and_the_rest_as_numbers() {
        assert!(greater_than(&s("b"), &s("a")));
        assert!(!greater_than(&s("10"), &s("9")));
        assert!(greater_than(&s("10"), &JsValue::Num(9.0)));
        assert!(!greater_than(&JsValue::Undefined, &JsValue::Num(0.0)));
        assert!(!greater_than(&JsValue::Null, &JsValue::Num(0.0)));
        assert!(greater_than(&JsValue::Bool(true), &JsValue::Num(0.0)));
    }

    #[test]
    fn plus_concatenates_once_a_string_is_involved() {
        assert_eq!(add(&JsValue::Null, &s("x")), s("nullx"));
        assert!(matches!(add(&JsValue::Null, &JsValue::Undefined), JsValue::Num(n) if n.is_nan()));
        assert_eq!(add(&s("a"), &JsValue::Undefined), s("aundefined"));
        assert_eq!(add(&s("a"), &JsValue::Num(1.5)), s("a1.5"));
    }

    #[test]
    fn property_reads_throw_only_on_undefined_and_null() {
        assert!(prop(&JsValue::Undefined, "x").is_err());
        assert!(prop(&JsValue::Null, "x").is_err());
        assert_eq!(prop(&s("abc"), "x").unwrap(), &JsValue::Undefined);
        assert_eq!(prop(&JsValue::Num(1.0), "content").unwrap(), &JsValue::Undefined);
    }
}
