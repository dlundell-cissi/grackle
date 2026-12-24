//! Undo and redo for renaming, pasting and the trash. All windows share one history, and it ends with
//! the program.
//!
//! What was done is kept as the steps that take it back, and taking those returns the steps that do it
//! again. No step deletes or replaces a file: a copy that is undone goes to the trash.

use crate::files;
use futures::channel::oneshot;
use gpui_kit::Global;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use url::Url;

/// Older changes are forgotten.
const MAX_CHANGES: usize = 100;

/// A file in the trash, as https://specifications.freedesktop.org/trash-spec describes it.
#[derive(Clone, Debug, PartialEq)]
pub struct Trashed {
    /// Where it was.
    path: PathBuf,
    file: PathBuf,
    info: PathBuf,
    /// What is in `info`. If that changes, the trash was emptied and another file got the name.
    entry: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Steps {
    /// From where, and to where.
    Move(Vec<(PathBuf, PathBuf)>),
    Trash(Vec<PathBuf>),
    Restore(Vec<Trashed>),
}

impl Steps {
    fn is_empty(&self) -> bool {
        match self {
            Steps::Move(files) => files.is_empty(),
            Steps::Trash(files) => files.is_empty(),
            Steps::Restore(files) => files.is_empty(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    /// For the status bar, such as "renaming".
    pub what: String,
    pub steps: Steps,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    Undo,
    Redo,
}

#[derive(Default)]
pub struct History {
    undo: Vec<Change>,
    redo: Vec<Change>,
    /// How many changes are under way.
    running: usize,
    waiting: Vec<oneshot::Sender<()>>,
    /// Whether something is being undone or redone, or waits for that.
    busy: bool,
}

impl Global for History {}

impl History {
    /// Before a change. `finish` has to follow.
    pub fn start(&mut self) {
        self.running += 1;
    }

    /// `back` takes back what was done. It has no steps if nothing was.
    pub fn finish(&mut self, back: Option<Change>) {
        self.running -= 1;
        let back = back.filter(|b| !b.steps.is_empty());
        if self.running == 0 {
            for waiting in self.waiting.drain(..) {
                // otherwise it is dropped, which calls the waiting one off
                if back.is_some() {
                    let _ = waiting.send(());
                }
            }
        }
        if let Some(back) = back {
            self.redo.clear();
            self.push(Direction::Undo, back);
        }
    }

    fn push(&mut self, to: Direction, change: Change) {
        let changes = self.changes(to);
        changes.push(change);
        if changes.len() > MAX_CHANGES {
            changes.remove(0);
        }
    }

    fn changes(&mut self, direction: Direction) -> &mut Vec<Change> {
        match direction {
            Direction::Undo => &mut self.undo,
            Direction::Redo => &mut self.redo,
        }
    }

    /// Before `take`. None if the last one isn't done yet, such as when the key is held down.
    /// Otherwise it is ready when no change is under way: the last one is what should be undone. If
    /// nothing came of that one, it is canceled, so that an older change isn't undone instead.
    pub fn begin(&mut self) -> Option<oneshot::Receiver<()>> {
        if std::mem::replace(&mut self.busy, true) {
            return None;
        }
        let (tx, rx) = oneshot::channel();
        if self.running > 0 {
            self.waiting.push(tx);
        } else {
            let _ = tx.send(());
        }
        Some(rx)
    }

    /// Instead of `take`, when it was canceled.
    pub fn cancel(&mut self) {
        self.busy = false;
    }

    pub fn take(&mut self, direction: Direction) -> Option<Change> {
        let change = self.changes(direction).pop();
        self.busy = change.is_some();
        change
    }

    pub fn done(&mut self, direction: Direction, what: &str, taken: &Taken) {
        self.busy = false;
        let change = |steps: &Steps| Change {
            what: what.to_string(),
            steps: steps.clone(),
        };
        // still to be done: the same key tries again, and doesn't take the change before this one
        if !taken.left.is_empty() {
            self.push(direction, change(&taken.left));
        }
        if !taken.back.is_empty() {
            let other = match direction {
                Direction::Undo => Direction::Redo,
                Direction::Redo => Direction::Undo,
            };
            self.push(other, change(&taken.back));
        }
    }
}

/// What came of taking some steps.
pub struct Taken {
    /// Those that take it back.
    pub back: Steps,
    /// Those that failed but could work later, such as when a name is free again.
    pub left: Steps,
    pub error: Option<String>,
}

/// Blocks.
pub fn take(steps: &Steps) -> Taken {
    take_with(steps, trash)
}

fn take_with(steps: &Steps, trash: impl Fn(&[PathBuf]) -> (Vec<Trashed>, Result<(), String>)) -> Taken {
    let mut errors = Vec::new();
    let mut failed = |path: &Path, e: String| errors.push(format!("{}: {e}", path.file_name().unwrap_or_default().to_string_lossy()));
    // the last one first: a file may have been moved out of a folder that was moved after it
    let (back, left) = match steps {
        Steps::Move(files) => {
            let (mut back, mut left) = (Vec::new(), Vec::new());
            for (from, to) in files.iter().rev() {
                match files::check(from).and_then(|()| files::relocate(from, to)) {
                    Ok(()) => back.push((to.clone(), from.clone())),
                    Err(e) => {
                        failed(from, e);
                        if exists(from) {
                            left.push((from.clone(), to.clone()));
                        }
                    }
                }
            }
            left.reverse();
            (Steps::Move(back), Steps::Move(left))
        }
        Steps::Trash(files) => {
            let (here, gone): (Vec<_>, Vec<_>) = files.iter().rev().cloned().partition(|f| exists(f));
            for path in gone {
                failed(&path, "The file is no longer there".into());
            }
            let (back, done) = trash(&here);
            if let Err(e) = done {
                failed(Path::new("Trash"), e);
            }
            let mut left: Vec<_> = here.into_iter().filter(|f| exists(f)).collect();
            left.reverse();
            (Steps::Restore(back), Steps::Trash(left))
        }
        Steps::Restore(files) => {
            let (mut back, mut left) = (Vec::new(), Vec::new());
            for file in files.iter().rev() {
                match restore(file) {
                    Ok(()) => back.push(file.path.clone()),
                    Err(e) => {
                        failed(&file.path, e);
                        if file.is_there() {
                            left.push(file.clone());
                        }
                    }
                }
            }
            left.reverse();
            (Steps::Trash(back), Steps::Restore(left))
        }
    };
    let error = match errors.as_slice() {
        [] => None,
        [e] => Some(e.clone()),
        [e, ..] => Some(format!("{} files failed. {e}", errors.len())),
    };
    Taken { back, left, error }
}

fn exists(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

impl Trashed {
    fn is_there(&self) -> bool {
        exists(&self.file) && std::fs::read(&self.info).is_ok_and(|entry| entry == self.entry)
    }
}

fn restore(file: &Trashed) -> Result<(), String> {
    if !file.is_there() {
        return Err("The file is no longer in the trash".into());
    }
    files::relocate(&file.file, &file.path)?;
    // without its file it is only a leftover, which file managers clean up too
    let _ = std::fs::remove_file(&file.info);
    Ok(())
}

/// Move files to the trash. Returns those that got there, also after an error. Blocks.
pub fn trash(paths: &[PathBuf]) -> (Vec<Trashed>, Result<(), String>) {
    trash_in(paths, files::data_home().map(|d| d.join("Trash")), files::trash)
}

fn trash_in(paths: &[PathBuf], home: Option<PathBuf>, trash: impl Fn(&[PathBuf]) -> Result<(), String>) -> (Vec<Trashed>, Result<(), String>) {
    // The trash has the real paths. Afterwards a folder may be gone, and can't be asked for its own.
    let paths: Vec<_> = paths.iter().map(|p| files::real(p).unwrap_or_else(|| p.clone())).collect();
    let folders = trash_folders(&paths, home);
    let entries = || folders.iter().flat_map(|(dir, top)| infos(dir).into_iter().map(move |info| (info, top)));
    let before: HashSet<PathBuf> = entries().map(|(info, _)| info).collect();
    let done = trash(&paths);
    let mut found: HashMap<PathBuf, Trashed> = entries()
        .filter(|(info, _)| !before.contains(info))
        .filter_map(|(info, top)| trashed(info, top))
        .map(|t| (t.path.clone(), t))
        .collect();
    // in the order in which they went
    (paths.iter().filter_map(|p| found.remove(p)).collect(), done)
}

/// Where the trash of these files can be, and the folder that the paths in it start from. The one at
/// home is for the disk with the home folder, and other disks have their own at the top.
fn trash_folders(paths: &[PathBuf], home: Option<PathBuf>) -> Vec<(PathBuf, PathBuf)> {
    let user = rustix::process::getuid().as_raw();
    let above: HashSet<&Path> = paths.iter().flat_map(|p| p.ancestors().skip(1)).collect();
    let tops = above.into_iter().flat_map(|top| {
        let dirs = [top.join(format!(".Trash/{user}")), top.join(format!(".Trash-{user}"))];
        dirs.map(|dir| (dir, top.to_path_buf()))
    });
    home.map(|dir| (dir, PathBuf::from("/"))).into_iter().chain(tops).collect()
}

fn infos(trash: &Path) -> Vec<PathBuf> {
    let Ok(files) = std::fs::read_dir(trash.join("info")) else {
        return Vec::new();
    };
    files
        .filter_map(|f| Some(f.ok()?.path()))
        .filter(|p| p.extension().is_some_and(|e| e == "trashinfo"))
        .collect()
}

fn trashed(info: PathBuf, top: &Path) -> Option<Trashed> {
    let entry = std::fs::read(&info).ok()?;
    let path = std::str::from_utf8(&entry).ok()?.lines().find_map(|l| l.strip_prefix("Path="))?;
    // written as in a URL, and relative on other disks
    let path = Url::parse(&format!("file:///{}", path.trim_start_matches('/'))).ok()?.to_file_path().ok()?;
    let path = top.join(path.strip_prefix("/").ok()?);
    let file = info.parent()?.with_file_name("files").join(info.file_stem()?);
    Some(Trashed { path, file, info, entry })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::tests::TempDir;
    use std::process::Command;

    /// Into a trash of its own, and not the user's.
    fn trash_at(d: &TempDir) -> impl Fn(&[PathBuf]) -> (Vec<Trashed>, Result<(), String>) {
        let home = d.0.clone();
        move |paths| {
            let gio = |paths: &[PathBuf]| {
                let mut command = Command::new("gio");
                command.args(["trash", "--"]).args(paths).env("HOME", &home).env("XDG_DATA_HOME", &home);
                let done = command.output().unwrap().status.success();
                if done { Ok(()) } else { Err("gio failed".into()) }
            };
            trash_in(paths, Some(home.join("Trash")), gio)
        }
    }

    fn change(what: &str) -> Change {
        Change {
            what: what.into(),
            steps: Steps::Trash(vec![what.into()]),
        }
    }

    #[test]
    fn trash_and_back() {
        let d = TempDir::new("undo-trash");
        let trash = trash_at(&d);
        // two with one name, one that a URL would write otherwise, and a folder with its file
        let paths = [d.write("a/x"), d.write("b/x"), d.write("a/å %20 #?.txt"), d.write("c/d/y"), d.0.join("c/d")];
        let (trashed, done) = trash(&paths);
        done.unwrap();
        assert_eq!(trashed.iter().map(|t| &t.path).collect::<Vec<_>>(), paths.iter().collect::<Vec<_>>());
        assert!(paths.iter().all(|p| !exists(p)));

        let taken = take_with(&Steps::Restore(trashed), &trash);
        assert_eq!((taken.error, taken.left.is_empty()), (None, true));
        assert_eq!([d.read("a/x"), d.read("b/x"), d.read("c/d/y")], ["a/x", "b/x", "c/d/y"]);
        assert!(infos(&d.0.join("Trash")).is_empty());

        // and once more in both directions
        let taken = take_with(&taken.back, &trash);
        assert_eq!((taken.error, exists(&paths[0]), exists(&paths[4])), (None, false, false));
        take_with(&taken.back, &trash);
        assert_eq!([d.read("a/å %20 #?.txt"), d.read("c/d/y")], ["a/å %20 #?.txt", "c/d/y"]);
    }

    #[test]
    fn restores_only_what_it_trashed_and_replaces_nothing() {
        let d = TempDir::new("undo-taken");
        let trash = trash_at(&d);
        let x = d.write("x");
        let steps = Steps::Restore(trash(std::slice::from_ref(&x)).0);
        std::fs::write(&x, "new").unwrap();
        let taken = take_with(&steps, &trash);
        assert!(taken.error.unwrap().contains("already"));
        assert_eq!((d.read("x").as_str(), taken.back.is_empty(), &taken.left), ("new", true, &steps));

        // the trash is emptied, and another file gets the same name there
        std::fs::remove_dir_all(d.0.join("Trash")).unwrap();
        let other = d.write("other/x");
        trash(&[other]).1.unwrap();
        std::fs::remove_file(&x).unwrap();
        let entry = d.0.join("Trash/info/x.trashinfo");
        assert!(exists(&entry));
        let taken = take_with(&steps, &trash);
        assert!(taken.error.unwrap().contains("no longer in the trash"));
        assert!(taken.back.is_empty() && taken.left.is_empty() && !exists(&x) && exists(&entry));
    }

    #[test]
    fn moves_back() {
        let d = TempDir::new("undo-move");
        let trash = trash_at(&d);
        // first a file out of a folder, and then the folder
        d.write("a/b/x");
        std::fs::create_dir(d.0.join("to")).unwrap();
        let (moved, done) = files::paste(&[d.0.join("a/b/x"), d.0.join("a/b")], true, &d.0.join("to"));
        done.unwrap();
        assert_eq!((d.names("a").len(), d.names("to")), (0, vec!["b".to_string(), "x".into()]));
        let taken = take_with(&Steps::Move(moved.into_iter().map(|(from, to)| (to, from)).collect()), &trash);
        assert_eq!((taken.error, d.read("a/b/x").as_str(), d.names("to").len()), (None, "a/b/x", 0));
        let taken = take_with(&taken.back, &trash);
        assert_eq!((taken.error, d.names("to")), (None, vec!["b".to_string(), "x".into()]));

        // what has been moved elsewhere can't go back, but the others can
        std::fs::remove_file(d.0.join("to/x")).unwrap();
        let taken = take_with(&taken.back, &trash);
        assert!(taken.error.unwrap().contains("no longer there"));
        assert!(taken.left.is_empty() && exists(&d.0.join("a/b")));
    }

    #[test]
    fn finds_the_trash_of_another_disk() {
        let d = TempDir::new("undo-disk");
        let trash = d.0.join(".Trash-1");
        d.write(".Trash-1/files/x.2");
        d.write(".Trash-1/info/x.2.trashinfo");
        let info = trash.join("info/x.2.trashinfo");
        std::fs::write(&info, "[Trash Info]\nPath=sub/x%20y\nDeletionDate=2026-01-01T00:00:00\n").unwrap();
        let t = trashed(info, &d.0).unwrap();
        assert_eq!(
            (t.path.clone(), t.file.clone(), t.is_there()),
            (d.0.join("sub/x y"), trash.join("files/x.2"), true)
        );
        let folders = trash_folders(&[d.0.join("sub/x y")], None);
        let user = rustix::process::getuid().as_raw();
        assert!(folders.contains(&(d.0.join(format!(".Trash-{user}")), d.0.clone())));
    }

    #[test]
    fn history() {
        let mut h = History::default();
        for what in ["a", "b"] {
            h.start();
            h.finish(Some(change(what)));
        }
        assert!(h.begin().is_some() && h.begin().is_none(), "one at a time");
        let b = h.take(Direction::Undo).unwrap();
        assert_eq!(b.what, "b");
        let empty = || Steps::Trash(Vec::new());
        let taken = |back, left| Taken { back, left, error: None };
        // it failed, so it is still the next one
        h.done(Direction::Undo, "b", &taken(empty(), b.steps.clone()));
        assert!(h.begin().is_some());
        assert_eq!(h.take(Direction::Undo).unwrap(), b);
        h.done(Direction::Undo, "b", &taken(b.steps.clone(), empty()));
        assert!(h.begin().is_some());
        assert_eq!(h.take(Direction::Redo).unwrap(), b);
        h.done(Direction::Redo, "b", &taken(b.steps.clone(), empty()));
        assert_eq!((h.undo.len(), h.redo.len()), (2, 0));

        // it waits for a change that isn't done yet, and a new one leaves nothing to redo
        h.redo.push(change("old"));
        h.start();
        let mut wait = h.begin().unwrap();
        assert!(wait.try_recv().unwrap().is_none());
        h.finish(Some(change("c")));
        assert_eq!(wait.try_recv(), Ok(Some(())), "it goes on");
        assert_eq!((h.take(Direction::Undo).unwrap().what.as_str(), h.redo.len()), ("c", 0));
        h.done(Direction::Undo, "c", &taken(empty(), empty()));
        // nothing was done, so there is nothing to undo
        h.start();
        h.finish(Some(Change {
            what: "d".into(),
            steps: empty(),
        }));
        assert_eq!(h.undo.len(), 2);
        // and nothing older is undone instead
        h.start();
        let mut wait = h.begin().unwrap();
        h.finish(None);
        assert!(wait.try_recv().is_err());
        h.cancel();
        h.undo.clear();
        assert!(h.begin().is_some() && h.take(Direction::Undo).is_none() && h.begin().is_some());
    }
}
