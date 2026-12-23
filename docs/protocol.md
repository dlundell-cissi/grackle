# kestrel-indexd client protocol

This document describes everything a client needs to talk to `kestrel-indexd`, the Kestrel search daemon. It was written from the source of version 0.9.43, which is in `kestrel/`. Where the text and the code disagree, the code wins; [Source map](#source-map) lists where each part lives.

Contents: [Overview](#overview) · [Connecting](#connecting) · [Framing](#framing) · [Request](#request) · [Response](#response) · [Paging](#paging) · [Search as you type](#search-as-you-type) · [Query language](#query-language) · [Network shares](#network-shares) · [Fault handling](#fault-handling) · [Example client](#example-client) · [Running a test daemon](#running-a-test-daemon) · [HTTP interface](#http-interface) · [Checklist](#checklist) · [Source map](#source-map)

## Overview

`kestrel-indexd` runs as root, keeps an in-memory index of every local disk, and answers searches on a Unix stream socket. A client sends one JSON object on one line and gets one JSON object on one line back.

```console
$ python3 - <<'PY'
import socket
s = socket.socket(socket.AF_UNIX)
s.connect("/run/kestrel/sock")
s.sendall(b'{"q":"report ext:pdf","limit":2}\n')
print(s.makefile().readline())
PY
{"total":14,"bytes":5310022,"hits":[{"path":"/home/me/report.pdf","size":48211,"mtime":1797957698,"dir":false}, …]}
```

Some properties shape the whole client:

- **There is no handshake and no version field.** The first line you send is already a request.
- **There are no request ids.** Replies on a connection come back in the order the requests were sent.
- **There are no push messages.** The index follows the disk live, but a client only sees changes by asking again.
- **Results are filtered per user.** The daemon returns only what the connecting user could have found themselves with `ls`.
- **The protocol is read-only.** No request changes a file or the index.

## Connecting

| | |
|---|---|
| Socket type | Unix domain, `SOCK_STREAM` |
| Default path | `/run/kestrel/sock` |
| Override | the `KESTREL_SOCK` environment variable; clients should honour it too |
| Permissions | `0666`: any local user may connect |

### Identity

There is no login. The daemon reads the uid, gid and supplementary groups from the kernel (`SO_PEERCRED` and `SO_PEERGROUPS`). They are fixed when the connection is made, so a process whose groups change must reconnect.

An entry is visible if the user has read and execute permission on its folder, and execute permission on every folder above that. Mode bits and POSIX ACLs on folders both count. Uid 0 sees everything. `total` and `bytes` are computed after filtering, so they never reveal hidden files.

### Connection limits

| Limit | Value |
|---|---|
| Open connections per uid | 32 |
| Open connections in total | 256 |
| Request line, including its newline | 65,536 bytes |
| Idle timeout | none |

At a connection limit, `connect()` still succeeds and the daemon closes the socket straight away without sending anything. You see end of file, `ECONNRESET` or `EPIPE`. All of one user's programs share the 32, so close connections you no longer need.

## Framing

- Each message is one JSON object in UTF-8, followed by `\n`.
- Never put a raw newline inside a request. A JSON serializer in its compact mode does the right thing; pretty-printing does not.
- A reply is also one line, but it can be **very** long: without a `limit` it holds every hit. The 64 KiB cap applies to requests only.
- A reply that doesn't end in `\n` was cut off. Discard it.
- You may send several requests without waiting. They are handled one at a time, in order, so a slow one holds up those behind it.

> **Don't half-close the socket after sending.** The daemon treats `shutdown(SHUT_WR)` as "the client hung up" and abandons the search. You then get a normal-looking reply with `total: 0` and no `error`. Tools that close their sending side at the end of input, such as `echo … | nc -N -U`, run into this. Keep both directions open until you have read the reply.

## Request

```json
{"q":"invoice ext:pdf","sort":"mtime","desc":true,"offset":0,"limit":500,"more":false}
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `q` | string | **required** | The query, see [Query language](#query-language). An empty string matches everything. |
| `sort` | string | `"name"` | `name`, `path`, `size`, `mtime`, `ext` or `relevance`. Lowercase only. |
| `desc` | bool | `false` | Reverse the order. Ignored for `relevance`. |
| `offset` | integer ≥ 0 | `0` | Hits to skip. |
| `limit` | integer ≥ 0 or `null` | `null` | Most hits to return. `null` returns all of them; `0` returns only the totals. |
| `more` | bool | `false` | Reuse this connection's previous result, see [Paging](#paging). |
| `shares` | bool | `false` | Return [network share](#network-shares) status instead of searching. `q` must still be present; its value is ignored. |
| `prefer` | array of `[path, bonus]` | `[]` | Paths to rank higher, see below. |

Unknown fields are ignored. Only `limit` accepts `null`. A wrong type, a negative number or an unknown `sort` value fails the whole request.

**Always set a `limit` in a GUI.** An empty or one-letter query can match millions of entries.

### Sort order

- `name`, `path` and `ext` compare lowercased text by its bytes. This is not locale collation: `item10` sorts before `item2`, and `ä` sorts after `z`.
- `relevance` is Best Match. It scores how well the name fits the typed words, then adjusts for location (your own folders up; caches, `node_modules` and system folders down) and recent changes.
- If the query contains a typed file type such as `.deb` or `excel`, files of that type come first in every sort order, also with `desc`.
- A `dupe:` query is ordered by duplicate group. `sort` then only decides the order inside a group.

### Preferred paths

`prefer` lets a client bring back what the user opened before. It only affects `relevance`.

```json
{"q":"report","sort":"relevance","limit":20,"prefer":[["/home/me/report.pdf",510]]}
```

- The daemon stores nothing. The client keeps the history and sends the relevant part each time.
- Only the first 50 pairs are used, so send the largest bonuses first.
- Bonuses are clamped to 0–1000. A whole-name match is worth 120 per word, so a few hundred is usually enough to reach the top.
- Paths must be absolute and match exactly, including case. Unknown paths are ignored.
- A preferred path must still match the query. `prefer` never adds a hit.

The existing GUI computes `weight × (15 + 6 × min(opens, 8) + freshness)`. The weight is 10 for the same query and 6 when one query is a prefix of the other; freshness falls from 30 to 0 over 30 days. See `kestrel/crates/kestrel/src/picks.rs`.

## Response

```json
{"total":3,"bytes":11,"hits":[{"path":"/home/me/a.txt","size":3,"mtime":1797957698,"dir":false}]}
```

| Field | Type | Sent | Meaning |
|---|---|---|---|
| `total` | integer | always | Number of matches, regardless of `limit`. |
| `bytes` | integer | always | Sum of the sizes of all matching regular files, not just this page. Always `0` when the request had `more: true`. |
| `hits` | array | always | The requested page. |
| `error` | string | on failure | Human-readable reason, see [Fault handling](#fault-handling). |
| `indexing` | bool | only when `true` | The first scan hasn't finished. `error` is set as well. |
| `shares` | array | when not empty | Answer to a `shares` request. |

Treat a missing field as its empty value, and ignore fields you don't know.

### Hit

| Field | Type | Meaning |
|---|---|---|
| `path` | string | Absolute path. |
| `size` | integer | Apparent size in bytes. For a folder this is the folder's own inode size (often 4096), not its contents. For a symlink it is the length of the link. |
| `mtime` | integer | Modification time, Unix seconds. Show `0` as unknown. |
| `dir` | bool | `true` for a folder. |

What to watch for:

- **`dir: false` doesn't mean regular file.** It also covers symlinks, sockets, pipes and devices. Use `lstat` if it matters.
- **Names that aren't valid UTF-8 are damaged in transit.** Bad bytes become U+FFFD (`�`), and the resulting path can't be opened. Show such a hit, but expect opening it to fail.
- **A hit is a snapshot.** The file may be gone, or unreadable, by the time the user clicks it.
- **Names are untrusted text.** They can contain newlines and control characters. Escape them for display, and pass paths as arguments, never through a shell.

### Useful request patterns

| Goal | Request |
|---|---|
| Count matches | `{"q":"…","limit":0}`, read `total` |
| Folder size and item count | `{"q":"\"under:/some/dir\"","limit":0}`, read `bytes` and `total` |
| List one folder | `{"q":"\"parent:/some/dir\""}` |

A folder count of 0 can also mean the folder isn't indexed (tmpfs, an excluded path, a share that didn't opt in). Check the disk before you show it as empty.

## Paging

The daemon remembers the last search result **on each connection**. To fetch the next page, send the same request on the same connection with a new `offset` and `more: true`:

```json
{"q":"invoice","sort":"name","limit":500}
{"q":"invoice","sort":"name","limit":500,"offset":500,"more":true}
{"q":"invoice","sort":"name","limit":500,"offset":1000,"more":true}
```

The stored result is reused only if `q`, `sort` and `desc` are identical and the index hasn't been replaced since. `limit` may change. Otherwise the daemon silently runs the search again and answers from the new result. That makes `more: true` safe to send, but it has consequences:

- **Keep the first reply's `bytes`.** Every `more` reply says `0`, even when the search was run again.
- **A different `total` means the search was run again.** Drop your cached pages and restart from offset 0. The index is replaced after a full rescan, for example the one that follows every daemon start. A rerun with an unchanged `total` can't be detected.
- **Pages can come back short.** Deleted entries are left out, while `total` stays as it was. Compute the next offset from what you asked for, not from how many hits arrived.
- **A short page before the end means the result is stale.** Run the query again without `more`. After a network share is re-listed, for instance, all its old hits disappear from a stored result.
- **New files never show up** in a stored result. Search again to see them.
- An `offset` past the end returns an empty `hits`, not an error.

Send `prefer` with every page as well, in case the daemon has to run the search again.

## Search as you type

The existing GUI works like this, and the daemon is built for it:

1. Open a **new connection for each query**, so it doesn't queue behind a slow one.
2. When the user types again, **shut down the old connection in both directions**. The daemon checks about every 5 ms while searching and abandons the work. There is no cancel message.
3. Number your queries, and drop any reply that isn't for the newest one.
4. Keep the winning connection open for paging.
5. On a query error, keep the last good results on screen and show the error text. Half-typed queries are normal.

New connections don't lose speed: the daemon remembers each user's last plain-word search across connections, so going from `repo` to `repor` filters the previous hits when it can.

Do socket I/O off the UI thread. In a GPUI client that means the background executor. Dropping an async task does not interrupt a blocking read that has already started, so cancel by shutting down the socket.

## Query language

The daemon parses `q`. A client normally passes the user's text through unchanged.

### Terms

| Syntax | Matches |
|---|---|
| `a b` | both, in any order |
| `a\|b` | either; binds tighter than AND, so `a\|b c` is `(a or b) and c` |
| `!a` | not `a` |
| `<a b>\|c` | `<` and `>` group terms |
| `"a b"` | a literal space |
| `*.rs`, `img?.png` | wildcards, against the **whole** name |
| `src/main` | the full path, because the term contains `/` |

Plain terms match anywhere in the name and ignore case, including outside ASCII (`É` matches `é`).

Bare `pdf`, `word`, `excel`, `spreadsheet`, `powerpoint` and `presentation` also match files of that type, and `spreadsheets` and `presentations` work too.

### Modifiers

| Modifier | Meaning |
|---|---|
| `case:X`, `nocase:X` | turn case sensitivity on or off for this term |
| `regex:X` | regular expression (Rust `regex` syntax) |
| `path:X` | match the full path |
| `file:`, `folder:` | everything but folders, or folders only |
| `ext:pdf;docx` | extension |
| `size:` | `>1gb`, `1mb..10mb`, or `empty`, `tiny`, `small`, `medium`, `large`, `huge`, `gigantic`; units are powers of 1024 |
| `dm:`, `dc:`, `da:` | date modified, created, accessed |
| `parent:/dir` | directly inside this folder |
| `under:/dir` | anywhere below this folder, not the folder itself; ignores case |
| `depth:2`, `len:<9` | folder depth; name length in characters |
| `empty:` | empty folders |
| `tag:red;blue` | any of these color tags: red, orange, yellow, green, blue, purple, gray |
| `content:text` | file contents; **slow**, skips files over 64 MiB and files the user can't read |
| `dupe:`, `sizedupe:`, `namesizedupe:` | same name, same size, or both |
| `audio:` `video:` `pic:` `doc:` `zip:` `exe:` `lib:` `code:` `font:` `diagram:` `cad:` `gis:` `data:` `cert:` | files of that kind; the extensions are in `macro_exts` in `query.rs` |

Dates are `today`, `yesterday`, `thisweek`, `thismonth`, `thisyear`, `last7days` (also weeks, months, years), `2026`, `2026-10` or `2026-10-25`, in the daemon's time zone.

`size`, the dates, `depth` and `len` accept `>`, `>=`, `<`, `<=`, `=` and `a..b`. A range includes both ends.

Details that surprise people:

- Units in `size:` are binary, but a plain number is bytes. Grackle shows decimal sizes, so it sends `size:>1mb` as `size:>1000000` (`src/units.rs`).
- A modifier with no value yet (`ext:`, `size:`) is ignored, so results don't vanish while typing. An unknown one (`foo:bar`) is literal text.
- Quotes only protect spaces and `|<>`. `"!a"` still negates, and `"ext:pdf"` is still a modifier.
- Quote a regex that contains `|`, spaces, or `<` or `>`: `"regex:^(a|b)"`.
- `case:` must come before `content:`, as in `case:content:Hello`.
- A literal `"` can't be written in a query. In a regex, use `\x22`. A folder with `"` in its path can't be used with `under:` or `parent:`.

### Limiting a query to a folder

Put the scope first and wrap the user's text in a group:

```text
"under:/home/me/My Docs" <USER TEXT >
```

The quotes are needed for paths with spaces. Keep the space before `>`, or a query ending in `size:` would swallow it.

`ks --scope` and the existing GUI append the scope instead (`USER TEXT "under:/dir"`). That works for complete queries, but a trailing `|`, as in `report|`, turns the scope into an alternative and matches outside the folder.

## Network shares

Send `{"q":"","shares":true}` for the status of the network shares in `/etc/fstab` that opted in with `x-kestrel`. The reply lists only shares the user may open. This works during the first scan too.

```json
{"total":0,"bytes":0,"hits":[],"shares":[{"path":"/mnt/nas","state":"listed","entries":169000,"at":1797957698,"errors":2}]}
```

With no shares to report, the `shares` field is left out.

| Field | Meaning |
|---|---|
| `path` | Mount point. |
| `state` | See below. |
| `entries` | Entries in the current listing, or counted so far while `listing`. |
| `at` | When the current listing was made, Unix seconds; `0` if not since the daemon started. |
| `errors` | Folders that couldn't be read in the last attempt that recorded a count. |

| `state` | Meaning |
|---|---|
| `waiting` | Not looked at since the daemon started. |
| `listing` | Being read now. The old listing, if any, is still searched. |
| `listed` | Up to date as of `at`. |
| `offline` | Not reachable; its last listing is still searched. |
| `failed` | Reached, but more than 10 folders were unreadable; its last listing is still searched. |

Shares send no change events. They are re-listed every 3 hours, or at once on `systemctl reload kestrel-indexd`. Hits on an `offline` share are returned like any others, so opening one can fail or hang for a while.

### Adding and removing shares

This is not part of the socket protocol. The existing GUI runs the daemon binary as a helper:

- `pkexec /usr/bin/kestrel-indexd --add-share`, with four lines on standard input: server, share, user, password. It prints the new mount point.
- `pkexec /usr/bin/kestrel-indexd --remove-share MOUNTPOINT`. It only removes shares added this way.

Exit code 0 is success, and 1 is failure with the reason on standard error. 126 or 127 comes from `pkexec` itself, usually because the user cancelled the password prompt. Only SMB is supported, and it needs `cifs-utils`. Never put the password on the command line.

## Fault handling

Faults come in two kinds: the connection fails, or the reply has an `error`.

### Connection faults

| What you see | Cause | What to do |
|---|---|---|
| `connect`: `ENOENT` | not installed, not started, or stopped | Say that the search service isn't running. |
| `connect`: `ECONNREFUSED` | the socket is left over from a daemon that died | Same. systemd restarts it after a crash, so retry with a delay. |
| Closed before any reply, on a **new** connection | connection limit reached, or the request was over 64 KiB | Close idle connections and retry with a delay. Don't retry an oversized request. |
| Closed before any reply, on a **reused** connection | the daemon restarted | Reconnect and resend once. |
| Reply without a final `\n` | the daemon stopped while sending | Discard it, reconnect and resend once. |
| No reply for a long time | a slow search, or an index update in progress | Offer cancel, or time out and **close the connection**. |

Resending is always safe, because requests change nothing. Limit it to one immediate retry, then back off, for example 1, 2, 5 and then 10 seconds.

After a timeout, never reuse the connection. The late reply would be taken as the answer to your next request.

Choose timeouts by purpose. The existing GUI uses 2 seconds for share status, 5 for its quick-search window, and none for the main search, where `content:` can legitimately take minutes.

### Errors in a reply

After any of these, the connection stays open and usable. `total` and `bytes` are 0 and `hits` is empty.

| Reply | Meaning | What to do |
|---|---|---|
| `indexing: true` | first scan still running, and no saved index from last time | Show "Indexing…" and retry every 1–2 seconds. |
| `error` starts with `bad request:` | malformed JSON, or a missing or wrong field | A client bug or a version mismatch. Log it; don't retry. |
| any other `error` | the query didn't parse | Show the text by the search box and keep the old results. |

**Check `indexing` before `error`**, because both are set. There are no error codes, and the texts can change, so don't match on them beyond the `bad request:` prefix. These are the current query errors:

```text
bad size: >lots
bad date: soon
bad depth: x
bad length: x
unknown tag: pink (tags: red, orange, yellow, green, blue, purple, gray)
regex parse error: …            (several lines)
```

A query with a syntax error reports that error even during the first scan.

### Wrong answers without an error

The daemon can't flag these, so the client has to know about them:

- **After a restart, results may be out of date.** The daemon answers from its saved index at once and rescans in the background. Nothing in the reply says so.
- **Zero hits can be your own hang-up.** See the half-close warning under [Framing](#framing).
- **Some files are never indexed:** paths in `/etc/kestrel/excludes`, network shares without `x-kestrel`, and file systems such as tmpfs.
- **Some disks lag.** Drives that can't be watched, such as NTFS through FUSE, are re-listed every 10 minutes.

## Example client

A complete blocking client in Rust. It needs only `serde` (with `derive`) and `serde_json`.

```rust
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;

#[derive(Serialize, Clone, Copy, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sort { #[default] Name, Path, Size, Mtime, Ext, Relevance }

#[derive(Serialize, Clone, Default)]
pub struct Request {
    pub q: String, // always required, even with `shares`
    pub sort: Sort,
    pub desc: bool,
    pub offset: usize,
    pub limit: Option<usize>, // None = every hit
    pub more: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub shares: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub prefer: Vec<(String, i32)>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Response {
    pub total: usize,
    pub bytes: u64,
    pub hits: Vec<Hit>,
    pub error: Option<String>,
    pub indexing: bool,
    pub shares: Vec<ShareStatus>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Hit { pub path: String, pub size: u64, pub mtime: i64, pub dir: bool }

#[derive(Deserialize, Debug, Clone)]
pub struct ShareStatus { pub path: String, pub state: String, pub entries: usize, pub at: i64, pub errors: usize }

#[derive(Debug)]
pub enum Error {
    /// Can't connect, or the connection died: daemon down, restarting, or over the connection cap.
    Unavailable(io::Error),
    /// First scan still running: retry in a second or two.
    Indexing,
    /// The daemon refused the request, nearly always a query typo. Show the text; don't retry.
    Rejected(String),
    /// The reply wasn't valid JSON of the expected shape: probably mismatched versions.
    Protocol(serde_json::Error),
}

pub struct Client { r: BufReader<UnixStream> }

impl Client {
    pub fn connect() -> Result<Client, Error> {
        let path = std::env::var("KESTREL_SOCK").unwrap_or_else(|_| "/run/kestrel/sock".into());
        let s = UnixStream::connect(path).map_err(Error::Unavailable)?;
        Ok(Client { r: BufReader::new(s) })
    }

    /// Keep this to cancel a running `ask` from another thread.
    pub fn canceller(&self) -> io::Result<Canceller> {
        Ok(Canceller(self.r.get_ref().try_clone()?))
    }

    /// Blocking: call it off the UI thread. After Unavailable or Protocol, drop the Client.
    pub fn ask(&mut self, req: &Request) -> Result<Response, Error> {
        let mut line = serde_json::to_vec(req).expect("a Request always serializes");
        line.push(b'\n');
        self.r.get_mut().write_all(&line).map_err(Error::Unavailable)?;

        let mut reply = Vec::new();
        self.r.read_until(b'\n', &mut reply).map_err(Error::Unavailable)?;
        if reply.last() != Some(&b'\n') {
            // closed before, or partway through, the reply
            return Err(Error::Unavailable(io::ErrorKind::UnexpectedEof.into()));
        }
        let resp: Response = serde_json::from_slice(&reply).map_err(Error::Protocol)?;
        if resp.indexing {
            return Err(Error::Indexing); // check first: `error` is set as well
        }
        match resp.error {
            Some(e) => Err(Error::Rejected(e)),
            None => Ok(resp),
        }
    }
}

pub struct Canceller(UnixStream);

impl Canceller {
    pub fn cancel(&self) {
        let _ = self.0.shutdown(Shutdown::Both);
    }
}

/// `user_query`, limited to everything below `dir`.
pub fn scoped(user_query: &str, dir: &str) -> String {
    format!("\"under:{dir}\" <{user_query} >")
}
```

Using it, with a second page on the same connection:

```rust
let mut c = Client::connect()?;
let first = Request { q: "invoice".into(), limit: Some(500), ..Default::default() };
let page1 = c.ask(&first)?;
let page2 = c.ask(&Request { offset: 500, more: true, ..first.clone() })?;
```

Inside this repository you don't need to define the message types. Depend on `kestrel-index` and use `kestrel_index::proto::{Request, Response, Hit, ShareStatus, ShareState, socket_path}` and `kestrel_index::Sort`. Then the compiler catches protocol changes for you. The cost is that the crate also brings in the index itself and its dependencies (`rayon`, `regex`, `chrono`).

The smallest existing client to read is `kestrel/crates/ks/src/main.rs`. `ks --json QUERY` prints the daemon's raw reply, which is handy for debugging. `ks` exits with 0 for matches, 1 for none and 2 for errors, except with `--json`, where it exits 0 whenever it got a reply.

## Running a test daemon

You can develop without root and without touching the installed service. This indexes one folder and serves it on a private socket:

```sh
export KESTREL_SOCK=/tmp/kestrel-dev/sock
KESTREL_ROOT="$HOME/some-folder" KESTREL_STATE=/tmp/kestrel-dev/index.bin \
  cargo run --manifest-path kestrel/Cargo.toml -p kestrel-indexd -- --no-watch &
cargo run --manifest-path kestrel/Cargo.toml -p ks -- --json -n 5 report
```

`--no-watch` is required without root. The index is then static, so restart the daemon to pick up changes.

| Variable | Effect on the daemon |
|---|---|
| `KESTREL_SOCK` | socket path (clients read it too) |
| `KESTREL_ROOT` | index only this folder instead of all local disks |
| `KESTREL_STATE` | saved index file, instead of `/var/lib/kestrel/index.bin` |
| `KESTREL_FSTAB` | read network shares from this file |
| `KESTREL_SHARE_SECS` | seconds between share listings |

Cases worth testing: no daemon; daemon killed between two pages; no saved index and a large `KESTREL_ROOT` (gives `indexing`); 33 open connections; `size:>lots`; and a file name with invalid UTF-8.

## HTTP interface

The daemon can also serve searches over HTTP with `--http ADDR:PORT --http-user NAME`. It is off by default and is not recommended for a desktop client: there is no encryption or login, every request searches as the one named user, and there is no paging.

- `GET /api?q=…&sort=…&desc=1&limit=…` returns the same JSON response object.
- `limit` defaults to 200 and is capped at 100,000.
- `sort` accepts `name`, `path`, `size`, `mtime` and `ext`. Anything else, including `relevance`, means `name`.
- Query errors still have HTTP status 200, so check `error`.

The packaged systemd unit allows only Unix sockets (`RestrictAddressFamilies=AF_UNIX`, `PrivateNetwork=yes`), so using HTTP with the installed service requires changing the unit.

## Checklist

- [ ] Honour `KESTREL_SOCK`, with `/run/kestrel/sock` as the default.
- [ ] Always send `q`, and always a `limit`.
- [ ] Read a whole line, with no size cap, and reject one without a final newline.
- [ ] Never half-close; shut down both directions to cancel.
- [ ] Keep all socket I/O off the UI thread.
- [ ] Check `indexing`, then `error`, then use the hits.
- [ ] Page on the same connection with `more: true`, and handle a changed `total` and short pages.
- [ ] Ignore replies to superseded queries.
- [ ] Reconnect and resend once, then back off.
- [ ] Drop the connection after a timeout.
- [ ] Handle paths that contain `�` or no longer exist.

## Source map

| Topic | Where |
|---|---|
| Message types, socket path | `kestrel/crates/kestrel-index/src/proto.rs` |
| Accepting, limits, credentials | `serve`, `peer_cred` in `kestrel/crates/kestrel-indexd/src/main.rs` |
| Request handling, paging, cancelling | `handle`, `search_unless_hung_up` in the same file |
| Share status and refresh | `share_status`, `refresh_shares` in the same file |
| Query language | `kestrel/crates/kestrel-index/src/query.rs` |
| Sorting, ranking, permissions | `kestrel/crates/kestrel-index/src/lib.rs` |
| What is indexed | `kestrel/crates/kestrel-index/src/scan.rs` |
| Share helper, HTTP | `share.rs` and `http.rs` in `kestrel/crates/kestrel-indexd/src/` |
| Example clients | `kestrel/crates/ks/src/main.rs`, `kestrel/crates/kestrel/src/search.rs` |
