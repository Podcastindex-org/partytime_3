//! The child-row batch statements are copied from partytime2.js; this test checks every pre/post string
//! and the flush order against a committed golden (tests/fixtures/batch-statements.json), so batches that
//! other tests do not exercise are pinned too.

use partytime3::emit::batches::Batches;
use serde_json::Value;

fn golden() -> Vec<Value> {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/batch-statements.json");
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn batch_statements_are_the_pinned_strings_in_flush_order() {
    let golden = golden();
    let batches = Batches::new();
    assert_eq!(golden.len(), batches.list.len(), "golden entries: {}", golden.len());
    for (g, b) in golden.iter().zip(&batches.list) {
        let name = g["name"].as_str().unwrap();
        assert_eq!(b.pre, g["pre"].as_str().unwrap(), "stmtPre{name}");
        assert_eq!(b.post, g["post"].as_str().unwrap(), "stmtPost{name}");
        assert!(
            b.pre.contains(&format!("INSERT INTO `{}`", b.table)),
            "{name}: table {}",
            b.table
        );
    }
}
