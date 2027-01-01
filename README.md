# partytime3

A podcast feed parser and aggregator, in Rust. It reads a batch of downloaded feed files (RSS/XML) from a
directory, parses them (including the `podcast:` namespace tags), and writes the result as SQL to a MySQL database
that has the Podcast Index schema.

partytime3 is a port of partytime2.js, the Node parser of the same job. The port is statement for statement: given
the same files and the same database replies, it issues the same SQL, in the same order, and deletes and writes the
same files.

This repository is published from a private one at each release. It is not database- or schema-agnostic: the
expected use is to point a coding agent (or yourself) at the code and adapt it to your own storage. The SQL is all in
`src/emit/statements.rs` and `src/emit/batches.rs`; the parsing is in `src/fxp/` (the XML parser) and `src/tags/`
(one module per tag family); `src/run.rs` and `src/feed.rs` drive a run.

## Requirements

- Linux or macOS.
- Rust 1.97.1 (pinned by `rust-toolchain.toml`; rustup installs it on first use).
- For a real run: MySQL 8 on port 3306 (the port is fixed), with a user created `WITH mysql_native_password`. The
  built-in client speaks only that auth method (`src/mysql.rs`); `caching_sha2_password`, MySQL 8's default, is
  refused.

## Build and test

```
cargo build --release
cargo test --locked
```

The tests need no database, no network and no Node: they replay about 550 synthetic cases (`tests/cases/`)
against scripted database replies and compare every effect with a committed golden, and check the primitives and
parser against committed goldens (`tests/prims/`, `tests/parse/`). The case format is in `docs/case-format.md`;
`docs/parser.md` describes the XML parser; `AGENTS.md` is the guide for adapting the code.

To see what a run does without a database, replay one case:

```
target/release/partytime3 replay tests/cases/ingest/basic
```

It prints the run's effects, one JSON line each (every SQL statement as sent, every file unlinked or written, the
exit code). `--out <file>` writes them to a file instead.

## Run

```
partytime3 --root /srv/pt
```

`--root <dir>` is the directory under which partytime3's fixed paths (`/opt/...` and `/tmp/...`) resolve. Without
it they are absolute. With `--root /srv/pt`:

| Path | What |
| --- | --- |
| `/srv/pt/opt/api.podcastindex.org/conf/global.conf` | the config (see `global.conf.example`) |
| `/srv/pt/opt/aggrivator/feeds/` | the feed files, one per feed, named `{id}_{status}.txt` |
| `/srv/pt/opt/aggrivator/saved/` | a feed that fails to parse is saved here as `{id}_error.txt` |
| `/srv/pt/opt/api.podcastindex.org/<cg_log>/` | the log files named in `[logging]` (a log that cannot be opened is skipped) |
| `/srv/pt/opt/aggrivator/drinks.txt` | removed at the end of a successful run, if present |

Create the directories first:

```
mkdir -p /srv/pt/opt/aggrivator/feeds /srv/pt/opt/aggrivator/saved \
         /srv/pt/opt/api.podcastindex.org/conf /srv/pt/opt/api.podcastindex.org/logs
cp global.conf.example /srv/pt/opt/api.podcastindex.org/conf/global.conf   # then fill it in
```

### Feed files

`{id}` is the feed's `id` in the feeds table; `{status}` is the HTTP status of the download.

- `200`: parsed. The file is four header lines, then the feed body:

  ```
  <Last-Modified, as a unix time, or 0>
  <ETag, or [[NO_ETAG]]>
  <the feed URL>
  <the check time, as a unix time>
  <?xml version="1.0" ...?>
  <rss ...> ... </rss>
  ```

- `201`, `304`, `429`: unchanged; the feed's `lastcheck` is updated and the file deleted.
- `301`, `308`, `408`: left alone.
- Any other status: an error; the feed's `lasthttpstatus` is set and the file deleted.

Empty lines are dropped everywhere in a feed file. A `200` file is deleted once it has been read.

### Arguments

`partytime3 [--root <dir>] [--effects-log <file>] [checkall | checkdead | <url>]`, as partytime2.js:

- no argument: one SELECT for the feeds whose `_200` files are present (feeds with no row are skipped), then
  each feed is parsed and written;
- an argument containing `http` (and no `checkall` or `checkdead` before it): the SELECT looks the feed up by that
  URL instead (`checkone`). The URL is put into the SQL unescaped, as partytime2 did; it is your own argument,
  never feed content;
- the other arguments partytime2 accepted are accepted and have no further effect here.

`--effects-log <file>` also writes the run's effects (every statement, unlink and write) in the form `replay`
prints, so two runs can be compared line by line. The exit code is partytime2's: 0 after a complete run.

## Config

`global.conf` is an ini file; `global.conf.example` lists every section and key partytime3 reads. `[database]` is
the connection (the port is always 3306); `[tables]` names the feeds and items tables; `[folders]` `cg_log` and
`[logging]` name the log files; `[partytime]` `cg_partytime_hostid` is the value written to `nfitems.purge` when a
feed's `parsenow` is 2.

## Database

`schema.sql` creates the tables partytime3 reads or writes, taken from the Podcast Index schema with the columns
the parser never touches removed:

- read: `newsfeeds` (the feed list), `directory_apple` (Apple ids by feed URL), `nfitems` (item counts) and
  `nfguids` (podcast GUIDs);
- written: `newsfeeds` and `nfitems`, and the per-feed and per-item tag tables: `nfcategories`, `nffunding`,
  `nfguids`, `nfliveitems`, `nflocations`, `nfmediums`, `nfpersons`, `nfpodrolls`, `nfvalue`, `pubsub`,
  `nfitem_chapters`, `nfitem_persons`, `nfitem_socialinteract`, `nfitem_soundbites`, `nfitem_transcripts`,
  `nfitem_value` and `nfitem_valuetimesplits`.

```
mysql -uroot -p < schema.sql      # creates the database pcapi
```

partytime3 only updates feeds that already have a row in `newsfeeds`: adding feeds and downloading their files is
another program's job.

## Acknowledgements

partytime3 follows partytime2.js, the Podcast Index's Node feed parser, which it replaces; its behaviour, quirks
included, is partytime2's.

## Third-party notices

partytime3 ports code from fast-xml-parser, strnum, he, ini, mysqljs and V8, and carries Unicode case-mapping
data; their notices are in `THIRD_PARTY_NOTICES.md`.

## Licence

MIT. See `LICENSE`.
