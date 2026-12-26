use super::*;

/// Every contrast that `derive` promises.
fn check(ui: &UiColors, name: &str) {
    let mut wanted = vec![
        ("text on the selection", ui.text, ui.selection, TEXT),
        ("text on the accent", ui.accent_text, ui.accent, TEXT),
        ("selection", ui.selection, ui.surface, 1.2),
    ];
    for back in [ui.surface, ui.raised_surface] {
        wanted.extend([
            ("text", ui.text, back, TEXT),
            ("muted text", ui.muted_text, back, TEXT),
            ("error", ui.error, back, TEXT),
            ("warning", ui.warning, back, TEXT),
            ("success", ui.success, back, TEXT),
            ("info", ui.info, back, TEXT),
            ("accent", ui.accent, back, GRAPHICS),
            ("border", ui.border, back, GRAPHICS),
        ]);
    }
    for (what, color, back, least) in wanted {
        let found = color.contrast(back);
        assert!(found >= least, "{name}: {what} {color} on {back} has {found}");
    }
}

#[test]
fn any_palette_has_enough_contrast() {
    let parts = [0x00, 0x33, 0x66, 0x77, 0x99, 0xcc, 0xff];
    let colors = (0..parts.len().pow(3)).map(|i| Color {
        r: parts[i / 49],
        g: parts[i / 7 % 7],
        b: parts[i % 7],
    });
    let greys = (0..=255).map(|v| Color { r: v, g: v, b: v });
    for background in colors.chain(greys) {
        // the same colour everywhere is the hardest
        for other in [
            background,
            Color::BLACK,
            Color::WHITE,
            Color::hex(0x808080),
            Color::hex(0x0000ff),
            Color::hex(0xffff00),
        ] {
            let palette = TerminalPalette {
                ansi: [other; 16],
                background,
                foreground: other,
                cursor: other,
            };
            check(&palette.derive(), &format!("{other} on {background}"));
        }
    }
}

#[test]
fn where_dark_ends() {
    // where the two meet, both can be read
    for v in 0..=255 {
        let grey = Color { r: v, g: v, b: v };
        assert_eq!(grey.is_dark(), v <= 117, "{grey}");
        assert!(text_on(grey, &[]).contrast(grey) >= TEXT);
    }
}

#[test]
fn what_is_readable_stays_as_it_is() {
    let mut ansi = [Color::hex(0xf8f8f2); 16];
    ansi[4..7].copy_from_slice(&[Color::hex(0xbd93f9), Color::hex(0xff79c6), Color::hex(0x8be9fd)]);
    let palette = TerminalPalette {
        ansi,
        background: Color::hex(0x282a36),
        foreground: Color::hex(0xf8f8f2),
        cursor: Color::WHITE,
    };
    let ui = palette.derive();
    assert!(ui.dark);
    assert_eq!((ui.surface, ui.text), (palette.background, palette.foreground));
    // the most readable of the three, and not one without a hue
    assert_eq!(ui.accent, ansi[6]);
    ansi[6] = Color::WHITE;
    assert_eq!(TerminalPalette { ansi, ..palette }.derive().accent, ansi[5]);
}

#[test]
fn oklch() {
    // the values of CSS Color 4 for red, and there and back again
    let [l, c, h] = Color::hex(0xff0000).oklch();
    assert!(
        (l - 0.628).abs() < 0.001 && (c - 0.2577).abs() < 0.001 && (h - 29.23).abs() < 0.05,
        "{l} {c} {h}"
    );
    for v in (0..0x1000000).step_by(4999) {
        let color = Color::hex(v);
        let back = Color::from_oklch(color.oklch());
        let off = [color.r.abs_diff(back.r), color.g.abs_diff(back.g), color.b.abs_diff(back.b)];
        assert!(off.iter().all(|o| *o <= 1), "{color} became {back}");
    }
    assert_eq!(Color::WHITE.difference(Color::WHITE), 0.);
    assert!((Color::WHITE.difference(Color::BLACK) - 1.).abs() < 0.001);
}

#[test]
fn light_colors() {
    // Gogh's bright one, if it can be told apart
    assert_eq!(light(Color::hex(0xcc0000), Color::hex(0xff5555), true), None);
    for dark in [true, false] {
        for v in (0..0x1000000).step_by(4999) {
            let normal = Color::hex(v);
            let light = light(normal, normal, dark).unwrap();
            let ([l, c, h], [light_l, light_c, light_h]) = (normal.oklch(), light.oklch());
            let step = if dark { 0.1 } else { 0.17 };
            assert!(light_l >= l - 0.003 && light_l <= l + step + 0.003, "{normal} became {light}");
            assert!(light_c <= c + 0.005 && light_c >= c / 2. - 0.01, "{normal} became {light}");
            // in what is nearly grey, one step of a channel is a large part of the hue
            let turned = (light_h - h + 180.).rem_euclid(360.) - 180.;
            assert!(light_c < 0.03 || turned.abs() < 4., "{normal} became {light}, turned by {turned}");
            if l < 0.93 {
                assert!(normal.difference(light) >= DISTINCT, "{normal} became {light}");
            }
        }
    }
}

#[test]
fn reads_colors() {
    let parse = Color::parse_with_opacity;
    assert_eq!(parse("#1d1f21"), Some((Color::hex(0x1d1f21), 1.)));
    assert_eq!(parse("#fa0"), Some((Color::hex(0xffaa00), 1.)));
    assert_eq!(parse("#fa00"), Some((Color::hex(0xffaa00), 0.)));
    assert_eq!(parse("#1d1f2133"), Some((Color::hex(0x1d1f21), 0.2)));
    for bad in ["", "#", "1d1f21", "#1d1f2", "#1d1f2g", "#éé", "red", "neutral-800"] {
        assert_eq!(parse(bad), None, "{bad}");
    }
}

#[cfg(feature = "files")]
mod files {
    use crate::files::{load, slug, validate};
    use serde_json::{Value, json};
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn themes() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../themes")
    }

    /// Loads the real Adventure and Nord with this as the only override.
    fn with(file: &str, over: &str) -> Result<Vec<crate::files::Final>, Vec<String>> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let next = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("showcase-test-{}-{next}", std::process::id()));
        fs::create_dir_all(dir.join("generated")).unwrap();
        fs::create_dir_all(dir.join("overrides")).unwrap();
        fs::create_dir_all(dir.join("showcase")).unwrap();
        fs::create_dir_all(dir.join("gpui-kit")).unwrap();
        for file in [".theme-schema.json", "generated/adventure.json", "generated/nord.json"] {
            fs::copy(themes().join(file), dir.join(file)).unwrap();
        }
        fs::write(dir.join("overrides").join(file), over).unwrap();
        let result = load(&dir);
        fs::remove_dir_all(&dir).unwrap();
        result.map(|loaded| loaded.themes)
    }

    fn adventure(entry: Value) -> Result<Value, Vec<String>> {
        let themes = with("adventure-override.json", &json!({ "themes": [entry] }).to_string())?;
        assert_eq!(themes.len(), 2);
        Ok(themes.into_iter().find(|t| t.name == "Adventure").unwrap().config)
    }

    fn dark(entry: Value) -> Result<Value, Vec<String>> {
        let mut whole = json!({ "name": "Adventure", "mode": "dark" });
        whole.as_object_mut().unwrap().extend(entry.as_object().unwrap().clone());
        adventure(whole)
    }

    #[test]
    fn every_final_theme_is_valid() {
        let all = load(&themes()).unwrap_or_else(|problems| panic!("{}", problems.join("\n")));
        assert!(all.themes.iter().any(|t| t.name == "Adventure" && t.dark));
        for theme in all.themes {
            // gpui-kit's aren't checked, and those in showcase/ only get a warning
            let kit = fs::read_dir(themes().join("gpui-kit")).unwrap().map(|f| f.unwrap().path());
            if kit
                .into_iter()
                .any(|f| fs::read_to_string(f).unwrap().contains(&format!("\"name\": \"{}\"", theme.name)))
            {
                continue;
            }
            let problems = validate(&theme.config).into_iter().map(|p| format!("{}: {p}", theme.name));
            assert_eq!(problems.filter(|p| !all.warnings.contains(p)).collect::<Vec<_>>(), [""; 0]);
        }
    }

    /// They have to fit the schema, but their colours are up to who made them.
    #[test]
    fn hand_made_themes() {
        let dir = std::env::temp_dir().join(format!("showcase-test-{}-own", std::process::id()));
        for folder in ["generated", "gpui-kit", "overrides", "showcase"] {
            fs::create_dir_all(dir.join(folder)).unwrap();
        }
        fs::copy(themes().join(".theme-schema.json"), dir.join(".theme-schema.json")).unwrap();
        let nord = fs::read_to_string(themes().join("generated/nord.json")).unwrap();
        fs::write(dir.join("generated/nord.json"), &nord).unwrap();
        let mut own: Value = serde_json::from_str(&nord.replace("\"Nord\"", "\"My own\"")).unwrap();
        own["themes"][0]["colors"]["link"] = own["themes"][0]["colors"]["background"].clone();
        let with = |own: &Value| {
            fs::write(dir.join("showcase/my-own.json"), own.to_string()).unwrap();
            load(&dir)
        };
        let loaded = with(&own).unwrap();
        assert_eq!(loaded.themes.iter().map(|t| &*t.name).collect::<Vec<_>>(), ["My own", "Nord"]);
        assert_eq!(loaded.warnings, ["My own: link on background has a contrast of 1.00, and needs 4.5"]);
        own["themes"][0]["colors"]["lnik"] = json!("#ffffff");
        assert_eq!(with(&own).unwrap_err(), ["showcase/my-own.json: My own: colors.lnik is an unknown key"]);
        own = serde_json::from_str(&nord).unwrap();
        assert_eq!(with(&own).unwrap_err(), ["two themes are called Nord"]);

        // a light and a dark one in a file are two styles of the same theme, and gpui-kit's goes before Gogh's
        fs::remove_file(dir.join("showcase/my-own.json")).unwrap();
        let pair = json!({ "name": "Nord", "author": "me", "themes": [
            { "name": "Nord Dark", "mode": "dark", "colors": { "not.in.the.schema": "red-600" } },
            { "name": "Nord Light", "mode": "light", "colors": {} },
        ] });
        fs::write(dir.join("gpui-kit/nord.json"), pair.to_string()).unwrap();
        let loaded = load(&dir).unwrap();
        let found: Vec<_> = loaded.themes.iter().map(|t| (&*t.family, &*t.name, t.dark)).collect();
        assert_eq!(found, [("Nord", "Nord Light", false), ("Nord", "Nord Dark", true)]);
        assert_eq!((loaded.themes[0].author.as_deref(), loaded.warnings.len()), (Some("me"), 0));
        let over = json!({ "themes": [{ "name": "Nord", "mode": "dark" }] });
        fs::write(dir.join("overrides/nord-override.json"), over.to_string()).unwrap();
        assert_eq!(
            load(&dir).unwrap_err(),
            ["overrides/nord-override.json: gpui-kit has a theme with this name, and that is the one used"]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_override_only_changes_what_it_names() {
        let plain = dark(json!({})).unwrap();
        let mut wanted = plain.clone();
        wanted["colors"]["ring"] = json!("#ffffff");
        wanted["highlight"]["syntax"]["keyword"]["color"] = json!("#abcdef");
        wanted["highlight"]["syntax"]["comment"]["font_style"] = json!("normal");
        wanted["highlight"]["editor.background"] = json!("#000");
        wanted["radius"] = json!(3);
        assert_ne!(plain, wanted);
        let changed = dark(json!({
            "radius": 3,
            "colors": { "ring": "#ffffff" },
            "highlight": {
                "editor.background": "#000",
                "syntax": { "keyword": { "color": "#abcdef" }, "comment": { "font_style": "normal" } },
            },
        }));
        assert_eq!(changed.unwrap(), wanted);
    }

    #[test]
    fn says_what_is_wrong_with_an_override() {
        let at = |message: &str| vec![format!("overrides/adventure-override.json: {message}")];
        // Gogh's Adventure is only dark
        assert_eq!(
            adventure(json!({ "name": "Adventure", "mode": "light" })).unwrap_err(),
            at("Adventure has no light mode")
        );
        assert_eq!(
            adventure(json!({ "name": "Nord", "mode": "dark" })).unwrap_err(),
            at("there is no theme Nord in this file's theme")
        );
        assert_eq!(
            adventure(json!({ "name": "Adventure" })).unwrap_err(),
            at("a theme needs its name and its mode")
        );
        for (entry, message) in [
            (
                json!({ "colors": { "backgruond": "#000000" } }),
                "Adventure: colors.backgruond is an unknown key",
            ),
            (json!({ "colour": {} }), "Adventure: colour is an unknown key"),
            (
                json!({ "highlight": { "syntax": { "keywrod": {} } } }),
                "Adventure: highlight: syntax: keywrod is an unknown key",
            ),
            (
                json!({ "colors": { "ring": "red" } }),
                "Adventure: colors.ring is \"red\", and not a colour such as \"#1d1f21\"",
            ),
            (json!({ "colors": { "ring": 7 } }), "Adventure: colors.ring is 7, and not string or null"),
            (
                json!({ "colors": { "ring": null } }),
                "Adventure: colors.ring is null, but an override can't delete anything",
            ),
            (
                json!({ "highlight": { "syntax": { "keyword": { "color": "#12" } } } }),
                "Adventure: highlight: syntax: keyword: color is \"#12\", and not a colour such as \"#1d1f21\"",
            ),
            (json!({ "mode": "grey" }), "Adventure: mode is \"grey\", and not one of [\"light\",\"dark\"]"),
        ] {
            assert_eq!(dark(entry).unwrap_err(), at(message));
        }

        let entry = json!({ "name": "Adventure", "mode": "dark" });
        for (file, over, message) in [
            (
                "no-such-override.json",
                json!({ "themes": [entry] }),
                "there is no theme generated/no-such.json",
            ),
            ("adventure.json", json!({ "themes": [entry] }), "the name doesn't end in -override.json"),
            ("adventure-override.json", json!({ "themes": [] }), "it has no themes"),
            (
                "adventure-override.json",
                json!({ "themes": [entry, entry] }),
                "Adventure is there twice with the mode dark",
            ),
            (
                "adventure-override.json",
                json!({ "name": "Nord", "themes": [entry] }),
                "the name is \"Nord\", but this file is for \"Adventure\"",
            ),
            (
                "adventure-override.json",
                json!({ "author": "me", "themes": [entry] }),
                "author can't be overridden, so it has to be the same as in the theme or left out",
            ),
        ] {
            assert_eq!(with(file, &over.to_string()).unwrap_err(), [format!("overrides/{file}: {message}")]);
        }
        // a copy of the whole file is fine
        let copy = fs::read_to_string(themes().join("generated/adventure.json")).unwrap();
        assert!(copy.contains("\"url\""));
        with("adventure-override.json", &copy).unwrap();
        let problems = with("adventure-override.json", "{").unwrap_err();
        assert!(
            problems.len() == 1 && problems[0].starts_with("overrides/adventure-override.json: EOF"),
            "{problems:?}"
        );
    }

    /// With the theme, the key and the ratio.
    #[test]
    fn an_override_can_not_make_a_theme_hard_to_see() {
        for (colors, message) in [
            // black on nearly black
            (
                json!({ "link": "#000000" }),
                "Adventure: link on background has a contrast of 1.02, and needs 4.5",
            ),
            (
                json!({ "ring": "#333333" }),
                "Adventure: ring on background has a contrast of 1.62, and needs 3",
            ),
            // the text is there, but one can see through it
            (
                json!({ "popover.foreground": "#ffffff00" }),
                "Adventure: popover.foreground on popover.background has a contrast of 1.00, and needs 4.5",
            ),
            (json!({ "background": "#04040480" }), "Adventure: background must be opaque"),
        ] {
            let problems = dark(json!({ "colors": colors })).unwrap_err();
            assert!(problems.iter().any(|p| p == message), "{message}: {problems:#?}");
        }
        // gpui-kit shows only a fifth of this, so the letters that match can still be read
        dark(json!({ "colors": { "list.active.background": "#ffffff" } })).unwrap();
        let problems = dark(json!({ "colors": { "list.hover.background": "#ffffff" } })).unwrap_err();
        assert!(problems.iter().any(|p| p.contains("foreground on list.hover.background")), "{problems:?}");
    }

    #[test]
    fn slugs() {
        for (name, wanted) in [
            ("Tomorrow Night Bright", "tomorrow-night-bright"),
            ("Ibm 3270 (High Contrast)", "ibm-3270-high-contrast"),
            ("One Dark Classic - Cool", "one-dark-classic-cool"),
            ("Vs Code Dark+", "vs-code-dark"),
        ] {
            assert_eq!(slug(name), wanted);
        }
    }
}
