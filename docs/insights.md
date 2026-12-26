# Insights

What was learned while building Grackle that the code alone doesn't tell, and that would cost time to find out again. `progress.md` says what was done and when; this file is sorted by subject. An entry that is no longer true is corrected or removed.

## Dependencies

- **`gpui-icons` asks for exactly GPUI 0.3.0** (`gpui = "=0.3.0"`). When gpui-kit moves to a newer GPUI, `gpui-icons` has to follow first. Otherwise the build has two GPUIs, and the types of one don't fit the other. The same goes for `ashpd`, `x11rb` and the `wayland-*` crates, which have the versions that GPUI uses. `cargo tree -p grackle -d` shows what is there twice.
- **GPUI comes through gpui-kit only**, as `gpui_kit::*`. A direct dependency on `gpui` could get another version.
- **`freedesktop-icons` reads the installed themes only once**, so a program that uses it can't follow a change. That is why Grackle has its own search for icons (`icons.rs`).

## Everything's names

- **Everything's setting names are on two pages.** The forum's list for 1.5 has only the new settings, so older ones such as `single_click_open` and `search_history_enabled` are missing there. `font` and `font_size` are only in the forum's list. A name is missing only if neither page has it.
- **What Everything does without `match_diacritics`** is only told by its author in the forum: `e` finds `é`, and `é` finds `e`. Letters such as `ø` and `ß`, and the text in the status bar, aren't documented.
- **In Everything 1.5, `_` divides words**, so that Match Whole Word finds `rep` in `my_rep`. In most regular expressions `\b` says otherwise, because `_` is a letter there. Its setting `filename_underscore_word_character` changes that. Regular expressions switch whole words off. Both are only in the forum.

## Letters

- **`é` can be one character or two**, an `e` and an accent that is drawn over it. Names from macOS often have two. They look the same, but are different names on the disk.
- **Unicode doesn't take `æ`, `ø` and `ß` apart**, though people expect them to match `ä`, `ö` and `ss`. They are listed by hand, and `ß` is why one character can be two letters.
- **Taking all of Unicode's marks away goes too far.** `が` would become `か`, and a Korean syllable would fall apart. Only the blocks of accents count (`base_letters` in `grackle-index`).

## The desktop's settings

- **KDE's portal doesn't tell when the icon theme changes, or what a click does**, though it knows both. KDE's own programs learn it from D-Bus signals: `iconChanged` of `org.kde.KIconLoader`, and `notifyChange` of `org.kde.KGlobalSettings`. Grackle listens to those, and then asks the portal again.
- **KDE's portal reads its settings again only after `notifyChange`.** With just the signal that `kwriteconfig6 --notify` sends, it goes on giving the old value. A test has to send both, as System Settings does.
- **For a new colour scheme, KDE's portal names only one setting**, `ColorScheme`, and not the colours. So any change in `org.kde.kdeglobals` makes Grackle read everything again.
- **KDE leaves out what the user never chose.** Then the defaults have to be known: Breeze's colours and its icons.
- **GNOME tells light or dark and the accent colour, but no other colours.** The rest are libadwaita's, copied into `theme.rs`, and need an update when GNOME changes them.
- **KDE has no switch for high contrast** (Plasma 6.8), and its portal doesn't have the setting `contrast` of `org.freedesktop.appearance`. If it is there on KDE, it comes from GTK's portal, which KDE asks second, and is GNOME's setting. What KDE has is `frameContrast` in the group `KDE`, from 0 to 1 and normally 0.2: how much of the text's colour is in lines and frames.
- **With high contrast, libadwaita changes few colours**: lines get 50% of the text's colour instead of 15%, and dimmed text 90% instead of 55%.
- **GNOME's settings can be there on KDE too, but out of date.** KDE's go first.
- **Fonts are in points on the desktops and in pixels in GPUI.** 1 point is 96/72 pixels.
- **KDE's SVG icons name colours of the colour scheme** in a style sheet with the id `current-color-scheme`. A program has to put its own colours in, or Breeze's folders are black on a dark theme.
- **KDE has no setting for 12 or 24 hours**, only the language settings. GNOME has `clock-format`, and its portal can be there on KDE too, where nothing sets it, so Grackle asks for it only on GNOME.
- **Adwaita is marked as hidden** in its `index.theme`, though it is GNOME's default. A list of icon themes that leaves out all hidden ones lacks it.

## GPUI and gpui-kit

- **A button is pressed when Enter comes up**, not when it goes down. `simulate_keystrokes` in a test only sends the key down, so the test has to send a `KeyUpEvent` as well.
- **A dialog of gpui-kit gives the focus back only after it has faded out.** Keys pressed until then are lost. Grackle calls `close_dialog` itself, and returns `false` from `on_ok`.
- **Settings are read before there is a window.** What the user has to know about them is kept in `Settings`, and the first window shows it.
- **SVG images are drawn at their own size, times two, and then scaled.** A large icon in a small place looks rough, so `icons.rs` draws each one at the size it is shown in.
- **An element's `on_mouse_move` stops at its edge**, also during a drag. A drag has to listen on the window.
- **`cx.notify()` in an `on_blur` listener does nothing**, because the listener runs during the drawing. `cx.defer_in` works.
- **Positions are 32-bit numbers of pixels**, too coarse for a list of millions of rows. Grackle keeps the position in the list itself.
- **gpui-kit follows the desktop's reduced motion by itself**, since `gpui_kit::init`, also when it changes. Its dialogs then don't slide. Nothing in Grackle does that, so an animation of our own has to ask `cx.reduce_motion()`. `set_reduce_motion_preference` could overrule the desktop.
- **A popup has to be opened when the mouse button goes down**, as `on_mouse_down` does. Wayland only lets a popup take the mouse and keys for a press, and a button's `on_click` comes when it is let go.
- **gpui-kit's components ask for icons by its own names**, such as `icons/chevron-down.svg`. Without them, the arrow, the search icon and the check mark of a `Select`, and a dialog's X, take up room but can't be seen, and nothing says so. `main.rs` gives them Grackle's icons.
- **A `Select` can have lines between its items**, but only as the header of a section, with a delegate of our own (`Groups` in `preferences.rs`). All headers get the height of the first one, so that can't be left out.
- **A `Select` only tells what is chosen**, not what the arrow keys are on. `SelectState::selected_index` does say that while the list is open, and `observe_keystrokes` comes after the list has moved, so the Preferences ask then (`preview` in `preferences.rs`).
- **An open `Select` doesn't scroll again when its rows get higher**, so the line that the arrow keys are on goes out of sight. That is why the Preferences show a font size only when it is chosen, and not already with Up and Down.
- **Ctrl+H is Replace in gpui-kit's text entry**, so Grackle binds it there too.
- **A dialog's normal text is larger than the results.** gpui-kit's normal text is 16/14 of the desktop's size in Grackle, and `text_sm` is the desktop's.
- **gpui-kit draws its menus inside the window**, so they are cut off at its edge. Grackle's own (`menu.rs`) are popups on Wayland.
- **Keys of gpui-kit's components win over Grackle's**, unless they are bound for the component by name, as in `SearchInput > Input`.
- **gpui-kit's `TitleBar` doesn't fit Grackle** (1.1.0). It is 34 pixels high, with square buttons and the title to the left, unlike GNOME's. It can carry Grackle's look, and was tried so, but then its buttons, height, padding, line and background all have to be overruled, to save some 20 lines for the mouse. So `frame.rs` keeps its own.

## Themes

- **On every background either black or white has a contrast of 4.58 or more.** The two meet at a luminance of 0.179, so that is where dark ends and light begins. A limit of 0.5 would put black text's backgrounds among the dark ones.
- **Gogh's `variant` isn't always right.** Jup, Nep and Sat call themselves dark, but black can be read better on their grey.
- **On a background of middle brightness there is no room for a lighter and a darker shade.** A bar or a selection that is moved towards the text's colour, as usual, can take away the contrast. Then it has to go the other way (`derive.rs` in showcase).
- **The sixteen colours don't always mean what they are called.** In themes such as Mono Amber all are the same, and in others blue is grey.
- **Text with little contrast leaves no room for a dimmed one.** About 30 of the themes have text just above 4.5, so that dimmed text with 4.5 looks the same. Where the two must be told apart, as for "Search..." in the empty entry, the dimmed one has to go below 4.5 (`hint_text` in `theme.rs`).
- **Move a colour towards the text to make it stronger, not towards white or black**, unless it is the text itself. Otherwise it loses the theme's hue.
- **gpui-kit's structs for a theme have private fields**, those of the base colours. They can only be set through its JSON format, which is what showcase's files have.
- **gpui-kit's own themes leave out most colours**, and gpui-kit fills them in for its components. Of the 36 in its `themes` folder, only five say what the selection is, and none what the letters that match are. Grackle makes those from the main colour (`Palette::of_theme`). Colours can be transparent or gradients there, unlike in the generated themes.
- **The colours of code in a theme file have some of the same keys** as those of the window, such as `warning.background`, so a search in the text of the file can find the wrong one.
- **gpui-kit's schema for themes isn't complete.** It lacks the keys `button.*` and `status_bar.*`, which gpui-kit reads, has `accordion.hover.background`, which it doesn't read, and doesn't refuse unknown keys. gpui-kit itself ignores those without a word.
- **gpui-kit shows at most 20% of `list.active.background` and `table.active.background`**, whatever opacity a theme gives them. What can be read on a selected row has to be measured with that.
- **A colour that went through GPUI's `Hsla` isn't quite the same any more.** That can push a contrast of 4.50 below the limit. Rounded to 8 bits for each channel it is the one from the file again.
- **gpui-kit 1.1 uses `base.*.light` only in its colour picker**, as swatches beside the normal colours. "Light" means lighter there, also in light themes: its own go up by about 0.17 in OKLCH's lightness, and the dark ones by about 0.1.
- **More lightness alone makes bright colours white.** sRGB has little chroma for a bright green or yellow that is made still lighter, so `light()` in showcase takes a smaller step for those.
- **The code that generates files mustn't need a crate whose build checks them.** Otherwise one bad file stops the generator that could replace it. That is why `xtask` uses `showcase-core` and not `showcase`.
- **serde_json keeps the order of keys or sorts them, depending on a feature that any crate in the build can turn on.** A generator that has to write the same bytes each time sorts them itself.

## Links

- **The daemon must not follow a link on the disk.** It is root, so the answer would tell a user about folders that they can't see. It follows links in its index, with the permissions of the one who asks. Something hidden on the way has to give the same answer as something that isn't there, also before a `..`.
- **The index has nothing below a link.** The daemon goes through the links in a typed path (`through.rs`), and the window only sees the paths that lead through them. So a path in the window need not be the real one: the trash and pasting look that up themselves.
- **Any look at a network share can hang for good**, `lstat` and `canonicalize` too, and the thread with it. `shares.rs` reads the mounts first and stops at a share. A share that hangs can be made without root: `unshare --user --map-root-user --mount`, and a FUSE mount that nobody answers.
- **The window is the wrong place to look up links.** It did so at first, and could only do it for a path from the root: which folder `me/Docs` means, only the index knows.
- **Wine makes links such as `Downloads` to the whole home folder**, inside that same folder. Following it for `Downloads/` gave over a million hits, so `through.rs` skips links that lead up.
- **A link can lead to a folder that it is in**, such as `loop -> ..`. The typed path then starts with the real one, and rows that are already under the typed path must stay as they are.

## Installing

- **Files from an installation by hand win over a package's.** systemd takes a unit in `/etc/systemd/system` before the one in `/usr/lib/systemd/system`, and `/usr/local/bin` comes before `/usr/bin`. The old daemon goes on running, and nothing says so. That is why the package looks for them.
- **On Wayland a window has no icon of its own.** The desktop takes its `app_id`, looks for a `.desktop` file with that name, and shows the icon named there. With `cargo run` and nothing installed, KDE shows Wayland's icon.
- **`makepkg` on CachyOS builds with `-march=native` and `target-cpu=native`**, and still calls the package `x86_64`. The PKGBUILD takes both out.
- **`makepkg` writes the version into its PKGBUILD**, so the script gives it a copy, or git would see a change after every build.
- **A daemon can't be restarted in the package's own script** `post_upgrade`: systemd reads the new unit only afterwards, in a hook of pacman's. The script marks the daemon with `needs-restart` instead, and a later hook restarts it.

## Trying it out

- **`cargo test` and `cargo clippy` don't rebuild the program.** Run `cargo build --workspace` before trying the window, or an old one is tested.
- **A nested session needs its own `XDG_RUNTIME_DIR` and D-Bus**, set outside `dbus-run-session`. Otherwise helpers write into the real session.
- **In nested GNOME, the overview has the keyboard at the start**, and keys don't reach the window until it is hidden and `global.stage.set_key_focus(null)` was called.
- **In nested GNOME, `Main.overview.hide()` does nothing while the shell is still starting.** Ask for `Main.overview.visible` until it is false. The mouse can be driven through `org.gnome.Shell.Eval`, with a virtual pointer from Clutter's `create_virtual_device`.
- **In nested GNOME, the first click of a new virtual pointer can get lost.** Click once on the title bar before testing, or a button seems to be broken.
- **A stand-in for the portal has to respect the filter of `ReadAll`.** Grackle takes any answer to `org.kde.kdeglobals.*` for KDE.
- **A small stand-in for the settings portal is enough to try live changes, but it can hide faults.** Only KDE's real portal showed that no signal comes for the icon theme.
