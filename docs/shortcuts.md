# Keyboard shortcuts

The keys that Grackle has, or should get, to work like Everything 1.5. The README lists only those that work today.

The source is the list of default keys for 1.5 in the voidtools forum. That list only has names, no explanations. Where this document had to guess what a key does, it says so.

The State column says how far Grackle is:

- **Done**: works like this today.
- **Partly**: works, with the difference that is mentioned.
- **Perhaps later**: does nothing today.

A number leads to [Decisions](#decisions).

## In the whole window

| Key | What it does | State |
|---|---|---|
| Ctrl+E, Ctrl+L | goes to the search entry and selects its text | Done. Everything also has Alt+D for this: [decision 8](#decisions) |
| Ctrl+F | the same, until there is something to find within the results | Done: [decision 3](#decisions) |
| F6, Shift+F6 | goes to the next or previous part of the window | Done. There are only two parts, so it does the same as Tab |
| Tab, Shift+Tab | switches between the search entry and the results | Done. Not in the 1.5 list |
| Esc | closes the window | Done. It closes an open list or menu first. It clears the search instead if Exit on Escape is off |
| Ctrl+W | closes the window | Done |
| Ctrl+Shift+Q | quits, with all windows | Done, like Ctrl+Q: [decision 4](#decisions) |
| Ctrl+N | opens a new window | Done |
| F5, Ctrl+R | reads the results again | Done. Ctrl+R is Grackle's own, as in browsers |
| F11 | switches full screen on or off | Done |
| Alt+U | corrects a theme's colours where they are hard to see, or no longer | Done. Grackle's own |
| Alt+C | matches case, or no longer | Done. Grackle's own: [decision 8](#decisions) |
| Alt+R | searches with regular expressions, or no longer | Done. Grackle's own: [decision 8](#decisions) |
| Alt+D | matches diacritics, so that `e` and `é` differ, or no longer | Done. Grackle's own: [decision 8](#decisions) |
| Alt+P | matches the whole path, or no longer | Done. Grackle's own: [decision 9](#decisions) |
| Alt+W | matches whole words only, or no longer | Done. Grackle's own: [decision 8](#decisions) |
| Ctrl+H | shows hidden files, or no longer | Done, as in file managers. In Everything it opens the search history |
| Ctrl+, | opens the preferences | Done. Everything has Ctrl+P |

## In the search entry

| Key | What it does | State |
|---|---|---|
| Enter | goes to the results and selects the first one | Done: [decision 1](#decisions) |
| Up, Down, Page Up, Page Down, also with Shift, Ctrl or both | goes to the results, and does there what it always does | Done: [decision 2](#decisions) |
| Alt+Up, Alt+Down | shows the recent searches | Done, but the history is off by default |
| Ctrl+Space | lists the recent searches that have the typed text in them | Done, but the history is off by default |
| Ctrl+Backspace | deletes the word before the cursor | Done |
| Ctrl+Shift+V | pastes with spaces instead of punctuation (a guess), so that a file name becomes separate words | Done |
| Ctrl+Alt+Space | types a space that is searched for (a guess), not one that separates two words | Done. Grackle puts it in quotes |

The usual keys for editing text stay, although the 1.5 list leaves them out: Left, Right, Home and End, with Ctrl for words and Shift to select; Delete, Ctrl+Delete, Ctrl+A, Ctrl+X, Ctrl+C and Ctrl+V. Ctrl+Z and Ctrl+Y undo and redo in the text, and Ctrl+Insert, Shift+Insert and Shift+Delete copy, paste and cut. All of these work in the entry for a new name too.

A double click selects a word, and a triple click selects everything.

## In the results

### Moving and selecting

"The focused row" is where the keyboard is. It has a dotted frame, and can be another row than the selected ones. Everything also has a focused column; Grackle leaves that out.

| Key | What it does | State |
|---|---|---|
| Up, Down, Page Up, Page Down, Home, End | moves, and selects that row | Done |
| Shift + these keys | selects everything from where it began | Done: at most 50,000 |
| Ctrl + these keys | moves the focused row only, and leaves the selection alone | Done |
| Ctrl+Shift + these keys | the same, and keeps what was selected before | Done |
| Space | selects the focused row, and keeps what was selected before | Done. In Grackle it also takes a selected row out of the selection, because there is no empty place to click on for that |
| Ctrl+Space | selects the focused row, or takes it out of the selection | Done |
| Ctrl+A | selects all results | Partly: at most 50,000 |
| F4, Shift+F4 | goes to the next or previous selected row | Done |
| Any character | jumps to the result that starts with what is typed | Perhaps later: [decision 5](#decisions) |

The mouse does the same: Shift+click extends the selection, Ctrl+click selects one more row or one less, and Ctrl+Shift+click extends it and keeps what was selected before. A click alone selects only that row, or opens the file if KDE is set to a single click. The status bar says "2 items selected" and so on, and nothing for one. At the right it shows the size of what is selected, or of all results.

### Files

| Key | What it does | State |
|---|---|---|
| Enter | opens the selected files | Done: asks first if they are more than 10 |
| Ctrl+Enter | shows the selected file in the file manager | Done |
| Alt+Enter | shows the properties of the selected files | Done |
| F2 | renames the focused file | Done |
| Delete | moves the selected files to the trash | Done |
| Shift+Delete | deletes the selected files for good | Done: [decision 6](#decisions) |
| Ctrl+C, Ctrl+Insert | copies the selected files | Done |
| Ctrl+X | cuts the selected files | Done |
| Ctrl+V, Shift+Insert | pastes files into the selected folder | Done |
| Ctrl+Shift+C | copies the full paths | Done |
| Ctrl+Z | undoes the last change to files | Done: [decision 7](#decisions) |
| Ctrl+Y | does it again | Done: [decision 7](#decisions) |
| Shift+F10 | opens the context menu, like the Menu key | Done, also in the search entry |

## Decisions

1. **Enter in the search entry** goes to the first result. It also saves the search in the history, if that is on, and starts a `content:` search that still waits. F5 and Ctrl+R repeat a search.
2. **Up, Down, Page Up and Page Down in the search entry** are for the results, as in Everything. They used to step through older searches; Alt+Up and Alt+Down open the list of those. The 1.5 list doesn't say whether the focus moves along. In Grackle it does, so that Delete, Ctrl+C and the other file keys then work.
3. **Ctrl+F** goes to the search entry, as it did in 1.4. In 1.5 it finds something within the results, with F3 and Shift+F3 for the next and previous match. Grackle has no such thing.
4. **Quit** is both Ctrl+Shift+Q, as in 1.5, and Ctrl+Q, as in most programs on Linux.
5. **Jumping to a name by typing** comes later, if at all. The daemon would have to find the row, which it can't do today.
6. **Shift+Delete** always asks first, and says how many files.
7. **Undo and redo** are for the trash, renaming and pasting only. Everything's Alt+Backspace for undo is left out, because it is an odd key for it. What Shift+Delete deleted can't come back. Undoing a pasted copy moves the copy to the trash, so that nothing is lost if it was changed in the meantime.
8. **The five ways to match** have Alt+C for case, Alt+D for diacritics, Alt+P for the path, Alt+W for whole words and Alt+R for regular expressions. Everything 1.5 has no keys for them, and in 1.4 they were Ctrl+I, Ctrl+M, Ctrl+U, Ctrl+B and Ctrl+R. In Everything, Alt+D goes to the search entry; Grackle has Ctrl+E, Ctrl+L and Ctrl+F for that. They are in the menu beside the search entry too.
9. **Alt+P** matches the path. In Everything it shows the preview, which Grackle doesn't have. The corrections of a theme's colours had this key first, and have Alt+U now.

## Changed since 1.4

The manual on the website is still for 1.4. In the 1.5 list:

- Ctrl+I, Ctrl+B, Ctrl+M and Ctrl+R no longer switch matching of case, whole words, accents and regular expressions. Those have no keys any more. Grackle has its own, and Ctrl+R searches again: [decision 8](#decisions). Ctrl+B now selects a bookmark.
- Ctrl+E now goes to the search entry. Reading sizes and dates again is Ctrl+Shift+E.
- F3 no longer goes to the search entry.

## Left out

Grackle doesn't have these features, or not yet:

- Ctrl+J: run history
- F1, Ctrl+F1: help and About. About is in the menu beside the search entry
- Ctrl+Num + and Ctrl+Shift+Num +: fit the columns
- Alt+1 to Alt+4: window sizes
- Alt+P (something else in Grackle: [decision 9](#decisions)), Ctrl+Shift+1 to 3 and 6, Ctrl+Shift+= and Ctrl+Shift+-: preview and thumbnails
- Ctrl+=, Ctrl+-, Ctrl+0: zoom
- Ctrl+1 to Ctrl+9: sorting
- Ctrl+K, Ctrl+Shift+K, Ctrl+[ and Ctrl+]: filters
- Ctrl+B, Ctrl+D, Ctrl+Shift+B: bookmarks
- Ctrl+O, Ctrl+S: file lists and export
- Ctrl+P: options. It is Ctrl+, in Grackle
- Alt+Home, Alt+Left, Alt+Right and the browser keys: home search, previous and next search
- Ctrl+H (something else in Grackle), Ctrl+Shift+H: search history. Alt+Down shows it
- Ctrl+Shift+J, Ctrl+~: debug console

New in the 1.5 list, or without a use in Grackle, and left out as well:

- F3, Shift+F3: find the next or previous match, see decision 3
- Ctrl+G, Ctrl+Shift+F: Go To, and Find and Select
- Ctrl+Shift+Z: the undo history
- Ctrl+Shift+U: the index journal
- Ctrl+Shift+E: reads extended information. Grackle's sizes and dates come from the index, or are read for the rows on screen
- Left and Right in the results, also with Shift, Ctrl or both: scroll sideways and move between thumbnails. Grackle's columns fit the window unless they are made wider, and then the mouse scrolls them

A key that opens Grackle from anywhere is set in the desktop's own settings.
