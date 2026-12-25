//! The last searches, in a file of their own, so that all of them are gone when it is deleted.

use crate::state::{warn, write};
use std::fs;
use std::io::ErrorKind;
use std::path::PathBuf;

/// The first byte of the file, for a later version that has to convert it.
const VERSION: u8 = 1;
const MAX: usize = 10;

pub struct Searches {
    /// None keeps them in memory only.
    path: Option<PathBuf>,
    /// The newest first.
    list: Vec<String>,
}

impl Searches {
    pub fn open(path: Option<PathBuf>) -> Searches {
        let mut searches = Searches { path, list: Vec::new() };
        let _ = searches.read();
        searches
    }

    pub fn list(&self) -> &[String] {
        &self.list
    }

    /// Put a search at the top.
    pub fn record(&mut self, query: &str) {
        let query = query.trim();
        if !query.is_empty() && self.list.first().is_none_or(|q| q != query) {
            self.change(|list| add(list, query));
        }
    }

    pub fn clear(&mut self) {
        // without a file there is nothing to clear, and none is made
        if self.path.as_ref().is_some_and(|p| p.exists()) {
            self.change(Vec::clear);
        }
        self.list.clear();
    }

    /// Delete them all, with the file.
    pub fn delete(&mut self) {
        self.list.clear();
        if let Some(path) = &self.path
            && let Err(e) = fs::remove_file(path)
            && e.kind() != ErrorKind::NotFound
        {
            warn(path, format_args!("can't delete it: {e}"));
        }
    }

    /// Another process may have saved something since, so the change is made to what the file has now.
    fn change(&mut self, change: impl FnOnce(&mut Vec<String>)) {
        let readable = self.read().is_ok();
        change(&mut self.list);
        if let Some(path) = self.path.as_ref().filter(|_| readable)
            && let Err(e) = write(path, encode(&self.list))
        {
            warn(path, format_args!("can't save it: {e}"));
        }
    }

    /// An error, already reported, means that there is a file which must not be overwritten.
    fn read(&mut self) -> Result<(), ()> {
        let Some(path) = &self.path else { return Ok(()) };
        self.list = match fs::read(path) {
            Ok(bytes) => decode(&bytes).unwrap_or_else(|| {
                warn(path, "can't understand it, starting afresh");
                Vec::new()
            }),
            Err(e) if e.kind() == ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                warn(path, format_args!("can't read it, so nothing will be saved: {e}"));
                return Err(());
            }
        };
        Ok(())
    }
}

fn add(list: &mut Vec<String>, query: &str) {
    let query = query.trim();
    if !query.is_empty() {
        list.retain(|q| q != query);
        list.insert(0, query.to_string());
        list.truncate(MAX);
    }
}

/// JSON with every bit turned over. That keeps the searches from being read in passing or found by a
/// search in files. It is no encryption: who can read the file can turn them back.
fn encode(list: &[String]) -> Vec<u8> {
    let json = serde_json::json!(list).to_string();
    [VERSION].into_iter().chain(json.bytes().map(|b| !b)).collect()
}

fn decode(bytes: &[u8]) -> Option<Vec<String>> {
    let json: Vec<u8> = bytes.strip_prefix(&[VERSION])?.iter().map(|b| !b).collect();
    let saved: Vec<String> = serde_json::from_slice(&json).ok()?;
    let mut list = Vec::new();
    for query in saved.iter().rev() {
        add(&mut list, query);
    }
    Some(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::TempFile;

    #[test]
    fn file() {
        let state = TempFile::new("searches");
        let path = state.0.with_file_name("history");
        let open = || Searches::open(Some(path.clone()));
        let (mut a, mut b) = (open(), open());
        a.clear();
        assert!(!path.exists(), "neither reading nor clearing makes a file");
        a.record("ext:pdf \"annual report\"");
        b.record("C:\\år\t'x'");
        a.record("third");
        assert_eq!(a.list(), ["third", "C:\\år\t'x'", "ext:pdf \"annual report\""]);
        assert_eq!(open().list(), a.list());

        let bytes = fs::read(&path).unwrap();
        for word in ["annual", "third"] {
            assert!(!bytes.windows(word.len()).any(|w| w == word.as_bytes()), "{word} can be read");
        }
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert_eq!(fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "a temporary file is left");

        a.clear();
        assert_eq!((a.list().len(), open().list().len(), path.exists()), (0, 0, true));
        a.record("fourth");
        a.delete();
        assert_eq!((a.list().len(), path.exists()), (0, false));
        a.delete(); // there is nothing to delete, which is fine
        // what was deleted doesn't come back from another window's memory
        b.record("fifth");
        assert_eq!(open().list(), ["fifth"]);

        for broken in [&b""[..], b"\x01", b"\x01[\"a\"]", b"\x02x"] {
            fs::write(&path, broken).unwrap();
            let mut searches = open();
            assert_eq!(searches.list(), [""; 0]);
            searches.record("new");
            assert_eq!(open().list(), ["new"]);
        }
    }

    #[test]
    fn unreadable_file_is_left_alone() {
        let state = TempFile::new("unreadable-searches");
        fs::create_dir_all(&state.0).unwrap(); // a folder can't be read as a file
        let mut searches = Searches::open(Some(state.0.clone()));
        searches.record("a");
        searches.record("b");
        assert_eq!(searches.list(), ["b", "a"], "it still works until Grackle closes");
        assert!(state.0.is_dir());
    }

    #[test]
    fn rules() {
        let mut searches = Searches::open(None);
        for i in 0..12 {
            searches.record(&format!("q{i}"));
        }
        assert_eq!(searches.list().len(), 10);
        assert_eq!((searches.list()[0].as_str(), searches.list()[9].as_str()), ("q11", "q2"));
        for query in ["  q5 ", " \t", ""] {
            searches.record(query);
        }
        assert_eq!(searches.list()[..3], ["q5", "q11", "q10"]);
        assert_eq!(searches.list().len(), 10);
        // the same rules for a list that something else wrote
        let list = ["b", " b", "", "a"].map(String::from);
        assert_eq!(decode(&encode(&list)).unwrap(), ["b", "a"]);
    }
}
