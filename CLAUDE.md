# Grackle

A file search for Linux in Rust: a window with GPUI, and a daemon derived from Kestrel. README.md describes what it does and how the folder is laid out.

- Always keep `progress.md` up to date: with every change, add what was done and why, in the same commit.
- Documentation is never out of date. A change comes with the changes to every document that it makes wrong or incomplete, in the same commit. `docs/protocol.md` always describes the daemon as it is.
- Write important insights into `docs/insights.md`, in the same commit: pitfalls, and how the desktops, GPUI and the libraries behave where the code alone doesn't tell. That includes the insights you give in chat, if they will matter later. Read it before work on the window, and correct what is no longer true.
- The repository is public. Keep real searches, private file names and personal paths out of the code, tests and documents.
- Try Grackle with a temporary `XDG_STATE_HOME`, so that the user's own state isn't touched.
- Before a change is done, run `cargo fmt -p grackle -p grackle-cli -p showcase -p showcase-core -p xtask`, `cargo test --workspace`, `cargo clippy --workspace --all-targets` and `cargo deny check`.

## The daemon and the index

`crates/grackle-indexd` and `crates/grackle-index` come from Kestrel.

- Don't run `cargo fmt` on them: it changes lines all over, and then fixes from upstream no longer apply.
- A file from Kestrel that is changed for the first time gets "Modified for Grackle, 2026" as its first line, in a comment. Keep the comments that were there.
- Add what differs from Kestrel to `DIVERGENCE.md`. It also says how to take over a fix.
- Try the daemon without root, with `--no-watch` and its own `GRACKLE_ROOT`, `GRACKLE_SOCK` and `GRACKLE_STATE` (`docs/protocol.md`). Leave the installed services alone, both `grackle-indexd` and `kestrel-indexd`.
- A test only stops processes that it started, by their own PID.

## showcase

`crates/showcase` has the themes, and is to get its own repository. It and the crates in it, `showcase-core` and `xtask`, must not depend on Grackle's crates or the workspace's settings, and it must build without features: `cargo test -p showcase`.

- Don't change `themes/generated/`, `themes/REPORT.md` or `themes/ATTRIBUTION.md` by hand. Change the generator and run `cargo xtask themes`, or add an override (`crates/showcase/themes/README.md`).
- `themes/showcase/` has Daniel's own themes. They stay as they are, without overrides, and what is hard to see in them is only a warning.
- What the generator and the build both need goes into `showcase-core`.

## Licences

Grackle is MIT OR Apache-2.0. Don't copy code from GPL projects, such as Zed's editor, FSearch or Nautilus. Code from elsewhere goes into `ATTRIBUTION.md`. After a change of dependencies, run `python3 scripts/third-party-licenses.py`. If `cargo deny` refuses a licence, ask before allowing it.
