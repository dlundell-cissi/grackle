# showcase

Colour themes for programs with [gpui-kit](https://github.com/longbridge/gpui-kit). Most are made from the terminal themes of [Gogh](https://github.com/Gogh-Co/Gogh), can be changed by hand, and are checked for contrast. gpui-kit's own themes are there too, as they are. All of them are in the program: nothing is read while it runs.

```rust
let theme = showcase::THEMES.iter().find(|t| t.name == "Dracula").unwrap();
assert!(theme.dark);
assert!(theme.json.contains(r##""background":"#282a36""##));
```

`json` is one theme in gpui-kit's own format. With the feature `gpui`, `theme.config()` gives it as gpui-kit's `ThemeConfig`, to use with `Theme::apply_config`.

A light and a dark theme that belong together have the same `family`, which is what a list should show. `Theme::styles("Ayu")` gives both of them, and for a theme with one style only that.

## How a theme is made

1. `cargo xtask themes` reads Gogh's files and writes one JSON file for each theme into `themes/generated/`.
2. While showcase is built, `build.rs` puts the hand-made files in `themes/overrides/` over them, checks the result, and turns it into Rust data. gpui-kit's themes, in `themes/gpui-kit/`, and those that are all made by hand, in `themes/showcase/`, are added as they are. If anything is wrong, the build fails and says what.

[themes/README.md](https://github.com/dlundell-cissi/grackle/blob/main/crates/showcase/themes/README.md) says how to take newer themes from Gogh, how to change or add a theme, and what is checked.

| Crate | Does |
|---|---|
| `showcase` | has the final themes |
| `showcase-core`, in `core/` | makes the colours of a window from those of a terminal, measures contrast, and merges and checks the files. The other two use it, so that they agree |
| `xtask` | is the generator, and the only one that reads YAML |

## Features

None is on by default, and without them showcase brings no crates of others into a program.

| Feature | What it adds |
|---|---|
| `gpui` | `Theme::config`, and conversions between showcase's colours and GPUI's |
| `portal` | `showcase::portal::Appearance`, which has the desktop's light or dark mode and accent colour from xdg-desktop-portal |

## Licence

MIT OR Apache-2.0. The themes are Gogh's, under the same licences, except for those in `themes/showcase/` and `themes/gpui-kit/`; see `themes/ATTRIBUTION.md`. Those in `themes/gpui-kit/` are Copyright 2024 - 2026 Longbridge, and only under the Apache License 2.0.
