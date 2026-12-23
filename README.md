# Grackle

A slim, Everything-style search window for [Kestrel](https://github.com/Stolly345/kestrel)'s search daemon, written with GPUI.

Grackle only talks to the `kestrel-indexd` that is installed on the system. It doesn't build or run one.

```sh
cargo run --release
```

Grackle follows the desktop's light or dark style, accent colour and font through xdg-desktop-portal, also while it is running. Without a portal it is dark with a blue accent.

## Keys

Tab switches between the search entry and the results, and a click focuses what is clicked. The one that has the focus has a frame in the accent colour, and only that one gets the keys.

In both:

| Key | What |
|---|---|
| Tab, Shift+Tab | switches between the search entry and the results |
| Ctrl+Shift+Delete | clears the search history |
| Esc, Ctrl+W, Ctrl+Q | quits |

In the search entry, besides the usual keys for editing text:

| Key | What |
|---|---|
| Enter | searches again |
| Up, Down | goes to older and newer searches |
| Alt+Down, Alt+Up | opens or closes the list of recent searches |
| Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+A | cuts, copies, pastes, selects all |
| Menu, Shift+F10 | opens the entry's context menu |
| Middle click | pastes what was last selected, in any program |

Text that is selected in the entry can be pasted in other programs with a middle click too.

In the results:

| Key | What |
|---|---|
| Up, Down, Page Up, Page Down, Home, End | moves through the results |
| Enter | opens the selected file |
| Menu, Shift+F10 | opens the context menu of the selected file |
| Ctrl+Enter | shows the selected file in the file manager |
| Ctrl+A | selects all results |
| Ctrl+C, Ctrl+X, Ctrl+Shift+C | copies or cuts the selected files, or copies their full paths |
| Delete | moves the selected files to the trash |
| Alt+Enter | shows the properties of the selected file |

Tab selects the first visible result if none is selected, and the whole search on the way back, so that typing replaces it.

Whether Esc quits or clears the search is set in `src/settings.rs`, until there is a Preferences dialog.

## Columns

A right click on the column headers opens a menu to show or hide columns: Path, Extension, Type, Size, Date Modified, Date Created and Date Accessed. Name is always there. Grackle remembers the choice.

- A click on a header sorts by that column, except for Date Created and Date Accessed: the daemon can't sort by those. Hiding the column that the results are sorted by sorts them by name again.
- "Type" is named after the extension, such as "PDF File", and both sort by the extension.
- The daemon doesn't send the last two dates, so Grackle reads them from the disk, for the rows on screen. The filters `dc:` and `da:` use the daemon's own copy, which can be older than the date in the row.
- Not every file system knows when a file was created; the cell is then empty. Most systems don't update the accessed date at every read.
- In a narrow window the other columns shrink before Name and Path get too small.

## Sizes

Sizes are decimal: 1 KB is 1000 bytes, 1 MB is 1000 KB, and so on. This goes for the sizes that Grackle shows and for filters such as `size:>1mb` or `size:1.5gb..2gb`.

The daemon itself counts in 1024s, so Grackle turns the units into bytes before it sends a search. The named sizes, such as `size:large`, are the daemon's own and still binary.

## Search history and window

Grackle remembers the size of its window, the columns and the last 10 searches in `$XDG_STATE_HOME/grackle/state.toml`, by default in `~/.local/state`. On X11 it remembers the place of the window too; Wayland doesn't tell a window where it is.

- A search is remembered when Enter is pressed, when a result is opened, when the search entry loses the focus and when Grackle closes; not while typing.
- In the search entry, Up recalls older searches and Down goes back, at last to what was typed before.
- The arrow at the right end of the entry opens a list of the remembered searches, the newest first. Click one, or choose with Up and Down and press Enter, to search for it again. Typing, Esc, Tab or a click elsewhere closes the list.
- Ctrl+Shift+Delete clears the history, and nothing else in the file. What is in the entry then is not remembered unless it is changed.
- `keep_history` in `src/settings.rs` switches the history off, and removes the arrow. Searches that were saved before stay until they are cleared.
- A file that Grackle can't understand is renamed to `state.broken.toml`. Clearing the history leaves that one alone, so searches in it stay until you delete it.

## Context menu

A right click in the search entry opens a menu for its text: Cut, Copy, Paste, Delete and Select All. What can't be done at the moment is dimmed.

A right click on a result opens the menu for files. "Copy" and "Cut" put the file itself on the clipboard, to paste in a file manager.

"Select All" selects every result, also those that are not on screen. "Select All of This Type" selects those with the same extension, or every folder. Neither selects more than 50,000 files: with more, nothing is selected and the status bar says so. Copy, Cut and Move to Trash then work on all of them; the menu shows how many. The other commands are for the file that was clicked.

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
| `progress.md` | what has been done so far, and why |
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
