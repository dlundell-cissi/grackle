//! What the user can choose. The themes, the font, the contrast and how searches match are in the settings
//! file, and have dialogs or keys; a Preferences dialog will change the rest, which are always the defaults until then.

use crate::icons::BUILT_IN;
use crate::state;
use crate::theme::{Font, SYSTEM};
use gpui_kit::Global;
use grackle_index::query::Matching;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use toml_edit::{DocumentMut, Item, Value};

pub struct Settings {
    /// Esc closes the window. Otherwise it clears the search.
    pub esc_closes: bool,
    /// Remember the last searches. Off to begin with, because they can be private. When it is off, all that
    /// were saved are deleted (`Store::delete_history`), at the latest at the next start.
    pub search_history_enabled: bool,
    /// When folders come before files, with Everything's numbers: 0 when ascending, 1 always, 2 never,
    /// 3 when descending.
    pub folders_first: u8,
    /// Numbers in names are sorted as numbers: 3, 20, 100.
    pub natural_sort: bool,
    /// What opens a file, with Everything's numbers: 0 as on the desktop, 1 a single click, 2 a double click.
    pub single_click_open: u8,
    /// `theme` in the file, by its name. None is `SYSTEM`, and isn't there.
    pub theme: Option<String>,
    /// `icon_theme` in the file: the folder name of the icon theme, or one of the names in icons.rs. None is
    /// `BUILT_IN`, and isn't there.
    pub icon_theme: Option<String>,
    /// `font` and `font_size` in the file. The names are Everything's, but the size is in points, as in
    /// the desktop's own settings.
    pub font: Font,
    /// `high_contrast` in the file. None is as in the desktop, and isn't there.
    pub high_contrast: Option<bool>,
    /// `correct_colors` in the file, only when it is on. Whether a theme's colours are changed where they are hard to
    /// see.
    pub correct_colors: bool,
    /// `match_case` in the file, only when it is on. For new windows: each has its own from then on.
    pub match_case: bool,
    /// `match_regex`, likewise.
    pub match_regex: bool,
    /// `match_diacritics`, likewise. When it is off, `e` finds `é` too.
    pub match_diacritics: bool,
    /// None keeps the settings in memory only.
    path: Option<PathBuf>,
    /// What the user has to know about the file.
    problem: Option<Problem>,
}

/// For a dialog.
#[derive(Clone, Debug, PartialEq)]
pub struct Problem {
    pub title: &'static str,
    pub detail: String,
}

impl Settings {
    pub fn open(path: Option<PathBuf>) -> Settings {
        let mut problem = None;
        let file = path.as_deref().and_then(|p| read(p, &mut problem)).unwrap_or_default();
        let bad = |key| eprintln!("grackle: \"{key}\" in the settings is not usable, using the default");
        let text = |key| {
            file.get(key).and_then(|v| {
                let text = v.as_str();
                if text.is_none() {
                    bad(key);
                }
                text.filter(|t| !t.is_empty()).map(String::from)
            })
        };
        let size = file.get(FONT_SIZE).and_then(|v| {
            let size = v.as_float().or(v.as_integer().map(|n| n as f64)).filter(|n| (1. ..=100.).contains(n));
            if size.is_none() {
                bad(FONT_SIZE);
            }
            size.map(|n| n as f32)
        });
        let on = |key| {
            file.get(key).and_then(|v| {
                let on = v.as_bool();
                if on.is_none() {
                    bad(key);
                }
                on
            })
        };
        Settings {
            theme: text(THEME),
            icon_theme: text(ICON_THEME),
            font: Font { family: text(FONT), size },
            high_contrast: on(HIGH_CONTRAST),
            correct_colors: on(CORRECT_COLORS).unwrap_or_default(),
            match_case: on(MATCH_CASE).unwrap_or_default(),
            match_regex: on(MATCH_REGEX).unwrap_or_default(),
            match_diacritics: on(MATCH_DIACRITICS).unwrap_or_default(),
            path,
            problem,
            ..Settings::default()
        }
    }

    /// Change the theme and save it.
    pub fn set_theme(&mut self, name: String) {
        self.theme = Some(name).filter(|n| n != SYSTEM);
        self.save([(THEME, self.theme.as_deref().map(Value::from))]);
    }

    /// Change the icon theme and save it.
    pub fn set_icon_theme(&mut self, id: String) {
        self.icon_theme = Some(id).filter(|i| i != BUILT_IN);
        self.save([(ICON_THEME, self.icon_theme.as_deref().map(Value::from))]);
    }

    /// Change the font and save it.
    pub fn set_font(&mut self, font: Font) {
        self.font = font;
        let (family, size) = (self.font.family.as_deref().map(Value::from), self.font.size.map(number));
        self.save([(FONT, family), (FONT_SIZE, size)]);
    }

    /// Change the contrast and save it.
    pub fn set_high_contrast(&mut self, high_contrast: Option<bool>) {
        self.high_contrast = high_contrast;
        self.save([(HIGH_CONTRAST, high_contrast.map(Value::from))]);
    }

    /// Change whether themes are corrected and save it.
    pub fn set_correct_colors(&mut self, correct: bool) {
        self.correct_colors = correct;
        self.save([(CORRECT_COLORS, correct.then(|| correct.into()))]);
    }

    /// Change how searches match and save it.
    pub fn set_matching(&mut self, matching: Matching) {
        self.match_case = matching.case;
        self.match_regex = matching.regex;
        self.match_diacritics = !matching.ignore_diacritics;
        let values = [
            (MATCH_CASE, self.match_case),
            (MATCH_REGEX, self.match_regex),
            (MATCH_DIACRITICS, self.match_diacritics),
        ];
        self.save(values.map(|(key, on)| (key, on.then(|| on.into()))));
    }

    /// For a new window.
    pub fn matching(&self) -> Matching {
        Matching {
            case: self.match_case,
            regex: self.match_regex,
            ignore_diacritics: !self.match_diacritics,
        }
    }

    /// The rest of the file stays as it is, with its comments.
    fn save<const N: usize>(&mut self, values: [(&str, Option<Value>); N]) {
        let Some(path) = &self.path else { return };
        let Some(mut file) = read(path, &mut self.problem) else { return };
        for (key, value) in values {
            set(&mut file, key, value);
        }
        // a link to a file elsewhere stays a link
        let target = fs::canonicalize(path).unwrap_or(path.clone());
        if let Err(e) = state::write(&target, file.to_string()) {
            eprintln!("grackle: {}: can't save it: {e}", path.display());
        }
    }

    /// Only once for each problem.
    pub fn take_problem(&mut self) -> Option<Problem> {
        self.problem.take()
    }

    pub fn folders_first(&self, desc: bool) -> bool {
        match self.folders_first {
            0 => !desc,
            1 => true,
            2 => false,
            _ => desc,
        }
    }

    /// `desktop` is what the desktop does.
    pub fn single_click(&self, desktop: bool) -> bool {
        match self.single_click_open {
            1 => true,
            2 => false,
            _ => desktop,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            esc_closes: true,
            search_history_enabled: false,
            folders_first: 0,
            natural_sort: true,
            single_click_open: 0,
            theme: None,
            icon_theme: None,
            font: Font::default(),
            high_contrast: None,
            correct_colors: false,
            match_case: false,
            match_regex: false,
            match_diacritics: false,
            path: None,
            problem: None,
        }
    }
}

impl Global for Settings {}

const THEME: &str = "theme";
const ICON_THEME: &str = "icon_theme";
const FONT: &str = "font";
const FONT_SIZE: &str = "font_size";
const HIGH_CONTRAST: &str = "high_contrast";
const CORRECT_COLORS: &str = "correct_colors";
const MATCH_CASE: &str = "match_case";
const MATCH_REGEX: &str = "match_regex";
const MATCH_DIACRITICS: &str = "match_diacritics";

/// `$XDG_CONFIG_HOME/grackle/config.toml`
pub fn path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = dir.or_else(|| Some(std::env::home_dir()?.join(".config")))?;
    Some(dir.join("grackle/config.toml"))
}

/// A file that isn't TOML is set aside, and the settings start afresh. None means that there is a file which
/// must not be overwritten.
fn read(path: &Path, problem: &mut Option<Problem>) -> Option<DocumentMut> {
    let mut report = |title, detail: String| {
        eprintln!("grackle: {}: {detail}", path.display());
        *problem = Some(Problem { title, detail });
    };
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Some(DocumentMut::new()),
        Err(e) => {
            let detail = format!("{}: {e}. Grackle uses the default settings, and saves no changes to them.", path.display());
            report("The settings can't be read", detail);
            return None;
        }
    };
    let parsed = String::from_utf8(bytes).map_err(|_| "It is not text".to_string()).and_then(|text| {
        text.parse::<DocumentMut>().map_err(|e| {
            let line = e.span().map_or(1, |s| text[..s.start].matches('\n').count() + 1);
            format!("Line {line}: {}", e.message().trim())
        })
    });
    match parsed {
        Ok(file) => Some(file),
        Err(mistake) => {
            let title = "The settings file has a mistake";
            let aside = free_name(path);
            match fs::rename(path, &aside) {
                Ok(()) => {
                    let aside = aside.display();
                    report(
                        title,
                        format!("{mistake}. The file is now called {aside}, and Grackle uses the default settings."),
                    );
                    Some(DocumentMut::new())
                }
                Err(e) => {
                    let detail = format!("{mistake}. Grackle uses the default settings, and saves no changes, because it can't rename the file: {e}.");
                    report(title, detail);
                    None
                }
            }
        }
    }
}

/// `config.broken.toml`, or with a number if there is one: the user may still want the older one.
fn free_name(path: &Path) -> PathBuf {
    let names = std::iter::once("broken.toml".to_string()).chain((2..).map(|n| format!("broken-{n}.toml")));
    names
        .map(|extension| path.with_extension(extension))
        .find(|p| p.symlink_metadata().is_err())
        .unwrap_or_else(|| path.with_extension("broken.toml"))
}

/// Whole numbers without decimals, and 10.1 not as 10.100000381.
fn number(n: f32) -> Value {
    let text = n.to_string();
    text.parse::<i64>()
        .map(Value::from)
        .unwrap_or_else(|_| text.parse::<f64>().unwrap_or(n.into()).into())
}

/// None is the default, which isn't in the file.
fn set(file: &mut DocumentMut, key: &str, value: Option<Value>) {
    let Some(mut value) = value else {
        file.remove(key);
        return;
    };
    if let Some(old) = file.get(key).and_then(Item::as_value) {
        // a comment behind it
        *value.decor_mut() = old.decor().clone();
    }
    file[key] = Item::Value(value);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders() {
        for (folders_first, up, down) in [(0, true, false), (1, true, true), (2, false, false), (3, false, true)] {
            let s = Settings {
                folders_first,
                ..Default::default()
            };
            assert_eq!((s.folders_first(false), s.folders_first(true)), (up, down));
        }
    }

    #[test]
    fn font() {
        let dir = std::env::temp_dir().join(format!("grackle-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("grackle/config.toml");
        let open = || Settings::open(Some(path.clone()));
        let own = Font {
            family: Some("Noto \"Sans\"".into()),
            size: Some(10.1),
        };
        assert_eq!(open().font, Font::default());
        open().set_font(own.clone());
        assert_eq!(open().font, own);
        assert_eq!(fs::read_to_string(&path).unwrap(), "font = 'Noto \"Sans\"'\nfont_size = 10.1\n");
        open().set_font(Font::default());
        assert_eq!(open().font, Font::default());

        // a link stays one
        let real = dir.join("real.toml");
        fs::rename(&path, &real).unwrap();
        std::os::unix::fs::symlink(&real, &path).unwrap();
        open().set_font(own.clone());
        assert!(path.is_symlink());
        assert_eq!(open().font, own);

        // the rest of the file stays
        let text = "# mine\nfont = \"A\" # good\nother = [1,2]\n\n# more\n[table]\nfont = \"B\"\n";
        fs::write(&real, text).unwrap();
        assert_eq!(open().font.family.as_deref(), Some("A"));
        open().set_font(Font {
            family: Some("C".into()),
            size: Some(12.),
        });
        let expected = text.replace("\"A\"", "\"C\"").replace("[1,2]\n", "[1,2]\nfont_size = 12\n");
        assert_eq!(fs::read_to_string(&real).unwrap(), expected);

        for bad in ["\"x\"", "-3", "0", "nan", "inf"] {
            fs::write(&real, format!("font = 1\nfont_size = {bad}\n")).unwrap();
            assert_eq!((open().font, open().take_problem()), (Font::default(), None));
        }
        // the contrast is on its own, and what isn't chosen isn't there
        fs::write(&real, "font_size = 12\n").unwrap();
        for (chosen, line) in [(Some(true), "high_contrast = true\n"), (Some(false), "high_contrast = false\n"), (None, "")] {
            open().set_high_contrast(chosen);
            assert_eq!((open().high_contrast, open().font.size), (chosen, Some(12.)));
            assert_eq!(fs::read_to_string(&real).unwrap(), format!("font_size = 12\n{line}"));
        }
        fs::write(&real, "high_contrast = 1\n").unwrap();
        assert_eq!(open().high_contrast, None);

        // only what is on is there
        fs::write(&real, "font_size = 12\n").unwrap();
        for (case, regex, diacritics, lines) in [
            (true, false, false, "match_case = true\n"),
            (true, true, true, "match_case = true\nmatch_regex = true\nmatch_diacritics = true\n"),
            (false, true, false, "match_regex = true\n"),
            (false, false, false, ""),
        ] {
            let matching = Matching {
                case,
                regex,
                ignore_diacritics: !diacritics,
            };
            open().set_matching(matching);
            assert_eq!(open().matching(), matching);
            assert_eq!(fs::read_to_string(&real).unwrap(), format!("font_size = 12\n{lines}"));
        }
        fs::write(&real, "match_case = 1\nmatch_regex = \"yes\"\n").unwrap();
        assert_eq!(open().matching(), Settings::default().matching());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn themes() {
        let dir = std::env::temp_dir().join(format!("grackle-theme-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let open = || Settings::open(Some(path.clone()));
        let text = || fs::read_to_string(&path).unwrap();
        let some = |s: &str| Some(s.to_string());

        open().set_theme("Dracula".into());
        open().set_icon_theme("breeze".into());
        assert_eq!((open().theme, open().icon_theme), (some("Dracula"), some("breeze")));
        assert_eq!(text(), "theme = \"Dracula\"\nicon_theme = \"breeze\"\n");
        // System is the default for one, but not for the other
        open().set_theme(SYSTEM.into());
        open().set_icon_theme(SYSTEM.into());
        assert_eq!(text(), "icon_theme = \"System\"\n");
        open().set_icon_theme(BUILT_IN.into());
        assert_eq!(text(), "");
        fs::write(&path, "theme = 3\nicon_theme = \"\"\n").unwrap();
        assert_eq!((open().theme, open().icon_theme), (None, None));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn broken_file() {
        let dir = std::env::temp_dir().join(format!("grackle-broken-settings-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("config.toml");
        let open = || Settings::open(Some(path.clone()));
        // each is set aside under a name of its own
        for (content, name, mistake) in [
            (&b"font = \"A\"\nfont_size = \n"[..], "config.broken.toml", "Line 2: "),
            (b"font = \xff\n", "config.broken-2.toml", "It is not text"),
        ] {
            fs::write(&path, content).unwrap();
            let mut settings = open();
            let problem = settings.take_problem().unwrap();
            assert!(problem.detail.starts_with(mistake) && problem.detail.contains(name), "{problem:?}");
            assert_eq!((settings.take_problem(), &settings.font), (None, &Font::default()));
            assert_eq!(fs::read(dir.join(name)).unwrap(), content);
            assert!(!path.exists());
        }
        // it can break while Grackle runs, and the change is saved all the same
        let mut settings = open();
        assert_eq!(settings.take_problem(), None);
        fs::write(&path, "[").unwrap();
        settings.set_font(Font { family: None, size: Some(12.) });
        assert!(settings.take_problem().unwrap().detail.contains("config.broken-3.toml"));
        assert_eq!(open().font.size, Some(12.));

        // what can't even be read stays as it is
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let mut settings = open();
        assert!(settings.take_problem().is_some());
        settings.set_font(Font::default());
        assert!(path.is_dir());
        fs::remove_dir_all(&dir).unwrap();
    }
}
