//! Looking for texts in files, for `content:`. Not from Kestrel.
//!
//! This reads with the rights of the process that calls it. The daemon never does: it leaves that to
//! a helper process with the rights of the user who asks (`helper.rs` in `grackle-indexd`).

use crate::open::Base;
use crate::query::CONTENT_MAX;
use memchr::memmem::Finder;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// A file that a search has to look into, with what is needed to do so without the index.
pub struct Unread {
    pub id: u32,
    /// The indexed root that it is in.
    pub root: PathBuf,
    pub path: PathBuf,
}

/// At most 64 texts to look for, and whether case counts in each (if not, it is lowercased).
pub struct Texts(Vec<(Finder<'static>, bool)>);

impl Texts {
    pub fn new<'a>(texts: impl IntoIterator<Item = (&'a [u8], bool)>) -> Texts {
        Texts(texts.into_iter().map(|(t, case)| (Finder::new(t).into_owned(), case)).collect())
    }
}

/// Which of the texts are in the file, one bit each. None if it can't be read, or if it isn't a
/// regular file in that root any more.
pub fn look_into(root: &Path, path: &Path, texts: &Texts) -> Option<u64> {
    let file = Base::new(root).and_then(|b| b.file(path, CONTENT_MAX)).ok()?;
    find(file, &texts.0).ok()
}

/// Read piece by piece, keeping just enough of the last one to find a text that spans two.
fn find(file: impl Read, texts: &[(Finder, bool)]) -> io::Result<u64> {
    const PIECE: usize = 256 << 10;
    let overlap = texts.iter().map(|(t, _)| t.needle().len()).max().unwrap_or(1).saturating_sub(1);
    let all = u64::MAX >> (64 - texts.len().clamp(1, 64));
    // the size was checked, but the file can grow while it is read
    let mut file = file.take(CONTENT_MAX);
    let (mut buf, mut lower, mut found) = (Vec::with_capacity(overlap + PIECE), Vec::new(), 0);
    while found != all {
        let kept = buf.len().min(overlap);
        buf.drain(..buf.len() - kept);
        if file.by_ref().take(PIECE as u64).read_to_end(&mut buf)? == 0 {
            break;
        }
        if texts.iter().any(|(_, case)| !case) {
            lower.clear();
            lower.extend(buf.iter().map(u8::to_ascii_lowercase));
        }
        for (n, (text, case)) in texts.iter().enumerate() {
            if text.find(if *case { &buf } else { &lower }).is_some() {
                found |= 1 << n;
            }
        }
    }
    Ok(found)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Index, Query, Sort, scan};
    use std::fs::File;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("grackle-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }

        fn look(&self, name: &str, texts: &[(&str, bool)]) -> Option<u64> {
            look_into(&self.0, &self.0.join(name), &Texts::new(texts.iter().map(|&(t, case)| (t.as_bytes(), case))))
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finds_texts_across_pieces() {
        let d = Dir::new("pieces");
        let mut text = vec![b'.'; (256 << 10) - 3];
        text.extend(b"Needle");
        text.extend(vec![b'.'; 300 << 10]);
        text.extend(b"last");
        std::fs::write(d.0.join("f"), text).unwrap();
        assert_eq!(d.look("f", &[("needle", false), ("needle", true), ("Needle", true), ("last", true), ("none", false)]), Some(0b01101));
        std::fs::write(d.0.join("empty"), "").unwrap();
        assert_eq!(d.look("empty", &[("a", true)]), Some(0));
    }

    /// Each of these hung the search or read without end.
    #[test]
    fn reads_only_regular_files() {
        let d = Dir::new("swapped");
        let fifo = std::ffi::CString::new(d.0.join("pipe").to_str().unwrap()).unwrap();
        assert_eq!(unsafe { libc::mkfifo(fifo.as_ptr(), 0o644) }, 0);
        std::os::unix::fs::symlink("/dev/zero", d.0.join("zero")).unwrap();
        std::fs::create_dir(d.0.join("real")).unwrap();
        std::fs::write(d.0.join("real/f"), "text").unwrap();
        std::os::unix::fs::symlink("real", d.0.join("link")).unwrap();
        File::create(d.0.join("big")).unwrap().set_len(CONTENT_MAX + 1).unwrap();
        for name in ["pipe", "zero", "real", "link/f", "big", "missing"] {
            assert_eq!(d.look(name, &[("text", false)]), None, "{name}");
        }
        assert_eq!(d.look("real/f", &[("text", false)]), Some(1));
    }

    #[test]
    fn content_with_other_terms() {
        let d = Dir::new("mixed");
        std::fs::create_dir(d.0.join("dir")).unwrap();
        for (name, text) in [("a.txt", "Red"), ("b.txt", "red blue"), ("c.md", "blue"), ("d.md", "")] {
            std::fs::write(d.0.join(name), text).unwrap();
        }
        let mut ix = Index::default();
        scan::scan(&mut ix, &d.0, &[]).unwrap();
        let find = |q: &str| -> Vec<String> {
            let q = Query::parse(q).unwrap();
            let texts = Texts::new(q.texts());
            let read = |files: &[Unread]| Ok(files.iter().filter_map(|f| Some((f.id, look_into(&f.root, &f.path, &texts)?))).collect());
            let (_, hits) = crate::filter(|| &ix, &q, None, &Default::default(), |_| None, read).unwrap();
            let (hits, _) = ix.rank(hits, &q, Sort::Name, false, None);
            hits.iter().map(|&i| String::from_utf8_lossy(ix.name(i)).into_owned()).collect()
        };
        assert_eq!(find("content:red content:blue"), ["b.txt"]);
        assert_eq!(find("content:red|content:blue"), ["a.txt", "b.txt", "c.md"]);
        assert_eq!(find("case:content:Red"), ["a.txt"]);
        assert_eq!(find("file: !content:red"), ["c.md", "d.md"]);
        assert_eq!(find("d.md|content:red ext:md;txt"), ["a.txt", "b.txt", "d.md"]);
        assert_eq!(find("!<a.txt|content:blue> file:"), ["d.md"]);
        assert_eq!(find("ext:md content:blue"), ["c.md"]);
        // one that was removed can't be read: it doesn't lack the text either
        std::fs::remove_file(d.0.join("d.md")).unwrap();
        assert_eq!(find("file: !content:red"), ["c.md"]);
        assert_eq!(find("d.md|content:blue"), ["b.txt", "c.md", "d.md"]);
    }
}
