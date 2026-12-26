# Preferences

The preferences that Grackle has. Each one has the name that Everything uses in its `Everything.ini`, if there is one, and what it does in Grackle.

The names come from voidtools' [INI page](https://www.voidtools.com/support/everything/ini/) and the list of new 1.5 settings in its forum. Where neither has a name for something, this document says so.

## Overview

| Preference | Everything's name | Name in Grackle | Default | Where to change it |
|---|---|---|---|---|
| [Theme](#theme) | `theme`, with other values | `theme` | `"System"` | the dialog |
| [Icon theme](#icon-theme) | none | `icon_theme` | `"Default"` | the dialog |
| [Style](#style) | `theme`, 1 and 2 | `style` | the desktop's | the dialog |
| [Time format](#time-format) | none | `time_format` | the desktop's | the dialog |
| [Font](#font) | `font` | `font` | the desktop's | the dialog |
| [Font size](#font-size) | `font_size`, in pixels | `font_size`, in points | the desktop's | the dialog |
| [Correct colours](#correct-colours) | none | `correct_colors` | `false` | Alt+U |
| [Folders first](#folders-first) | `folders_first`, with other values | `folders_first` | `true` | the dialog |
| [Natural sort](#natural-sort) | none | `natural_sort` | `true` | the dialog |
| [Hidden files](#hidden-files) | none | `show_hidden_files` | `true` | the dialog, Ctrl+H |
| [Match case](#match-case) | `match_case` | `match_case` | `false` | Alt+C, the menu |
| [Match regex](#match-regex) | `match_regex` | `match_regex` | `false` | Alt+R, the menu |
| [Match diacritics](#match-diacritics) | `match_diacritics` | `match_diacritics` | `false` | Alt+D, the menu |
| [Match path](#match-path) | `match_path` | `match_path` | `false` | Alt+P, the menu |
| [Match whole words](#match-whole-words) | `match_whole_word` | `match_whole_words` | `false` | Alt+W, the menu |
| [Search history](#search-history) | `search_history_enabled` | `search_history_enabled` | `false` | the dialog |
| [Esc closes the window](#esc-closes-the-window) | `esc_action`, with other values | `esc_closes` | `true` | the dialog |

The dialog is Preferences, on Ctrl+, and in the menu (`preferences.rs`). All are saved in `config.toml`, which is in `$XDG_CONFIG_HOME/grackle`, by default `~/.config/grackle`. A preference that has its default there isn't in the file, except where someone wrote it.

## Appearance

### Theme

The colours of the window. `"System"` has the desktop's colours and changes with them. Any other value is the name of a theme in the list, such as `"Dracula"`. One with a light and a dark style has one name for both, such as `"Gruvbox"`. A name that isn't there means System.

Everything's `theme` is a number: 0 the system's, 1 light, 2 dark. The name fits, but Grackle needs the names of its themes as values.

### Style

Whether a theme that can be both is light or dark: `"Light"` or `"Dark"`. Without it, it is as in the desktop. That goes for System and the themes of gpui-kit that have two styles, such as Gruvbox.

With System, the accent colour stays the desktop's. If KDE's colour scheme isn't as light or dark as that, Breeze's colours are used.

The other themes have only one style. The dialog then shows which, dimmed, and what was chosen stays saved.

### Time format

`"24h"` is `18:30`, and `"12h"` is `6:30 PM`. Without it, it is GNOME's own setting there, and elsewhere what the language settings (`LC_TIME`) say. The date is always written like `2026-10-25`.

The pages have no name for it.

### Icon theme

The icons of files and folders. `"None"` is no icons, called No Icons in the list. `"Default"` is Grackle's own icons, and `"System"` is the icon theme of KDE or GNOME. Any other value is the folder name of an installed icon theme.

Everything has no choice of icon themes. Its `icons` is something else: whether files get their own icons or only the standard ones for files and folders.

### Font

The font family of the whole window, such as `"Noto Sans"`. Without it, or if it is empty, it is the desktop's font, and changes with it. That is also used if the font isn't installed.

Everything's `font` works the same way: empty is the default font.

### Font size

The size of the text, from 1 to 100; decimals are allowed. Without it, it is the desktop's size, and changes with it.

Everything counts in pixels, Grackle in points like GNOME and KDE. 1 point is 96/72 pixels, so a number from an `Everything.ini` gives larger text in Grackle.

### Correct colours

With `false`, a theme's colours are as in its file. With `true`, they are changed where they would be hard to see. Alt+U switches it for all windows. It makes no difference to System or with high contrast.

Everything has no name for it.

## Results

### Folders first

With `true`, folders come before files, also when the order is descending. With `false`, they are mixed. Sorted by path, this holds within each folder. The daemon does the sorting, so a change searches again.

Everything has four values: 0 when ascending, 1 always, 2 never and 3 when descending. Grackle's `true` and `false` are its 1 and 2.

### Natural sort

Numbers in names are sorted as numbers: `3.mp3`, `20.mp3`, `100.mp3`. With `false` they are compared character by character: `100.mp3`, `20.mp3`, `3.mp3`. The daemon does this too.

The pages have no name for it.

### Hidden files

With `false`, files whose name begins with a dot are left out, and so is everything in folders whose name does. Ctrl+H switches it for all windows. The daemon leaves them out, so the number of results is right.

Everything has no such preference in the pages: Windows marks hidden files in another way.

## Search

### Match case

With `true`, upper and lower case are different, also in `content:`. Each window has its own, which Alt+C and the menu beside the search entry switch; the file has the last choice, for new windows.

Everything remembers it too, as 1 or 0.

### Match regex

With `true`, each word of the search is a regular expression. Alt+R switches it, and it is remembered like Match case.

### Match diacritics

With `true`, `e` and `é` are different. With `false`, each finds the other, in names and paths. Alt+D switches it, and it is remembered like Match case.

It is off by default in Everything too.

### Match path

With `true`, every word is looked for in the whole path, and not only in the name. Alt+P and the menu switch it, and it is remembered like Match case.

### Match whole words

With `true`, `rep` doesn't find `report`. Alt+W and the menu switch it, and it is remembered like Match case.

### Search history

Remembers the last 10 searches, for the list at the search entry. It is off by default, because searches can be private; it is off by default in Everything too.

Turning it off deletes the searches that were saved. If the file is changed by hand, that happens when Grackle starts. Everything has 1 for on and 0 for off.

### Esc closes the window

With `true`, Esc closes the window. With `false`, it clears the search. In both cases it first closes an open list or menu.

The closest name in Everything is `esc_action`, which says what Esc does: 0 nothing, 1 "cancel action", the default. It has no value for clearing the search, and Grackle has none for doing nothing.

## Decided

1. **Everything's name wins where it means the same**, so the search history is `search_history_enabled`. `esc_closes` keeps its own name, because the values of `esc_action` mean something else. `match_whole_words` is Daniel's choice, although Everything has `match_whole_word`.
2. **`icon_theme`, `correct_colors` and `natural_sort` keep their names**, since Everything has none for them.
3. **All preferences belong in `config.toml`**, also the themes.
4. **On and off are `true` and `false`**, as is usual in TOML, and not 1 and 0 as in Everything.
5. **There is no preference for opening with a single click.** Grackle always does what the desktop does: KDE's setting, and a double click elsewhere.
6. **What follows the desktop is called just System** in the lists, without what the desktop has.
7. **There is no preference for high contrast.** Grackle has it when the desktop asks for it.
8. **`folders_first` is only on or off**, although Everything has four values.
