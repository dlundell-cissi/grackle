# grackle-indexd client protocol

This document describes everything a client needs to talk to `grackle-indexd`, Grackle's search daemon. The daemon comes from Kestrel 0.9.43 ([DIVERGENCE.md](../DIVERGENCE.md)), and the protocol is a smaller version of Kestrel's; what is missing is listed there. Where the text and the code disagree, the code wins; [Source map](#source-map) lists where each part lives.

Contents: [Overview](#overview) · [Connecting](#connecting) · [Framing](#framing) · [Request](#request) · [Response](#response) · [Paging](#paging) · [Search as you type](#search-as-you-type) · [Query language](#query-language) · [Network shares](#network-shares) · [Fault handling](#fault-handling) · [Example client](#example-client) · [Running a test daemon](#running-a-test-daemon) · [Checklist](#checklist) · [Source map](#source-map)

## Overview

`grackle-indexd` runs as root, keeps an in-memory index of every local disk, and answers searches on a Unix stream socket. A client sends one JSON object on one line and gets one JSON object on one line back. Only a client that asks for [progress](#progress) can get more lines.

```console
$ python3 - <<'PY'
import socket
s = socket.socket(socket.AF_UNIX)
s.connect("/run/grackle/sock")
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
| Default path | `/run/grackle/sock` |
| Override | the `GRACKLE_SOCK` environment variable; clients should honour it too |
| Permissions | `0666`: any local user may connect |

### Identity

There is no login. The daemon reads the uid, gid and supplementary groups from the kernel (`SO_PEERCRED` and `SO_PEERGROUPS`). They are fixed when the connection is made, so a process whose groups change must reconnect.

An entry is visible if the user has read and execute permission on its folder, and execute permission on every folder above that, also above the place where a disk is mounted. Mode bits and POSIX ACLs on folders both count. Uid 0 sees everything. `total` and `bytes` are computed after filtering, so they never reveal hidden files.

### Connection limits

| Limit | Value |
|---|---|
| Open connections per uid | 32 |
| Open connections in total | 256 |
| Searches running at once per uid | 4, and 2 with `content:`; others wait for their turn |
| Request line, including its newline | 65,536 bytes |
| Query (`q`) | 8,192 bytes |
| Groups (`<`) inside each other | 50 |
| `regex:` terms in a query, or plain terms with `regex: true` | 4, each at most 2 MiB when compiled |
| `content:` terms in a query | 64 |
| Reading nothing of a reply | 15 to 30 seconds, then the daemon hangs up |
| Idle timeout | none |

At a connection limit, `connect()` still succeeds and the daemon closes the socket straight away without sending anything. You see end of file, `ECONNRESET` or `EPIPE`. All of one user's programs share the 32, so close connections you no longer need.

## Framing

- Each message is one JSON object in UTF-8, followed by `\n`.
- Never put a raw newline inside a request. A JSON serializer in its compact mode does the right thing; pretty-printing does not.
- A reply is also one line, but it can be **very** long: without a `limit` it holds every hit. The 64 KiB cap applies to requests only.
- A reply that doesn't end in `\n` was cut off. Discard it. The daemon writes long replies in parts, and hangs up if the index is replaced in the middle of one.
- You may send several requests without waiting. They are handled one at a time, in order, so a slow one holds up those behind it.

> **Don't half-close the socket after sending.** The daemon treats `shutdown(SHUT_WR)` as "the client hung up" and abandons the search. You then get a normal-looking reply with `total: 0` and no `error`. Tools that close their sending side at the end of input, such as `echo … | nc -N -U`, run into this. Keep both directions open until you have read the reply.

## Request

```json
{"q":"invoice ext:pdf","sort":"mtime","desc":true,"offset":0,"limit":500,"more":false}
```

| Field | Type | Default | Meaning |
|---|---|---|---|
| `q` | string | **required** | The query, see [Query language](#query-language). An empty string matches everything. |
| `sort` | string | `"name"` | `name`, `path`, `size`, `mtime` or `ext`. Lowercase only. |
| `desc` | bool | `false` | Reverse the order. |
| `folders_first` | bool | `false` | Folders before everything else, also with `desc`. With `path`, this holds within each folder. |
| `natural` | bool | `false` | Numbers in names and paths count as numbers: 3, 20, 100. |
| `case` | bool | `false` | Match case, see [Match case and regex](#match-case-and-regex). |
| `regex` | bool | `false` | Plain terms are regular expressions, see the same place. |
| `diacritics` | bool | `false` | Accents count. Without it, `e` and `é` match each other, see [Diacritics](#diacritics). |
| `path` | bool | `false` | Plain terms match the full path, see [Path and whole words](#path-and-whole-words). |
| `whole_words` | bool | `false` | Plain terms match whole words only, see the same place. |
| `skip_hidden` | bool | `false` | Leave out hidden files: those whose name begins with a dot, and everything below a folder whose name does. |
| `offset` | integer ≥ 0 | `0` | Hits to skip. |
| `limit` | integer ≥ 0 or `null` | `null` | Most hits to return. `null` returns all of them; `0` returns only the totals. |
| `more` | bool | `false` | Reuse this connection's previous result, see [Paging](#paging). |
| `progress` | bool | `false` | Send lines about the progress of a `content:` search, see [Progress](#progress). |

Unknown fields are ignored. Only `limit` accepts `null`. A wrong type, a negative number or an unknown `sort` value fails the whole request.

**Always set a `limit` in a GUI.** An empty or one-letter query can match millions of entries.

### Sort order

- `name`, `path` and `ext` compare lowercased text by its bytes. This is not locale collation: `item10` sorts before `item2`, and `ä` sorts after `z`.
- `path` goes by the folder that a hit is in, then by its name. A folder comes right before its subfolders: `/a`, `/a/b`, `/a-b`.
- If the query contains a typed file type such as `.deb` or `excel`, files of that type come first in every sort order, also with `desc`. Not with `case`, `regex` or `path`.
- A `dupe:` query is ordered by duplicate group. `sort` then only decides the order inside a group.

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
| `case`, `regex`, `diacritics`, `path`, `whole_words`, `skip_hidden` | bool | only when `true` | The request had this field and the daemon applied it, see [Match case and regex](#match-case-and-regex). |

Treat a missing field as its empty value, and ignore fields you don't know.

### Hit

| Field | Type | Meaning |
|---|---|---|
| `path` | string | Absolute path. |
| `size` | integer | Apparent size in bytes. For a folder this is the folder's own inode size (often 4096), not its contents. For a symlink it is the length of the link, or if it leads to a folder, that folder's size. |
| `mtime` | integer | Modification time, Unix seconds. Show `0` as unknown. For a symlink to a folder it is the folder's. |
| `dir` | bool | `true` for a folder, and for a symlink that leads to one, see below. |

What to watch for:

- **`skip_hidden` goes by the real place.** A file that is found through a link to a hidden folder is left out, although the `path` in the hit has no dot in it. `total` and `bytes` don't count what is left out.
- **`dir: false` doesn't mean regular file.** It also covers symlinks to files, sockets, pipes and devices. Use `lstat` if it matters.
- **`dir: true` can be a symlink.** One that leads to a folder counts as that folder in `folder:`, `file:`, `size:`, `ext:`, `empty:`, the dates and the sort order. `path` is where the link is. The daemon follows links in its index, not on the disk, and only through what the user can see. A link to a folder that isn't indexed has `dir: false`.
- **Names that aren't valid UTF-8 are damaged in transit.** Bad bytes become U+FFFD (`�`), and the resulting path can't be opened. Show such a hit, but expect opening it to fail.
- **A hit is a snapshot.** The file may be gone, or unreadable, by the time the user clicks it.
- **Names are untrusted text.** They can contain newlines and control characters. Escape them for display, and pass paths as arguments, never through a shell.

### Progress

With `progress: true`, a search that reads files can send lines like these before its response:

```json
{"progress":0.1273}
{"progress":0.2518}
```

- The number goes from 0 to 1 and is the part of the reading that is done. It starts over if the index is replaced during the search.
- A line comes at most every 100 ms, and only when a file has been read. A short search sends none, and neither does one without `content:` or one that waits for its turn.
- The last one is seldom 1. The response is what ends the search.
- Read these lines all the time. The time limit for a client that reads nothing counts here too.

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

The stored result is reused only if `q`, `case`, `regex`, `diacritics`, `path`, `whole_words`, `skip_hidden`, `sort`, `desc`, `folders_first` and `natural` are identical and the index hasn't been replaced since. `limit` may change. Otherwise the daemon silently runs the search again and answers from the new result. That makes `more: true` safe to send, but it has consequences:

- **Keep the first reply's `bytes`.** Every `more` reply says `0`, even when the search was run again.
- **A different `total` means the search was run again.** Drop your cached pages and restart from offset 0. The index is replaced after a full rescan, for example the one that follows every daemon start. A rerun with an unchanged `total` can't be detected.
- **Pages can come back short.** Deleted entries are left out, while `total` stays as it was. Compute the next offset from what you asked for, not from how many hits arrived.
- **A short page before the end means the result is stale.** Run the query again without `more`. After a network share is re-listed, for instance, all its old hits disappear from a stored result.
- **New files never show up** in a stored result. Search again to see them.
- An `offset` past the end returns an empty `hits`, not an error.

## Search as you type

Grackle works like this, and the daemon is built for it:

1. Open a **new connection for each query**, so it doesn't queue behind a slow one.
2. When the user types again, **shut down the old connection in both directions**. The daemon checks about every 5 ms while searching and abandons the work. There is no cancel message.
3. Number your queries, and drop any reply that isn't for the newest one.
4. Keep the winning connection open for paging.
5. On a query error, keep the last good results on screen and show the error text. Half-typed queries are normal.

New connections don't lose speed: the daemon remembers each user's last plain-word search across connections, so going from `repo` to `repor` filters the previous hits when it can. It doesn't do this with `regex`, `path` or `whole_words`, where more letters can match more, or when `case` or `diacritics` has changed.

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
| `src/main` | anywhere in the full path, because the term contains `/` |
| `/home/me/Doc` | the full path from its start, because the term begins with `/`. This also holds after `path:`. `*/src/*` finds a folder anywhere |

Plain terms match anywhere in the name. They ignore case, including outside ASCII (`É` matches `é`), and [diacritics](#diacritics) (`e` matches `é`).

Bare `pdf`, `word`, `excel`, `spreadsheet`, `powerpoint` and `presentation` also match files of that type, and `spreadsheets` and `presentations` work too. With a modifier in front, or with `case`, `regex` or `path` in the request, they are only words.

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
| `under:/dir` | anywhere below this folder, also on disks that are mounted in it, but not the folder itself; ignores case |
| `depth:2`, `len:<9` | folder depth; name length in characters |
| `empty:` | empty folders, of those that the user can list |
| `content:text` | file contents; **slow**, see [Searching in files](#searching-in-files) |
| `dupe:`, `sizedupe:`, `namesizedupe:` | same name, same size, or both |
| `audio:` `video:` `pic:` `doc:` `zip:` `exe:` `lib:` `code:` `font:` `diagram:` `cad:` `gis:` `data:` `cert:` | files of that kind; the extensions are in `macro_exts` in `query.rs` |

Dates are `today`, `yesterday`, `thisweek`, `thismonth`, `thisyear`, `last7days` (also weeks, months, years), `2026`, `2026-10` or `2026-10-25`, in the daemon's time zone. Years go from 0 to 9999.

`size`, the dates, `depth` and `len` accept `>`, `>=`, `<`, `<=`, `=` and `a..b`. A range includes both ends.

Details that surprise people:

- Units in `size:` are binary, but a plain number is bytes. Grackle shows decimal sizes, so it sends `size:>1mb` as `size:>1000000` (`crates/grackle/src/units.rs`).
- **Paths go through links to folders.** `/home/me/link/`, `me/link`, `*/link/*`, `under:/home/me/link` and `parent:/home/me/link` also find what is in the folder that `/home/me/link` leads to, and `path` in the hit is then `/home/me/link/…`. Sorting by path goes by that too. In a regex it doesn't work.
  - Each entry is still one hit. If its real path matches as well, or fits another path in the query, `path` is the real one. If several links fit, it is the shortest.
  - The link has to be in what was typed: `/home/me/` doesn't go into the links in there. Links that the user can't see or follow find nothing.
  - A path that begins anywhere leaves out links that lead up to a folder that they are in.
  - `.` and `..` work in a path from the root, if a `/` or nothing comes after them in `under:` and `parent:`, and a `/` in the others.
- A modifier with no value yet (`ext:`, `size:`) is ignored, so results don't vanish while typing. An unknown one (`foo:bar`) is literal text.
- Quotes only protect spaces and `|<>`. `"!a"` still negates, and `"ext:pdf"` is still a modifier.
- Quote a regex that contains `|`, spaces, or `<` or `>`: `"regex:^(a|b)"`.
- `case:` must come before `content:`, as in `case:content:Hello`.
- A literal `"` can't be written in a query. In a regex, use `\x22`. A folder with `"` in its path can't be used with `under:` or `parent:`.

### Match case and regex

Two request fields change what plain terms mean. Everything calls these settings `match_case` and `match_regex`.

```json
{"q":"^IMG_\\d+ ext:jpg","case":true,"regex":true,"limit":500}
{"total":2,"bytes":5310022,"case":true,"regex":true,"hits":[…]}
```

- **`case: true`** works as if `case:` was in front of every term, also of `content:`. `nocase:` in front of a term still wins. `ext:`, `parent:` and `under:` ignore case as always.
- **`regex: true`** works as if `regex:` was in front of every term. It ignores case, unless `case` is `true` too.

With `regex: true`:

- **Modifiers, `!`, `<` `>`, `|`, quotes and spaces keep their meaning.** `a|b` finds the same as without it. For a `|`, a space or a group that belongs to the regex, quote the term: `"^(a|b)"`. The text of `content:` isn't a regex.
- **A regex that starts like a modifier must be escaped.** `size:` is a modifier, and `size\:` finds that text in a name. The same goes for `!` at the start: `\!`.
- **A term with a `/` matches the full path**, anywhere in it. One that begins with `/` doesn't count from the root, as a plain term does. For that, write `^/home/me/`.
- **Each term is a regex of its own, and there can be 4.** A query with five words is an error.

**The response repeats the fields that were applied**, before `hits`, and also when it is an error, except for `bad request:`. A daemon from before these fields ignores them and answers as if they weren't there. So if you sent `true` and it doesn't come back, the hits are for an ordinary search. Grackle then shows an error instead.

### Diacritics

Plain terms match with and without accents, both ways: `resume` finds `Résumé`, and `résumé` finds `resume`. With `diacritics: true`, which is Everything's `match_diacritics`, accents count, and each finds only itself. The field goes together with the others, and the response repeats it in the same way.

The rest of this part is about searches without the field:

- It holds for names and paths, also with wildcards. A `?` then stands for `é` too; with the field it is one byte.
- An `é` can be one character or an `e` with an accent behind it. These two are the same, and with the field they are different.
- It doesn't hold for regexes, `content:`, `ext:`, `under:` and `parent:`. Accents always count there.
- Only what Unicode takes apart into a letter and an accent counts: `å`, `ç`, `ñ`, `ő`, `й`, `ế`. Three more are added: `æ` counts as `a`, like `ä`; `ø` as `o`, like `ö`; and `ß` as `ss`. Others, such as `ł` and `œ`, stay letters of their own, and so do marks of other scripts, such as those of `が`.
- A daemon from before this field tells accents apart unless the request has `ignore_diacritics: true`, which is gone. It can't be recognized by its reply to a request without `diacritics`, so the daemon and its clients have to be updated together.

### Path and whole words

```json
{"q":"docs report","path":true,"whole_words":true,"limit":500}
{"total":1,"bytes":3,"path":true,"whole_words":true,"hits":[…]}
```

Everything calls these settings `match_path` and `match_whole_word`. They go together with `case`, `regex` and `diacritics`, and the response repeats them in the same way.

**`path: true`** works as if `path:` was in front of every term, so `docs report` also finds `/home/me/docs/report.pdf`.

- Wildcards are for the whole path then: `*/r*.txt` and not `r*.txt`.
- A term that begins with `/` still counts from the root. Modifiers such as `ext:` and `content:` work as always.

**`whole_words: true`** only finds a term where a word begins and ends: `rep` finds `my_rep-2.txt`, and not `report.txt`.

- Letters and digits of every script make words. Everything else divides them, also `_`, as in Everything 1.5. `IMG2024` is one word (`same_word` in `lib.rs`).
- A term can have several words, `"annual report"`, or signs: `.txt` finds `a.txt`, and `.tx` doesn't.
- In a path, both ends count too: `docs/rep` finds `/my docs/rep.txt`, and `ocs/rep` doesn't. `/my` finds everything in `/my docs`, and `/m` nothing.
- It doesn't hold for wildcards, regexes, `content:`, `ext:`, `under:` and `parent:`.

### Limiting a query to a folder

Put the scope first and wrap the user's text in a group:

```text
"under:/home/me/My Docs" <USER TEXT >
```

The quotes are needed for paths with spaces. Keep the space before `>`, or a query ending in `size:` would swallow it.

Appending the scope instead (`USER TEXT "under:/dir"`) works for complete queries, but a trailing `|`, as in `report|`, turns the scope into an alternative and matches outside the folder.

### Searching in files

The daemon runs as root, and never opens a file for a search. For a query with `content:` it starts a helper process, which first becomes the user who asks, and then reads the files.

- **Rights.** The helper has the uid, gid and supplementary groups that the client had when it connected, and no capabilities. The kernel decides what it can read. If the switch or one of its other limits fails, nothing is read and the reply is an error.
- **What is skipped.** Files over 64 MiB, files that the user can't read, and whatever isn't the regular file that was indexed any more. Symbolic links are not followed, in the folders above a file either.
- **A skipped file never matches because of its contents**, also not for `!content:text`. It can still match by its name, as in `report|content:text`.
- `content:` combines with every other term, also with `|`, `!` and groups. The helper only gets the files for which the rest of the query leaves it open.
- **Cancelling.** When the client hangs up, the helper is killed at once.
- Case is ignored for A to Z, unless `case:` comes first.
- It needs Linux 5.13 or later with Landlock, on x86-64, ARM64 or RISC-V 64.

A search has one helper, which reads four files at a time. The user owns that process, so they can end it; the search then answers with an error instead of with half of the hits.

## Network shares

Network shares in `/etc/fstab` are indexed if they opted in with `x-grackle`. Clients can't ask for their status; the daemon's log has it.

Shares send no change events. They are re-listed every 3 hours, or at once on `systemctl reload grackle-indexd`. If a share can't be reached, its last listing is still searched. Those hits are returned like any others, so opening one can fail or hang for a while.

## Fault handling

Faults come in two kinds: the connection fails, or the reply has an `error`.

### Connection faults

| What you see | Cause | What to do |
|---|---|---|
| `connect`: `ENOENT` | not installed, not started, or stopped | Say that the search service isn't running. |
| `connect`: `ECONNREFUSED` | the socket is left over from a daemon that died | Same. systemd restarts it after a crash, so retry with a delay. |
| Closed before any reply, on a **new** connection | connection limit reached, or the request was over 64 KiB | Close idle connections and retry with a delay. Don't retry an oversized request. |
| Closed before any reply, on a **reused** connection | the daemon restarted | Reconnect and resend once. |
| Reply without a final `\n` | the daemon stopped, or the index was replaced, while sending | Discard it, reconnect and resend once. |
| No reply for a long time | a slow search, or an index update in progress | Offer cancel, or time out and **close the connection**. |

Resending is always safe, because requests change nothing. Limit it to one immediate retry, then back off, for example 1, 2, 5 and then 10 seconds.

After a timeout, never reuse the connection. The late reply would be taken as the answer to your next request.

Choose timeouts by purpose. Kestrel's GUI uses 5 seconds for its quick-search window, and none for the main search, where `content:` can legitimately take minutes.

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
content: needs text
regex parse error: …            (several lines)
Compiled regex exceeds size limit of 2097152 bytes.
too many regex: terms (at most 4)   (also for plain terms with regex: true)
too many content: terms (at most 64)
can't look into files: …         (the helper didn't start, or was ended)
too many groups inside each other (at most 50)
the search is too long (at most 8192 bytes)
too busy to search: …           (no thread left; try again)
```

A query with a syntax error reports that error even during the first scan.

### Wrong answers without an error

The daemon can't flag these, so the client has to know about them:

- **After a restart, results may be out of date.** The daemon answers from its saved index at once and rescans in the background. Nothing in the reply says so.
- **Zero hits can be your own hang-up.** See the half-close warning under [Framing](#framing).
- **Some files are never indexed:** paths in `/etc/grackle/excludes`, network shares without `x-grackle`, and file systems such as tmpfs.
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
pub enum Sort { #[default] Name, Path, Size, Mtime, Ext }

#[derive(Serialize, Clone, Default)]
pub struct Request {
    pub q: String, // always required
    pub sort: Sort,
    pub desc: bool,
    pub offset: usize,
    pub limit: Option<usize>, // None = every hit
    pub more: bool,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct Response {
    pub total: usize,
    pub bytes: u64,
    pub hits: Vec<Hit>,
    pub error: Option<String>,
    pub indexing: bool,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Hit { pub path: String, pub size: u64, pub mtime: i64, pub dir: bool }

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
        let path = std::env::var("GRACKLE_SOCK").unwrap_or_else(|_| "/run/grackle/sock".into());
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

Inside this repository you don't need to define the message types. Depend on `grackle-index` and use `grackle_index::proto::{Request, Response, Hit, socket_path}` and `grackle_index::Sort`. Then the compiler catches protocol changes for you. The cost is that the crate also brings in the index itself and its dependencies (`rayon`, `regex`, `jiff`).

Grackle's own client is `crates/grackle/src/client.rs`.

## Running a test daemon

You can develop without root and without touching the installed service. This indexes one folder and serves it on a private socket:

```sh
export GRACKLE_SOCK=/tmp/grackle-dev/sock
GRACKLE_ROOT="$HOME/some-folder" GRACKLE_STATE=/tmp/grackle-dev/index.bin \
  cargo run -p grackle-indexd -- --no-watch &
python3 - <<'PY'
import os, socket
s = socket.socket(socket.AF_UNIX)
s.connect(os.environ["GRACKLE_SOCK"])
s.sendall(b'{"q":"report","limit":5}\n')
print(s.makefile().readline())
PY
```

`--no-watch` is required without root. The index is then static, so restart the daemon to pick up changes.

| Variable | Effect on the daemon |
|---|---|
| `GRACKLE_SOCK` | socket path (clients read it too) |
| `GRACKLE_ROOT` | index only this folder instead of all local disks |
| `GRACKLE_STATE` | saved index file, instead of `/var/lib/grackle/index.bin` |
| `GRACKLE_FSTAB` | read network shares from this file |
| `GRACKLE_SHARE_SECS` | seconds between share listings |
| `GRACKLE_UNWATCHED_SECS` | seconds between listings of disks that can't be watched |
| `GRACKLE_LOST_GAP_SECS` | least seconds between two rescans after lost events |

Cases worth testing: no daemon; daemon killed between two pages; no saved index and a large `GRACKLE_ROOT` (gives `indexing`); 33 open connections; `size:>lots`; and a file name with invalid UTF-8.

## Checklist

- [ ] Honour `GRACKLE_SOCK`, with `/run/grackle/sock` as the default.
- [ ] Always send `q`, and always a `limit`.
- [ ] Read a whole line, with no size cap, and reject one without a final newline.
- [ ] Never half-close; shut down both directions to cancel.
- [ ] Keep all socket I/O off the UI thread.
- [ ] Check `indexing`, then `error`, then use the hits.
- [ ] Page on the same connection with `more: true`, and handle a changed `total` and short pages.
- [ ] After sending `case`, `regex`, `diacritics`, `path` or `whole_words`, check that it comes back.
- [ ] Ignore replies to superseded queries.
- [ ] Reconnect and resend once, then back off.
- [ ] Drop the connection after a timeout.
- [ ] Handle paths that contain `�` or no longer exist.

## Source map

| Topic | Where |
|---|---|
| Message types, socket path | `crates/grackle-index/src/proto.rs` |
| Accepting, limits, credentials | `serve`, `peer_cred` in `crates/grackle-indexd/src/main.rs` |
| Request handling, paging, cancelling | `handle`, `search_unless_hung_up` in the same file |
| Searches at once per user | `crates/grackle-indexd/src/slots.rs` |
| Refreshing network shares | `refresh_shares` in `crates/grackle-indexd/src/main.rs` |
| Query language | `crates/grackle-index/src/query.rs` |
| Sorting, ranking, permissions | `crates/grackle-index/src/lib.rs` |
| What is indexed | `crates/grackle-index/src/scan.rs` |
| Opening files and folders | `open.rs` in the same folder |
| `content:`: finding text, and the helper | `content.rs` in the same folder, and `crates/grackle-indexd/src/helper.rs` |
| Example client | `crates/grackle/src/client.rs` |
| Tests with a real daemon | `crates/grackle-indexd/tests/private_socket.rs`, and `crates/grackle/src/client.rs` |
