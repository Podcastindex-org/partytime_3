# The XML parser

`src/fxp/` reproduces what partytime2 got from fast-xml-parser 4.0.6 with its options, byte for byte:

- `validator.rs` — `XMLValidator.validate(xml)` (default options): `true`, the `{err: {code, msg, line, col}}`
  object (message text, line and column included), or the TypeError it throws for a closing tag with nothing open.
- `parser.rs` — `new XMLParser(options).parse(xml)`: OrderedObjParser builds the ordered node tree, node2json
  `prettify` flattens it. `ParseOptions::prod()` is partytime2's options (`stopNodes ['parse-me-as-string']`,
  `parseTagValue true`). Errors are the JS ones (`Error: CDATA is not closed.`, TypeErrors from an undefined
  current node, …).
- `doctype.rs` — DocTypeReader: `<!ENTITY name "value">` declarations are applied to later text and attributes
  (including String.replace `$&`/`$$` patterns in the value).
- `value.rs` — text and attribute value conversion: trim, DOCTYPE entities, the five XML entities, he.decode, then
  `true`/`false`/strnum for text (only when `parseTagValue`); CDATA values that are falsy become `""`.
- `ladder.rs` — partytime2's validate → fix-up (xmlns, line breaks, ampersands, angle brackets) → parse sequence.

Everything scans UTF-16 code units, like the JS: lookaheads, `substring` swaps, error columns and name checks
(astral characters are never name characters) behave identically. Feed bodies are well-formed (they come from
UTF-8 decoding) and most extracted strings start and end at ASCII delimiters, so they become Rust strings. The
exception is `<![…]]>` content, sliced at a fixed offset for any `<![` (not only `<![CDATA[`): a malformed section
can split a surrogate pair, so that slice stays a `JsString` and keeps the unpaired halves, as in JS.

The validator's seen-attribute map is a plain JS object, and that is reproduced: an attribute named
`hasOwnProperty` shadows `attrNames.hasOwnProperty` (the next checked attribute throws a TypeError, so partytime2
rejects the feed), and `__proto__` is never recorded (never "repeated").

## Not supported (never seen in real feeds)

- Tag names that are Object.prototype properties (`constructor`, `toString`, `valueOf`, `hasOwnProperty`, …):
  fast-xml-parser's `compressedObj[name] !== undefined` sees the inherited function and builds `[function, value]`.
- The tag name `__proto__`: the assignment sets the object's prototype instead of a property; Rust drops it.
- DOCTYPE entity names containing `[`, `\`, `]` or `^`: fast-xml-parser builds an invalid or different RegExp.

## Nesting depth

`prettify` recurses once per nesting level, and Node 16 throws `RangeError: Maximum call stack size exceeded` when
the stack runs out. Where that happens depends on V8's JIT state and the document's shape: on the pinned Node,
5,000 nested elements always parsed and 6,500 always failed. Rust throws the same RangeError above `MAX_DEPTH`
(5,000); partytime2 then treats the feed as unparseable. Real feeds nest a few dozen levels. `compress` recurses,
so callers need a thread stack that holds 5,000 levels (an 8 MB main thread in a release build is plenty; a 2 MB
debug-build thread is not).

## Streaming

The tree driver held a whole feed as one `JsValue` (plus the parser's ordered node arena and several copies of
the body). The streaming driver keeps only what the JS semantics need at once.

### How a feed goes through

1. The body: the feed file is read, trimmed and prepared; each earlier copy is dropped as soon as the next one
   exists. The ladder (`fxp/ladder.rs`) validates the whole body (the fix-up passes rewrite the whole string, so
   validation cannot stream) and parses the UTF-16 units that validated, normalizing line ends in place.
2. The parse (`fxp::parser::parse_streaming`): the scanner is the tree parser's. When an `<item>` whose parent is
   the `channel` of the `rss` at the document root closes (or is self-closing), it is compressed exactly as
   `prettify` would (`node_value`, depth 3), handed to the `ItemSink`, and its nodes are freed; the channel keeps a
   placeholder (`item: null`) so it compresses as before (a channel of only items, or text and items, stays an
   object). Everything else stays in the arena and is compressed at the end.
3. The items (`feed.rs`, `ItemStream`): each item goes through the gate and the item families as it arrives (at
   most 1,000, as `item.slice(0, 1000)`); only its `ItemRecord` is kept.
4. After `</rss>`: the channel families run on the channel object, then the item results are applied.

### Why the JS order still holds

partytime2.js runs every channel family before any item. Streaming runs items first, which is safe because:

- Item families cannot read channel state: they get the item and an `ItemCtx` (capture flag, clock), never the
  `FeedState` (enforced by the types).
- The item-content string starts with what the channel families appended (live item urls). Item families record
  their appends (`ItemCtx::captured`); `feed.rs` applies them after the channel families, with JS `+`.
- An item family's throw is kept, not raised, and later items are skipped: it is raised after the channel
  families, and never when the parse fails later in the document (partytime2 takes the error path then).
- A too-deep item raises prettify's RangeError only after the scan, so a scan error later in the document still
  comes first, as in the JS.

### When the tree is used instead

If items were streamed but `theFeed.rss.channel` is not one object (two `rss` or two `channel` elements), or an
item was left open, was a stop node, or has an array value (it holds a tag named `#text`; prettify then pushes the
later items into that array — the validator rejects such names, so only the parser primitive meets it), the
placeholder cannot stand for the items: `feed.rs` parses the kept body again with the tree parser. Atom feeds are
always tree-parsed; their entries read the feed's image, which may come after them.

## Tests

- `tests/prims/`: the `fxp.validate`, `fxp.parse`, `fxp.value` and `fxp.attr` tables; every parse row also runs
  the streaming parser, reassembled (`tests/common/stream.rs`), which must give the same object or exception.
- `tests/parse_feeds.rs`: every feed file of the cases through the feed-file reader, body preparation, the ladder
  and the parser, compared with `tests/parse/expected.jsonl` (each validator result, the final body's sha256 and
  the parsed object's sha256, or the exception). On a mismatch, `PT3_PARSE_DUMP=<dir> cargo test --test
  parse_feeds` writes the typed JSON Rust produced to `<dir>/<id>.json`.
- `tests/cases/streaming/`: channel tags and a live item after the items, an item throw before a parse failure and
  before channel tags, channels of only items or text, two channels, self-closing items, rss not at the root.
