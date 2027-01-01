//! The case walker the effects tests share: every case directory under a root is replayed through the Rust
//! port and its effects compared with `expected.effects.jsonl`.
#![allow(dead_code)]

use partytime3::emit::effects::to_jsonl;
use partytime3::replay::{load_case, replay_case, FIXTURE_CONF};
use std::fs;
use std::path::{Path, PathBuf};

pub fn repo() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Case directories under `root` (depth 1 or 2), skipping `_*` and `*.failed`.
pub fn case_dirs(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().path())
            .filter(|p| p.is_dir())
            .collect();
        entries.sort();
        for p in entries {
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            if name.starts_with('_') || name.ends_with(".failed") {
                continue;
            }
            if p.join("case.json").is_file() {
                out.push(p);
            } else if depth < 2 {
                walk(&p, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, 1, &mut out);
    out
}

/// The first differing line of two effects files, with a caret under the first differing column.
pub fn first_difference(got: &str, want: &str) -> String {
    let (g, w): (Vec<&str>, Vec<&str>) = (got.lines().collect(), want.lines().collect());
    for i in 0..g.len().max(w.len()) {
        let (a, b) = (
            g.get(i).copied().unwrap_or("<none>"),
            w.get(i).copied().unwrap_or("<none>"),
        );
        if a != b {
            let col = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
            let from = col.saturating_sub(60);
            let clip = |s: &str| s.chars().skip(from).take(160).collect::<String>();
            return format!(
                "line {}, column {col}:\n  want: {}\n  got:  {}\n        {}^",
                i + 1,
                clip(b),
                clip(a),
                " ".repeat(col - from)
            );
        }
    }
    "identical".into()
}

/// How a root's cases may differ from their expected effects: `None` byte for byte, `Some(f)` byte for byte or
/// differing only in ways `f(want, got)` accepts.
pub type Explain = Option<fn(&str, &str) -> bool>;

/// `Ok(true)` when the case's effects equal the expected ones, `Ok(false)` when `explain` accepts every
/// difference, else `Err(first difference)`.
fn check_case(dir: &Path, scratch: &Path, explain: Explain) -> Result<bool, String> {
    let case = load_case(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let want =
        fs::read_to_string(dir.join("expected.effects.jsonl")).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let (effects, outcome) =
        replay_case(&case, &repo().join(FIXTURE_CONF), scratch).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    let got = to_jsonl(&effects, &outcome);
    if got == want {
        Ok(true)
    } else if explain.is_some_and(|f| f(&want, &got)) {
        Ok(false)
    } else {
        Err(first_difference(&got, &want))
    }
}

/// Checks every case on all cores (large stacks: the parser recurses per nesting level).
fn check_all(dirs: &[PathBuf], explain: Explain) -> Vec<(PathBuf, Result<bool, String>)> {
    // One scratch directory per call: the tests run in parallel and each removes its own at the end.
    static CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    let call = CALLS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let scratch = std::env::temp_dir().join(format!("pt3-effects-{}-{call}", std::process::id()));
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let chunk = dirs.len().div_ceil(threads).max(1);
    let results: Vec<Vec<(PathBuf, Result<bool, String>)>> = std::thread::scope(|scope| {
        let handles: Vec<_> = dirs
            .chunks(chunk)
            .map(|part| {
                let scratch = &scratch;
                std::thread::Builder::new()
                    .stack_size(256 << 20)
                    .spawn_scoped(scope, move || {
                        part.iter()
                            .map(|d| (d.clone(), check_case(d, scratch, explain)))
                            .collect()
                    })
                    .unwrap()
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let _ = fs::remove_dir_all(&scratch);
    results.into_iter().flatten().collect()
}

/// Every case under `root` must match; returns how many there were.
pub fn check_root(root: &Path, explain: Explain) -> usize {
    let dirs = case_dirs(root);
    assert!(!dirs.is_empty(), "no cases under {}", root.display());
    let results = check_all(&dirs, explain);
    let identical = results.iter().filter(|(_, r)| *r == Ok(true)).count();
    let explained = results.iter().filter(|(_, r)| *r == Ok(false)).count();
    let problems: Vec<String> = results
        .into_iter()
        .filter_map(|(dir, r)| r.err().map(|d| format!("{}: {d}", dir.display())))
        .collect();
    let explained = if explain.is_some() {
        format!(", {explained} explained")
    } else {
        String::new()
    };
    eprintln!(
        "{}: {} cases, {} identical{}",
        root.display(),
        dirs.len(),
        identical,
        explained
    );
    assert!(
        problems.is_empty(),
        "{} cases differ (first 20):\n{}",
        problems.len(),
        problems.iter().take(20).cloned().collect::<Vec<_>>().join("\n")
    );
    dirs.len()
}
