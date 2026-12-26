//! What the user can choose, and the settings file that it is in. It is chosen in the Preferences dialog, in dialogs of
//! its own, in the menu and with keys.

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
    /// `folders_first` in the file, likewise for the next four. Folders come before files, also when descending.
    pub folders_first: bool,
    /// Numbers in names are sorted as numbers: 3, 20, 100.
    pub natural_sort: bool,
    /// Also files whose name, or that of a folder they are in, begins with a dot.
    pub show_hidden_files: bool,
    /// Esc closes the window. Otherwise it clears the search.
    pub esc_closes: bool,
    /// Remember the last searches. Off to begin with, because they can be private. When it is off, all that
    /// were saved are deleted (`Store::delete_history`), at the latest at the next start.
    pub search_history_enabled: bool,
    /// `theme` in the file, by its name. None is `SYSTEM`, and isn't there.
    pub theme: Option<String>,
    /// `icon_theme` in the file: the folder name of the icon theme, or one of the names in icons.rs. None is
    /// `BUILT_IN`, and isn't there.
    pub icon_theme: Option<String>,
    /// `style` in the file, "Light" or "Dark": whether themes with two styles are dark. None is as in the desktop, and isn't there.
    pub dark: Option<bool>,
    /// `time_format` in the file, "12h" or "24h". None is as in the desktop, and isn't there.
    pub twelve_hours: Option<bool>,
    /// `font` and `font_size` in the file. The names are Everything's, but the size is in points, as in
    /// the desktop's own settings.
    pub font: Font,
    /// `correct_colors` in the file, only when it is on. Whether a theme's colours are changed where they are hard to
    /// see.
    pub correct_colors: bool,
    /// `match_case` in the file, only when it is on. For new windows: each has its own from then on.
    pub match_case: bool,
    /// `match_regex`, likewise.
    pub match_regex: bool,
    /// `match_diacritics`, likewise. When it is off, `e` finds `é` too.
    pub match_diacritics: bool,
    /// `match_path`, likewise.
    pub match_path: bool,
    /// `match_whole_words`, likewise.
    pub match_whole_words: bool,
    /// None keeps the settings in memory only.
    path: Option<PathBuf>,
    /// What the user has to know about the file.
    problem: Option<Problem>,
}

/// What is only on or off in the Preferences dialog.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Switch {
    FoldersFirst,
    NaturalSort,
    HiddenFiles,
    EscCloses,
    History,
}

impl Switch {
    const ALL: [Switch; 5] = [
        Switch::FoldersFirst,
        Switch::NaturalSort,
        Switch::HiddenFiles,
        Switch::EscCloses,
        Switch::History,
    ];

    fn key(self) -> &'static str {
        match self {
            Switch::FoldersFirst => "folders_first",
            Switch::NaturalSort => "natural_sort",
            Switch::HiddenFiles => "show_hidden_files",
            Switch::EscCloses => "esc_closes",
            Switch::History => "search_history_enabled",
        }
    }

    fn of(self, settings: &mut Settings) -> &mut bool {
        match self {
            Switch::FoldersFirst => &mut settings.folders_first,
            Switch::NaturalSort => &mut settings.natural_sort,
            Switch::HiddenFiles => &mut settings.show_hidden_files,
            Switch::EscCloses => &mut settings.esc_closes,
            Switch::History => &mut settings.search_history_enabled,
        }
    }
}

/// The ways to match that can be switched on and off.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Match {
    Case,
    Diacritics,
    Path,
    WholeWords,
    Regex,
}

impl Match {
    /// In the order of the menu and the status bar.
    pub const ALL: [Match; 5] = [Match::Case, Match::Diacritics, Match::Path, Match::WholeWords, Match::Regex];

    fn of(self, matching: &mut Matching) -> &mut bool {
        match self {
            Match::Case => &mut matching.case,
            Match::Diacritics => &mut matching.diacritics,
            Match::Path => &mut matching.path,
            Match::WholeWords => &mut matching.whole_words,
            Match::Regex => &mut matching.regex,
        }
    }

    pub fn is_on(self, mut matching: Matching) -> bool {
        *self.of(&mut matching)
    }

    pub fn switched(self, mut matching: Matching) -> Matching {
        let on = self.of(&mut matching);
        *on = !*on;
        matching
    }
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
        let one_of = |key, no: &str, yes: &str| {
            text(key).and_then(|t| {
                let found = [no, yes].iter().position(|name| *name == t);
                if found.is_none() && t != SYSTEM {
                    bad(key);
                }
                found.map(|n| n == 1)
            })
        };
        let mut settings = Settings {
            theme: text(THEME),
            icon_theme: text(ICON_THEME),
            dark: one_of(STYLE, LIGHT, DARK),
            twelve_hours: one_of(TIME_FORMAT, HOURS_24, HOURS_12),
            font: Font { family: text(FONT), size },
            correct_colors: on(CORRECT_COLORS).unwrap_or_default(),
            match_case: on(MATCH_CASE).unwrap_or_default(),
            match_regex: on(MATCH_REGEX).unwrap_or_default(),
            match_diacritics: on(MATCH_DIACRITICS).unwrap_or_default(),
            match_path: on(MATCH_PATH).unwrap_or_default(),
            match_whole_words: on(MATCH_WHOLE_WORDS).unwrap_or_default(),
            path,
            problem,
            ..Settings::default()
        };
        for switch in Switch::ALL {
            if let Some(on) = on(switch.key()) {
                *switch.of(&mut settings) = on;
            }
        }
        settings
    }

    /// Change one of them and save it, unless it is as it is by default.
    pub fn switch(&mut self, switch: Switch, on: bool) {
        *switch.of(self) = on;
        let default = *switch.of(&mut Settings::default());
        self.save([(switch.key(), (on != default).then(|| on.into()))]);
    }

    /// Change whether themes with two styles are dark and save it.
    pub fn set_dark(&mut self, dark: Option<bool>) {
        self.dark = dark;
        self.save([(STYLE, dark.map(|dark| if dark { DARK } else { LIGHT }.into()))]);
    }

    /// Change how times are written and save it.
    pub fn set_twelve_hours(&mut self, twelve: Option<bool>) {
        self.twelve_hours = twelve;
        self.save([(TIME_FORMAT, twelve.map(|twelve| if twelve { HOURS_12 } else { HOURS_24 }.into()))]);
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

    /// Change whether themes are corrected and save it.
    pub fn set_correct_colors(&mut self, correct: bool) {
        self.correct_colors = correct;
        self.save([(CORRECT_COLORS, correct.then(|| correct.into()))]);
    }

    /// Change how searches match and save it.
    pub fn set_matching(&mut self, matching: Matching) {
        self.match_case = matching.case;
        self.match_regex = matching.regex;
        self.match_diacritics = matching.diacritics;
        self.match_path = matching.path;
        self.match_whole_words = matching.whole_words;
        let values = [
            (MATCH_CASE, self.match_case),
            (MATCH_REGEX, self.match_regex),
            (MATCH_DIACRITICS, self.match_diacritics),
            (MATCH_PATH, self.match_path),
            (MATCH_WHOLE_WORDS, self.match_whole_words),
        ];
        self.save(values.map(|(key, on)| (key, on.then(|| on.into()))));
    }

    /// For a new window.
    pub fn matching(&self) -> Matching {
        Matching {
            case: self.match_case,
            regex: self.match_regex,
            diacritics: self.match_diacritics,
            path: self.match_path,
            whole_words: self.match_whole_words,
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
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            folders_first: true,
            natural_sort: true,
            show_hidden_files: true,
            esc_closes: true,
            search_history_enabled: false,
            theme: None,
            icon_theme: None,
            dark: None,
            twelve_hours: None,
            font: Font::default(),
            correct_colors: false,
            match_case: false,
            match_regex: false,
            match_diacritics: false,
            match_path: false,
            match_whole_words: false,
            path: None,
            problem: None,
        }
    }
}

impl Global for Settings {}

const THEME: &str = "theme";
const ICON_THEME: &str = "icon_theme";
const STYLE: &str = "style";
const LIGHT: &str = "Light";
const DARK: &str = "Dark";
const TIME_FORMAT: &str = "time_format";
const HOURS_12: &str = "12h";
const HOURS_24: &str = "24h";
const FONT: &str = "font";
const FONT_SIZE: &str = "font_size";
const CORRECT_COLORS: &str = "correct_colors";
const MATCH_CASE: &str = "match_case";
const MATCH_REGEX: &str = "match_regex";
const MATCH_DIACRITICS: &str = "match_diacritics";
const MATCH_PATH: &str = "match_path";
const MATCH_WHOLE_WORDS: &str = "match_whole_words";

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
    fn preferences() {
        let dir = std::env::temp_dir().join(format!("grackle-preferences-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.join("config.toml");
        let open = || Settings::open(Some(path.clone()));
        let text = || fs::read_to_string(&path).unwrap();

        // only what isn't the default is there
        for switch in Switch::ALL {
            let default = *switch.of(&mut open());
            assert_eq!(default, switch != Switch::History);
            open().switch(switch, !default);
            assert_eq!((*switch.of(&mut open()), text()), (!default, format!("{} = {}\n", switch.key(), !default)));
            open().switch(switch, default);
            assert_eq!((*switch.of(&mut open()), text()), (default, String::new()));
        }
        for (chosen, lines) in [
            (Some(true), "style = \"Dark\"\ntime_format = \"12h\"\n"),
            (Some(false), "style = \"Light\"\ntime_format = \"24h\"\n"),
            (None, ""),
        ] {
            open().set_dark(chosen);
            open().set_twelve_hours(chosen);
            assert_eq!((open().dark, open().twelve_hours, text().as_str()), (chosen, chosen, lines));
        }
        fs::write(&path, "style = \"dim\"\ntime_format = 12\nfolders_first = 1\n").unwrap();
        assert_eq!((open().dark, open().twelve_hours, open().folders_first), (None, None, true));
        fs::remove_dir_all(&dir).unwrap();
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
        // only what is on is there
        fs::write(&real, "font_size = 12\n").unwrap();
        for (case, regex, others, lines) in [
            (true, false, false, "match_case = true\n"),
            (
                true,
                true,
                true,
                "match_case = true\nmatch_regex = true\nmatch_diacritics = true\nmatch_path = true\nmatch_whole_words = true\n",
            ),
            (false, true, false, "match_regex = true\n"),
            (false, false, false, ""),
        ] {
            let matching = Matching {
                case,
                regex,
                diacritics: others,
                path: others,
                whole_words: others,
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
