# Grackle

A slim, Everything-style search window for [Kestrel](https://github.com/Stolly345/kestrel)'s search daemon, written with GPUI.

Grackle only talks to the `kestrel-indexd` that is installed on the system. It doesn't build or run one.

```sh
cargo run --release
```

## Layout

| Path | What |
|---|---|
| `src/`, `assets/` | Grackle |
| `docs/protocol.md` | how a client talks to the daemon |
| `kestrel/` | upstream Kestrel, a git submodule; don't edit it here |
| `everything/` | reference screenshots, not in git |

Grackle uses one crate from `kestrel/`: `kestrel-index`, for the message types.

After a fresh clone, run `git submodule update --init`.

## Refreshing Kestrel

```sh
git submodule update --remote kestrel
cargo test
git commit -m "Update Kestrel" kestrel Cargo.lock
```

Git records the exact Kestrel commit, so reverting that commit and running `git submodule update` goes back.

The installed daemon is updated separately, by the system's package manager. Keep the two at about the same version: `git -C kestrel describe --tags` and `pacman -Q kestrel-file-manager-bin` show them.

## Licence

Grackle is licensed under the GNU General Public License, version 3 ([LICENSE](LICENSE)). Kestrel, in `kestrel/`, has its own licence: MIT or Apache-2.0.
