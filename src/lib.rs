//! partytime3: Rust port of podcastindex.org `partytime2.js` with byte-identical side effects.
//! Spec: the Rust port design for partytime2.js (byte-identical effects; console output is outside the contract).

pub mod config;
pub mod emit;
pub mod feed;
pub mod fxp;
pub mod ingest;
pub mod jscompat;
pub mod jsvalue;
// rustfmt resolves a `mod` file whatever its cfg, so it is told to skip this one.
#[cfg(feature = "pi")]
#[rustfmt::skip]
pub mod ledger;
pub mod model;
pub mod mysql;
#[cfg(feature = "pi")]
#[rustfmt::skip]
pub mod quirks;
pub mod replay;
pub mod run;
pub mod sys;
pub mod tags;

/// Without the `pi` feature no feed is special: every quirk answers the plain way.
#[cfg(not(feature = "pi"))]
pub mod quirks {
    use crate::fxp::parser::ParseOptions;
    use crate::jsvalue::JsValue;

    pub fn parse_options(_feed_id: &JsValue) -> ParseOptions {
        ParseOptions::prod()
    }

    pub fn parse_options_for_id(_id: i64) -> ParseOptions {
        ParseOptions::prod()
    }

    pub fn saves_a_copy(_feed_id: &JsValue) -> bool {
        false
    }

    pub fn reads_channel_title(_feed_id: &JsValue) -> bool {
        false
    }

    pub fn ignores_itunes_block(_feed_id: &JsValue) -> bool {
        false
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn no_feed_is_special() {
            for id in [1.0, 42.0, 7_000_000.0] {
                let v = JsValue::Num(id);
                assert_eq!(parse_options(&v), ParseOptions::prod());
                assert_eq!(parse_options_for_id(id as i64), ParseOptions::prod());
                assert!(!saves_a_copy(&v));
                assert!(!reads_channel_title(&v));
                assert!(!ignores_itunes_block(&v));
            }
        }
    }
}
