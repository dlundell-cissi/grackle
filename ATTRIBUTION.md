# Attribution

Grackle is licensed under either the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option.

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

## Themes

The files in `crates/showcase/themes/gogh/` are unchanged copies from [Gogh](https://github.com/Gogh-Co/Gogh). Copyright (c) 2024 Gogh, MIT OR Apache-2.0, used under the [Apache License 2.0](LICENSE-APACHE). The themes in the window are made from them. [crates/showcase/themes/ATTRIBUTION.md](https://github.com/dlundell-cissi/grackle/blob/main/crates/showcase/themes/ATTRIBUTION.md) has the commit and the authors, and the README.md beside it what is known about their licences.

The files in `crates/showcase/themes/gpui-kit/` are unchanged copies from [gpui-kit](https://github.com/longbridge/gpui-kit/tree/v1.1.0/themes), commit `69b14e8f8481e4e675b179c38dfff33e29b304f5`, and are built into the window. In `default.json`, which is gpui-kit's default theme, the name was changed. Copyright 2024 - 2026 Longbridge, [Apache License 2.0](LICENSE-APACHE). Each file names the author of its colours.

`crates/showcase/themes/.theme-schema.json` is an unchanged copy from the same place, under the same licence. It is only used while Grackle is built.

## Icons for files

- The icons themselves are from [Lucide](https://lucide.dev), through the crate [gpui-icons](https://github.com/karyalabs/gpui-icons). ISC License, and MIT for the crate and for the icons that come from Feather. The texts are with those of the other crates, see below.
- Which icon and colour each kind of file has, and the endings of each kind (`Kind` in `crates/grackle/src/icons.rs`), come from [rustyfiles](https://github.com/gelenmedya/rustyfiles), commit `fa601d2`, with a few endings added:

  > MIT License
  >
  > Copyright (c) 2026 Özer Güzel (gelenmedya)
  >
  > Permission is hereby granted, free of charge, to any person obtaining a copy
  > of this software and associated documentation files (the "Software"), to deal
  > in the Software without restriction, including without limitation the rights
  > to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
  > copies of the Software, and to permit persons to whom the Software is
  > furnished to do so, subject to the following conditions:
  >
  > The above copyright notice and this permission notice shall be included in all
  > copies or substantial portions of the Software.
  >
  > THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
  > IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
  > FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
  > AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
  > LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
  > OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
  > SOFTWARE.

Icon themes that are installed on the computer are only read, and are not part of Grackle.

## Libraries in the binaries

No library is bundled in this repository's files. The compiled programs contain Rust crates from crates.io. [packaging/THIRD-PARTY-LICENSES.txt](packaging/THIRD-PARTY-LICENSES.txt) has the licence texts of all of them, and has to accompany the binaries if they are given to others. Write it again after a change of dependencies: `python3 scripts/third-party-licenses.py`.

`deny.toml` lists the licences that are accepted; `cargo deny check` checks them. Worth knowing:

| What | Licence | How it is used |
|---|---|---|
| `gpui` and its companion crates, through `gpui-kit` | Apache-2.0 | the window; also used unmodified |
| `gpui-kit` and its companion crates | Apache-2.0 | components for the window; used unmodified |
| `enum-iterator` and `enum-iterator-derive`, through `gpui-kit` | 0BSD | used unmodified |
| `notify`, through `gpui-kit` | CC0-1.0 | used unmodified |
| `xxhash-rust`, through `notify` | BSL-1.0 | used unmodified |
| `option-ext`, through GPUI's font loading | MPL-2.0 | unmodified, only in `grackle`; its source is at https://crates.io/crates/option-ext |
| `self_cell`, through GPUI's text rendering | Apache-2.0 OR GPL-2.0-only | used under Apache-2.0 |
| `tiny-keccak`, through GPUI's X11 input | CC0-1.0 | only runs while compiling |
| FreeType, through `freetype-sys` | FreeType License | the system's library if there is one; otherwise its C code is compiled in |

`grackle-indexd` contains only small, permissively licensed Rust crates. Neither libgit2, 7-Zip nor any font from Kestrel is part of Grackle.

## In the git history

Kestrel's complete history is part of this repository's. Older commits therefore also contain files that Grackle doesn't use, under their own licences, which are in the same commits:

- the Geologica font, SIL Open Font License 1.1 (`packaging/fonts/OFL.txt`)
- archive samples for tests, some from libarchive (BSD-2-Clause) and one from PuTTY (MIT); see `crates/kestrel/tests/fixtures/archives/README.md` there

The 7-Zip program was never committed to Kestrel. Grackle itself was GPL-3.0-only until 2026-12-23, and copies from before then stay available under that licence.
