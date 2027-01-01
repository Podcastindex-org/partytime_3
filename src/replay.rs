//! Replaying a case directory (a synthetic case or a corpus snapshot, docs/case-format.md) through the
//! Rust port: the sandbox is built as the recording harness built it, the database answers from the case's
//! reply script, and the effects come back in the form the harness wrote them.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::config::ini_decode;
use crate::emit::effects::{to_jsonl, Effect, Outcome};
use crate::emit::sink::ScriptedSink;
use crate::jscompat::convert::to_js_string;
use crate::jscompat::json::{self, quote};
use crate::jscompat::ops::{prop, truthy};
use crate::jscompat::string::JsString;
use crate::jsvalue::{JsObject, JsValue};
use crate::run::{run_reporting, Env, Uncaught};

/// The committed fixture config every case starts from.
pub const FIXTURE_CONF: &str = "tests/fixtures/global.conf";

/// A loaded `case.json`.
pub struct Case {
    pub dir: PathBuf,
    pub def: JsValue,
}

fn get<'a>(v: &'a JsValue, k: &str) -> &'a JsValue {
    prop(v, k).unwrap_or(&JsValue::Undefined)
}

fn text(v: &JsValue) -> String {
    to_js_string(v).to_utf8_lossy().into_owned()
}

pub fn load_case(dir: &Path) -> io::Result<Case> {
    let raw = fs::read_to_string(dir.join("case.json"))?;
    let def = json::parse(&raw).ok_or_else(|| io::Error::other(format!("{}: bad case.json", dir.display())))?;
    Ok(Case {
        dir: dir.to_path_buf(),
        def,
    })
}

/// ini 1.3.8 `safe(val)`.
fn ini_safe(v: &JsValue) -> String {
    let s = match v {
        JsValue::Str(s) => s.to_utf8_lossy().into_owned(),
        other => return json::stringify(other).map_or("undefined".into(), |j| j.to_utf8_lossy().into_owned()),
    };
    let quoted =
        s.len() > 1 && ((s.starts_with('"') && s.ends_with('"')) || (s.starts_with('\'') && s.ends_with('\'')));
    if s.contains(['=', '\r', '\n']) || s.starts_with('[') || quoted || s != crate::jscompat::string::trim(&s) {
        let mut out = JsString::new();
        quote(&JsString::from(s.as_str()), &mut out);
        return out.to_utf8_lossy().into_owned();
    }
    s.replace(';', "\\;").replace('#', "\\#")
}

/// ini 1.3.8 `encode` for a config of sections holding scalar values (what the fixture and the case
/// overrides contain).
pub fn ini_encode(conf: &JsValue) -> String {
    let JsValue::Obj(o) = conf else { return String::new() };
    let mut out = String::new();
    let mut children = Vec::new();
    for (k, v) in o.iter() {
        match v {
            JsValue::Obj(_) => children.push((k, v)),
            JsValue::Arr(_) => panic!("ini_encode: arrays are not used in configs"),
            _ => out.push_str(&format!("{}={}\n", ini_safe(&JsValue::Str(k.clone())), ini_safe(v))),
        }
    }
    for (k, v) in children {
        let JsValue::Obj(section) = v else { unreachable!() };
        let mut body = String::new();
        for (sk, sv) in section.iter() {
            assert!(
                !matches!(sv, JsValue::Obj(_) | JsValue::Arr(_)),
                "ini_encode: nested sections are not used"
            );
            body.push_str(&format!("{}={}\n", ini_safe(&JsValue::Str(sk.clone())), ini_safe(sv)));
        }
        if body.is_empty() {
            continue;
        }
        let name = k.to_utf8_lossy().replace('.', "\\.");
        let child = format!("[{}]\n{body}", ini_safe(&JsValue::str(&name)));
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&child);
    }
    out
}

/// The fixture config with the case's `conf` overrides (`{section: {k: v}}` merges, `{section: null}`
/// deletes).
fn merged_conf(fixture: &str, overrides: &JsValue) -> JsValue {
    let JsValue::Obj(mut conf) = ini_decode(fixture) else {
        unreachable!("ini_decode returns an object")
    };
    if let JsValue::Obj(ov) = overrides {
        for (section, kv) in ov.iter() {
            let name = section.to_utf8_lossy().into_owned();
            match kv {
                JsValue::Null => {
                    conf.remove(&name);
                }
                JsValue::Obj(kv) => {
                    let mut s = match conf.get(&name) {
                        Some(JsValue::Obj(s)) => s.clone(),
                        _ => JsObject::new(),
                    };
                    for (k, v) in kv.iter() {
                        s.set(k.clone(), v.clone());
                    }
                    conf.set(section.clone(), JsValue::Obj(s));
                }
                _ => {}
            }
        }
    }
    JsValue::Obj(conf)
}

/// `writeGenerated`: the 4 header lines, then NUL bytes (sparse) or the fill character up to `sizeBytes`.
fn write_generated(file: &Path, g: &JsValue) -> io::Result<()> {
    let h = get(g, "header");
    let field = |k: &str, d: &str| match get(h, k) {
        JsValue::Undefined => d.to_string(),
        v => text(v),
    };
    let header = format!(
        "{}\n{}\n{}\n{}\n",
        field("lastMod", "0"),
        field("etag", "[[NO_ETAG]]"),
        field("url", "https://example.com/feed.xml"),
        field("checkDate", "1758801540")
    );
    let size = crate::jscompat::convert::to_number(get(g, "sizeBytes")) as u64;
    let mut bytes = header.into_bytes();
    assert!(bytes.len() as u64 <= size, "generated file smaller than its header");
    if text(get(g, "mode")) == "sparse" {
        fs::write(file, &bytes)?;
        return fs::File::options().write(true).open(file)?.set_len(size);
    }
    let fill = match get(g, "fillChar") {
        JsValue::Undefined => b'a',
        v => text(v).as_bytes()[0],
    };
    bytes.resize(size as usize, fill);
    fs::write(file, bytes)
}

/// `buildSandbox`: a fresh directory under `parent` holding the case's `/opt` tree.
pub fn build_sandbox(case: &Case, fixture_conf: &Path, parent: &Path) -> io::Result<PathBuf> {
    fs::create_dir_all(parent)?;
    let sb = tempdir_in(parent)?;
    for d in [
        "opt/aggrivator/feeds",
        "opt/aggrivator/saved",
        "opt/api.podcastindex.org/conf",
        "opt/api.podcastindex.org/logs",
        "opt/api.podcastindex.org/partytime",
        "tmp",
    ] {
        fs::create_dir_all(sb.join(d))?;
    }
    let feeds_src = case.dir.join("feeds");
    if feeds_src.is_dir() {
        for e in fs::read_dir(&feeds_src)? {
            let e = e?;
            fs::copy(e.path(), sb.join("opt/aggrivator/feeds").join(e.file_name()))?;
        }
    }
    if let JsValue::Arr(gs) = get(&case.def, "generated") {
        for g in gs {
            write_generated(&sb.join("opt/aggrivator").join(text(get(g, "path"))), g)?;
        }
    }
    let conf = merged_conf(&fs::read_to_string(fixture_conf)?, get(&case.def, "conf"));
    fs::write(sb.join("opt/api.podcastindex.org/conf/global.conf"), ini_encode(&conf))?;
    let drinks = match get(&case.def, "drinks") {
        JsValue::Undefined => true,
        v => truthy(v),
    };
    if drinks {
        fs::write(sb.join("opt/aggrivator/drinks.txt"), "")?;
    }
    Ok(sb)
}

fn tempdir_in(parent: &Path) -> io::Result<PathBuf> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static N: AtomicU64 = AtomicU64::new(0);
    loop {
        let name = format!("pt3-sb-{}-{}", std::process::id(), N.fetch_add(1, Ordering::Relaxed));
        let p = parent.join(name);
        match fs::create_dir(&p) {
            Ok(()) => return Ok(p),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
}

/// Runs a case in a sandbox under `scratch` (removed afterwards): its effects and outcome.
pub fn replay_case(case: &Case, fixture_conf: &Path, scratch: &Path) -> io::Result<(Vec<Effect>, Outcome)> {
    let (effects, outcome, _) = replay_case_reporting(case, fixture_conf, scratch)?;
    Ok((effects, outcome))
}

/// `replay_case`, plus the uncaught exception that ended the run, if one did.
pub fn replay_case_reporting(
    case: &Case,
    fixture_conf: &Path,
    scratch: &Path,
) -> io::Result<(Vec<Effect>, Outcome, Option<Uncaught>)> {
    let sb = build_sandbox(case, fixture_conf, scratch)?;
    let conf = ini_decode(&fs::read_to_string(
        sb.join("opt/api.podcastindex.org/conf/global.conf"),
    )?);
    let items_table = match prop(&conf, "tables").and_then(|t| prop(t, "cg_table_newsfeed_items")) {
        Ok(v) if truthy(v) => text(v),
        _ => "nfitems".to_string(),
    };
    let mut sink = ScriptedSink::new(&case.def, &items_table);
    let argv = match get(&case.def, "argv") {
        JsValue::Arr(a) => a.iter().map(text).collect(),
        _ => Vec::new(),
    };
    let env = Env {
        root: sb.clone(),
        now_ms: crate::jscompat::convert::to_number(get(&case.def, "nowMs")),
        argv,
        logs: false,
        clock: crate::run::Clock::Frozen,
    };
    let result = run_reporting(&env, &mut sink);
    fs::remove_dir_all(&sb)?;
    Ok(result)
}

/// The effects file text for a case (what `expected.effects.jsonl` holds when the port agrees).
pub fn replay_case_jsonl(case: &Case, fixture_conf: &Path, scratch: &Path) -> io::Result<String> {
    let (effects, outcome) = replay_case(case, fixture_conf, scratch)?;
    Ok(to_jsonl(&effects, &outcome))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ini_encode_round_trips_the_fixture_shape() {
        let src = "[a]\nk=v\nn=1\n\n[b]\nx=y z\n";
        let conf = ini_decode(src);
        assert_eq!(ini_encode(&conf), src);
        assert_eq!(ini_decode(&ini_encode(&conf)), conf);
    }

    #[test]
    fn overrides_merge_and_delete_sections() {
        let ov = json::parse(r#"{"a":{"k":"w","new":"9"},"b":null}"#).unwrap();
        let merged = merged_conf("[a]\nk=v\n\n[b]\nx=1\n", &ov);
        assert_eq!(ini_encode(&merged), "[a]\nk=w\nnew=9\n");
    }
}
