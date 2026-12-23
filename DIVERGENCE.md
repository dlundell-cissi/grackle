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
| Share passwords | `/etc/kestrel/shares/` | `/etc/grackle/shares/` |
| Option in fstab | `x-kestrel` | `x-grackle` |
| Backup of fstab | `/etc/fstab.kestrel-bak` | `/etc/fstab.grackle-bak` |
| Variables | `KESTREL_*` | `GRACKLE_*` |

The systemd unit is otherwise the same, with all of its hardening.

## Kept on purpose

- **The protocol** is the same, see [docs/protocol.md](docs/protocol.md).
- **Colour tags** are still read from the `user.chimera.tags` attribute. It is on the users' files, so with another name `tag:` would no longer find the tags they set in Kestrel.
- **Sizes** in `size:` are still binary in the daemon. The Grackle window converts them (`crates/grackle/src/units.rs`).
- **The code's layout** is not run through `cargo fmt`. Upstream's isn't either, and reformatting would make later fixes hard to apply.

## Other changes

- The unused dependency `serde_json` is gone from `grackle-index`.
- `serde_json` is at 1.0.157, because of three security advisories for 1.0.154.
- `crates/grackle-indexd/tests/` is new: it runs the real daemon without root.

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

Nothing has been removed. Sizes are of the release build of the daemon, 3.10 MB in all.

| Feature | Code | Program | What else it would save |
|---|---|---|---|
| HTTP interface (`--http`) | 225 lines | 43 KB | A network service in a root process. The systemd unit already blocks it, so it only works when the daemon is started another way. |
| Adding and removing shares (`--add-share`) | 267 lines | 100 KB | Code that writes `/etc/fstab` and stores passwords as root. Grackle has nothing that calls it. |
| Indexing network shares | about 100 lines more, and some 60 in `scan.rs` | 42 KB more | A thread that lists the shares every 3 hours. Local disks don't need it. Without it, files on a NAS can't be found. |
| Searching in files (`content:`) | about 100 lines | not measured | The right to act as any user (`CAP_SETUID`, `CAP_SETGID`), and reading files' contents at all. This is the largest gain in security, but the window supports `content:` today. |
