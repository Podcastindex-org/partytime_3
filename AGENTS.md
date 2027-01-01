# Working on partytime3

A guide for a coding agent, or a person, adapting this code. Read it with `README.md`.

## What this is

A reference parser for podcast RSS feeds with the `podcast:` namespace, written as a statement-for-statement port
of partytime2.js: given the same feed files and the same database replies it issues the same SQL in the same
order and touches the same files. Everything partytime2 did, it does, quirks included. It is not a library: the
expected use is to adapt it to your own storage, or to read it as the specification of how the Podcast Index
parses a feed.

## Data flow

1. `src/main.rs` parses the command line; `src/run.rs` runs partytime2's event loop: one SELECT for the feed list,
   then each feed, then the batched child-table INSERTs, then exit.
2. `src/feed.rs` handles one feed: the feed file (`src/ingest/`), the body preparation, the validate/fix-up/parse
   ladder, the tag families, the derived fields, and the statements for that feed.
3. `src/fxp/` is the XML parser (a port of fast-xml-parser): it streams each `<item>` to the feed as it closes.
4. `src/tags/channel/` and `src/tags/item/` are the tag families, one module each, run in partytime2's order;
   they write `FeedState` and `ItemRecord` and never see SQL.
5. `src/emit/statements.rs` renders the feed and item statements; `src/emit/batches.rs` accumulates the
   child-table rows into the `INSERT ... ON DUPLICATE KEY UPDATE` batches; `src/mysql.rs` sends them.
6. `src/emit/effects.rs` records every statement, unlink and write: that record is what the tests compare and
   what `replay` and `--effects-log` print.

## Where to change storage

- `src/emit/statements.rs`: the SELECTs and the per-feed UPDATE/INSERT text.
- `src/emit/batches.rs`: the child-table batches (one `Batch` per table; the row shape is the `pre`/`post` text).
- `schema.sql`: the tables as the code expects them; `global.conf.example`: the table names and the connection.
- `src/mysql.rs` speaks MySQL's wire protocol with `mysql_native_password` only. A different database means
  replacing the sink behind `src/emit/mysql_sink.rs`, not the parser.

## Adding or changing a tag family

A family is a module in `src/tags/channel/` or `src/tags/item/`, registered in that directory's `mod.rs` in
execution order. It reads its element from the parsed channel or item and writes `FeedState` or `ItemRecord`;
child-table rows go through `FeedState::channel_rows` or `ItemRecord::children`. Add a case in `tests/cases/`
(a directory with `case.json`, a `feeds/` file and a golden, see `docs/case-format.md`) and bless it as below.

## Quirks kept for partytime2 parity

- The `checkone` URL (a command-line argument) is put into the SQL unescaped (`src/emit/statements.rs`).
- A feed file is four header lines, then the body (`README.md`, "Feed files"); empty lines are dropped.
- The database client speaks `mysql_native_password` only; the port is 3306.
- At most 1,000 items of a feed are processed (`item.slice(0, 1000)` in the JS).
- A feed file over 70 MiB is skipped as too large (`src/feed.rs`, `MAX_CONTENT_LENGTH`).
- Messages on stderr are one line each; control characters in them become spaces.
- Retries after a lock error, splitting a rejected batch into single rows, and percent-encoding person URLs that
  latin1 cannot hold are deliberate improvements over partytime2, described where they happen (`src/run.rs`,
  `src/tags/util.rs`).

## Running

`partytime3 --root <dir>` resolves the fixed `/opt/...` and `/tmp/...` paths under `<dir>` (`PT3_ROOT` does the
same from the environment; the flag wins). `README.md` lists the paths. `partytime3 replay <case>` runs a case
against its scripted database and prints the effects.

## Testing and re-blessing

`cargo test --locked` needs no database, network or Node. The whole-run tests replay every case under
`tests/cases/` and compare the effects with `expected.effects.jsonl` byte for byte; `tests/prims/` and
`tests/parse/` pin the parser and the primitives to what partytime2 and its libraries computed.

After an intended change of behaviour, regenerate a case's golden and read the diff before committing it:

```
cargo run --release -- replay tests/cases/<group>/<case> --out tests/cases/<group>/<case>/expected.effects.jsonl
git diff tests/cases/<group>/<case>/expected.effects.jsonl
```

The primitive and parse tables cannot be regenerated here (they came from the pinned JavaScript). A parser
change that fails rows of `tests/prims/` or `tests/parse/` is a departure from partytime2: keep it only knowing
that, and remove the rows it contradicts deliberately.
