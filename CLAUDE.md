# Grackle

A search window for the Kestrel daemon, in Rust with GPUI. README.md describes what it does and how the folder is laid out.

- Always keep `progress.md` up to date: with every change, add what was done and why, in the same commit.
- The repository is public. Keep real searches, private file names and personal paths out of the code, tests and documents.
- Try Grackle with a temporary `XDG_STATE_HOME`, so that the user's own state isn't touched.
- Don't edit anything in `kestrel/`; it is a submodule.
- Before a change is done, run `cargo fmt`, `cargo test` and `cargo clippy --all-targets`.
