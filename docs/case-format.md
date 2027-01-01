# Case format and effects contract

A case is a directory `tests/cases/<group>/<name>/`. Contents:

- `case.json` — inputs (below).
- `feeds/` — raw files copied byte-for-byte into `/opt/aggrivator/feeds/`. May be absent (no files).
- `expected.effects.jsonl` — the expected effects (the golden). Never hand-edited: regenerate it with `replay`
  ("Re-blessing a case" below).

## case.json

| key | type | default | meaning |
|---|---|---|---|
| `description` | string | required | why the case exists |
| `nowMs` | integer | required | frozen `Date.now()` / zero-arg `new Date()` |
| `argv` | string[] | `[]` | arguments after `partytime2.js` |
| `drinks` | bool | `true` | create `/opt/aggrivator/drinks.txt` before the run |
| `conf` | object | `{}` | overrides merged onto `tests/fixtures/global.conf`: `{section: {key: value}}`; `{section: null}` deletes a section |
| `rows` | object[] | `[]` | rows returned by any `SELECT` that no reply rule matched |
| `firstInsertId` | integer | `1000` | first `insertId` handed to default item INSERT replies |
| `replies` | rule[] | `[]` | reply script, see below |
| `generated` | spec[] | `[]` | large files created at sandbox-build time, see below |
| `checks` | object | `{}` | intent assertions checked when the case was made, not read by the Rust tests: `contains: string[]`, `notContains: string[]` (substrings of the effects rendered one per line as raw SQL text for `sql` effects and as the JSON line otherwise), `exit: integer` |
| `slow` | bool | `false` | informational: case takes > 10 s |

Keys not listed here are ignored by `replay`.

## Sandbox layout

`<sb>/opt/aggrivator/{feeds,saved}`, `<sb>/opt/api.podcastindex.org/{conf/global.conf,logs,partytime}`, `<sb>/tmp`.
Every absolute path the program uses that starts with `/opt/` or `/tmp/` is resolved under `<sb>`.

## DB replies

Queries are answered strictly in issue order. For the formatted SQL text `T` of each query:

1. Walk `replies` in order. Every rule whose `match` is a substring of `T` increments that rule's own counter
   (even if an earlier rule already won). The **first** rule that matches and has no `nth`, or whose counter now
   equals `nth`, supplies the reply.
2. Otherwise, if `T` matches `/^\s*SELECT/i`: reply `rows`.
3. Otherwise, if `T` starts with `INSERT INTO <cg_table_newsfeed_items> ` (`nfitems` in the fixture config):
   reply `{affectedRows: 1, insertId: next}` and increment `next` (starts at `firstInsertId`). Only this default
   consumes an insert id.
4. Otherwise: `{affectedRows: 1, insertId: 0}`.

Rule `reply` shapes: `{"rows": [...]}`, `{"affectedRows": n, "insertId": n}` (each defaults to 1 / 0),
`{"err": "ER_DUP_ENTRY"}` (callback gets only an Error with that `code`; `errno` 1062 for ER_DUP_ENTRY,
1213 ER_LOCK_DEADLOCK, 1205 ER_LOCK_WAIT_TIMEOUT, 1406 ER_DATA_TOO_LONG, 1064 ER_PARSE_ERROR, otherwise 1105: a code
the sinks do not know, such as ER_1452 or ER_1366, is still handed to the callback by name. A rule whose substring
occurs in one row's values matches the flush batch and that row's single-row statement and nothing else, which is
how one bad row of a batch is scripted),
`{"hang": true}` (the callback is never called).

## Generated files

`{"path": "feeds/77_200.txt", "mode": "sparse"|"fill", "sizeBytes": N, "fillChar": "a", "header": {"lastMod", "etag", "url", "checkDate"}}`

Both modes first write the 4-line header (`lastMod` 0, `etag` `[[NO_ETAG]]`, `url` `https://example.com/feed.xml`,
`checkDate` 1758801540 by default), then bring the file to exactly `sizeBytes`: `sparse` by truncation (NUL bytes),
`fill` by repeating the single ASCII `fillChar`.

## Effects (`*.effects.jsonl`)

One JSON object per line, in the order they happened:

- `{"k":"sql","q":"<SQL exactly as mysql 2.18.1 formats it>"}`
- `{"k":"unlink","path":"/opt/...","ok":true|false}`
- `{"k":"write","path":"/opt/...","ok":true,"sha256":"<hex>","bytes":N}` or `{"k":"write","path":"/opt/...","ok":false}`
- `{"k":"end"}` (connection.end)
- last line: `{"k":"exit","code":N}`, `{"k":"exit","signal":"SIGABRT"}` or `{"k":"timeout"}`

Strings are JSON-encoded by Node 16 `JSON.stringify` (lone surrogates appear as `\udXXX` escapes).

## Re-blessing a case

After an intended change of behaviour, regenerate the golden and read the diff before committing it:

```
cargo run --release -- replay tests/cases/<group>/<name> --out tests/cases/<group>/<name>/expected.effects.jsonl
git diff tests/cases/<group>/<name>/expected.effects.jsonl
```
