//! Gogh's themes: which of them there should be, downloading them, and reading them.

use showcase_core::{Color, TerminalPalette};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};

/// A theme file of Gogh's.
pub struct Gogh {
    pub name: String,
    pub author: Option<String>,
    pub url: Option<String>,
    pub dark: bool,
    pub palette: TerminalPalette,
    /// A line in the file that is about a licence.
    pub licence: Option<String>,
}

pub fn parse(text: &str) -> Result<Gogh, String> {
    let values: BTreeMap<String, String> = serde_saphyr::from_str(text).map_err(|e| e.to_string())?;
    let given = |key: &str| values.get(key).map(|v| v.trim()).filter(|v| !v.is_empty());
    let get = |key: &str| given(key).ok_or_else(|| format!("{key} is missing"));
    let color = |key: &str| {
        let value = get(key)?;
        Color::parse(value).ok_or_else(|| format!("{key} is {value:?} and not a colour such as #1d1f21"))
    };
    let mut ansi = [Color::BLACK; 16];
    for (ix, c) in ansi.iter_mut().enumerate() {
        *c = color(&format!("color_{:02}", ix + 1))?;
    }
    // some have both in one: "name (https://…)"
    let both = given("author").and_then(|a| a.strip_suffix(')')?.split_once(" (http"));
    let author = given("author_name").or(both.map(|b| b.0)).or(given("author"));
    let url = given("author_url").map(String::from).or(both.map(|b| format!("http{}", b.1)));
    Ok(Gogh {
        name: get("name")?.into(),
        author: author.map(String::from),
        url,
        dark: match get("variant")? {
            "dark" => true,
            "light" => false,
            other => return Err(format!("variant is {other:?}, and not dark or light")),
        },
        palette: TerminalPalette {
            ansi,
            background: color("background")?,
            foreground: color("foreground")?,
            cursor: color("cursor")?,
        },
        licence: text
            .lines()
            .find(|l| ["licens", "licenc"].iter().any(|w| l.to_lowercase().contains(w)))
            .map(|l| l.trim().into()),
    })
}

/// A name with only a-z and 0-9 left: "Catppuccin Frappé" and "Cobalt 2" in the list are "Catppuccin Frappe" and
/// "Cobalt2" at Gogh.
fn key(name: &str) -> String {
    let name = name.to_lowercase().replace('é', "e");
    name.chars().filter(char::is_ascii_alphanumeric).collect()
}

pub fn commit(dir: &Path) -> Result<String, String> {
    let commit = read(&dir.join("GOGH_COMMIT"))?.trim().to_string();
    if commit.len() != 40 || !commit.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!("GOGH_COMMIT has {commit:?}, and not a whole commit id"));
    }
    Ok(commit)
}

pub fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The names of the `.yml` files in a folder, by their key.
fn themes_in(dir: &Path) -> BTreeMap<String, String> {
    let files = fs::read_dir(dir).into_iter().flatten().flatten();
    let names = files.filter_map(|f| f.file_name().into_string().ok());
    names.filter_map(|n| Some((key(n.strip_suffix(".yml")?), n))).collect()
}

/// Downloads the themes in `themes.txt`, unless `gogh/` has all of them, and from the commit in `GOGH_COMMIT`.
pub fn update(dir: &Path) -> Result<(), String> {
    let commit = commit(dir)?;
    let list = read(&dir.join("themes.txt"))?;
    let wanted: BTreeSet<_> = list.lines().map(key).filter(|k| !k.is_empty()).collect();
    let gogh = dir.join("gogh");
    let have: BTreeSet<_> = themes_in(&gogh).into_keys().collect();
    // the last run wrote the commit in there
    let same_commit = fs::read_to_string(dir.join("ATTRIBUTION.md")).is_ok_and(|a| a.contains(&commit));
    if same_commit && have == wanted {
        return Ok(());
    }

    println!("downloading Gogh {commit}");
    let new = std::env::temp_dir().join(format!("showcase-gogh-{}", std::process::id()));
    fs::create_dir(&new).map_err(|e| format!("{}: {e}", new.display()))?;
    let done = download(&commit, &new).and_then(|()| replace(&gogh, &new, &list));
    let _ = fs::remove_dir_all(&new);
    done
}

fn download(commit: &str, to: &Path) -> Result<(), String> {
    let archive = to.join("gogh.tar.gz");
    let url = format!("https://codeload.github.com/Gogh-Co/Gogh/tar.gz/{commit}");
    run(Command::new("curl").args(["-fsSL", "--retry", "3", "-o"]).arg(&archive).arg(url))?;
    let parts = ["*/themes/*.yml", "*/LICENSE*"];
    run(Command::new("tar")
        .args(["--strip-components=1", "--wildcards", "-xzf"])
        .arg(&archive)
        .arg("-C")
        .arg(to)
        .args(parts))
}

fn run(command: &mut Command) -> Result<(), String> {
    let name = command.get_program().to_string_lossy().into_owned();
    let status = command.stdin(Stdio::null()).status().map_err(|e| format!("{name}: {e}"))?;
    if status.success() { Ok(()) } else { Err(format!("{name} failed")) }
}

/// Puts the wanted themes of `new` into `gogh` and removes the others.
fn replace(gogh: &Path, new: &Path, list: &str) -> Result<(), String> {
    let error = |e: std::io::Error| e.to_string();
    let there = themes_in(&new.join("themes"));
    let missing: Vec<_> = list.lines().filter(|n| !key(n).is_empty() && !there.contains_key(&key(n))).collect();
    if !missing.is_empty() {
        return Err(format!("Gogh has no theme for these names in themes.txt: {}", missing.join(", ")));
    }
    fs::create_dir_all(gogh).map_err(error)?;
    for file in themes_in(gogh).into_values() {
        fs::remove_file(gogh.join(file)).map_err(error)?;
    }
    for name in list.lines().filter_map(|n| there.get(&key(n))) {
        fs::copy(new.join("themes").join(name), gogh.join(name)).map_err(error)?;
    }
    for file in fs::read_dir(new).map_err(error)?.flatten() {
        if file.file_name().to_string_lossy().starts_with("LICENSE") {
            fs::copy(file.path(), gogh.join(file.file_name())).map_err(error)?;
        }
    }
    Ok(())
}
