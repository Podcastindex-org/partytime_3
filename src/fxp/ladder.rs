//! partytime2's validate → fix-up → parse sequence for one feed body (partytime2.js, "Validate the XML"
//! through "Parse the XML"): validate; while invalid, apply the next fix-up pass (xmlns spacing, line
//! breaks, ampersands, angle brackets) and validate again; parse only a valid body. A validator or parser
//! exception counts as invalid, as in the JS try/catch blocks. The UTF-16 units of the body that validated
//! are the ones parsed (no second conversion).

use super::fixups;
use super::parser::{parse, parse_streaming, ItemSink, ParseOptions, StreamedTree};
use super::validator::{validate, Verdict};
use crate::jsvalue::{JsError, JsValue};

/// One validator call's outcome: its verdict, or the exception it threw.
#[derive(Clone, Debug, PartialEq)]
pub enum Validation {
    Verdict(Verdict),
    Threw(JsError),
}

impl Validation {
    fn is_valid(&self) -> bool {
        matches!(self, Validation::Verdict(Verdict::Valid))
    }
}

/// What the ladder did with a feed body.
#[derive(Clone, Debug, PartialEq)]
pub struct LadderResult {
    /// Every validator call, in order (1 to 5).
    pub validations: Vec<Validation>,
    /// The body after the fix-ups that ran (what was parsed, when it was).
    pub content: String,
    /// The parse: `None` when the body never validated; `Some(Err)` when the parser threw.
    pub parsed: Option<Result<JsValue, JsError>>,
}

/// The streaming ladder's outcome: as `LadderResult`, with the streamed parse.
#[derive(Debug)]
pub struct StreamLadder {
    pub validations: Vec<Validation>,
    pub content: String,
    pub parsed: Option<Result<StreamedTree, JsError>>,
}

fn run_validate(content: &str) -> (Validation, Vec<u16>) {
    let units: Vec<u16> = content.encode_utf16().collect();
    let v = match validate(&units) {
        Ok(v) => Validation::Verdict(v),
        Err(e) => Validation::Threw(e),
    };
    (v, units)
}

/// Validate, fixing up while invalid: the validator calls, the final body, and its units when it is valid.
fn ladder(body: String) -> (Vec<Validation>, String, Option<Vec<u16>>) {
    let passes: [fn(&str) -> String; 4] = [fixups::xmlns, fixups::newlines, fixups::amp, fixups::ltgt];
    let mut content = body;
    let (first, mut units) = run_validate(&content);
    let mut validations = vec![first];
    for pass in passes {
        if validations.last().unwrap().is_valid() {
            break;
        }
        // The rejected body's units are not needed again: free them before the next copy is built.
        drop(std::mem::take(&mut units));
        content = pass(&content);
        let (v, u) = run_validate(&content);
        validations.push(v);
        units = u;
    }
    let valid = validations.last().unwrap().is_valid();
    (validations, content, valid.then_some(units))
}

/// The ladder for a body that has already been trimmed, YouTube-converted and stylesheet-stripped.
pub fn validate_and_parse(body: &str, opts: &ParseOptions) -> LadderResult {
    let (validations, content, units) = ladder(body.to_string());
    LadderResult {
        validations,
        content,
        parsed: units.map(|u| parse(&u, opts)),
    }
}

/// `validate_and_parse` with the streaming parser: the items of `rss > channel` go to `sink`.
pub fn validate_and_stream(body: String, opts: &ParseOptions, sink: &mut dyn ItemSink) -> StreamLadder {
    let (validations, content, units) = ladder(body);
    StreamLadder {
        validations,
        content,
        parsed: units.map(|u| parse_streaming(u, opts, sink)),
    }
}
