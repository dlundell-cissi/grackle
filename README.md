# Grackle

A slim, Everything-style search window for [Kestrel](https://github.com/Stolly345/kestrel)'s search daemon, written with GPUI.

Grackle only talks to the `kestrel-indexd` that is installed on the system. It doesn't build or run one.

```sh
cargo run --release
```

Grackle follows the desktop's light or dark style, accent colour and font through xdg-desktop-portal, also while it is running. Without a portal it is dark with a blue accent.

## Keys

| Key | What |
|---|---|
| Enter | opens the selected file, or repeats the search when none is selected |
| Menu, Shift+F10 | opens the context menu of the selected file |
| Ctrl+Enter | shows the selected file in the file manager |
| Ctrl+C, Ctrl+X, Ctrl+Shift+C | copies or cuts the selected files, or copies their full paths |
| Delete | moves the selected files to the trash |
| Alt+Enter | shows the properties of the selected file |
| Esc, Ctrl+W, Ctrl+Q | quits |

The search entry goes first: Ctrl+C and Ctrl+X work on text that is selected there, and Delete removes the character after the cursor, if there is one.

Whether Esc quits or clears the search is set in `src/settings.rs`, until there is a Preferences dialog.

## Context menu

A right click on a result opens it. "Copy" and "Cut" put the file itself on the clipboard, to paste in a file manager.

"Select All of This Type" selects every result with the same extension, or every folder. Copy, Cut and Move to Trash then work on all of them; the menu shows how many. The other commands are for the file that was clicked.

- "Open With" lists the programs that `gio mime` knows for the file's type, the default one first. "Other Application…" opens the desktop's own dialog, through xdg-desktop-portal.
- "Scripts" has the user's Nautilus scripts, from `~/.local/share/nautilus/scripts`. It is only there if that folder has any that can be run. They get the same arguments and `NAUTILUS_SCRIPT_…` variables as in Nautilus, except `NAUTILUS_SCRIPT_WINDOW_GEOMETRY`.
- On Wayland the menu is a popup of its own (`WindowKind::AnchoredPopup`). GPUI has none on X11, so there it is drawn inside the window.
- "Open Folder" goes through the desktop portal to `ShowItems` of `org.freedesktop.FileManager1`, because GPUI then gets the activation token that brings the file manager to the front. For programs and scripts, `src/activation.rs` gets one. "Properties" asks the file manager directly.
- "Open in Terminal" uses `xdg-terminal-exec` if it is installed, or else a common terminal.
- "Move to Trash" runs `gio`, which is part of GLib.
- The clipboard is served by a small `grackle --serve-clipboard` process, so that it still works after Grackle quits. It ends when something else is copied. On GNOME it needs XWayland.

## Installing

This puts Grackle in the application menu, for your user only:

```sh
cargo install --path .
install -Dm644 data/se.cissikatt.grackle.desktop -t ~/.local/share/applications
install -Dm644 data/se.cissikatt.grackle.svg -t ~/.local/share/icons/hicolor/scalable/apps
```

`~/.cargo/bin` must be in the desktop session's `PATH`. The window's `app_id`, the `.desktop` file and the icon share the name `se.cissikatt.grackle`; the desktop needs that to show the icon.

## Layout

| Path | What |
|---|---|
| `src/`, `assets/` | Grackle |
| `data/` | menu entry and icon |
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
