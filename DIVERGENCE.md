# Differences from Kestrel

Grackle's daemon and index come from [Kestrel](https://github.com/Stolly345/kestrel) 0.9.43, commit `caec5b7cbc59d9fd83b85d61f63ceebc9dffdee2`. This file lists what differs, and why. Add to it when `crates/grackle-index` or `crates/grackle-indexd` changes.

## Names

Everything on the system has a name of its own, so that both daemons can be installed without touching each other's files, and so that Grackle doesn't pass for Kestrel.

| | Kestrel | Grackle |
|---|---|---|
| Crates | `kestrel-index`, `kestrel-indexd` | `grackle-index`, `grackle-indexd` |
| Program | `/usr/bin/kestrel-indexd` | `/usr/local/bin/grackle-indexd` |
| systemd unit | `kestrel-indexd.service` | `grackle-indexd.service` |
| Socket | `/run/kestrel/sock` | `/run/grackle/sock` |
| Saved index | `/var/lib/kestrel/index.bin` | `/var/lib/grackle/index.bin` |
| Its first bytes | `CHIMIDX` | `GRCKIDX` |
| Excludes | `/etc/kestrel/excludes` | `/etc/grackle/excludes` |
| Option in fstab | `x-kestrel` | `x-grackle` |
| Variables | `KESTREL_*` | `GRACKLE_*` |

The systemd unit is otherwise the same, with all of its hardening. Only `TasksMax` is higher, 640 instead of 256, because 256 connections can take two threads each.

## Kept on purpose

- **The protocol** is the same, except for what is listed under [Removed from the daemon](#removed-from-the-daemon). See [docs/protocol.md](docs/protocol.md).
- **Sizes** in `size:` are still binary in the daemon. The Grackle window converts them (`crates/grackle/src/units.rs`).
- **The code's layout** is not run through `cargo fmt`. Upstream's isn't either, and reformatting would make later fixes hard to apply.

## Other changes

- The unused dependency `serde_json` is gone from `grackle-index`.
- `serde_json` is at 1.0.157, because of three security advisories for 1.0.154.
- `crates/grackle-indexd/tests/` is new: it runs the real daemon without root.

## Security

Any local user can talk to the daemon, and it runs as root. These are changes for that reason. Each has a test, except where it says otherwise.

- **Names of other users' files.** The permission check goes on above the root of a disk, so a disk mounted in a private folder is private too. An ACL is read whole, however long, and a folder whose ACL can't be read is hidden.
- **Swapped folders** (`open.rs`). The scanner and the live updates open folders without following links, and a folder's names always go with the permissions of the folder that was really listed.
- **`content:`** (`content.rs`) only opens regular files on the indexed file system, reads them in pieces, and has threads of its own.
- **The index is let go** between blocks of entries, and while files are read or a reply is sent. A slow search or client no longer keeps the others waiting. `search_with` became `filter` and `rank` for this.
- **Limits** on the length and nesting of a query, on `regex:` and `content:` terms, on years, and on searches at once per user (`slots.rs`). They are listed in [docs/protocol.md](docs/protocol.md#connection-limits).
- **Replies** are written in parts of 1,000 hits, and a client that doesn't read is hung up on (the time limit was only tried by hand).
- **Without a free thread**, a connection is refused, or a search answers that it is too busy. The daemon used to end (only tried by hand).
- **A folder whose name ends in " (deleted)"** gets live updates.

## Removed from the daemon

- **The HTTP interface** (`--http`, `http.rs`). It was a network service in a root process, and the systemd unit blocked it anyway.
- **The helper that adds and removes shares** (`--add-share`, `--remove-share`, `share.rs`). It wrote `/etc/fstab` and stored passwords as root, and nothing in Grackle called it. Shares that are in `/etc/fstab` with `x-grackle` are still indexed.
- Unknown options are now an error. Kestrel's daemon ignores them, so a call to the old helper would have started a second daemon that takes over the socket.
- **Best Match**: the sort order `relevance`, the request field `prefer` and the example `rank.rs`. Grackle's window never asked for them. A typed file type, such as `.deb` or `excel`, still comes first in every order.
- **The status of network shares**: the request and response field `shares`. Nothing in Grackle showed it, and the log says the same. The shares are still indexed.
- **Colour tags**: `tag:`, and reading the `user.chimera.tags` attribute of every file. Grackle can't set tags, so it only found those from Kestrel.
- The saved index has version 2, because it no longer holds tags. An index from before is ignored and made anew.

## Left out

- The GTK file manager, `ks`, 7-Zip, the font, the icons and the Debian, RPM and AUR packaging: the daemon doesn't need them.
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
| Searching in files (`content:`) | about 100 lines | not measured | The right to act as any user (`CAP_SETUID`, `CAP_SETGID`), and reading files' contents at all. This is the largest gain in security, but the window supports `content:` today. |
