//! What Grackle remembers between runs: the window, the columns and the last searches. It isn't meant to be edited;
//! what the user can choose is in settings.rs.

use crate::columns::{Column, Columns, MIN_WIDTH, Widths};
use crate::icons::BUILT_IN;
use crate::theme::SYSTEM;
use gpui_kit::Global;
use std::fmt::Display;
use std::fs;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use toml::{Table, Value};

/// For a later version that has to convert the file.
const VERSION: i64 = 1;
const MAX_HISTORY: usize = 10;

#[derive(Clone, Debug, PartialEq)]
pub struct State {
    pub width: f32,
    pub height: f32,
    /// Only where the desktop tells a window its place, so not on Wayland.
    pub position: Option<(f32, f32)>,
    pub columns: Columns,
    pub widths: Widths,
    /// The name of the theme.
    pub theme: String,
    /// The folder name of the icon theme, or one of the names in icons.rs.
    pub icon_theme: String,
    /// The last searches, the newest first.
    history: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        State {
            width: 950.,
            height: 650.,
            position: None,
            columns: Columns::default(),
            widths: Widths::default(),
            theme: SYSTEM.into(),
            icon_theme: BUILT_IN.into(),
            history: Vec::new(),
        }
    }
}

impl State {
    fn record(&mut self, query: &str) {
        let query = query.trim();
        if !query.is_empty() {
            self.history.retain(|q| q != query);
            self.history.insert(0, query.to_string());
            self.history.truncate(MAX_HISTORY);
        }
    }

    /// Reads each key on its own: a bad one gets its default and a warning. An error means that the text
    /// isn't TOML at all. Neither quotes the file, because the log is no place for searches.
    fn parse(text: &str, warn: &mut dyn FnMut(&str)) -> Result<State, String> {
        let table: Table = text.parse().map_err(|e: toml::de::Error| {
            let line = e.span().map_or(1, |s| text[..s.start].matches('\n').count() + 1);
            format!("line {line}: {}", e.message())
        })?;
        let mut state = State::default();

        match table.get("version").map(Value::as_integer) {
            None | Some(Some(VERSION)) => {}
            Some(Some(_)) => warn("it is from another version of Grackle"),
            Some(None) => warn("\"version\" is not a number"),
        }

        match table.get("history") {
            None => {}
            Some(Value::Array(list)) => {
                if list.iter().any(|v| !v.is_str()) {
                    warn("\"history\" has something that is not text");
                }
                for query in list.iter().rev().filter_map(Value::as_str) {
                    state.record(query);
                }
            }
            Some(_) => warn("\"history\" is not a list"),
        }

        match table.get("columns") {
            None => {}
            Some(Value::Array(list)) => {
                let column = |v: &Value| Column::ALL.into_iter().find(|c| v.as_str() == Some(c.key()));
                if list.iter().any(|v| column(v).is_none()) {
                    warn("\"columns\" has something that is not a column");
                }
                state.columns = list.iter().filter_map(column).collect();
            }
            Some(_) => warn("\"columns\" is not a list"),
        }

        match table.get("theme").map(Value::as_str) {
            None => {}
            Some(Some(theme)) => state.theme = theme.into(),
            Some(None) => warn("\"theme\" is not text"),
        }

        match table.get("icon_theme").map(Value::as_str) {
            None => {}
            Some(Some(theme)) => state.icon_theme = theme.into(),
            Some(None) => warn("\"icon_theme\" is not text"),
        }

        let none = Table::new();
        let [window, widths] = ["window", "widths"].map(|name| match table.get(name) {
            None => &none,
            Some(Value::Table(table)) => table,
            Some(_) => {
                warn(&format!("\"{name}\" is not a table"));
                &none
            }
        });
        let mut number_in = |table: &Table, name: &str, key: &str, min: f64| {
            let value = table.get(key)?;
            let found = value
                .as_float()
                .or(value.as_integer().map(|i| i as f64))
                .filter(|n| (min..=32_767.).contains(n));
            if found.is_none() {
                warn(&format!("\"{name}.{key}\" is not a usable number"));
            }
            found.map(|n| n as f32)
        };
        for column in Column::ALL {
            state.widths.set(column, number_in(widths, "widths", column.key(), MIN_WIDTH.into()));
        }
        let mut number = |key: &str, min: f64| number_in(window, "window", key, min);
        if let Some(width) = number("width", 1.) {
            state.width = width;
        }
        if let Some(height) = number("height", 1.) {
            state.height = height;
        }
        state.position = number("x", -32_768.).zip(number("y", -32_768.));
        Ok(state)
    }

    fn to_toml(&self) -> String {
        let number = |n: f32| Value::Integer(n.round() as i64);
        let mut window = Table::from_iter([("width".to_string(), number(self.width)), ("height".to_string(), number(self.height))]);
        if let Some((x, y)) = self.position {
            window.insert("x".into(), number(x));
            window.insert("y".into(), number(y));
        }
        let columns: Vec<_> = self.columns.iter().map(Column::key).collect();
        let widths = Column::ALL.into_iter().filter_map(|c| Some((c.key().to_string(), number(self.widths.get(c)?))));
        let rest = Table::from_iter([
            ("columns".to_string(), Value::from(columns)),
            ("history".to_string(), Value::from(self.history.clone())),
            ("icon_theme".to_string(), Value::from(self.icon_theme.clone())),
            ("theme".to_string(), Value::from(self.theme.clone())),
            ("widths".to_string(), Table::from_iter(widths).into()),
            ("window".to_string(), window.into()),
        ]);
        format!("version = {VERSION}\n{rest}")
    }
}

/// The state and its file.
pub struct Store {
    /// None keeps the state in memory only.
    path: Option<PathBuf>,
    state: State,
}

impl Global for Store {}

impl Store {
    pub fn open(path: Option<PathBuf>) -> Store {
        let state = path.as_deref().and_then(|p| read(p).ok()).unwrap_or_default();
        Store { path, state }
    }

    pub fn state(&self) -> &State {
        &self.state
    }

    pub fn history(&self) -> &[String] {
        &self.state.history
    }

    /// Put a search at the top of the history.
    pub fn record(&mut self, query: &str) {
        let query = query.trim();
        if !query.is_empty() && self.state.history.first().is_none_or(|q| q != query) {
            self.change(|s| s.record(query));
        }
    }

    /// Only empties the list: the window's size stays, and so does a broken file that was set aside.
    pub fn clear_history(&mut self) {
        self.change(|s| s.history.clear());
    }

    /// Change the state and save it. Another window may have saved something since this one read the
    /// file, so the change is made to what the file has now.
    pub fn change(&mut self, change: impl FnOnce(&mut State)) {
        let Some(path) = &self.path else { return change(&mut self.state) };
        let file = read(path);
        let readable = file.is_ok();
        if let Ok(state) = file {
            self.state = state;
        }
        change(&mut self.state);
        if readable && let Err(e) = write(path, &self.state.to_toml()) {
            warn(path, format_args!("can't save it: {e}"));
        }
    }
}

/// `$XDG_STATE_HOME/grackle/state.toml`
pub fn path() -> Option<PathBuf> {
    let dir = std::env::var_os("XDG_STATE_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
    let dir = dir.or_else(|| Some(std::env::home_dir()?.join(".local/state")))?;
    Some(dir.join("grackle/state.toml"))
}

fn broken(path: &Path) -> PathBuf {
    path.with_extension("broken.toml")
}

fn warn(path: &Path, what: impl Display) {
    eprintln!("grackle: {}: {what}", path.display());
}

/// An error, already reported, means that there is a file which must not be overwritten.
fn read(path: &Path) -> Result<State, ()> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(State::default()),
        Err(e) => {
            warn(path, format_args!("can't read it, so nothing will be saved: {e}"));
            return Err(());
        }
    };
    let parsed = str::from_utf8(&bytes)
        .map_err(|_| "it is not text".to_string())
        .and_then(|text| State::parse(text, &mut |what| warn(path, format_args!("{what}, using the default"))));
    parsed.or_else(|e| {
        warn(path, format_args!("can't understand it, starting afresh: {e}"));
        let aside = broken(path);
        match fs::rename(path, &aside) {
            Ok(()) => Ok(State::default()),
            Err(e) => {
                warn(&aside, format_args!("can't set it aside, so nothing will be saved: {e}"));
                Err(())
            }
        }
    })
}

/// Replaces the file in one step, so that it is never half written. Only the user can read it.
pub fn write(path: &Path, text: &str) -> std::io::Result<()> {
    let dir = path.parent().unwrap_or(Path::new("."));
    fs::DirBuilder::new().recursive(true).mode(0o700).create(dir)?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let written = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&temp)
        .and_then(|mut f| f.write_all(text.as_bytes()))
        .and_then(|()| fs::rename(&temp, path));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A state file in a folder of its own, which goes when this is dropped.
    pub struct TempFile(pub PathBuf);

    impl TempFile {
        pub fn new(test: &str) -> TempFile {
            let dir = std::env::temp_dir().join(format!("grackle-state-{test}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            TempFile(dir.join("grackle/state.toml"))
        }

        fn with(test: &str, content: impl AsRef<[u8]>) -> TempFile {
            let file = TempFile::new(test);
            fs::create_dir_all(file.0.parent().unwrap()).unwrap();
            fs::write(&file.0, content).unwrap();
            file
        }

        pub fn store(&self) -> Store {
            Store::open(Some(self.0.clone()))
        }
    }

    impl Drop for TempFile {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(self.0.ancestors().nth(2).unwrap());
        }
    }

    fn parse(text: &str) -> (State, Vec<String>) {
        let mut warnings = Vec::new();
        let state = State::parse(text, &mut |w| warnings.push(w.to_string())).unwrap();
        (state, warnings)
    }

    #[test]
    fn round_trip() {
        let file = TempFile::new("round-trip");
        let mut store = file.store();
        store.change(|s| (s.width, s.height, s.position) = (1200., 700., Some((-30., 40.))));
        store.change(|s| s.columns = [Column::Type, Column::Created].into_iter().collect());
        store.change(|s| s.widths.set(Column::Path, Some(321.)));
        store.change(|s| s.theme = "Dracula".into());
        store.change(|s| s.icon_theme = "breeze".into());
        store.record("ext:pdf \"annual report\"");
        store.record("C:\\år\t'x'");
        assert_eq!(file.store().state(), store.state());
        assert_eq!(store.history(), ["C:\\år\t'x'", "ext:pdf \"annual report\""]);
        assert_eq!(store.state().position, Some((-30., 40.)));

        let text = fs::read_to_string(&file.0).unwrap();
        assert_eq!(text.parse::<Table>().unwrap()["version"].as_integer(), Some(1));
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&file.0).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_dir(file.0.parent().unwrap()).unwrap().count(), 1, "a temporary file is left");
    }

    #[test]
    fn missing_file() {
        let file = TempFile::new("missing");
        assert_eq!(file.store().state(), &State::default());
        assert!(!file.0.exists(), "reading must not write");
    }

    #[test]
    fn corrupt_file() {
        for (name, content) in [("corrupt", &b"version = 1\nhistory = [\"a"[..]), ("binary", b"\xff\xfe\0")] {
            let file = TempFile::with(name, content);
            let mut store = file.store();
            assert_eq!(store.state(), &State::default());
            let aside = file.0.with_file_name("state.broken.toml");
            assert_eq!(fs::read(&aside).unwrap(), content);
            store.record("new");
            assert_eq!(file.store().history(), ["new"]);
            assert_eq!(fs::read(&aside).unwrap(), content);

            // clearing the history empties the list and nothing else
            store.change(|s| s.width = 700.);
            store.clear_history();
            assert_eq!(
                file.store().state(),
                &State {
                    width: 700.,
                    ..State::default()
                }
            );
            assert_eq!(fs::read(&aside).unwrap(), content);
        }
        let error = State::parse("history = [\"secret\", oops]", &mut |_| {}).unwrap_err();
        assert!(error.starts_with("line 1: ") && !error.contains("secret"), "{error}");
    }

    #[test]
    fn unreadable_file_is_left_alone() {
        let file = TempFile::new("unreadable");
        fs::create_dir_all(&file.0).unwrap(); // a folder can't be read as a file
        let mut store = file.store();
        store.record("a");
        store.record("b");
        assert_eq!(store.history(), ["b", "a"], "it still works until Grackle closes");
        assert!(file.0.is_dir());
    }

    #[test]
    fn one_bad_value() {
        let good = "version = 1\nhistory = [\"a\", \"b\"]\ncolumns = [\"type\"]\nlater = true\n[window]\nwidth = 800\nheight = 500.5\nx = 1\ny = 2\n";
        let (all, warnings) = parse(good);
        assert_eq!((all.width, all.height, all.position, all.history.len()), (800., 500.5, Some((1., 2.)), 2));
        assert_eq!(warnings, [""; 0], "unknown keys are ignored");

        let d = State::default;
        for (from, to, expected) in [
            (
                "width = 800",
                "width = \"wide\"",
                State {
                    width: d().width,
                    ..all.clone()
                },
            ),
            (
                "height = 500.5",
                "height = -5",
                State {
                    height: d().height,
                    ..all.clone()
                },
            ),
            (
                "height = 500.5",
                "height = nan",
                State {
                    height: d().height,
                    ..all.clone()
                },
            ),
            ("x = 1", "x = []", State { position: None, ..all.clone() }),
            (
                "[\"a\", \"b\"]",
                "3",
                State {
                    history: vec![],
                    ..all.clone()
                },
            ),
            ("[\"a\", \"b\"]", "[\"a\", 3, \"b\"]", all.clone()),
            (
                "[\"type\"]",
                "true",
                State {
                    columns: d().columns,
                    ..all.clone()
                },
            ),
            ("[\"type\"]", "[\"type\", \"colour\", 3]", all.clone()),
            ("version = 1", "version = \"one\"", all.clone()),
            ("version = 1", "theme = 3", all.clone()),
            ("version = 1", "icon_theme = 3", all.clone()),
        ] {
            let (state, warnings) = parse(&good.replace(from, to));
            assert_eq!((state, warnings.len()), (expected, 1), "{to}");
        }
        assert_eq!(parse("window = 1\nhistory = [\"a\"]").0.history, ["a"]);
    }

    #[test]
    fn columns() {
        let shown = |text| parse(text).0.columns.iter().collect::<Vec<_>>();
        assert_eq!(shown(""), [Column::Name, Column::Path, Column::Size, Column::Modified]);
        assert_eq!(shown("columns = []"), [Column::Name]);
        assert_eq!(shown("columns = [\"accessed\", \"path\"]"), [Column::Name, Column::Path, Column::Accessed]);
    }

    #[test]
    fn history_rules() {
        let mut store = Store::open(None);
        for i in 0..12 {
            store.record(&format!("q{i}"));
        }
        assert_eq!(store.history().len(), 10);
        assert_eq!((store.history()[0].as_str(), store.history()[9].as_str()), ("q11", "q2"));
        store.record("  q5 ");
        store.record(" \t");
        store.record("");
        assert_eq!(store.history()[..3], ["q5", "q11", "q10"]);
        assert_eq!(store.history().len(), 10);
        // the same rules for a list that something else wrote
        assert_eq!(parse("history = [\"b\", \" b\", \"\", \"a\"]").0.history, ["b", "a"]);
    }

    #[test]
    fn two_windows() {
        let file = TempFile::new("two");
        let (mut a, mut b) = (file.store(), file.store());
        a.record("a");
        b.record("b");
        a.change(|s| s.width = 700.);
        assert_eq!(a.history(), ["b", "a"]);
        assert_eq!(file.store().state(), a.state());
    }
}
