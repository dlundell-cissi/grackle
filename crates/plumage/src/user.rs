//! Themes that the user added.

use crate::{Theme, parse};
use std::path::{Path, PathBuf};
use std::{env, fs, io::Read};

/// Theme files are about 1 kB. This is only there to not read a film that ended up in the folder.
const LARGEST: u64 = 64 * 1024;

/// `~/.local/share/plumage/themes`, or the same in `$XDG_DATA_HOME`.
pub fn user_dir() -> Option<PathBuf> {
    let absolute = |name| env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = absolute("XDG_DATA_HOME").or_else(|| Some(absolute("HOME")?.join(".local/share")))?;
    Some(data.join("plumage/themes"))
}

/// Reads all `.yml` and `.yaml` files in a folder, by file name. A folder that isn't there has no themes. Also
/// returns what couldn't be read, one message for each file.
pub fn read_dir(dir: &Path) -> (Vec<Theme>, Vec<String>) {
    let mut paths: Vec<_> = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path()).collect();
    paths.retain(|p| p.extension().is_some_and(|e| e == "yml" || e == "yaml"));
    paths.sort();
    let (mut themes, mut problems) = (Vec::new(), Vec::new());
    for path in paths {
        match read(&path) {
            Ok(theme) => themes.push(theme),
            Err(e) => problems.push(format!("{}: {e}", path.display())),
        }
    }
    (themes, problems)
}

fn read(path: &Path) -> Result<Theme, String> {
    // opening a pipe would wait for someone to write to it
    if !fs::metadata(path).map_err(|e| e.to_string())?.is_file() {
        return Err("not a file".into());
    }
    let mut text = String::new();
    let file = fs::File::open(path).map_err(|e| e.to_string())?;
    let size = file.take(LARGEST + 1).read_to_string(&mut text).map_err(|e| e.to_string())?;
    if size as u64 > LARGEST {
        return Err("too large for a theme".into());
    }
    parse(&text)
}
