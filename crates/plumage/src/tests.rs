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
fn every_theme_has_enough_contrast() {
    assert!(!THEMES.is_empty());
    for theme in THEMES {
        check(&theme.palette.derive(), &theme.name);
    }
}

/// The user's own themes can have any colours.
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
fn what_is_readable_stays_as_it_is() {
    let theme = THEMES.iter().find(|t| t.name == "Dracula").unwrap();
    let ui = theme.palette.derive();
    assert!(ui.dark);
    assert_eq!((ui.surface, ui.text), (theme.palette.background, theme.palette.foreground));
}

#[test]
fn light_and_dark() {
    let is_dark = |name: &str| THEMES.iter().find(|t| t.name == name).unwrap().palette.derive().dark;
    assert!(is_dark("Nord") && is_dark("Solarized Dark"));
    assert!(!is_dark("Solarized Light") && !is_dark("Catppuccin Latte"));
    // where the two meet, both can be read
    for v in 0..=255 {
        let grey = Color { r: v, g: v, b: v };
        assert_eq!(grey.is_dark(), v <= 117, "{grey}");
        assert!(text_on(grey, &[]).contrast(grey) >= TEXT);
    }
}

const FILE: &str = include_str!("../themes/3024.yml");

#[test]
fn reads_a_file() {
    let theme = parse(FILE).unwrap();
    assert_eq!((&*theme.name, &*theme.author), ("3024", "Jan T. Sott (http://github.com/idleberg)"));
    assert_eq!((theme.palette.ansi[0], theme.palette.ansi[15]), (Color::hex(0x090300), Color::hex(0xf7f7f7)));
    assert_eq!(theme.palette.background, Color::hex(0x090300));
    assert_eq!(THEMES.iter().find(|t| t.name == "3024"), Some(&theme));
    // other ways to write the same
    let name = |line: &str| parse(&FILE.replace("name: '3024'", line)).map(|t| t.name.into_owned());
    assert_eq!(name("name: \"It's\" # yes").unwrap(), "It's");
    assert_eq!(name("name: 'It''s #1'").unwrap(), "It's #1");
    assert_eq!(name("name: Plain name # comment").unwrap(), "Plain name");
    assert_eq!(parse(&FILE.replace('\n', "\r\n")).unwrap(), theme);
}

#[test]
fn says_what_is_wrong_with_a_file() {
    for (from, to, message) in [
        ("name: '3024'", "", "name is missing"),
        ("name: '3024'", "name: ''", "name is missing"),
        ("name: '3024'", "name: '3024", "no closing quote for name"),
        ("name: '3024'", "nothing", "no key in the line \"nothing\""),
        ("color_16: ", "color_17: ", "color_16 is missing"),
        ("color_16: ", "color_15: ", "color_15 is there twice"),
        ("cursor: '#A5A2A2'", "cursor: 'red'", "cursor is \"red\" and not a colour such as #1d1f21"),
        ("cursor: '#A5A2A2'", "cursor: '#A5A2é'", "cursor is \"#A5A2é\" and not a colour such as #1d1f21"),
    ] {
        assert_eq!(parse(&FILE.replace(from, to)).unwrap_err(), message);
    }
}

#[test]
fn themes_of_the_user() {
    let dir = std::env::temp_dir().join(format!("plumage-test-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("folder.yml")).unwrap();
    let write = |file: &str, text: &str| std::fs::write(dir.join(file), text).unwrap();
    write("a.yml", &FILE.replace("'3024'", "'dracula'"));
    write("b.yaml", &FILE.replace("'3024'", "'My own'"));
    write("bad.yml", "name: 'Bad'");
    write("large.yml", &"#\n".repeat(40_000));
    write("notes.txt", "not a theme");
    let (own, problems) = read_dir(&dir);
    std::fs::remove_dir_all(&dir).unwrap();

    assert_eq!(own.iter().map(|t| &*t.name).collect::<Vec<_>>(), ["dracula", "My own"]);
    let files: Vec<_> = problems.iter().map(|p| p.rsplit('/').next().unwrap()).collect();
    assert_eq!(
        files,
        ["bad.yml: color_01 is missing", "folder.yml: not a file", "large.yml: too large for a theme"]
    );

    // one replaces Dracula, and one is new
    let all = merge(own);
    assert_eq!(all.len(), THEMES.len() + 1);
    assert!(all.iter().any(|t| t.name == "dracula") && !all.iter().any(|t| t.name == "Dracula"));
    assert!(all.is_sorted_by_key(|t| t.name.to_lowercase()));
    assert_eq!(read_dir(&dir), (vec![], vec![]));
}
