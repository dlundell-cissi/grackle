# plumage

Colour themes for the user interfaces of Rust programs. They are made from the terminal themes of [Gogh](https://github.com/Gogh-Co/Gogh), and text can be read in all of them.

A terminal theme has 16 colours, a background, a text colour and a cursor. `derive()` makes from these what a window needs:

```rust
let theme = plumage::THEMES.iter().find(|t| t.name == "Dracula").unwrap();
let ui = theme.palette.derive();
assert!(ui.dark);
assert_eq!(ui.surface.to_string(), "#282a36");
assert!(ui.text.contrast(ui.surface) >= 4.5);
```

| Colour | For | Contrast, at least |
|---|---|---|
| `surface` | behind lists and text fields | |
| `raised_surface` | behind bars, menus and dialogs | |
| `text`, `muted_text` | text | 4.5 on both surfaces; `text` also on `selection`. The two can be the same where `text` has little contrast |
| `error`, `warning`, `success` | text and icons | 4.5 on both surfaces |
| `accent` | what is active, and icons | 3 on both surfaces |
| `accent_text` | text on `accent` | 4.5 on `accent` |
| `border` | lines | 3 on both surfaces |
| `selection` | behind selected text and rows | 1.2 to `surface`, plumage's own number |

The ratios are those of WCAG 2, level AA. A colour that has too little is moved towards white or black until it has enough, and one that has enough stays as it is. `muted_text` is moved towards `text` instead, so that it keeps the hue. The tests check every theme, and many made-up ones, because a user can add any. Whether a theme is dark depends on its background, and not on what its file says.

## Themes of the user

`plumage::themes()` also reads `~/.local/share/plumage/themes/`, or `plumage/themes/` in `$XDG_DATA_HOME`. The files have Gogh's format and end in `.yml` or `.yaml`. One with the name of a theme in plumage replaces it. A file that can't be read is skipped, and the function says why.

## Features

None is on by default, and without them plumage has no dependencies.

| Feature | What it adds |
|---|---|
| `gpui` | `plumage::gpui::theme_config`, a theme for [gpui-kit](https://github.com/longbridge/gpui-kit). gpui-kit mixes some colours itself, such as those of a button under the mouse, and the contrast of these isn't checked |
| `portal` | `plumage::portal::Appearance`, which has the desktop's light or dark mode and accent colour from xdg-desktop-portal |

## Adding themes from Gogh

`themes.txt` has the names of the themes in `themes/`, which are a selection from Gogh. Add a name and run `./fetch-themes.sh`, which needs `curl` and `jq`. It downloads Gogh's newest files, so write the new commit into `themes/ATTRIBUTION.md`. `build.rs` turns the files into Rust data. It reads only the flat `key: 'value'` lines that Gogh has, and no other YAML.

## Licence

MIT OR Apache-2.0. The themes are Gogh's, under the same licences; see `themes/ATTRIBUTION.md`.
