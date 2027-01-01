//! Maps each primitive id of the primitive tables to its Rust port.
// The helpers and imports serve arms that are added with each family of primitives.
#![allow(dead_code, unused_imports)]

use partytime3::jscompat::string::JsString;
use partytime3::jsvalue::{JsError, JsObject, JsValue};

fn s(v: &JsValue) -> &JsString {
    v.as_js_str().expect("string input")
}

fn text(v: &JsValue) -> String {
    s(v).as_str().expect("well-formed string input").to_string()
}

fn num(n: f64) -> Result<JsValue, JsError> {
    Ok(JsValue::Num(n))
}

fn st(x: impl Into<JsString>) -> Result<JsValue, JsError> {
    Ok(JsValue::Str(x.into()))
}

fn pair(v: &JsValue) -> (&JsValue, &JsValue) {
    match v {
        JsValue::Arr(a) if a.len() == 2 => (&a[0], &a[1]),
        _ => panic!("expected [a, b]"),
    }
}

pub fn run(id: &str, input: &JsValue) -> Result<JsValue, JsError> {
    use partytime3::*;
    #[cfg(feature = "pi")]
    if let Some(r) = super::pi::run(id, input) {
        return r;
    }
    let out = match id {
        // the whole validator and parser
        "fxp.validate" => {
            let units: Vec<u16> = text(input).encode_utf16().collect();
            fxp::validator::validate(&units).map(|v| v.to_js())
        }
        // every parse row also checks the streaming parser (common::stream).
        "fxp.parse" => super::stream::checked_parse(&text(input), &fxp::parser::ParseOptions::prod()),
        // strings
        "str.trim" => st(jscompat::string::js_trim(s(input))),
        "str.toLowerCase" => st(jscompat::string::to_lower(s(input))),
        "str.toUpperCase" => st(jscompat::string::to_upper(s(input))),
        // numbers
        "num.toString" => st(jscompat::convert::to_js_string(input)),
        "parseInt" => num(jscompat::number::parse_int(
            &jscompat::convert::to_js_string(input).to_utf8_lossy(),
        )),
        "parseFloat" => num(jscompat::number::parse_float(
            &jscompat::convert::to_js_string(input).to_utf8_lossy(),
        )),
        "Math.round" => num(jscompat::number::math_round(jscompat::convert::to_number(input))),
        // dates
        "date.getTime" => num(jscompat::v8date::date_value(input)),
        "date.toUTCString" => st(jscompat::v8date::to_utc_string(jscompat::v8date::date_value(input))),
        // JSON, md5, encodeURI
        "json.stringify" => Ok(jscompat::json::stringify(input).map_or(JsValue::Undefined, JsValue::Str)),
        "md5" => st(jscompat::hash::md5_hex(s(input))),
        "encodeURI" => jscompat::uri::encode_uri(&jscompat::convert::to_js_string(input)).map(JsValue::Str),
        // SQL
        "sql.escape" => st(emit::sqlstring::escape(input, false)),
        "sql.format" => {
            let (sql, values) = pair(input);
            st(emit::sqlstring::format(&text(sql), values))
        }
        // he entities
        "he.decode" => st(fxp::entities::he_decode(s(input), false)),
        "he.decodeAttr" => st(fxp::entities::he_decode(s(input), true)),
        // fast-xml-parser values and validator fix-ups
        "fxp.value" => fxp::parser::parse_str(&format!("<a>{}</a>", text(input)), &fxp::parser::ParseOptions::prod())
            .map(|v| match v {
                JsValue::Obj(o) => o.get("a").cloned().unwrap_or(JsValue::Undefined),
                other => other,
            }),
        "fxp.attr" => fxp::parser::parse_str(
            &format!("<a x=\"{}\"/>", text(input)),
            &fxp::parser::ParseOptions::prod(),
        )
        .map(|v| match v {
            JsValue::Obj(o) => o.get("a").cloned().unwrap_or(JsValue::Undefined),
            other => other,
        }),
        "fixup.xmlns" => st(fxp::fixups::xmlns(&text(input))),
        "fixup.newlines" => st(fxp::fixups::newlines(&text(input))),
        "fixup.amp" => st(fxp::fixups::amp(&text(input))),
        "fixup.ltgt" => st(fxp::fixups::ltgt(&text(input))),
        // partytime2 value helpers
        "pubDateToTimestamp" => num(tags::util::pub_date_to_timestamp(input)),
        "guessEnclosureType" => st(tags::util::guess_enclosure_type(&text(input))),
        "sanitizeUrl" => tags::util::sanitize_url(input).map(JsValue::Str),
        "truncateString" => {
            let (a, b) = pair(input);
            st(tags::util::truncate_string(a, b))
        }
        "truncateInt" => num(tags::util::truncate_int(input)),
        "timeToSeconds" => Ok(tags::util::time_to_seconds(&text(input))),
        "fixItunesEpisodeType" => st(tags::util::fix_itunes_episode_type(input)),
        "fixItunesType" => st(tags::util::fix_itunes_type(input)),
        "fixMediumValue" => {
            let (declared, medium) = tags::util::fix_medium_value(input);
            Ok(tags::util::medium_object(declared, medium))
        }
        "fixLiveItemStatusValue" => num(tags::util::fix_live_item_status_value(input) as f64),
        "fixSocialInteractProtocol" => num(tags::util::fix_social_interact_protocol(input) as f64),
        "isNonzeroPositiveInteger" => Ok(JsValue::Bool(tags::util::is_nonzero_positive_integer(&text(input)))),
        "category.split" => Ok(JsValue::Arr(
            tags::util::category_words(&text(input))
                .iter()
                .map(|w| JsValue::str(w))
                .collect(),
        )),
        "episode.digits" => Ok(tags::util::episode_digits(&text(input))),
        // ingest adapters
        "stylesheet.strip" => st(ingest::strip_stylesheets(&text(input))),
        "youTubeConvertToRSS" => {
            let (xml, url) = pair(input);
            st(ingest::youtube::youtube_convert_to_rss(&text(xml), &text(url)))
        }
        // global.conf
        "ini.parse" => Ok(config::ini_decode(&text(input))),
        other => panic!("no Rust port registered for primitive {other}"),
    };
    out
}
