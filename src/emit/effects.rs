//! The parity contract's effects stream (docs/case-format.md "Effects"): every SQL statement as issued,
//! every file unlink/write/copy, `connection.end`, and how the run ended. `to_jsonl` writes it exactly
//! as the recording harness around the pinned partytime2.js did (Node 16 `JSON.stringify`, one object per line).

use crate::jscompat::json::quote;
use crate::jscompat::string::JsString;

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Sql(JsString),
    Unlink {
        path: String,
        ok: bool,
    },
    /// `sha256`/`bytes` of the file as written; `None` when the write failed.
    Write {
        path: String,
        written: Option<(String, usize)>,
    },
    Copy {
        from: String,
        to: String,
        ok: bool,
    },
    End,
}

/// How a run ended.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// `process.exit(code)`, or 1 for an uncaught exception.
    Exit(i32),
    /// A query that never answers keeps partytime2's flush loop waiting forever.
    Timeout,
}

fn push_quoted(out: &mut JsString, s: &str) {
    quote(&JsString::from(s), out);
}

/// The effects file: one JSON line per effect, then the outcome line.
pub fn to_jsonl(effects: &[Effect], outcome: &Outcome) -> String {
    let mut out = JsString::new();
    for e in effects {
        match e {
            Effect::Sql(q) => {
                out.push_str(r#"{"k":"sql","q":"#);
                quote(q, &mut out);
                out.push_str("}");
            }
            Effect::Unlink { path, ok } => {
                out.push_str(r#"{"k":"unlink","path":"#);
                push_quoted(&mut out, path);
                out.push_str(&format!(r#","ok":{ok}}}"#));
            }
            Effect::Write { path, written } => {
                out.push_str(r#"{"k":"write","path":"#);
                push_quoted(&mut out, path);
                match written {
                    Some((sha, bytes)) => out.push_str(&format!(r#","ok":true,"sha256":"{sha}","bytes":{bytes}}}"#)),
                    None => out.push_str(r#","ok":false}"#),
                }
            }
            Effect::Copy { from, to, ok } => {
                out.push_str(r#"{"k":"copy","from":"#);
                push_quoted(&mut out, from);
                out.push_str(r#","to":"#);
                push_quoted(&mut out, to);
                out.push_str(&format!(r#","ok":{ok}}}"#));
            }
            Effect::End => out.push_str(r#"{"k":"end"}"#),
        }
        out.push_str("\n");
    }
    match outcome {
        Outcome::Exit(code) => out.push_str(&format!(r#"{{"k":"exit","code":{code}}}"#)),
        Outcome::Timeout => out.push_str(r#"{"k":"timeout"}"#),
    }
    out.push_str("\n");
    // Unpaired surrogates were escaped by `quote`, so the text is well-formed.
    out.as_str().expect("effects JSON is well-formed").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_match_the_shim_format() {
        let effects = [
            Effect::Sql(JsString::from("SELECT \"x\"\n")),
            Effect::Unlink {
                path: "/opt/a".into(),
                ok: false,
            },
            Effect::Write {
                path: "/opt/b".into(),
                written: Some(("ab".into(), 3)),
            },
            Effect::Write {
                path: "/opt/c".into(),
                written: None,
            },
            Effect::Copy {
                from: "/opt/d".into(),
                to: "/opt/e".into(),
                ok: true,
            },
            Effect::End,
        ];
        assert_eq!(
            to_jsonl(&effects, &Outcome::Exit(0)),
            concat!(
                r#"{"k":"sql","q":"SELECT \"x\"\n"}"#,
                "\n",
                r#"{"k":"unlink","path":"/opt/a","ok":false}"#,
                "\n",
                r#"{"k":"write","path":"/opt/b","ok":true,"sha256":"ab","bytes":3}"#,
                "\n",
                r#"{"k":"write","path":"/opt/c","ok":false}"#,
                "\n",
                r#"{"k":"copy","from":"/opt/d","to":"/opt/e","ok":true}"#,
                "\n",
                r#"{"k":"end"}"#,
                "\n",
                r#"{"k":"exit","code":0}"#,
                "\n",
            )
        );
        assert_eq!(to_jsonl(&[], &Outcome::Timeout), "{\"k\":\"timeout\"}\n");
    }
}
