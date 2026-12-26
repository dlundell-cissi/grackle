# Themes

| File or folder | What it is |
|---|---|
| `themes.txt` | the names of the themes to take from Gogh, one on each line |
| `GOGH_COMMIT` | the commit of [Gogh](https://github.com/Gogh-Co/Gogh) that they come from |
| `gogh/` | Gogh's files, unchanged |
| `generated/` | a gpui-kit theme file for each of them. `cargo xtask themes` writes these, so changes by hand are lost |
| `overrides/` | hand-made changes to them |
| `gpui-kit/` | gpui-kit's own themes, unchanged except for the name of one |
| `showcase/` | themes that are made by hand as a whole |
| `REPORT.md` | what may need an override: light colours that Gogh doesn't have, and blues that aren't blue. `cargo xtask themes` writes this too |
| `.theme-schema.json` | gpui-kit's schema for theme files, unchanged |
| `ATTRIBUTION.md` | who made the themes, and their licences. `cargo xtask themes` writes this too |

## The themes of gpui-kit

They are the files in [themes](https://github.com/longbridge/gpui-kit/tree/v1.1.0/themes) of gpui-kit 1.1.0, commit `69b14e8f8481e4e675b179c38dfff33e29b304f5`. Copyright 2024 - 2026 Longbridge, Apache License 2.0. Each file names who made its colours. `default.json` is `src/theme/default-theme.json` from the crate `gpui-component` 1.1.0, the colours gpui-kit has without a theme. Only its name is changed, from Default to gpui-kit, because a list of themes can have another default. For newer ones, copy the files again and change the commit here.

- They leave out many colours, have some keys that the schema lacks, and are often weaker than what is asked for below. So they are neither checked nor changed, and take no override. To change one, put a copy with another name into `showcase/`.
- A theme of Gogh with the same name as one of them, or as one of the files with two styles, is left out: 18 of them on 2026-12-26. Its files stay where they are.

## Light and dark

If a file has exactly one light and one dark theme, they are two styles of one theme, and `name` at the top of the file is what it is called (`family` in the code). This holds for files in `showcase/` too. Themes in different files are never put together, so Gogh's have one style each.

## Newer themes from Gogh

1. Write the new commit into `GOGH_COMMIT`, or change `themes.txt`.
2. Run `cargo xtask themes`. It downloads Gogh's files if the commit or the list has changed, for which it needs `curl` and `tar`, and writes `generated/`, `REPORT.md` and `ATTRIBUTION.md`.
3. Look at the changes with `git diff`. `ATTRIBUTION.md` lists the files that say something about a licence of their own.
4. Add or change overrides where they are needed.
5. Build. The build fails if an override doesn't fit any more, or if something is hard to see.

A name in `themes.txt` can be written with other spaces, punctuation and capitals than at Gogh. One that Gogh doesn't have is an error.

## Changing a theme

The file is called like the one in `generated/`, with `-override` behind the name: `dracula-override.json` changes `dracula.json`. It has the same format, but only the values to change:

```json
{
  "$schema": "../.theme-schema.json",
  "themes": [
    {
      "name": "Dracula",
      "mode": "dark",
      "colors": { "primary.background": "#ff79c6" },
      "highlight": { "syntax": { "keyword": { "color": "#ff79c6" } } }
    }
  ]
}
```

- `name` and `mode` say which theme it is, and both must be right. A theme of Gogh's has only one mode.
- Under `colors`, each key is replaced on its own. `highlight` and `highlight.syntax` are merged in the same way, so the other kinds of code stay as they were.
- The file can also start as a copy of the one in `generated/`. `author` and `url` can't be changed, so they are left out or stay the same. Every value that is left in the copy stays as it is when the generator makes another one.
- Nothing can be deleted. `null` is an error.
- Colours are written `#rrggbb`, `#rgb`, or with the opacity behind them. gpui-kit also knows names such as `neutral-800` and gradients, but their contrast can't be checked here, so they are errors.
- Keys that aren't in the schema are errors. gpui-kit 1.1 knows a few that its schema lacks, such as `button.primary.background` and `status_bar.background`. Those can't be used, and follow others.

Not every program shows every colour. Grackle uses `background`, `title_bar.background`, `foreground`, `muted.foreground`, `border`, `primary.background`, `selection.background`, `list.highlight.foreground`, `danger.background` and `warning.background`, and makes the rest from these. It shows them as they are here, unless Alt+U has turned on its corrections of what is hard to see.

## Adding a theme of one's own

Put a complete gpui-kit theme file into `showcase/`. It is built in as it is, takes no override, and the generator doesn't touch it. Its name must not be one of the generated themes. It has to fit the schema, or the build fails. What is hard to see in it is only a warning, because the colours are as somebody wanted them. Who made it is in the file, under `author` and `url`, and not in `ATTRIBUTION.md`.

## What is checked

The final themes, with the overrides in them, must fit the schema. After that:

- Text needs a contrast of 4.5 to what is behind it. That is the normal and the muted text, the text on buttons, menus, tabs, table heads, the side bar and rows, and links.
- `list.highlight.foreground`, for the letters that match a search, needs 4.5 on normal, even, hovered and selected rows. gpui-kit shows the colour of a selected row with an opacity of at most 20%, and that is what is measured.
- Lines and the ring around what has the focus need 3.

An error names the theme, the key and the ratio, such as `Dracula: link on background has a contrast of 1.55, and needs 4.5`. The whole list is in `core/src/files.rs`. The colours of code in `highlight` are made to be readable, but overrides of them aren't checked.

## How the generator chooses colours

- Surfaces are the background, and the background with a little of the text's colour.
- The accent is the most readable of blue, magenta and cyan. One without a hue only counts if none has one.
- Red, yellow, green and blue are danger, warning, success and info, each in its normal or its bright version, whichever can be read. `base.*` has the terminal's colours as they are.
- `base.*.light` is Gogh's bright colour if that differs from the normal one by a ΔE of 0.04 or more in OKLCH. In many themes it doesn't. Then it is the normal colour with 0.1 more lightness in dark themes and 0.17 more in light ones, which is what gpui-kit's own themes have, and the same hue. A bright colour gets a smaller step, so that it keeps at least about half of its chroma and doesn't become white. gpui-kit 1.1 shows these only in its colour picker, beside the normal ones. `REPORT.md` lists them.
- What has too little contrast is moved towards white or black until it has enough. Muted text, links and highlighted letters are moved towards the text's colour instead, so that they keep the theme's hue.
- `mode` is what Gogh says. Jup, Nep and Sat are called dark there, but are so bright that their text is black.

## What the authors say about licences

None of the files states a licence. Some link to the repository that the colours come from, and on 2026-12-26 GitHub named a licence for these:

| Licence there | Repository | Themes |
|---|---|---|
| Apache-2.0 | [craftzdog/solarized-osaka.nvim](https://github.com/craftzdog/solarized-osaka.nvim) | Solarized Osaka Night |
| Apache-2.0 | [folke/tokyonight.nvim](https://github.com/folke/tokyonight.nvim) | TokyoNight Day, TokyoNight Moon, TokyoNight Storm, TokyoNight |
| MIT | [altercation/solarized](https://github.com/altercation/solarized) | Solarized Dark, Solarized Light |
| MIT | [beatreichenbach/one-dark-two](https://github.com/beatreichenbach/one-dark-two) | One Dark Two |
| MIT | [bluz71/vim-moonfly-colors](https://github.com/bluz71/vim-moonfly-colors) | Moonfly |
| MIT | [jesseweed/seti-syntax](https://github.com/jesseweed/seti-syntax) | Seti |
| MIT | [mathiasbynens/dotfiles](https://github.com/mathiasbynens/dotfiles) | Mathias |
| MIT | [mhallendal/spacedust-theme](https://github.com/mhallendal/spacedust-theme) | Spacedust |
| MIT | [navarasu/onedark.nvim](https://github.com/navarasu/onedark.nvim) | One Dark Classic - Cool Light, One Dark Classic - Cool, One Dark Classic - Dark, One Dark Classic - Darker Light, One Dark Classic - Darker, One Dark Classic - Deep Light, One Dark Classic - Deep, One Dark Classic - Light, One Dark Classic - Warm Light, One Dark Classic - Warm, One Dark Classic - Warmer Light, One Dark Classic - Warmer |
| MIT | [pamburus/one-double](https://github.com/pamburus/one-double) | One Double Dark, One Double Light |
| MIT | [sainnhe/sonokai](https://github.com/sainnhe/sonokai) | Sonokai |
| MIT | [stoeffel/material-iterm](https://github.com/stoeffel/material-iterm) | Material |

Both licences fit the one of showcase. The other linked repositories have no licence that GitHub recognizes, or aren't there any more, and files that link only to a person or a website weren't followed. For all of these there is only Gogh's licence to go by.
