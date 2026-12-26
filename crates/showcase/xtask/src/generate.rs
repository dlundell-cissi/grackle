//! From Gogh's terminal colours to gpui-kit's theme files.

use crate::gogh::{self, Gogh};
use serde_json::{Map, Value, json};
use showcase_core::files::slug;
use showcase_core::{Color, DISTINCT, GRAPHICS, TEXT, TerminalPalette, light, readable, readable_towards, shade, text_on};
use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs;
use std::path::Path;

/// What the generator writes.
pub struct Files {
    /// The text of each file in `generated/`, by its name.
    pub themes: BTreeMap<String, String>,
    pub attribution: String,
    pub report: String,
}

pub fn all(dir: &Path) -> Result<Files, String> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir.join("gogh")).map_err(|e| e.to_string())? {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().is_some_and(|e| e == "yml") {
            let theme = gogh::parse(&gogh::read(&path)?).map_err(|e| format!("{}: {e}", path.display()))?;
            let slug = slug(&theme.name);
            if let Some(other) = found.insert(slug.clone(), theme) {
                return Err(format!("{} and another theme would both be {slug}.json", other.name));
            }
        }
    }
    Ok(Files {
        attribution: attribution(&gogh::commit(dir)?, &found),
        report: report(&found),
        themes: found.iter().map(|(slug, theme)| (format!("{slug}.json"), file(theme))).collect(),
    })
}

/// Also removes the files of themes that are gone.
pub fn write(dir: &Path, files: &Files) -> Result<(), String> {
    let error = |e: std::io::Error| e.to_string();
    let generated = dir.join("generated");
    fs::create_dir_all(&generated).map_err(error)?;
    for entry in fs::read_dir(&generated).map_err(error)? {
        let entry = entry.map_err(error)?;
        if !files.themes.contains_key(&*entry.file_name().to_string_lossy()) {
            fs::remove_file(entry.path()).map_err(error)?;
        }
    }
    for (name, text) in &files.themes {
        fs::write(generated.join(name), text).map_err(error)?;
    }
    fs::write(dir.join("REPORT.md"), &files.report).map_err(error)?;
    fs::write(dir.join("ATTRIBUTION.md"), &files.attribution).map_err(error)
}

fn file(theme: &Gogh) -> String {
    let set = json!({
        "$schema": "../.theme-schema.json",
        "name": theme.name,
        "author": theme.author,
        "url": theme.url,
        "themes": [{
            "name": theme.name,
            "mode": if theme.dark { "dark" } else { "light" },
            "colors": colors(&theme.palette, theme.dark),
            "highlight": highlight(&theme.palette),
        }],
    });
    serde_json::to_string_pretty(&sorted(set)).unwrap() + "\n"
}

/// The order of keys depends on a feature of serde_json, which any crate in the build can turn on. Sorted ones come
/// out the same with it and without.
fn sorted(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let map: BTreeMap<_, _> = map.into_iter().map(|(k, v)| (k, sorted(v))).collect();
            Value::Object(Map::from_iter(map))
        }
        Value::Array(list) => list.into_iter().map(sorted).collect(),
        other => other,
    }
}

/// How gpui-kit writes a colour with this opacity, from 0 to 255.
fn translucent(c: Color, opacity: u8) -> String {
    format!("{c}{opacity:02x}")
}

/// `dark` is what Gogh calls the theme.
fn colors(p: &TerminalPalette, dark: bool) -> Value {
    let c = p.derive();
    let (surface, raised, text, selection) = (c.surface, c.raised_surface, c.text, c.selection);
    let on = |back| text_on(back, &[surface, text]);
    let secondary = shade(raised, text, 0.06);

    // gpui-kit shows at most a fifth of the colour of a selected row
    let over = |c: Color, opacity: u8| surface.mix(c, opacity as f32 / 255.);
    let tint = (8..=51).rev().find(|o| over(c.accent, *o).contrast(text) >= TEXT);
    let (active, tint) = tint.map(|o| (c.accent, o)).unwrap_or_else(|| {
        let away = if text.luminance() > surface.luminance() { Color::BLACK } else { Color::WHITE };
        (away, 51)
    });
    let (even, hover) = (shade(surface, text, 0.03), shade(surface, text, 0.08));
    let highlight = readable_towards(c.accent, text, &[surface, even, hover, over(active, tint)], TEXT);
    let link = readable_towards(c.accent, text, &[surface, raised], TEXT);
    let icon = |ix: usize| readable(p.ansi[ix], &[surface, raised], GRAPHICS);

    let mut all = Map::new();
    let mut set = |key: &str, color: String| {
        all.insert(key.into(), color.into());
    };
    for (key, color) in [
        ("background", surface),
        ("foreground", text),
        ("border", c.border),
        ("input.border", c.border),
        ("window.border", c.border),
        ("ring", c.accent),
        ("caret", readable(p.cursor, &[surface, raised], GRAPHICS)),
        ("selection.background", selection),
        ("link", link),
        ("link.hover", link),
        ("link.active", link),
        ("muted.background", raised),
        ("muted.foreground", c.muted_text),
        ("popover.background", raised),
        ("popover.foreground", text),
        // what gpui-kit calls accent is behind the item under the mouse
        ("accent.background", selection),
        ("accent.foreground", text),
        ("accordion.background", surface),
        ("group_box.background", raised),
        ("group_box.foreground", text),
        ("group_box.title.foreground", c.muted_text),
        ("description_list.label.background", raised),
        ("description_list.label.foreground", c.muted_text),
        ("list.background", surface),
        ("list.even.background", even),
        ("list.head.background", raised),
        ("list.hover.background", hover),
        ("list.active.border", c.accent),
        ("list.highlight.foreground", highlight),
        ("table.background", surface),
        ("table.even.background", even),
        ("table.head.background", raised),
        ("table.head.foreground", c.muted_text),
        ("table.foot.background", raised),
        ("table.foot.foreground", c.muted_text),
        ("table.hover.background", hover),
        ("table.active.border", c.accent),
        ("table.row.border", c.border),
        ("tab_bar.background", raised),
        ("tab_bar.segmented.background", raised),
        ("tab.background", raised),
        ("tab.foreground", c.muted_text),
        ("tab.active.background", surface),
        ("tab.active.foreground", text),
        ("title_bar.background", raised),
        ("title_bar.border", c.border),
        ("sidebar.background", raised),
        ("sidebar.foreground", text),
        ("sidebar.border", c.border),
        ("sidebar.accent.background", selection),
        ("sidebar.accent.foreground", text),
        ("sidebar.primary.background", c.accent),
        ("sidebar.primary.foreground", c.accent_text),
        ("scrollbar.background", surface),
        ("scrollbar.thumb.background", c.border),
        ("scrollbar.thumb.hover.background", c.muted_text),
        ("progress.bar.background", c.accent),
        ("slider.background", c.accent),
        ("slider.thumb.background", c.accent_text),
        ("switch.background", c.border),
        ("switch.thumb.background", surface),
        ("skeleton.background", secondary),
        ("drag.border", c.accent),
        ("chart.1", icon(4)),
        ("chart.2", icon(5)),
        ("chart.3", icon(6)),
        ("chart.4", icon(2)),
        ("chart.5", icon(3)),
        ("chart.bullish", c.success),
        ("chart.bearish", c.error),
        ("chart.grid", c.border),
    ] {
        set(key, color.to_string());
    }
    for (key, back, front) in [
        ("primary", c.accent, c.accent_text),
        ("secondary", secondary, text),
        ("danger", c.error, on(c.error)),
        ("warning", c.warning, on(c.warning)),
        ("success", c.success, on(c.success)),
        ("info", c.info, on(c.info)),
    ] {
        set(&format!("{key}.background"), back.to_string());
        set(&format!("{key}.foreground"), front.to_string());
        set(&format!("{key}.hover.background"), shade(back, front, 0.1).to_string());
        set(&format!("{key}.active.background"), shade(back, front, 0.2).to_string());
    }
    for (key, normal, bright) in base(p) {
        set(&format!("base.{key}"), normal.to_string());
        set(&format!("base.{key}.light"), light(normal, bright, dark).unwrap_or(bright).to_string());
    }
    set("list.active.background", translucent(active, tint));
    set("table.active.background", translucent(active, tint));
    set("drop_target.background", translucent(c.accent, 0x33));
    set("overlay", translucent(Color::BLACK, 0x66));
    all.into()
}

/// The terminal's six colours with a hue, each with its bright version.
fn base(p: &TerminalPalette) -> [(&'static str, Color, Color); 6] {
    let names = ["red", "green", "yellow", "blue", "magenta", "cyan"];
    std::array::from_fn(|ix| (names[ix], p.ansi[ix + 1], p.ansi[ix + 9]))
}

/// For source code, which gpui-kit's editor shows. All of its colours can be read as text.
fn highlight(p: &TerminalPalette) -> Value {
    let c = p.derive();
    let back = c.surface;
    let ansi = |ix: usize| readable(p.ansi[ix], &[back, c.raised_surface], TEXT).to_string();
    let plain = |color: String| json!({ "color": color });
    let [red, green, yellow, blue, magenta, cyan] = [1, 2, 3, 4, 5, 6].map(ansi);
    let [text, muted] = [c.text, c.muted_text].map(|c| c.to_string());

    let mut all = Map::new();
    for (key, color) in [
        ("error", c.error),
        ("warning", c.warning),
        ("success", c.success),
        ("info", c.info),
        ("hint", c.muted_text),
    ] {
        all.insert(key.into(), color.to_string().into());
        all.insert(format!("{key}.background"), back.mix(color, 0.15).to_string().into());
        all.insert(format!("{key}.border"), color.to_string().into());
    }
    for (key, color) in [
        ("editor.background", back),
        ("editor.foreground", c.text),
        ("editor.active_line.background", c.raised_surface),
        ("editor.line_number", c.muted_text),
        ("editor.active_line_number", c.text),
    ] {
        all.insert(key.into(), color.to_string().into());
    }
    let mut syntax = Map::new();
    for (color, keys) in [
        (&red, &["tag", "variable.special"][..]),
        (&green, &["string", "text.literal"]),
        (&yellow, &["type", "enum", "constructor", "attribute", "label"]),
        (&blue, &["function", "link_text", "primary"]),
        (&magenta, &["keyword", "preproc", "tag.doctype"]),
        (
            &cyan,
            &[
                "operator",
                "string.escape",
                "string.regex",
                "string.special",
                "string.special.symbol",
                "punctuation.special",
            ],
        ),
        (&ansi(11), &["boolean", "constant", "number", "variant"]),
        (&text, &["embedded", "property", "variable"]),
        (
            &muted,
            &[
                "hint",
                "predictive",
                "punctuation",
                "punctuation.bracket",
                "punctuation.delimiter",
                "punctuation.list_marker",
            ],
        ),
    ] {
        syntax.extend(keys.iter().map(|k| (k.to_string(), plain(color.clone()))));
    }
    for key in ["comment", "comment_doc"] {
        syntax.insert(key.into(), json!({ "color": muted, "font_style": "italic" }));
    }
    syntax.insert("link_uri".into(), json!({ "color": cyan, "font_style": "underline" }));
    syntax.insert("title".into(), json!({ "color": blue, "font_weight": 700 }));
    syntax.insert("emphasis".into(), json!({ "font_style": "italic" }));
    syntax.insert("emphasis.strong".into(), json!({ "font_weight": 700 }));
    all.insert("syntax".into(), syntax.into());
    all.into()
}

/// The hues in OKLCH that pass for blue, from cyan to violet.
const BLUE: std::ops::RangeInclusive<f32> = 205. ..=300.;
/// Less chroma than this looks grey.
const GREY: f32 = 0.03;

/// What the generator had to decide, for whoever makes overrides.
fn report(themes: &BTreeMap<String, Gogh>) -> String {
    let (mut derived, mut close, mut blues) = (String::new(), String::new(), String::new());
    let (mut count, mut in_themes) = (0, 0);
    for theme in themes.values() {
        let before = count;
        for (key, normal, bright) in base(&theme.palette) {
            let Some(light) = light(normal, bright, theme.dark) else { continue };
            count += 1;
            writeln!(derived, "| {} | `base.{key}.light` | `{normal}` | `{bright}` | `{light}` |", theme.name).unwrap();
            if normal.difference(light) < DISTINCT {
                writeln!(close, "- {}: `base.{key}.light`, `{light}`", theme.name).unwrap();
            }
        }
        in_themes += (count > before) as usize;

        let blue = theme.palette.ansi[4];
        let [_, chroma, hue] = blue.oklch();
        if chroma < GREY || !BLUE.contains(&hue) {
            let what = match hue {
                _ if chroma < GREY => "grey",
                0. ..20. => "pink",
                20. ..40. => "red",
                40. ..80. => "orange",
                80. ..115. => "yellow",
                115. ..165. => "green",
                165. ..205. => "teal",
                300. ..325. => "purple",
                _ => "pink",
            };
            let ui = theme.palette.derive();
            writeln!(blues, "| {} | `{blue}` | {what} | {hue:.0}° | `{}` | `{}` |", theme.name, ui.info, ui.accent).unwrap();
        }
    }
    let close = if close.is_empty() {
        String::new()
    } else {
        format!("These are so close to white already that the two still look alike:\n\n{close}\n")
    };
    format!(
        "# Report\n\n\
        `cargo xtask themes` writes this file. Changes by hand are lost. It lists what may need an override. Overrides \
        and the themes in `showcase/` are not in here.\n\n\
        ## Blue that isn't blue\n\n\
        In these themes `base.blue` has a hue below {}° or above {}° in OKLCH, or is grey. `info` is made from it, or from \
        its bright version. The accent is the most readable of blue, magenta and cyan, so it may be from it too.\n\n\
        | Theme | `base.blue` | Looks | Hue | `info.background` | `primary.background` |\n|---|---|---|---|---|---|\n{blues}\n\
        ## Derived light colours\n\n\
        Gogh's bright colour is used for `base.*.light` if it differs from the normal one by {DISTINCT} or more (ΔE in \
        OKLCH). Here it doesn't, so it is made from the normal one. That is {count} colours in {in_themes} of the {} \
        themes.\n\n{close}\
        | Theme | Key | Normal | Gogh's bright one | Derived |\n|---|---|---|---|---|\n{derived}",
        BLUE.start(),
        BLUE.end(),
        themes.len(),
    )
}

fn attribution(commit: &str, themes: &BTreeMap<String, Gogh>) -> String {
    let mut text = format!(
        "# Attribution\n\n\
        `cargo xtask themes` writes this file. Changes by hand are lost.\n\n\
        The files in `gogh/` are unchanged copies from [Gogh](https://github.com/Gogh-Co/Gogh), commit `{commit}`, and the \
        files in `generated/` are made from them.\n\n\
        - Copyright (c) 2024 Gogh\n\
        - Licence: MIT OR Apache-2.0. `LICENSE`, `LICENSE-MIT` and `LICENSE-APACHE` in `gogh/` are Gogh's own files.\n\n\
        `.theme-schema.json` is an unchanged copy from [gpui-kit](https://github.com/longbridge/gpui-kit), Apache-2.0.\n\n\
        ## Other licences\n\n"
    );
    let other: Vec<_> = themes.values().filter_map(|t| Some((t, t.licence.as_ref()?))).collect();
    if other.is_empty() {
        text += "No theme file says anything about a licence of its own.\n";
    } else {
        text += "These files say something about a licence. Look at each of them before you use it.\n\n";
        for (theme, line) in other {
            writeln!(text, "- {}: `{line}`", theme.name).unwrap();
        }
    }
    let unknown = themes.values().filter(|t| t.author.is_none()).count();
    write!(
        text,
        "\n## Authors\n\nAs Gogh names them. For {unknown} of the {} themes it names nobody.\n\n| Theme | Author |\n|---|---|\n",
        themes.len()
    )
    .unwrap();
    for theme in themes.values() {
        let Some(author) = &theme.author else { continue };
        // a bare @ would name a user of GitHub
        let author = author.replace('|', "\\|").replace('@', "&#64;");
        let author = theme.url.as_ref().map(|url| format!("[{author}]({url})")).unwrap_or(author);
        writeln!(text, "| {} | {author} |", theme.name).unwrap();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir() -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../themes")
    }

    #[test]
    fn the_committed_files_are_up_to_date() {
        let dir = dir();
        let files = all(&dir).unwrap();
        let hint = "run cargo xtask themes";
        assert_eq!(fs::read_to_string(dir.join("ATTRIBUTION.md")).unwrap(), files.attribution, "{hint}");
        assert_eq!(fs::read_to_string(dir.join("REPORT.md")).unwrap(), files.report, "{hint}");
        let mut committed: Vec<_> = fs::read_dir(dir.join("generated"))
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        committed.sort();
        assert!(committed.iter().eq(files.themes.keys()), "other files in generated/; {hint}");
        for (name, text) in &files.themes {
            assert!(fs::read_to_string(dir.join("generated").join(name)).unwrap() == *text, "{name} is old; {hint}");
        }
    }

    /// A terminal's colours can be anything, and no theme should need an override to be readable.
    #[test]
    fn any_palette_is_valid() {
        let shades = [0x00, 0x33, 0x66, 0x77, 0x99, 0xcc, 0xff];
        for ix in 0..shades.len().pow(3) {
            let [r, g, b] = [ix / 49, ix / 7 % 7, ix % 7].map(|ix| shades[ix]);
            let background = Color { r, g, b };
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
                let problems = showcase_core::files::validate(&json!({ "colors": colors(&palette, background.is_dark()) }));
                assert!(problems.is_empty(), "{other} on {background}: {problems:?}");
            }
        }
    }

    #[test]
    fn reads_gogh() {
        let text = fs::read_to_string(dir().join("gogh/Adventure.yml")).unwrap();
        let theme = gogh::parse(&text).unwrap();
        assert_eq!((theme.name.as_str(), theme.dark, theme.licence), ("Adventure", true, None));
        assert_eq!(theme.author.unwrap(), "hongzimao");
        assert_eq!(theme.url.unwrap(), "https://github.com/hongzimao/iTerm2-Color-Schemes");
        assert_eq!(theme.palette.ansi[1], Color::hex(0xd84a33));
        for (from, to, message) in [
            ("name: 'Adventure'", "", "name is missing"),
            ("variant: 'dark'", "variant: 'grey'", "variant is \"grey\", and not dark or light"),
            ("color_16: ", "color_17: ", "color_16 is missing"),
            ("cursor: '#FEFFFF'", "cursor: 'red'", "cursor is \"red\" and not a colour such as #1d1f21"),
        ] {
            assert_eq!(gogh::parse(&text.replace(from, to)).err().unwrap(), message);
        }
        // both in one, as in a few files, and a licence
        let text = text.replace("author_name", "a").replace("author_url", "b") + "# License: CC-BY\n";
        let theme = gogh::parse(&text).unwrap();
        assert_eq!(
            (theme.author.as_deref(), theme.url.as_deref()),
            (Some("hongzimao"), Some("https://github.com/hongzimao/iTerm2-Color-Schemes"))
        );
        assert_eq!(theme.licence.unwrap(), "# License: CC-BY");
    }
}
