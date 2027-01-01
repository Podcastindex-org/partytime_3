# Primitive golden tables

`tests/prims/golden/<id>.jsonl` — one line per input: `{"in": Typed, "out": Typed}` or
`{"in": Typed, "throw": {"name", "message"}}`, generated from `tests/prims/seeds/<id>.json` by running each input
through the pinned partytime2.js and the libraries it used (the generator is not published; the tables are).

Typed values: `{"t":"u"}` undefined · `{"t":"null"}` · `{"t":"b","v":bool}` · `{"t":"n","v":"<String(n)>"}`
(`"-0"`, `"NaN"`, `"Infinity"`, `"-Infinity"` spelled out) · `{"t":"s","v":"…"}` · `{"t":"s16","v":[UTF-16 code units]}`
(strings with lone surrogates) · `{"t":"a","v":[…]}` · `{"t":"o","v":[[key, Typed], …]}` (insertion order kept).

Two-argument primitives take `[a, b]`. `fxp.validate` outputs `true` or the validator's error object.
The primitive ids are the ones `tests/common/dispatch.rs` maps to Rust functions; helpers such as `truncateInt`
were evaluated in the pinned partytime2.js itself.
