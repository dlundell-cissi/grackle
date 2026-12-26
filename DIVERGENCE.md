# Differences from Kestrel

Grackle's daemon and index come from [Kestrel](https://github.com/Stolly345/kestrel) 0.9.43, commit `caec5b7cbc59d9fd83b85d61f63ceebc9dffdee2`. This file lists what differs, and why. Add to it when `crates/grackle-index` or `crates/grackle-indexd` changes.

## Names

Everything on the system has a name of its own, so that both daemons can be installed without touching each other's files, and so that Grackle doesn't pass for Kestrel.

| | Kestrel | Grackle |
|---|---|---|
| Crates | `kestrel-index`, `kestrel-indexd` | `grackle-index`, `grackle-indexd` |
| Program | `/usr/bin/kestrel-indexd` | `/usr/bin/grackle-indexd`, or in `/usr/local/bin` if installed by hand |
| systemd unit | `kestrel-indexd.service` | `grackle-indexd.service` |
| Socket | `/run/kestrel/sock` | `/run/grackle/sock` |
| Saved index | `/var/lib/kestrel/index.bin` | `/var/lib/grackle/index.bin` |
| Its first bytes | `CHIMIDX` | `GRCKIDX` |
| Excludes | `/etc/kestrel/excludes` | `/etc/grackle/excludes` |
| Option in fstab | `x-kestrel` | `x-grackle` |
| Variables | `KESTREL_*` | `GRACKLE_*` |

The systemd unit is otherwise the same, with all of its hardening. Only `TasksMax` is higher, 768 instead of 256: 256 connections can take two threads each, and helpers for `content:` need some too. `CAP_KILL` is new, to end those helpers. It adds little to `CAP_SETUID`, which already lets the daemon act as any user.

## Kept on purpose

- **The protocol** is the same, except for what is listed under [Added to the daemon](#added-to-the-daemon) and [Removed from the daemon](#removed-from-the-daemon). See [docs/protocol.md](docs/protocol.md).
- **Sizes** in `size:` are still binary in the daemon. The Grackle window converts them (`crates/grackle/src/units.rs`).
- **The code's layout** is not run through `cargo fmt`. Upstream's isn't either, and reformatting would make later fixes hard to apply.

## Other changes

- The unused dependency `serde_json` is gone from `grackle-index`.
- `jiff` instead of `chrono`, which is no longer maintained, for the date filters (`query.rs`). Days that begin just when the clocks change at midnight now have the right limits.
- `serde_json` is at 1.0.157, because of three security advisories for 1.0.154.
- `crates/grackle-indexd/tests/` is new: it runs the real daemon without root.

## Security

Any local user can talk to the daemon, and it runs as root. These are changes for that reason. Each has a test, except where it says otherwise.

- **Names of other users' files.** The permission check goes on above the root of a disk, so a disk mounted in a private folder is private too. An ACL is read whole, however long, and a folder whose ACL can't be read is hidden.
- **Swapped folders** (`open.rs`). The scanner and the live updates open folders without following links, and a folder's names always go with the permissions of the folder that was really listed.
- **`content:`** is read by a process of its own (`helper.rs`), never by the daemon. Kestrel's daemon reads the files itself, in threads that switch to the user's rights and back.
  - The daemon starts one helper per search. It calls `setgroups`, `setresgid` and `setresuid`, in that order, for the uid, gid and groups from `SO_PEERCRED` and `SO_PEERGROUPS`. Then it checks all of them, drops every capability, and checks that too. There is no way back to root.
  - It is a new process and not a copy, so it doesn't have the index in memory. Paths go to it through a pipe. For each it answers whether it could be read, and which of the texts are in it. The daemon doesn't trust these answers beyond that: a user can only mislead their own search.
  - Landlock lets it read files and nothing else, and seccomp only allows the system calls for that and for threads: no sockets, signals or other programs. If any of this fails, the search is an error.
  - It only opens regular files on the indexed file system, without following links (`open.rs`), and reads them in pieces (`content.rs`).
  - It is killed when the search is done or cancelled. The search keeps its slot until the process is gone. If the daemon isn't allowed to kill it, the closed pipes make it end by itself.
  - When root itself asks, the helper stays root, with only the capability to read every file.
- **The index is let go** between blocks of entries, and while files are read or a reply is sent. A slow search or client no longer keeps the others waiting. `search_with` became `filter` and `rank` for this.
- **`empty:`** only finds folders that the user can list. Kestrel's also tells of a folder that is closed to the user whether there is anything in it.
- **Limits** on the length and nesting of a query, on `regex:` and `content:` terms, on years, and on searches at once per user (`slots.rs`). They are listed in [docs/protocol.md](docs/protocol.md#connection-limits).
- **Replies** are written in parts of 1,000 hits, and a client that doesn't read is hung up on (the time limit was only tried by hand).
- **Without a free thread**, a connection is refused, or a search answers that it is too busy. The daemon used to end (only tried by hand).
- **A folder whose name ends in " (deleted)"** gets live updates.

## Added to the daemon

- **Progress of `content:` searches**: the request field `progress`, and the lines that it asks for ([docs/protocol.md](docs/protocol.md#progress)). To know how much there is to read, `filter` first goes through the whole index and then reads, instead of doing both for each block of entries.

- **Folders first and natural sort**: the request fields `folders_first` and `natural`. The sort order and direction became one `Order`, which `rank`, `sort_rest` and the key of a page take. Without the two fields the order is Kestrel's. With them, sorting 2.4 million files by name took 134 ms instead of 118.

- **Links to folders** count as folders: in `dir`, the filters and the sort order. The index has the text of every symbolic link for that (`Index::links`), and `Index::folder` follows it in the index. Asking the disk would be easier, but the daemon would do that as root, and tell any user whether a hidden folder exists. `matches`, `rank` and `sort_rest` need to know who asks because of this. On 2.65 million files, everything with folders first took 256 ms instead of 178, `file:` 299 instead of 173, and `lib` 33 instead of 27. Sorting by name without folders first costs no more.

- **A path that begins with `/` counts from the root.** In Kestrel, `/me/` also finds everything in `/home/me/`.

- **Sorting by path goes by the folder, then by the name.** Kestrel compares whole paths, which mixes the files of a folder with those of its subfolders, and with folders first it put every folder on the disk before the first file. The folders are sorted once (`Index::places`), so this is also faster.

- **Match case and regex for a whole search**: the request fields `case` and `regex`, which the response repeats when they were applied ([docs/protocol.md](docs/protocol.md#match-case-and-regex)). They are the starting values of what `case:` and `regex:` switch on in `query.rs` (`Matching`, `Query::parse_as`). The key of a page has both. The user's last search (`LAST` in `main.rs`) is only narrowed with the same `case`, and never with `regex`. Without these two fields, the searches and replies are the same as before.

- **Ignoring diacritics**: `e` and `é` match each other, unless the request has `diacritics: true` ([docs/protocol.md](docs/protocol.md#diacritics)). In Kestrel they always differ, so this also changes searches without the field. `without_diacritics` in `lib.rs` takes the accents out of a name while it is compared, with the crate `unicode-normalization`. The index doesn't keep names without them, because most are ASCII and have none. On 690,000 files in `/usr`, `share/lib` took 52 ms instead of 47, and names took as long as before.

- **Match path and whole words for a whole search**: the request fields `path` and `whole_words`, which work like `case` ([docs/protocol.md](docs/protocol.md#path-and-whole-words)). `path` is the starting value of what `path:` switches on. Kestrel has nothing for whole words: `Pat::Sub` and `Pat::Start` have a flag for them, and `same_word` in `lib.rs` says what a word is. The user's last search is never narrowed with either (`narrows_as` in `main.rs`). How long these searches take wasn't measured.

- **Leaving out hidden files**: the request field `skip_hidden`, which the response repeats like `case`. `Index::is_hidden` goes up through the folders of each match, and is asked in `sift`. The key of a page has it. Without the field nothing changes. How long it takes wasn't measured.

- **Paths through links** (`through.rs`): `/home/me/Docs/`, `me/Docs/`, `under:` and `parent:` also find what is in the folder that the link `/home/me/Docs` leads to, and show it under the link. `Index::through` looks for the links once per search, with the rights of the one who asks; `matches`, `rank`, `sort_rest` and the hits take what it found. On 2.69 million files, a path through a link takes about 45 ms longer than without, and other searches take as long as before.
- **`under:` and `parent:` find disks that are mounted in the folder.** Kestrel left them out: `under:/mnt` missed everything on `/mnt/disk`, and `under:/` found nothing.

## Removed from the daemon

- **The HTTP interface** (`--http`, `http.rs`). It was a network service in a root process, and the systemd unit blocked it anyway.
- **The helper that adds and removes shares** (`--add-share`, `--remove-share`, `share.rs`). It wrote `/etc/fstab` and stored passwords as root, and nothing in Grackle called it. Shares that are in `/etc/fstab` with `x-grackle` are still indexed.
- Unknown options are now an error. Kestrel's daemon ignores them, so a call to the old helper would have started a second daemon that takes over the socket.
- **Best Match**: the sort order `relevance`, the request field `prefer` and the example `rank.rs`. Grackle's window never asked for them. A typed file type, such as `.deb` or `excel`, still comes first in every order.
- **The status of network shares**: the request and response field `shares`. Nothing in Grackle showed it, and the log says the same. The shares are still indexed.
- **Colour tags**: `tag:`, and reading the `user.chimera.tags` attribute of every file. Grackle can't set tags, so it only found those from Kestrel.
- The saved index has version 3: it no longer holds tags, and has the text of links. An index from before is ignored and made anew.

## Left out

- The GTK file manager, `ks`, 7-Zip, the font, the icons and the Debian, RPM and AUR packaging: the daemon doesn't need them. Grackle's own Arch package, in `packaging/arch/`, has nothing from Kestrel's.
- `scripts/smoke-live.sh` and `scripts/smoke-fs.sh`. They need `ks`, and root or a privileged container. They are upstream's only tests of live updates, so **nothing in Grackle tests those yet**. They can come back when `grackle-cli` can search.

## Taking over a fix from upstream

```sh
git remote add upstream https://github.com/Stolly345/kestrel   # once per clone
git fetch --no-tags upstream
git log caec5b7..upstream/master -- crates/kestrel-index crates/kestrel-indexd packaging/kestrel-indexd.service
git cherry-pick -x COMMIT
```

Git finds the renamed files by itself. A commit that also changes files that Grackle left out stops with conflicts on those: `git rm` them. Then look for new `kestrel` names in what was added, make sure each changed file has the "Modified for Grackle" line, and run the tests.

## Features that could go

These are still there, and could be removed.

| Feature | Code | Program | What else it would save |
|---|---|---|---|
| Indexing network shares | about 160 lines | 42 KB | A thread that lists the shares every 3 hours. Local disks don't need it. Without it, files on a NAS can't be found. |
| Searching in files (`content:`) | about 540 lines in `content.rs` and `helper.rs`, without tests, and some in `query.rs` and `main.rs` | not measured | The right to become any user (`CAP_SETUID`, `CAP_SETGID`) and to end their processes (`CAP_KILL`), and the helper process. |
