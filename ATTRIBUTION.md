# Attribution

Grackle is licensed under either the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option, except for the parts of one file that come from [GPUI](#gpuis-input-example).

## Kestrel

Grackle's daemon and index are derived from **Kestrel**, https://github.com/Stolly345/kestrel, at version 0.9.43, commit `caec5b7cbc59d9fd83b85d61f63ceebc9dffdee2`.

- Copyright (c) 2026 Alex Stoll
- Licence: MIT OR Apache-2.0. The licence texts are Kestrel's own files; `LICENSE-MIT` has one more copyright line, for Grackle.
- Kestrel has no NOTICE file at that commit.

| In Grackle | From Kestrel |
|---|---|
| `crates/grackle-index/` | `crates/kestrel-index/` |
| `crates/grackle-indexd/`, except `tests/` | `crates/kestrel-indexd/` |
| `packaging/grackle-indexd.service` | `packaging/kestrel-indexd.service` |
| `packaging/excludes` | `packaging/excludes` |
| `scripts/third-party-licenses.py` | the same path |

Every file of these that was changed says "Modified for Grackle, 2026" at the top. `git log --follow` shows its history in Kestrel, and [DIVERGENCE.md](DIVERGENCE.md) lists the changes. `Cargo.toml` files are included; `Cargo.lock` is generated.

Grackle is a project of its own. It is not made or endorsed by Kestrel's author.

## GPUI's input example

`crates/grackle/src/input.rs` is adapted from `examples/input.rs` of **GPUI** 0.3.0, https://github.com/zed-industries/gpui.

- Copyright 2022 - 2025 Zed Industries, Inc.
- Licence: Apache-2.0 only. The parts of that file that come from the example are therefore not available under the MIT licence.

## Libraries in the binaries

Nothing third-party is bundled in this repository's files. The compiled programs contain Rust crates from crates.io. [packaging/THIRD-PARTY-LICENSES.txt](packaging/THIRD-PARTY-LICENSES.txt) has the licence texts of all of them, and has to accompany the binaries if they are given to others. Write it again after a change of dependencies: `python3 scripts/third-party-licenses.py`.

`deny.toml` lists the licences that are accepted; `cargo deny check` checks them. Worth knowing:

| What | Licence | How it is used |
|---|---|---|
| `gpui` and its companion crates | Apache-2.0 | the window; also used unmodified |
| `gpui-kit` and its companion crates | Apache-2.0 | components for the window; used unmodified |
| `enum-iterator` and `enum-iterator-derive`, through `gpui-kit` | 0BSD | used unmodified |
| `notify`, through `gpui-kit` | CC0-1.0 | used unmodified |
| `xxhash-rust`, through `notify` | BSL-1.0 | used unmodified |
| `option-ext`, through `freedesktop-icons` | MPL-2.0 | unmodified, only in `grackle`; its source is at https://crates.io/crates/option-ext |
| `self_cell`, through GPUI's text rendering | Apache-2.0 OR GPL-2.0-only | used under Apache-2.0 |
| `tiny-keccak`, through GPUI's X11 input | CC0-1.0 | only runs while compiling |
| FreeType, through `freetype-sys` | FreeType License | the system's library if there is one; otherwise its C code is compiled in |

`grackle-indexd` contains only small, permissively licensed Rust crates. Neither libgit2, 7-Zip nor any font from Kestrel is part of Grackle.

## In the git history

Kestrel's complete history is part of this repository's. Older commits therefore also contain files that Grackle doesn't use, under their own licences, which are in the same commits:

- the Geologica font, SIL Open Font License 1.1 (`packaging/fonts/OFL.txt`)
- archive samples for tests, some from libarchive (BSD-2-Clause) and one from PuTTY (MIT); see `crates/kestrel/tests/fixtures/archives/README.md` there

The 7-Zip program was never committed to Kestrel. Grackle itself was GPL-3.0-only until 2026-12-23, and copies from before then stay available under that licence.
