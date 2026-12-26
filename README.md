# Grackle

A slim, Everything-style file search for Linux: a window written with GPUI, and a daemon that keeps an index of every local disk.

The window needs the daemon, `grackle-indexd`, to be installed and running: see [docs/install.md](docs/install.md). It is derived from [Kestrel](https://github.com/Stolly345/kestrel)'s, but separate from it ([DIVERGENCE.md](DIVERGENCE.md)).

```sh
cargo run --release -p grackle
```

Grackle has the colours of KDE's colour scheme or of GNOME, and the desktop's font and font size. They come through xdg-desktop-portal, also while it is running. Without a portal it has the dark colours of gpui-kit.

## Keys

Tab switches between the search entry and the results, and a click focuses what is clicked. Only the one with the focus gets the keys. The search entry then has a cursor, and its text is selected when it gets the focus, so that typing starts a new search. The selected files have a brighter colour while the results have the focus.

The keys follow Everything 1.5. [docs/shortcuts.md](docs/shortcuts.md) compares the two, and says what is still missing.

In both:

| Key | What |
|---|---|
| Tab, Shift+Tab, F6, Shift+F6 | switches between the search entry and the results |
| Ctrl+E, Ctrl+L, Ctrl+F | goes to the search entry and selects its text |
| F4, Shift+F4 | goes to the next or previous selected file |
| Ctrl+R, F5 | searches again |
| F11 | switches full screen on or off |
| Alt+U | [corrects a theme's colours](#themes) where they are hard to see, or no longer |
| Alt+C | [matches case](#match-case-and-regex), or no longer |
| Alt+R | [searches with regular expressions](#match-case-and-regex), or no longer |
| Alt+D | [tells `é` from `e`](#diacritics), or no longer |
| Alt+P | [looks in the whole path](#match-path-and-whole-words), or no longer |
| Alt+W | [finds whole words only](#match-path-and-whole-words), or no longer |
| Ctrl+H | shows [hidden files](#preferences), or no longer |
| Ctrl+, | opens the [preferences](#preferences) |
| Ctrl+N | opens another window |
| Esc, Ctrl+W | closes the window |
| Ctrl+Q, Ctrl+Shift+Q | closes all windows |

In the search entry, besides the usual keys for editing text:

| Key | What |
|---|---|
| Enter | goes to the first result. A `content:` search that still waits for a pause in the typing starts at once |
| Up, Down, Page Up, Page Down, also with Shift and Ctrl | goes to the results, and does there what it always does |
| Alt+Down, Alt+Up | opens or closes the list of recent searches, if the [history](#search-history-and-window) is on |
| Ctrl+Space | lists the recent searches that have the typed text in them, if the history is on |
| Ctrl+X, Ctrl+C, Ctrl+V, Ctrl+A | cuts, copies, pastes, selects all |
| Ctrl+Shift+V | pastes with spaces instead of punctuation, so that a file name becomes separate words |
| Ctrl+Alt+Space | types a space to search for, in quotes; other spaces separate words |
| Menu, Shift+F10 | opens the entry's context menu |
| Double click, triple click | selects a word, or everything |
| Middle click | pastes what was last selected, in any program |

Text that is selected in the entry can be pasted in other programs with a middle click too.

In the results:

| Key | What |
|---|---|
| Up, Down, Page Up, Page Down, Home, End | moves through the results, and selects one |
| Shift + these | selects everything from where it began |
| Ctrl + these | moves the focus only, and leaves the selection alone |
| Ctrl+Shift + these | selects more, and keeps what is selected |
| Space, Ctrl+Space | selects the file with the focus, or takes it out of the selection |
| Enter | opens the selected files; asks first if they are more than 10 |
| Menu, Shift+F10 | opens the context menu of the selected file |
| Ctrl+Enter | shows the selected file in the file manager |
| Ctrl+A | selects all results |
| Ctrl+C or Ctrl+Insert, Ctrl+X, Ctrl+Shift+C | copies or cuts the selected files, or copies their full paths |
| Ctrl+V, Shift+Insert | pastes files into the selected folder |
| F2 | renames the file with the focus: Enter gives it the new name, Escape or a click elsewhere leaves the old one |
| Delete | moves the selected files to the trash |
| Shift+Delete | deletes the selected files for good, after a question that says how many |
| Ctrl+Z, Ctrl+Y | undoes the last renaming, pasting or moving to the trash, or does it again. The status bar says what it was |
| Alt+Enter | shows the properties of the selected files |
| Click, double click | selects one file, or opens it. If KDE is set to open files with a single click, a click does that, and Ctrl+click only selects |
| Shift+click, Ctrl+click, Ctrl+Shift+click | selects up to there, selects one more or one less, or selects up to there and keeps what is selected |

Undo works until Grackle is closed, for the last 100 changes in all of its windows. It never replaces or deletes a file: a copy that is undone goes to the trash, and if another file has taken the old name, the status bar says so and nothing happens. In the search entry the same keys are for the text.

The selection and the focus are two things. The selected files are coloured, and a dotted frame shows the one with the focus, where the keys start from. The status bar tells how many are selected if there are several. At the right it shows the size of the selected files, or of all results if nothing is selected. Folders don't count, because their size isn't known.

No more than 50,000 files can be selected at once. Ctrl+Enter and pasting are for one of them, also when several are selected: the one with the focus, or else the first one that was selected.

Renaming and pasting never replace a file that is there already. A copy gets a number then, such as "report (2).pdf", and a file that was cut stays where it is. The status bar says so.

Tab selects the first visible result if none is selected, and the whole search on the way back, so that typing replaces it.

Esc can clear the search instead of closing the window: that is Exit on Escape in the [preferences](#preferences).

## Menu

The button at the right of the search entry opens a menu for the window:

- New Window, Refresh, which searches again, and Clear History, which is dimmed while no searches are saved.
- Match Case, Match Diacritics, Match Path, Match Whole Words and Regular Expressions, with a check mark at those that are on. They are the same as the keys above and what the status bar says. The menu stays open when one is switched, so that several can be changed in one go.
- [Preferences](#preferences) and About Grackle.

## Preferences

Ctrl+, or the menu opens them. A change counts at once in all windows and is saved in the [settings file](#font), so there is no OK button. In the open lists of fonts, icons and themes, Up and Down show each one at once. Enter or a click chooses it, and Esc goes back to the one before. Esc or the X closes the dialog.

| Preference | What it does | In the file |
|---|---|---|
| Font | the [font](#font) of the whole window. System is the desktop's | `font` |
| Font Size | its size, in points | `font_size` |
| Icons | the [icons](#icons), or No Icons | `icon_theme` |
| Theme | the [theme](#themes) | `theme` |
| Style | whether the theme is light or dark, if it has both: System does, and [ten others](#themes). System is as in the desktop | `style`, `"Light"` or `"Dark"` |
| Time Format | 24h is `18:30` and 12h is `6:30 PM`. System is as in GNOME's settings, and elsewhere as in the language settings (`LC_TIME`) | `time_format`, `"24h"` or `"12h"` |
| Folders First | folders come before files. Otherwise they are mixed | `folders_first` |
| Natural Sort | numbers in names count as numbers: `3.mp3`, `20.mp3`, `100.mp3` | `natural_sort` |
| Show Hidden Files | also shows files whose name begins with a dot, and everything in folders whose name does. Ctrl+H does the same | `show_hidden_files` |
| Exit on Escape | Esc closes the window. Otherwise it clears the search | `esc_closes` |
| Keep History | remembers the [last searches](#search-history-and-window). Turning it off deletes them | `search_history_enabled` |

The switches are `true` or `false` in the file, and all but Keep History are on to begin with. The search service has to be as new as the window to leave out hidden files; the status bar says so if it isn't. [docs/preferences.md](docs/preferences.md) has all preferences, also those without a place in the dialog.

## Columns

A right click on the column headers opens a menu to show or hide columns: Path, Extension, Type, Size, Date Modified, Date Created and Date Accessed. Name is always there. The edge of a header can be dragged to make the column wider or narrower. Grackle remembers both.

- A click on a header sorts by that column, except for Date Created and Date Accessed: the daemon can't sort by those. Hiding the column that the results are sorted by sorts them by name again.
- "Type" is named after the extension, such as "PDF File", and both sort by the extension.
- The daemon doesn't send the last two dates, so Grackle reads them from the disk, for the rows on screen. The filters `dc:` and `da:` use the daemon's own copy, which can be older than the date in the row.
- Not every file system knows when a file was created; the cell is then empty. Most systems don't update the accessed date at every read.
- Name and Path share the width that the others leave. In a narrow window the others shrink before those two get too small.
- A column that was made wider or narrower keeps that width, and so do the ones to its left. If the columns get too wide for the window, there is a scroll bar below them. A double click on the edge gives the column the width that fits again.

Folders come before files, also when the order is descending. Sorted by path, the results go folder by folder, and this holds in each of them. Numbers in names also count as numbers: `3.mp3`, `20.mp3`, `100.mp3`. The search service has to be as new as the window for this. Both can be turned off in the [preferences](#preferences).

## Themes

Grackle looks like the desktop. That is the theme System: on KDE it has the colour scheme, and on GNOME the light or dark colours of GNOME's own programs with the accent colour. Where the desktop has the settings of neither, it has the colours of [gpui-kit](https://github.com/longbridge/gpui-kit), the library that draws the window. Whether it is light or dark can also be chosen, as Style in the [preferences](#preferences). The list of themes there has many others.

The themes of gpui-kit are made for windows. Ten of them have a light and a dark style: Ayu, Everforest, Flexoki, gpui-kit (its default colours), Gruvbox, Hybrid, macOS Classic, Mellifluous, Molokai and Solarized. In the list of themes they come after System, between two lines, and before the rest. A theme with both styles is there once, and follows the desktop unless Style says otherwise. gpui-kit's leave out some colours, such as the selection in most of them, and Grackle then makes those from the main colour.

Monokai Cissi is made by hand. The others are terminal themes from [Gogh](https://github.com/Gogh-Co/Gogh). [showcase](crates/showcase/README.md) makes the colours of a window from them, and makes those stronger that would be hard to see. Where Gogh and gpui-kit have a theme with the same name, gpui-kit's is used. All of them are built into Grackle; [crates/showcase/themes/README.md](crates/showcase/themes/README.md) says how to change or add one. The font is chosen on its own, see below.

The choice is `theme = "Dracula"`, for example, in the same [settings file](#font) as the font. Without it, or if there is no theme with that name, it is System.

A theme's colours are shown exactly as they are in its file. Alt+U corrects those that are hard to see, in all windows: text, dimmed text and highlighted letters get more contrast, a selection that is nearly the background gets stronger, and so do icons. Alt+U again turns that off. It is remembered as `correct_colors = true` in the settings file. System and high contrast are always corrected. Shades that a theme has no colour for here, such as the row under the pointer, are always mixed from its other colours.

The title bar follows the theme only where Grackle draws it itself, as on GNOME.

## High contrast

With high contrast, text is black or white, lines and the selection are stronger, the icons are darker or lighter where they need it, and the letters that match the search are underlined. It works with every theme, and makes its colours stronger.

Grackle has it when the desktop asks for it, which is High Contrast in GNOME's accessibility settings. KDE has no such switch, so it is off there, unless another part of the desktop asks for it. On KDE the lines in the System theme are as strong as the colour settings say.

If the desktop asks for less motion (Animations off on GNOME, or animation speed set to instant on KDE), dialogs appear and go at once instead of sliding.

## Icons

Files and folders have an icon for their kind. The [preferences](#preferences) have a list to choose from: No Icons; Default, which are Grackle's own icons; System, which is the icon theme of KDE or GNOME and changes with it; and all installed icon themes, those of the system and your own in `~/.local/share/icons` and `~/.icons`.

Default has the icons of [Lucide](https://lucide.dev), with the colours that [rustyfiles](https://github.com/gelenmedya/rustyfiles) gives them. They are also used where the desktop has no icon theme, and for a file that the theme has no icon for. The icon depends on the name of the file only, so a program without an ending gets the one for unknown files.

The choice is `icon_theme` in the same [settings file](#font) as the font, with the name of the theme's folder, such as `"breeze"`, or `"System"`, or `"None"` for No Icons. Without it, it is Default.

## Font

The font and its size are the desktop's, and change with them. On GNOME that includes Large Text. The [preferences](#preferences) have a list for each to choose others, and typing in an open list searches it. System, at the top of both lists, is the desktop's.

The choice is saved in `$XDG_CONFIG_HOME/grackle/config.toml`, by default in `~/.config`. The names are Everything's:

```toml
font = "Noto Sans"
font_size = 11
```

The size is in points, as in the settings of GNOME and KDE, while Everything has pixels. A font or size that isn't in the file is the desktop's. Grackle reads the file when it starts, and leaves everything else in it as it is, with the comments. A file that isn't valid TOML is renamed to `config.broken.toml`; Grackle then uses the defaults, and a dialog tells about it. If the font isn't installed, the desktop's is used.

## Sizes

Sizes are decimal: 1 KB is 1000 bytes, 1 MB is 1000 KB, and so on. This goes for the sizes that Grackle shows and for filters such as `size:>1mb` or `size:1.5gb..2gb`.

The daemon itself counts in 1024s, so Grackle turns the units into bytes before it sends a search. The named sizes, such as `size:large`, are the daemon's own and still binary.

## Paths

A word with a `/` in it is looked for in the whole path. If it begins with `/`, the path has to begin with it: `/data/` finds what is in the folder `data` at the root, and not in `/home/me/data/`. `/home/me/Doc` finds everything that begins like that, `Documents` as well as `Docs-old`. To find a folder anywhere, leave out the first slash, as in `data/`, or write `*/data/*`.

## Match case and regex

Alt+C switches between matching case and ignoring it, and Alt+R switches regular expressions on or off, for the whole search. Both are in the [menu](#menu) too. The status bar says CASE and REGEX at the right while they are on, as in Everything, and a double click on one of these turns it off.

Each window has its own, and a new one begins with what was chosen last, also after a restart. That is `match_case = true` and `match_regex = true` in the same [settings file](#font) as the font; off isn't in the file.

- Case also counts in `content:`. `nocase:` in front of a word still ignores it.
- With regular expressions, each word is one of its own, and a search can have 4. Put quotes around one with a space, `|`, `<` or `>` in it: `"^(a|b)"`. Filters such as `ext:` and `size:` work as always. [docs/protocol.md](docs/protocol.md#match-case-and-regex) has the details.
- One with a `/` in it is looked for anywhere in the path. For the start of the path, write `^/home/`.
- The search service has to be as new as the window for this. An older one can't do it, and the status bar then says so.

## Match path and whole words

Alt+P switches matching the path on or off, and Alt+W whole words. The status bar says PATH and WHOLE WORDS. They are in the [menu](#menu) and work like the two above, and are remembered as `match_path = true` and `match_whole_words = true`.

- With Match Path, every word is looked for in the whole path: `docs report` also finds `report.pdf` in a folder `docs`. Wildcards are for the whole path then, so `r*.txt` has to be `*/r*.txt`.
- With Match Whole Words, `rep` finds `my_rep-2.txt` but not `report.txt`. Letters and digits make words, and everything else divides them, also `_`. Words with wildcards, regular expressions and `content:` work as always.

## Diacritics

Accents, and the dots and rings above letters, make no difference: `ars` finds "Års", and `résumé` finds "resume". Everything does the same to begin with. Alt+D or the [menu](#menu) makes them count, and the status bar then says DIACRITICS. It works like the others: each window has its own, a double click turns it off, and the last choice is remembered, as `match_diacritics = true`.

- It holds for names and paths. Regular expressions and `content:` always tell `é` from `e`, and `under:` and `parent:` need the folder's exact name.
- `æ` counts as `ä` and `ø` as `ö`, so `smör` finds "Smørrebrød", and `ß` counts as `ss`. Other letters that Unicode has no accent in, such as `ł`, are only found as themselves.
- The search service has to be as new as the window for this too. An older one tells them apart, and nothing says so.

## Linked folders

A link to a folder is treated as a folder. It has a folder's icon and date, is sorted with the folders, and is found with `folder:` and not with `file:`. That needs a folder that is in the index and that you can see; other links are shown as files.

The search service lists every file once, under its real path. If `~/Documents` is a link to another folder, `/home/me/Documents`, `me/Documents/`, `*/Documents/*`, `under:/home/me/Documents` and `parent:/home/me/Documents` also find what is in that folder, and the results show it as `/home/me/Documents/…`. Only links in the path you type count: a search for `/home/me/` doesn't go into the links in there. It doesn't work in a regular expression. A path that doesn't begin with `/` leaves out links that lead up to a folder that they are in, since such a link would find everything in there.

## Search history and window

Grackle remembers the size of its window, and the columns with their widths, in `$XDG_STATE_HOME/grackle/state.toml`, by default in `~/.local/state`. On X11 it remembers the place of the window too; Wayland doesn't tell a window where it is. A `state.toml` that Grackle can't understand is renamed to `state.broken.toml`, in place of an older one with that name.

It can also remember the last 10 searches, in the file `history` beside that one. This is off by default, because searches can be private. Keep History in the [preferences](#preferences) turns it on.

Turning it off deletes that file. Grackle also does that when it starts with the history off.

With the history on:

- A search is remembered when Enter is pressed, when a result is opened, when the search entry loses the focus and when Grackle closes; not while typing.
- The arrow at the right end of the entry opens a list of the remembered searches, the newest first. Click one, or choose with Up and Down and press Enter, to search for it again. Typing, Esc, Tab or a click elsewhere closes the list.
- The file is not plain text, so that the searches can't be read in passing. It is not encrypted, but only your user can open it.
- Clear History in the [menu](#menu) clears the history. It has no key. What is in the entry then is not remembered unless it is changed.

## Context menu

A right click in the search entry opens a menu for its text: Cut, Copy, Paste, Delete and Select All. What can't be done at the moment is dimmed.

A right click on a result opens the menu for files. "Copy" and "Cut" put the file itself on the clipboard, to paste in a file manager.

"Select All" selects every result, also those that are not on screen. "Select All of This Type" selects those with the same extension, or every folder. Neither selects more than 50,000 files: with more, nothing is selected and the status bar says so. Open, Cut, Copy, Copy Names, Copy Full Paths, Move to Trash and Properties then work on all of them; the menu shows how many. Scripts get all of them too. The other commands are for the file that was clicked.

- "Open With" lists the programs that `gio mime` knows for the file's type, the default one first. "Other Application…" opens the desktop's own dialog, through xdg-desktop-portal.
- "Scripts" has the user's Nautilus scripts, from `~/.local/share/nautilus/scripts`. It is only there if that folder has any that can be run. They get the same arguments and `NAUTILUS_SCRIPT_…` variables as in Nautilus, except `NAUTILUS_SCRIPT_WINDOW_GEOMETRY`.
- On Wayland the menu is a popup of its own (`WindowKind::AnchoredPopup`). GPUI has none on X11, so there it is drawn inside the window.
- "Open Folder" goes through the desktop portal to `ShowItems` of `org.freedesktop.FileManager1`, because GPUI then gets the activation token that brings the file manager to the front. For programs and scripts, `crates/grackle/src/activation.rs` gets one. "Properties" asks the file manager directly.
- "Open in Terminal" uses `xdg-terminal-exec` if it is installed, or else a common terminal.
- "Move to Trash" runs `gio`, which is part of GLib. Pasting and deleting for good run `cp` and `rm`. Deleting doesn't go into other disks that are mounted in a folder.
- The clipboard is served by a small `grackle --serve-clipboard` process, so that it still works after Grackle quits. It ends when something else is copied. On GNOME it needs XWayland.

## Installing

On Arch Linux and systems based on it, this builds a package with the window, its menu entry and icon, and the daemon:

```sh
scripts/build-arch-package.sh
```

[docs/install.md](docs/install.md) says how to install it, how to start the daemon, and how to install Grackle by hand on other systems.

## Layout

| Path | What |
|---|---|
| `crates/grackle/` | the window |
| `crates/grackle-cli/` | a command-line client, not written yet |
| `crates/grackle-indexd/` | the daemon |
| `crates/grackle-index/` | the index, the query language and the message types |
| `packaging/` | what is installed beside the programs: the icon in all sizes, the menu entry, the daemon's systemd unit and excludes, and the licences of the libraries |
| `packaging/arch/` | the Arch package |
| `scripts/build-arch-package.sh` | builds the Arch package |
| `crates/showcase/` | the themes, as a library of its own that other programs can use, and `cargo xtask themes`, which makes them from Gogh's |
| `docs/protocol.md` | how a client talks to the daemon |
| `docs/install.md` | how to install Grackle |
| `docs/shortcuts.md` | the keys, compared with Everything 1.5 |
| `docs/preferences.md` | the preferences, with Everything's names for them |
| `docs/insights.md` | what was learned about the desktops, GPUI and the libraries |
| `DIVERGENCE.md` | how the daemon differs from Kestrel's, and how to take over fixes |
| `progress.md` | what has been done so far, and why |
| `everything/` | reference screenshots, not in git |

## Testing

```sh
cargo test --workspace
cargo clippy --workspace --all-targets
cargo deny check
```

The tests start daemons of their own, without root, each with one folder of made-up files. They don't touch an installed one. `cargo deny` is a separate program: `cargo install --locked cargo-deny`.

## Licence

Grackle is licensed under either the [MIT License](LICENSE-MIT) or the [Apache License 2.0](LICENSE-APACHE), at your option. [ATTRIBUTION.md](ATTRIBUTION.md) says what comes from other projects.
