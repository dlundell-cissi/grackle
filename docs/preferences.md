# Preferences

The preferences that Grackle has today, as the basis for a Preferences window. Each one has the name that Everything uses in its `Everything.ini`, if there is one, and what it does in Grackle.

The names come from voidtools' [INI page](https://www.voidtools.com/support/everything/ini/) and the list of new 1.5 settings in its forum. Where neither has a name for something, this document says so.

## Overview

| Preference | Everything's name | Name in Grackle | Default | Where it is today |
|---|---|---|---|---|
| [Theme](#theme) | `theme`, with other values | `theme` | `"System"` | `state.toml`, Alt+T |
| [Icon theme](#icon-theme) | none | `icon_theme` | `"Default"` | `state.toml`, Alt+I |
| [Font](#font) | `font` | `font` | the desktop's | `config.toml`, Alt+F |
| [Font size](#font-size) | `font_size`, in pixels | `font_size`, in points | the desktop's | `config.toml`, Alt+F |
| [High contrast](#high-contrast) | none | `high_contrast` | the desktop's | `config.toml`, Alt+C |
| [Open with a single click](#open-with-a-single-click) | `single_click_open` | `single_click_open` | `0` | only in the code |
| [Folders first](#folders-first) | `folders_first` | `folders_first` | `0` | only in the code |
| [Natural sort](#natural-sort) | none | `natural_sort` | `true` | only in the code |
| [Search history](#search-history) | `search_history_enabled` | `keep_history` | `false` | only in the code |
| [Esc closes the window](#esc-closes-the-window) | `esc_action`, with other values | `esc_closes` | `true` | only in the code |

"Only in the code" means a value in `crates/grackle/src/settings.rs`: it isn't read from a file, and changing it takes a new build. `config.toml` is in `$XDG_CONFIG_HOME/grackle`, and `state.toml` in `$XDG_STATE_HOME/grackle`.

## Appearance

### Theme

The colours of the window. `"System"` has the desktop's colours and changes with them. Any other value is the name of a theme in the Alt+T list, such as `"Dracula"`.

Everything's `theme` is a number: 0 the system's, 1 light, 2 dark. The name fits, but Grackle needs the names of its themes as values.

### Icon theme

The icons of files and folders. `"Default"` is Grackle's own icons, and `"System"` is the icon theme of KDE or GNOME. Any other value is the folder name of an installed icon theme.

Everything has no choice of icon themes. Its `icons` is something else: whether files get their own icons or only the standard ones for files and folders.

### Font

The font family of the whole window, such as `"Noto Sans"`. Without it, or if it is empty, it is the desktop's font, and changes with it. That is also used if the font isn't installed.

Everything's `font` works the same way: empty is the default font.

### Font size

The size of the text, from 1 to 100; decimals are allowed. Without it, it is the desktop's size, and changes with it.

Everything counts in pixels, Grackle in points like GNOME and KDE. 1 point is 96/72 pixels, so a number from an `Everything.ini` gives larger text in Grackle.

### High contrast

Makes text, lines, icons and the selection stronger, in every theme. `true` is on and `false` is off. Without it, Grackle does what the desktop asks for, and it is off if the desktop has no such setting.

Everything has no name for it.

## Results

### Open with a single click

What opens a file or folder in the results. The numbers are Everything's:

| Value | What it does |
|---|---|
| `0` | as KDE is set; elsewhere a double click |
| `1` | a single click |
| `2` | a double click |

With a single click, Ctrl+click and Shift+click still only select.

### Folders first

When folders come before files. The numbers are Everything's:

| Value | What it does |
|---|---|
| `0` | when the order is ascending |
| `1` | always |
| `2` | never |
| `3` | when the order is descending |

Sorted by path, this holds within each folder. The daemon does the sorting, so a change shows only after a new search.

### Natural sort

Numbers in names are sorted as numbers: `3.mp3`, `20.mp3`, `100.mp3`. With `false` they are compared character by character: `100.mp3`, `20.mp3`, `3.mp3`. The daemon does this too, so a change shows only after a new search.

The pages have no name for it.

## Search

### Search history

Remembers the last 10 searches, for the list at the search entry. It is off by default, because searches can be private; it is off by default in Everything too.

Turning it off has to delete the searches that were saved. Today that happens when Grackle starts, so the window has to call `Store::delete_history` itself. Everything's name is `search_history_enabled`, with 1 for on and 0 for off.

### Esc closes the window

With `true`, Esc closes the window. With `false`, it clears the search. In both cases it first closes an open list or menu.

The closest name in Everything is `esc_action`, which says what Esc does: 0 nothing, 1 "cancel action", the default. It has no value for clearing the search, and Grackle has none for doing nothing.

## To decide before the window

1. **Two names differ from Everything's.** `keep_history` could become `search_history_enabled`. That is easy now, because it isn't in any file yet. `esc_closes` could become `esc_action`, but then it needs values of Grackle's own.
2. **Three have no name in Everything**: `icon_theme`, `high_contrast` and `natural_sort`. They can keep the names they have.
3. **The theme and the icon theme are in `state.toml`**, which isn't meant to be edited. As preferences they belong in `config.toml`; the choices that users have already made would have to move along.
4. **On and off** are `true` and `false` in Grackle, and 1 and 0 in Everything.
