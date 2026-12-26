# Progress

What has been done, oldest first. The newest step goes at the end.

## 2026-12-22

1. **The search window** (`a2f8367`). A slim window in the style of Everything, for the `kestrel-indexd` that is installed. It searches at every keystroke; only `content:` searches wait for a pause of 400 ms, because they read files. Results have sortable columns. The list keeps its own scroll position, because GPUI's pixels are too coarse for millions of rows. Kestrel is a submodule, and `docs/protocol.md` describes how to talk to the daemon.
2. **The desktop's look** (`c152490`). Light or dark style, accent colour and font come from xdg-desktop-portal and change live. There is a menu entry and an icon. Where the desktop doesn't decorate windows, as on GNOME, Grackle draws a title bar, shadow and edges.
3. **Esc and the clear button** (`effe93a`). Esc closes the window instead of clearing the search, and a button clears it. `src/settings.rs` can switch Esc back, for a later Preferences dialog.
4. **A system tray, removed again.** It was built and dropped the same day: Grackle starts fast enough without one.

## 2026-12-23

5. **The context menu** (`e465d53`). Open, Open With, Scripts, Copy, Cut, Move to Trash, Properties and more, with keys for the most common ones. It is a popup of its own on Wayland, and drawn in the window on X11. Programs get an activation token, so that they come to the front, and a helper process serves copied files.
6. **The path tooltip** (`9f9d2cf`). It shows a file's complete path, which the columns often cut off.
7. **Persistent state.** `state.toml` keeps the window's size, its place on X11, and the last 10 searches (`src/state.rs`, `src/place.rs`).
   - Every save starts from what the file has at that moment, so that two open windows don't undo each other's searches.
   - Up and Down in the search entry step through the history.
   - Ctrl+Shift+Delete clears the history and nothing else: it deletes no file, not even a broken one that was set aside. `keep_history` in `src/settings.rs` switches it off.
   - GPUI reports a Wayland screen with a fractional scale as too small, so the window is fitted to the screen with a corrected size, once it is open.
   - X11 window managers ignore the place a GPUI window asks for, so Grackle asks again when the window is there.
   - Tried in nested KDE sessions: Wayland at 100 % and 125 %, and X11 with two screens.
8. **Standard focus rules.** At first the entry always had the keyboard, and Up and Down served both the results and the history. That was hard to predict, so now the entry and the results are two controls.
   - Tab, Shift+Tab or a click moves the focus, and the focused one has a frame in the accent colour. The frame is drawn over the rows, so nothing moves.
   - Keys go to the focused control only. Delete, Ctrl+C and the other file commands need the focus on the results, so they can't hit a file while someone edits the search. Enter in the entry always searches.
   - Tab to the results selects the first visible row if none is selected. Tab to the entry selects its text.
9. **GNOME.** Tried in GNOME Shell 51.2 without a screen (`gnome-shell --headless`), on Wayland and X11: focus, history, clearing, size, place and a broken file. GNOME maximizes a window that opens larger than the screen, and Grackle then kept the impossible size in `state.toml`; now it saves one that fits.
10. **Dragging the scrollbar outside the window.** The list stopped moving when the pointer left the window, because GPUI calls an element's `on_mouse_move` only while the pointer is over that element. The desktop still sends the movements, so the scrollbar now listens on the window itself, until the button is released. The thumb also gets its normal colour back at the release, not at the next movement. Tried in nested KDE and GNOME sessions, on Wayland and X11, on all four sides of the window.
11. **Selecting text outside the search entry.** The same fault and the same cure as in step 10: the selection stopped at the entry's edge, and now follows the mouse anywhere until the button is released. Tried in the same four sessions.
12. **A hint and a magnifier in the search entry.** An empty entry without the focus shows "Search..." in dimmed text, so that it is clear what it is for. The magnifier at the left is always there. It is part of the entry, so a click on it focuses the entry, and a long query is cut off beside it instead of scrolling over it. Tried in nested sessions: KDE on X11 and GNOME on Wayland.
13. **A context menu and primary selection in the search entry.** A right click, the Menu key or Shift+F10 gives Cut, Copy, Paste, Delete and Select All, with their keys at the right as in the results menu. It is the same menu code, so it is a popup on Wayland and drawn in the window on X11.
   - Items that would do nothing are dimmed, and the arrow keys skip them.
   - Text selected with the mouse, the keys or Select All becomes the primary selection, and a middle click in the entry pastes it where the mouse is. A drag sets it only when it ends. Tab also selects the text, but leaves the primary selection alone, because the user didn't ask to select anything.
   - The menu's popup takes the keyboard from the window, which used to count as leaving the entry. It doesn't save the search now, so half-typed searches stay out of the history.
   - Known fault, in both menus: on GNOME with Wayland, a quick Shift+F10 opens nothing. GPUI takes about 200 ms to show a popup, and GNOME refuses it if both keys are up by then. The Menu key works.
   - Tried in nested KDE and GNOME sessions, on Wayland and X11, with two Grackle windows and `wl-paste` or `xclip` as the other program.
14. **Select All in the results.** The menu has it above "Select All of This Type", and Ctrl+A does the same when the results have the focus. In the search entry, Ctrl+A still selects the text.
   - The daemon looks the files up, because only the pages that were on screen are loaded. The limit is the same 50,000 files as for one type. With more, nothing is selected and the status bar says so, because a command on only a part of them would be a trap.
   - The answer takes a moment, so a file command that is pressed before it is there now waits for it. Otherwise a quick Ctrl+A, Ctrl+C would copy one file. This goes for "Select All of This Type" too.
   - Tried with 1,200 and 60,000 made-up results in nested KDE and GNOME sessions, on Wayland and X11.
15. **A list of recent searches.** An arrow at the right end of the search entry opens the history below it, as in Everything; Alt+Down and Alt+Up do the same. Up and Down choose one and Enter or a click searches for it at once, which also makes it the newest.
   - The list is drawn in the window, not in a popup like the menus. A popup takes the keyboard, and here one should be able to type on. It also avoids the fault with quick keys on GNOME (step 13).
   - While the list is open, Up and Down move in it and leave the entry alone. Esc closes only the list. Typing, Tab and a click elsewhere close it too, and that click does nothing else.
   - Text that was typed but not searched for is dropped when a recent search is chosen, so that half-typed searches stay out of the history.
   - The arrow is dimmed without a history, and gone when `keep_history` is off.
   - GPUI reports a lost focus while it draws, and ignores a request to draw again that is made then. The list is therefore closed just after, or it would stay on screen after Tab.
   - Tried with made-up searches in nested sessions: KDE on X11 and GNOME on Wayland.
16. **Decimal sizes.** 1 KB is now 1000 bytes, both in the sizes that are shown and in `size:` filters.
   - The daemon counts in 1024s, but also takes plain bytes. `src/units.rs` therefore turns `size:>1mb` into `size:>1000000` just before a search is sent. That needs no daemon of our own; forking Kestrel is left for when larger changes are wanted.
   - The entry, the history and the daemon's error messages keep what was typed.
   - It splits a search into terms as the daemon does, so text in `content:` or in an unknown modifier is left alone. A test runs the results through the daemon's own parser.
   - Named sizes such as `size:large` still have the daemon's binary limits.
17. **A column menu, and more columns.** A right click on the headers shows or hides columns. Extension, Type, Date Created and Date Accessed are new; the ones that were there are still the default (`src/columns.rs`).
   - The choice is in `state.toml`. A window changes only the column that was picked, so two open windows don't undo each other's choices.
   - The daemon keeps the created and accessed dates, but doesn't send them and can't sort by them. Grackle reads them from the disk, only for the rows on screen and outside the UI thread. It reads one batch at a time, so that a network share that hangs can't take the threads that searches need.
   - A click on those two headers says in the status bar that the daemon can't sort by them. Sorting only the rows that are loaded would show a wrong order.
   - Hiding the sorted column sorts by name, because nothing would show the order otherwise.
   - The menu keeps half-typed searches out of the history, as the entry's menu does, and gives the focus back to where it was.
   - Tried with made-up files in nested sessions: KDE on X11 and GNOME on Wayland.

18. **Kestrel's daemon and index, with their history.** Grackle is to have a daemon of its own, so that it doesn't depend on the Kestrel project. This step only brings the code in; nothing uses it yet.
   - The base is Kestrel 0.9.43, `caec5b7cbc59d9fd83b85d61f63ceebc9dffdee2`.
   - Kestrel's whole history is merged with its original commits, so that the hashes are the same as upstream's and later fixes can be cherry-picked. One commit on top of it moves the files into place, unchanged, and leaves out the rest. It comes before the merge, because `git log --follow` doesn't see a file that is moved in a merge.

19. **A daemon of our own.** Grackle is now a Cargo workspace with the window, the daemon, the index and an empty command-line client, and no longer needs Kestrel. The submodule is gone.
   - The daemon has its own names for everything on the system: program, service, socket, saved index, settings and variables. It can run beside Kestrel's. [DIVERGENCE.md](DIVERGENCE.md) lists the differences and the features that could be removed.
   - The window talks to `/run/grackle/sock`, so the daemon has to be installed first ([docs/install.md](docs/install.md)).
   - The licence is now MIT OR Apache-2.0 instead of GPL-3, the same as Kestrel's. Only the search entry differs: it is adapted from a GPUI example, which is Apache-2.0 only. A comparison with the seven files of Zed's editor that are closest to what Grackle does, which are GPL, found no copied code. [ATTRIBUTION.md](ATTRIBUTION.md) has the details.
   - `cargo deny` checks the licences of the dependencies, and known faults in them. `serde_json` was updated because of three of those.
   - New tests start the real daemon without root and search it, both with the window's client and with plain requests.
   - Tried as an installed service, with 2.5 million files: creating, changing, renaming and deleting files shows up in searches at once, `content:` works, and other users' files stay hidden. The scripted tests don't cover live updates, because those need root.
   - Timeshift snapshots on a second disk made the first index ten times too large for the service's memory limit. `docs/install.md` now says to exclude them.
20. **A smaller daemon.** The HTTP interface and the helper that adds network shares are gone, about 490 lines that ran as root. The installed service couldn't use the first, and nothing in Grackle called the second. Indexing the shares in `/etc/fstab` and `content:` stay.
   - The daemon now refuses options that it doesn't know. It used to ignore them, so an old `--add-share` would have started a second daemon in place of the running one.

## 2026-12-24

21. **Best Match, share status and colour tags removed from the daemon.** It should be as slim as possible, because it runs as root, and the window used none of the three.
   - Gone are the sort order `relevance` with its `prefer` field, the `shares` request, and `tag:`. Network shares are still indexed, and a typed file type still comes first in the results.
   - Scanning now makes one system call less for every file, because it no longer looks for tags.
   - The saved index has a new version without tags. At the first start after the upgrade the old one is ignored, so searching has to wait for the scan.
   - `tag:red` is now ordinary text, as every unknown modifier is.
22. **The daemon withstands hostile local users.** A review found ways for any local user to stop or block it, and to see names of other users' files. `content:` and `regex:` stay, so they got limits instead of being removed. `DIVERGENCE.md` lists the changes under Security, and `docs/protocol.md` has the limits.
   - A search no longer holds the index while it reads files or while a client reads the answer, so one slow search doesn't stop the others.
   - Files and folders are opened without following links. Staying on one disk is checked by its device number, not with `RESOLVE_NO_XDEV`: the service's own `ProtectHome=` puts a second mount on `/home`, which that flag would have shut out.
   - Tried on a private copy with 300,000 files and several users in a namespace of their own. Searches took about as long as before. Live updates were not tried, because they need root.
   - Not solved: moving a very large folder still blocks searches while it is listed again.
23. **`content:` moved to the window, and back.** The window read the files itself for a while, so that the daemon didn't have to. But then the daemon answers one half of a search and the window the other, and `report|content:text` can't work. That change is reverted.
24. **`content:` is read by a helper process with the rights of the user who asks.** The daemon runs as root and must not read what is in files, but it has to evaluate the whole search. So it starts a helper that becomes the user first, and only hears from it which files have the text (`crates/grackle-indexd/src/helper.rs`). `DIVERGENCE.md` describes it under Security.
   - The helper is the same program with the option `--read-files`, started anew instead of forked. So it doesn't have the index in memory, and nothing more has to be installed.
   - Who asks and the texts go through the pipe too, because every user can read the command line of a process.
   - The limits are written directly with the kernel's interfaces, without `bubblewrap` or new dependencies. They are required: without Landlock, `content:` is an error.
   - If the user ends the helper, the search is an error, so that half a result doesn't look complete.
   - The tests with several users run the daemon as root of a user namespace, and are skipped where that isn't possible. They fail, as they should, if the switch of user, the groups or the killing is taken out.
   - Tried on a private copy with 300,000 files and several users.
25. **`content:` searches finish in the installed service.** They never did: the service had no right to end a process of another user, so the daemon waited for its helper for good. Two of those took both of a user's places, and later searches waited for them.
   - The unit now has `CAP_KILL`. The daemon also closes the pipes before it waits, so the helper ends by itself when the unit is an old one.
   - The tests ran the daemon as a root without limits, which hid this. Those with several users now take the capabilities from the unit file itself.
26. **Searching through a linked folder.** `path:/home/me/Documents/` found nothing when `Documents` is a link, because the index has every file once, under its real path. The window now adds the real path just before a search is sent (`crates/grackle/src/links.rs`).
   - What was typed stays in the search as an alternative, because it can also be a part of other paths, such as those in a backup.
   - The window looks up the link, not the daemon. It does that with the user's own rights, and the daemon stays as it is.
   - Only links in the typed path count. `path:/home/me/` doesn't include a disk that a link in there leads to.
27. **A progress bar for `content:` searches**, at the right end of the status bar, like the one in Everything. Reading many files takes long, and "Searching…" didn't tell how long.
   - The daemon tells the window how far it is, if the window asks for it (`docs/protocol.md`, Progress). An older window or daemon works as before, without a bar.
   - A file counts by its size, plus a fixed amount for opening it. So the bar moves evenly through large files and through many small ones.
   - The daemon now finds all files that it has to read before it reads the first one. Before, it did that for one part of the index at a time, and so it didn't know how much was left.
28. **The keys of Everything 1.5**, the first part: the window, the search entry, and moving and selecting in the results. `docs/shortcuts.md` compares the two programs, and says what was decided and what is still to do. The keys that change files come next.
   - Enter, Up and Down in the search entry go to the results. Stepping through the history with Up and Down is gone; the list of recent searches stays, and Ctrl+Space shows those that match.
   - An Enter that comes before the answer waits for it, and is forgotten if one types on. Otherwise it would go to a file of the search before.
   - The row with the keyboard and the selected files are two things now, so that Ctrl can move without selecting. A command for one file takes the row with the keyboard only if that is selected.
   - Shift+End can select rows that were never loaded. The window gets them from the result that the daemon keeps on the connection, not with a new search, because rows could have moved in that.
   - Ctrl+N opens a window in the same process. Ctrl+W now closes one window, and Ctrl+Q all.
   - The focus has a dotted frame, also on a selected row, and that row is a little lighter, as in Everything. Shift and Ctrl work with the mouse too. The status bar counts the selection only from two files.
   - The size in the status bar is that of the selected files, or of all results if nothing is selected. Folders don't count: the daemon only knows the size of their own inode. With only folders selected it is empty.
   - Rows reach to where the next one begins. GPUI rounds a height and a position apart from each other, so at a scale of 125% there was an unpainted line after every fourth row, which showed in a selection.
   - Space also takes a row out of the selection. In Everything one clicks beside the columns to select nothing, but in Grackle the columns fill the window.
   - The accent frames around the search entry and the results are gone, as a try. The selection is brighter instead while the results have the focus, and dimmer than before while the search entry has it. How much of the accent it uses follows from the contrast with the text, so a light accent gets less.
   - A click that moves the focus to the search entry selects its text, as Tab and Ctrl+F did already. Dragging still selects a part.
   - Tried in nested sessions: KDE on X11 and GNOME on Wayland.
29. **The keys that change files**, the second part of the keys of Everything 1.5.
   - Nothing is ever replaced. Renaming and moving use `renameat2` with `RENAME_NOREPLACE`, because a check beforehand could be too late. A copy is made under a hidden name in the folder and gets its own name when it is complete, so that a failed one leaves nothing behind.
   - F2 changes the name in the row, with the part before the extension selected. The row stays where it is until the next search. If another program's window comes to the front, the entry stays.
   - Shift+Delete always asks, and so does opening more than 10 files. The question is drawn in the window, and has the keyboard until it is answered.
   - Pasting reads what file managers write: `x-special/gnome-copied-files`, or else `text/uri-list` with KDE's mark for a cut. GPUI only gives text. As with copying, GNOME needs XWayland for it.
   - Enter, Alt+Enter, and Open and Properties in the menu are for all selected files now. The menu also has Rename.
   - Tried in nested sessions with made-up files: KDE on X11 and GNOME on Wayland. Reading the clipboard was tried in KDE on Wayland too.
30. **gpui-kit**, on the branch `gpui-kit`: components for GPUI that replace some of Grackle's own, one at a time. The colours, the font and the row height stay Grackle's (`apply_to_kit` in `theme.rs`).
   - Done: the question before Shift+Delete and before opening many files is its dialog. Its own buttons start on Cancel in 1.1.0, so Grackle brings its own, where Enter is a yes. An Enter that is still held down from before doesn't press it.
   - Each window now has gpui-kit's `Root` around it. It draws the shadow and the edges for resizing where the desktop doesn't, so those are gone from `frame.rs`. The title bar is still Grackle's.
   - Done: the search entry and the one for a new name are its text field. New with it are undo and redo in the text, and a blinking cursor. The text is only marked while the field, or its menu, has the keyboard.
   - `input.rs` adds what the field lacks: the primary selection with the middle click, selecting all with a click that gives it the focus, Ctrl+Shift+V and Ctrl+Alt+Space, and line breaks that become spaces when pasted.
   - The field has keys of its own for Tab, Ctrl+F, Enter and the arrows. Grackle binds those for the field by name (`SearchInput > Input`), so that its own win.
   - It reports a change for Delete at the end of the text too, so the window compares the text before it searches again.
   - Nothing from GPUI's `input` example is left, so all of Grackle is MIT OR Apache-2.0 again.
   - Done: the results are in its table (`table.rs`). New with it: the columns can be made wider and narrower, a double click on the edge undoes that, and the widths are remembered. When a column is resized, those to its left keep their width, because otherwise Name and Path would give way and the edge wouldn't follow the mouse.
   - The selection and its keys stay Grackle's, because the table has no focus apart from the selection. The context menu stays too: gpui-kit's can't reach outside the window with this GPUI.
   - The table only gets the rows in view, and the scroll position stays Grackle's. The table's own is a 32-bit number of pixels, and with two million rows that has steps of 4 pixels: the slow movement of a touchpad would be lost. The scroll bars are gpui-kit's.
   - The table spaces its rows by whole pixels of the screen, so Grackle rounds the row height too. At 125% a row is 31 pixels instead of 31 or 32, and there is no line between them to paint.
   - The table only draws the titles of the columns that were in view the last time. When a window was maximized, the last title was missing until the mouse moved, so Grackle draws once more when the width changes.
   - Done: the buttons in the entry and in the title bar (`button.rs`), and the tooltip with the path. They look as before, and the buttons have names for a screen reader now.
   - `cargo deny check` passes with gpui-kit. It warned about four yanked versions, from before gpui-kit: `serde`, `serde_core`, `serde_derive` and `pin-project-lite` are updated.
   - Grackle depends on gpui-kit alone, no longer on `gpui` as well. gpui-kit passes all of GPUI on as `gpui_kit::*`, so the two versions can't get out of step.
   - Stays Grackle's own: the menus and the list of recent searches, see above, and the title bar around its buttons. gpui-kit's title bar doesn't look like GNOME's.
   - Four small crates that come with it have licences that weren't on the list; see `deny.toml`.
   - The program grew from 36 to 40 MB.
   - Tried in nested sessions: KDE on X11, also at 125%, and GNOME on Wayland, with up to 2.4 million made-up results. In a debug build, GNOME closes the context menu at once if Shift+F10 is let go very quickly, because the menu isn't drawn yet. A release build is fast enough.
31. **Undo and redo for files** (`undo.rs`): Ctrl+Z and Ctrl+Y, for renaming, pasting and the trash. Everything's Alt+Backspace was taken out again: an odd key for undo.
   - Every change leaves the steps that take it back, and taking those gives the steps that do it again. There are only three kinds: move, move to the trash, and restore. None of them replaces or deletes a file.
   - `gio trash` doesn't tell where it puts a file, so Grackle compares the trash before and after. It restores by itself: `gio trash --restore` needs GVfs, which not every desktop runs. The entry in the trash has to be the same as then, because after emptying the trash another file can get the same name there.
   - A step that failed stays the next one to undo as long as it could still work, so that pressing the key again doesn't undo an older change. If the file is gone, it is dropped.
   - Undo waits for a change that is still under way, such as a large copy, and for one that waits itself until Ctrl+A has found all files. If nothing comes of that change, nothing older is undone instead. All windows share one history, of 100 changes, and it isn't saved.
   - Tried in nested sessions with made-up files: KDE on X11 and GNOME on Wayland. Not tried with a second disk, which has a trash of its own; only reading such a trash has a test.
32. **Folders before files and natural sort**, as in Everything.
   - The daemon does both, because only it has all results: the request fields `folders_first` and `natural`. The installed service has to be updated for them; an older one ignores the fields.
   - `folders_first` in `settings.rs` has Everything's four values, and its default: only when ascending. `natural_sort` is a name of Grackle's own, because Everything's documentation has none.
   - A whole system of options with a window was made too, and taken out again before it was committed: too much at once. It will be made anew, a few options at a time.
33. **Themes** (`theme.rs`, `theme_picker.rs`), with a dialog on Alt+T.
   - System is the default and looks as before. The others are gpui-kit's own, the 21 files from its repository and Dracula, 39 in all. They are compiled in, because the crate only has its default theme.
   - Themes set few colours and don't know about a sorted column or a focused row. So Grackle takes the main ones (background, title bar, text, border, main colour, blue, red, yellow) and mixes the rest. Text that is hard to read is moved towards black or white; a test checks every theme.
   - Dracula was converted by hand: Zed's themes have another format.
   - gpui-kit's own list of themes (`ThemeRegistry`) isn't used, because a change to it sets the default colours again.
   - The choice is in `state.toml`. The dialog doesn't dim the window, so that one sees the theme.
   - Tried in nested sessions, KDE on X11 and GNOME on Wayland.

## 2026-12-25

34. **`jiff` instead of `chrono`**, which is no longer maintained. The exception for it in `deny.toml` is gone. `gpui-kit` already uses the same version of `jiff`.
   - The date filters in the daemon and the dates in the window's columns work as before. Old and new code were compared in 524 time zones, with 98 million filters and 8 million dates to show.
   - The filters differ only for a day that begins just when the clocks change at midnight, which `chrono` got wrong. When the clocks go back over midnight, it began the day an hour late. When they go forward over it, it took 1970 as the day's beginning. Python's `zoneinfo` agrees with the new code in the first case, and a test covers the second. In Sweden the only such day was in 1916.
   - `jiff` ends with the year 9999, so the window shows no date for a file from after that. The filters still take `dm:9999-12-31`.
   - After a change of the computer's time zone, it can take 5 minutes until running programs notice.
35. **Newer `libc`, `rustix` and `toml`**: 0.2.192, 1.1.7 and 1.2.3, with the small crates that `toml` consists of. All other crates were checked too, and none needs replacing. `ashpd` and `x11rb` stay at 0.13 until GPUI moves to 0.14, because Grackle uses the same versions as GPUI.
36. **The desktop's font size, and a dialog for the font** (`theme.rs`, `font_picker.rs`, `settings.rs`).
   - Only the family of the desktop's font was used; the size was always 14 pixels. Now the size comes from the desktop too, and changes live. The usual 11 points are 14.7 pixels, so the text is a little larger than before. GNOME's Large Text counts as well.
   - Rows, icons, headers, menus, the bars and the usual widths of the columns grow with the font (`Sizes`). The letters stay between 8 and 32 pixels, or the title bar would be too low for them.
   - Alt+F opens the dialog, which works like the one for themes. The first row of both lists is System, the default.
   - The font is the first thing in a settings file, `$XDG_CONFIG_HOME/grackle/config.toml`. It is TOML, like `state.toml`; the names `font` and `font_size` are those of Everything 1.5. What is System isn't in the file. Everything counts pixels; Grackle counts points, because the desktops do. Saving changes only these two and keeps comments (`toml_edit`, which was in the build already), and a link to a file elsewhere stays a link.
   - A `config.toml` with a mistake is renamed to `config.broken.toml`, as with the state, and Grackle starts with the defaults. An older broken file isn't replaced; the new one gets a number, because the user wrote it. gpui-kit's alert dialog tells what is wrong, in which line, and the new name. A value that can't be used, such as a size of -3, only gets its default and a line in the log.
   - Tried in nested sessions, KDE on X11 and GNOME on Wayland, with a small settings portal in place of the desktop's own.
37. **The System theme has the desktop's own colours.** Before, only light or dark and the accent colour came from the desktop, and the rest was made up.
   - On KDE they are those of the colour scheme, which its portal tells. They change live when another scheme is chosen. A scheme counts as dark if its lists are, whatever else the desktop says. Without a chosen scheme they are Breeze's.
   - GNOME doesn't tell its colours, so libadwaita's are in the code, light and dark, with the accent colour from the portal. Other desktops with GNOME's settings get them too, because GTK programs look like that there.
   - Without either, System is the same as `gpui-kit`. The list on Alt+T shows it: System (KDE), System (GNOME) or System (gpui-kit).
   - All themes now go through the same few main colours (`Palette`), and what is hard to read is made stronger, also in a colour scheme.
   - Tried in nested sessions: KDE on X11 with its real portal and four settings of the scheme, GNOME on Wayland with a small portal in place of its own, and without a portal.
38. **Icon themes** (`icons.rs`, `picker.rs`). Until now there was one icon for folders and one for files.
   - A new installation starts with Default, Grackle's own icons. System is the icon theme of KDE or GNOME. Alt+I lists Default, System and all installed themes, with lines between the three. The choice is `icon_theme` in `state.toml`, next to `theme`. The dialog is the one for themes, which now takes either list.
   - Default has the icons and colours of rustyfiles, as asked for. It is also what System is without a desktop's theme. The icons are Lucide's, from the crate `gpui-icons`, which is made for the same GPUI as gpui-kit.
   - KDE's portal knows the icon theme but doesn't tell when it changes. Grackle listens to the signal `iconChanged` of KDE's own programs instead, and then asks the portal again.
   - The type of a file comes from its name, with the desktop's list (`/usr/share/mime`). Opening the files to find out would be too slow for a list.
   - KDE's icons name the colours of the colour scheme. Grackle puts its own in, or Breeze's folders would be black on a dark theme.
   - The search for icons is Grackle's own, and `freedesktop-icons` is gone: it reads the themes only once, so it can't follow a change, and it doesn't tell a theme's folder from its name. The menu Open With uses the same search.
   - An icon is drawn once for each kind, size and look. Finding those for 16 kinds took 0.2 to 15 ms, depending on the theme.
   - Tried in nested sessions: KDE on X11 with its real portal, GNOME on Wayland with a small portal in place of its own, and without a desktop's settings.
39. **A file for insights**, `docs/insights.md`, as asked for. It has what would cost time to find out again, such as that `gpui-icons` is bound to one version of GPUI. `CLAUDE.md` says to keep it up to date. The first entries are from the work so far.
40. **A single click opens files if KDE is set to that**, otherwise a double click, as before. It changes live.
   - With a single click, Ctrl+click and Shift+click still only select, a second click right after the first doesn't open the file again, and the click that ends a change of a name does nothing else.
   - `single_click_open` in `settings.rs` can overrule the desktop, with the name and the numbers of Everything 1.5. Nothing shows it yet; it is for the options window.
   - Only KDE has such a choice for all programs. GNOME's is an option of its file manager alone.
   - Tried in nested sessions: KDE on X11 with its real portal, changed while Grackle ran, and GNOME on Wayland.
41. **The search history is off by default**, to be safe: searches can be private. Nothing is saved, and the arrow in the search entry, Alt+Down and Ctrl+Space do nothing.
   - It is still in the code, behind `keep_history` in `settings.rs`. A way to switch it on comes with the options window.
   - The searches have a file of their own now, `history` beside `state.toml` (`searches.rs`). While the history is off, it is deleted at the start. `state.toml` is saved again without the searches that older versions put there.
   - The file is JSON with every bit turned over, so that nobody reads the searches in passing and no search in files finds them. A binary format alone would leave the text readable. It is no encryption; that would need a key from the desktop's keyring. Only the user can read the file.
   - A damaged history is not set aside, as a damaged `state.toml` is, because that would leave searches behind.
   - GNOME's setting to remember recent files is ignored on purpose.
42. **High contrast**, with a dialog on Alt+C: System, On and Off. System is the default, and is off where the desktop doesn't have the setting.
   - It makes the colours of any theme stronger, instead of being a theme of its own. Text gets a contrast of at least 7, which is WCAG's strictest level, and lines and icons get 3. A test checks that for all themes.
   - The letters that match the search are underlined, because their colour is close to that of the others then.
   - The desktop tells it through the portal (`contrast`), and a change shows at once. KDE has no such setting. Instead, the lines in the System theme now follow KDE's own setting for frames.
   - The choice is `high_contrast` in `config.toml`; System isn't in the file. Everything has no name for it.
   - The dialog is the one for themes and icons, with gpui-kit's round boxes in place of the list.
   - Tried in nested sessions: KDE on X11 with its real portal, and GNOME on Wayland with a small portal in place of its own, where it was switched on while Grackle ran.
43. **Reduced motion** needed no code: gpui-kit already follows the desktop, and then its dialogs don't slide. They are the only things that move in Grackle. There is no option for it, as decided.
   - Checked by counting the different pictures of a window while a dialog opens: 8 or 9 normally, and 2 with reduced motion, before and after. Tried in nested sessions, KDE with its real portal and GNOME with a small portal in place of its own, also with the setting changed while Grackle ran.
   - Middle-click paste and a double click on the title bar don't follow the desktop, also as decided.

44. **A link to a folder is a folder**, in searches and in the results. `~/Downloads` as a link had a file's icon and stood among the files, and searching through it showed the real paths.
   - The daemon tells that a link leads to a folder, so the icon, the date, the order, `folder:` and `file:` are all right. It follows links in its index and with the rights of the user who asks, never on the disk as root. This needs the new daemon; the saved index is made anew once.
   - What is behind a link is shown under the path that was typed. If the real path is in the search too, that one is shown.
   - `/home/me/Downloads` without a slash at the end finds what is in there as well, as it does for other folders. It has to be the whole name.
   - The question before deleting folders says that links go without what they lead to.
   - A test with a second user makes links to folders that the user can't read, and asks in every way for what is in there. It found that `empty:` told whether a closed folder has anything in it, which it always did, also without links. Fixed.
   - Links that go round end, and each file has one row. Rows behind `loop -> ..` showed the real paths; now they are as typed.
   - The window looked up links on the disk, so one to a network share that doesn't answer would have stopped the search. It no longer touches shares, and what the index knows of one that is away is found through a link too. Tried with a mount that never answers.
   - Not done: sorting by path goes by the real paths, and a search for `/home/me/` doesn't go into the links in there.
   - Tried in nested sessions, KDE and GNOME, both on Wayland.

45. **A path that begins with `/` counts from the root.** `/data/` also found everything in `/home/me/data/`, so a small folder at the root drowned in the results. In Everything, `C:\` in front does the same. `data/` or `*/data/*` finds the folder anywhere. This is in the daemon, so it needs a new one.
   - `/bin/` is a link to `/usr/bin` on many systems, and now shows its files under `/bin/`.

46. **Sorting by path** goes by the Path column, then by name. It compared whole paths and put all folders before all files, so the column wasn't in order, and the files in `/data` came after every folder on the disk. Folders still come first within each folder. This is in the daemon too.

47. **A list of the preferences**, `docs/preferences.md`, as the basis for the Preferences window. It has the ten that Grackle uses today, each with Everything's name, what it does, and where it is saved. No code changed.
   - Where Everything has no name, or other values, the document says so instead of making one up. Five have a direct match, two have one with other values, and three have none.
   - It ends with what to decide before the window, such as whether `keep_history` gets Everything's name.

48. **The settings are ready for the Preferences window.** `keep_history` is now `search_history_enabled`, as in Everything; it is still only in the code. The theme and the icon theme are in `config.toml` with the font, and no longer in `state.toml`, which isn't meant to be edited.
   - Nothing in the window takes older files into account any more, since nobody else uses Grackle yet. A theme that was chosen before has to be chosen again, searches in an old `state.toml` are no longer cleaned out, and `state.toml` and `history` have no version number.
   - The defaults, System for the theme and Default for the icons, aren't written to the file, as with the font.
   - `docs/preferences.md` has the decisions.

49. **Match case and regex in the daemon.** The request has two new fields, `case` and `regex`, for buttons or settings that hold for the whole search. In Rust they have Everything's names, `match_case` and `match_regex`. There is nothing in the window yet, and it needs the new daemon.
   - They work as if `case:` or `regex:` was in front of every term, so modifiers, `!`, groups and `|` go on working, and `nocase:` still wins. `case` also holds for `content:`, as `case:content:` does.
   - The response repeats the fields, also with an error. Otherwise an invalid regex would look like the answer of an old daemon.
   - A kept result or the user's last search is never used for another way to match. The tests were tried with each of these checks taken out, and failed each time.
   - The limits for `regex:` hold here too: 2 MiB for each compiled regex, and 4 in a search. So a regex search with five words is an error.
   - `docs/protocol.md` was compared with the daemon as it is now. Links, paths from the root and sorting by path were already in it. Missing were an error text and two variables for tests, and it still named `chrono`.
   - `CLAUDE.md` now says that no documentation may be out of date.

50. **All documents compared with the code**, because no documentation may be out of date. No code changed.
   - `ATTRIBUTION.md` still named `freedesktop-icons`, which is gone; `option-ext` now comes with GPUI's font loading. It also said that nothing from others is in the repository, but the themes are.
   - `README.md` was wrong about which commands in the menu work on all selected files, about Alt+C, and about an old `state.broken.toml`, which a newer one replaces.
   - `docs/shortcuts.md` lacked Alt+F, and `docs/install.md` still told about windows that use Kestrel's daemon.
   - `docs/preferences.md` and `docs/insights.md` needed no changes. What the insights say about how the desktops behave was not tried again.

51. **Match case and regex in the window.** Alt+C and Alt+R switch them, and the status bar says CASE and REGEX at its right end, with thin lines between the parts, as in Everything. A double click on one turns it off, also as there.
   - High contrast has moved from Alt+C to Alt+H.
   - They are remembered in `config.toml` as `match_case` and `match_regex`, because Everything remembers them. Each window has its own, like its columns, so that the status bar always tells how that window's results were found.
   - The old results stay until the answer is here, but keys such as Enter wait for the new ones, as while typing.
   - The bold letters in the names follow: they are what the regex matched, and with match case only the same case. That needs the crate `regex` in the window, which the daemon already had.
   - A path in a regex isn't changed for linked folders, because it can't be told from the rest. `under:` and `parent:` still are.
   - An older daemon ignores both. Then the status bar says that the search service is too old, instead of showing the hits of another search.

52. **Match diacritics**, on Alt+D, with DIACRITICS in the status bar. It is off by default, as in Everything, so `ars` now finds "Års" and `résumé` finds "resume". That is new: until now they always counted.
   - Alt+D no longer goes to the search entry. Ctrl+E, Ctrl+L and Ctrl+F still do.
   - The daemon does it, with a new request field `ignore_diacritics`. It is the opposite of Everything's name, so that a request without it is answered as before.
   - The bold letters follow, also where a name spells `é` with two characters.
   - `æ` counts as `ä`, `ø` as `ö` and `ß` as `ss`, as Daniel suggested. Unicode doesn't take those apart. Others, such as `ł`, stay letters of their own. What Everything does with any of them isn't documented.
   - With an older daemon the search still works, but accents count, and the status bar says why. An error would have stopped every search until the new one is installed.
   - What the status bar says in Everything isn't documented either. DIACRITICS is a guess, after CASE and REGEX.

53. **An icon, and a package for Arch Linux.** Daniel made the new icon, a violet folder with an orange tab. It replaces the first one, a bird behind a magnifying glass.
   - `packaging/` became `dist/`, as Daniel suggested (item 58 takes the name back), and has everything that is installed beside the programs. The icon is there in six sizes and as SVG, in the folders of the icon theme `hicolor`, so that installing is only copying. The window has the same SVG in its own title bar.
   - `scripts/build-arch-package.sh` builds one package, `grackle`, with the window and the daemon in `/usr/bin`. One and not two, because the window needs a daemon that is as new as itself.
   - The version has the number of commits in it, so that pacman sees each new build as newer. A build with changes that aren't committed says `.changed`.
   - CachyOS tells `makepkg` to build for the processor at hand. The package doesn't, since it would crash on an older one, and it has no paths of the one who built it.
   - An upgrade restarts the daemon if it runs, through pacman's own hooks. A new installation doesn't start it, as is usual on Arch, but says how.
   - The package warns about files from an installation by hand, because the system would go on using those. `docs/install.md` says how to change over.
   - The menu entry was there since the beginning, but had to be installed by hand. Daniel made its Swedish description shorter: "Sök efter filer".

54. **The package is checked with `namcap`** after each build, if that is installed. Otherwise the script says that it is missing, and how to get it. Daniel asked for it. What `namcap` finds is only shown and doesn't stop the build, because some of its warnings are wrong: it says that seven dependencies may not be needed, but it can't see programs that Grackle runs, such as `gio`, or libraries that are loaded while it runs, such as Vulkan.
   - It found two mistakes in the PKGBUILD, which are fixed: a file named through `$startdir`, and no maintainer.

55. **A linked folder is searched without a leading slash too.** `me/Downloads/` found nothing in the folder that `/home/me/Downloads` leads to, and `me/Downloads` only the link itself, because the window can only look up a path from the root. Now the daemon finds the links that fit, in its index and with the rights of the user who asks.
   - The files are shown as `/home/me/Downloads/…`, and sorting by path goes by that.
   - Links that lead up to a folder that they are in are left out. Wine makes such links to the home folder, and `Downloads/` found everything in there.
   - The test with a second user now also asks for closed folders in this way.
   - This is in the daemon, so it needs a new package.

56. **All links are handled in the daemon.** The window looked up paths from the root, and the daemon the others, so that the two didn't follow quite the same rules. Daniel found that odd. Now the daemon does it for every path, also for `under:` and `parent:`, and the window sends what was typed.
   - Sorting by path goes by the shown path everywhere, and `disk/../Docs/` shows `Docs/` and not the real path.
   - The window's tests for links stayed, and now test the daemon.
   - What is left in the window is `shares.rs`, which keeps the date columns from waiting for a network share.
   - `under:` and `parent:` missed the disks that are mounted in a folder: `under:/mnt` found nothing on them, and `under:/` nothing at all. That came from Kestrel, and is fixed.
   - This is in the daemon, so it needs a new package, with the window.

57. **The title bar stays Grackle's own.** Daniel asked if gpui-kit's `TitleBar` could replace it where the desktop has none. It was tried and taken out again; `docs/insights.md` says why.

58. **`dist/` is called `packaging/` again.** Daniel asked for the old name back. Only the name changed: the icons, the menu entry and the Arch package are still in there, and the package installs the same files.

## 2026-12-26

59. **A script that downloads themes.** `scripts/fetch-themes.sh` gets the Gogh themes named in `docs/themes.txt` and puts them in `themes/`. Names are compared without case, spaces, punctuation and é, because the list and Gogh's files don't spell them the same. Names without a theme are listed.

60. **The themes come from Gogh, through a library of their own, `plumage`.** Daniel asked for it, instead of the themes from gpui-kit's repository and Dracula from Zed, which are gone. So is the entry `gpui-kit` in the list; System still has its colours where the desktop has none.
   - The files of step 59 are in `crates/plumage` now: `themes/`, `themes.txt` and `fetch-themes.sh`. `build.rs` makes Rust data from them. It and the user's themes are read by the same few lines, because Gogh's files are so simple, so there is no YAML library at all. They gave the same as a real YAML parser for all 1288 files of Gogh.
   - `derive()` makes the colours of a window from those of a terminal, and guarantees WCAG's contrast: 4.5 for text and 3 for lines and icons. The tests check it for every theme and for made-up ones.
   - No theme file states a licence other than Gogh's. `themes/ATTRIBUTION.md` lists what the authors' repositories say.
   - Own themes go into `~/.local/share/plumage/themes/`.
   - System works as before. Only light or dark and the accent colour are now read through plumage.
   - With these themes the icons of files are made lighter or darker where they need it, as with high contrast, and lines are stronger than before. Selected rows are a little stronger with high contrast.
   - Tried in KDE and GNOME, with a stand-in for the portal.

61. **The search entry has the theme's colours.** What is typed was plain white or black in every theme, and so were the cursor and the title in Grackle's own title bar. Daniel saw it in Cobalt Neon. All of them now have the colour of the other text, and what is selected in the entry is made to fit it.
   - "Search..." looked like typed text in themes where the text has little contrast. In about 30 of them it was as strong, and had lost the theme's hue. It is now always clearly weaker than the text, and has the same hue in the themes. Its contrast is 4.5 where that leaves a difference, and otherwise at least 3; with high contrast it is 7.
   - Other dimmed text keeps 4.5 everywhere. plumage now makes it stronger by moving it towards the text's colour and not towards white or black.

62. **plumage is called `showcase` now, and its themes are files that can be changed by hand.** Daniel asked for both, with a full description of the way from Gogh to the window. The names and the user's own themes in step 60 are gone.
   - `cargo xtask themes` makes a gpui-kit theme file from each of Gogh's, in `themes/generated/`. It replaces `fetch-themes.sh` and also downloads Gogh's files, from the commit in `themes/GOGH_COMMIT`. A test fails if the files are old.
   - Files in `themes/overrides/` change single values. The build merges them, checks the result against gpui-kit's schema and for contrast, and fails if something is wrong.
   - C64 and Xterm are new. They were in Daniel's list, but their files were missing in step 60, so there were 288 themes and not 290.
   - The accent is now the most readable of blue, magenta and cyan, and no longer the first with a hue. Many themes have another accent because of that.
   - Letters that match the search have the theme's `list.highlight.foreground`. On Grackle's own selected rows, which are stronger than gpui-kit's, they are made lighter or darker where they need it, as before.
   - The common code is in a third crate, `showcase-core`. With it in showcase itself, a bad override would also have stopped the generator.
   - `serde-saphyr` reads the YAML. It is only in the generator, and was in `Cargo.lock` before. The checks against the schema are our own code, because the schema uses little of JSON Schema and lets unknown keys through.

63. **Hand-made themes, and light colours that are lighter.** Daniel asked for both.
   - Whole theme files in `themes/showcase/` are built in as they are. The first is Daniel's Monokai Cissi. They must fit the schema, but too little contrast is a warning there and not an error, because the colours are as Daniel wants them.
   - In many themes of Gogh the bright colours are the normal ones, so `base.*.light` was the same as `base.*`. Where the two differ by a ΔE below 0.04, the light one is now made in OKLCH. That is 707 of 1740 colours. Only gpui-kit's colour picker shows them, so nothing looks different in Grackle.
   - `cargo xtask themes` writes `themes/REPORT.md`, with these colours and the 47 themes whose blue isn't blue.

64. **An override can be a copy of the whole theme file.** Daniel made the first one, for Ubuntu, and the build refused its `author` and `url`. They are fine now if they are the same as in the theme; another value is still an error. Grackle's test of the colours allows a hand-made theme a selection with less contrast, as showcase does.
   - The selection in that override is so near to the background that a selected row couldn't be seen (a contrast of 1.05). showcase doesn't check that, so Grackle's corrections (step 65) now move such a selection towards the text's colour until it can be seen. No other theme needs it.

65. **Alt+P turns the corrections of a theme's colours on and off, and they are off by default.** Daniel makes themes and couldn't see what was really in them. Now text, highlighted letters, the selection and icons have exactly the theme's colours, unless `correct_colors = true` is set, which Alt+P does. System and high contrast stay corrected. The status bar doesn't say which it is, because Daniel wants no sign of it there.

66. **A menu button to the right of the search entry**, as in FSearch, with check marks. Daniel asked for it and chose the entries: New Window, Clear History, the five ways to match, Preferences and About Grackle.
   - Match Path and Match Whole Words are new, in the daemon and the window. They follow Everything 1.5, where `_` divides words. The menu, the keys and the status bar share one state (`Match` in `settings.rs`).
   - The protocol's `ignore_diacritics` is now `diacritics`, the other way round, as Daniel named it. A search without the field ignores accents. An older daemon can't be recognized by that any more, so the window and the daemon need the new package together.
   - Preferences was dimmed until step 67. Clear History is dimmed while nothing is saved, which is always so while the history is off.
   - The menu stays open when a box is switched, and clearing the history has no key any more. Daniel asked for both after seeing the first version.
   - Then Daniel gave keys to the new ways to match: Alt+P for the path and Alt+W for whole words. The corrections of a theme's colours, which had Alt+P in step 65, moved to Alt+U. Refresh is new in the menu, below New Window, and has Ctrl+R beside F5.
   - The button is gpui-kit's. The menu is Grackle's own, because gpui-kit draws its menus inside the window.
   - Tried in KDE, on Wayland and X11, and in GNOME.

67. **The Preferences dialog**, on Ctrl+, and in the menu (`preferences.rs`). Daniel chose what is in it and shaped it from pictures: no title, no OK button, and text in the desktop's size.
   - Icons, Theme, Folders First, Natural Sort, Exit on Escape and Keep History were there before, some only in the code. All are in `config.toml` now.
   - New are No Icons, Style (System as light or dark), Time Format (12h or 24h) and Show Hidden Files, which also has Ctrl+H. The daemon leaves hidden files out (`skip_hidden`), because the window has only a page of the results and couldn't tell how many there are.
   - `folders_first` is only on or off, and on means also when descending. Everything's four values are gone.
   - `single_click_open` is gone. Daniel wants Grackle always to follow the desktop there.
   - The lists say just "System", as other programs do, and no longer what the desktop has. That goes for Alt+T, Alt+I, Alt+H and Alt+F too.
   - The themes of gpui-kit are back (step 68), so Style is for those with two styles too.
   - A change in one window searches again in the others, if it changes what they show.
   - Tried in KDE and GNOME, in a small window, and with a stand-in for the portal for GNOME's clock setting.

68. **gpui-kit's own themes are back**, beside Gogh's. Daniel missed those with a light and a dark variant, which Style in the Preferences needs.
   - They are the 21 files of gpui-kit 1.1.0, unchanged, in `crates/showcase/themes/gpui-kit/`. Its default colours are there too, as the entry `gpui-kit` that was in the list before step 60. Dracula from Zed isn't back, because Gogh has one.
   - Ten files have a light and a dark theme. Each is one theme in the list, with the file's name, and Style chooses between the two, or the desktop does. Hand-made files with two styles work in the same way.
   - The list of themes has System first, then gpui-kit's and then the rest, with lines between. Daniel asked for it.
   - Up and Down in the open lists of themes and icons in the Preferences show each one at once, as Alt+T and Alt+I did already. Daniel asked for it. Only what is chosen is saved.
   - The dialogs on Alt+T and Alt+I are gone, with their keys, because the Preferences do the same. The list of icons there got the lines that the dialog had. Daniel asked for it. Alt+F went the same way: Font and Font Size are first in the Preferences now. A font is shown at once with Up and Down, and a size when it is chosen.
   - High contrast can't be chosen any more. It is always as in the desktop, so Alt+H, its dialog and `high_contrast` in the settings file are gone.
   - 18 of Gogh's themes have the same name as one of these and are left out, such as Catppuccin Mocha and Ayu. gpui-kit's are made for windows, and Gogh's only from a terminal's colours.
   - showcase doesn't check their contrast, because they are somebody else's work and often weak. Alt+U corrects them like the others.

## Later

- `grackle-cli`, and with it Kestrel's tests of live updates.
