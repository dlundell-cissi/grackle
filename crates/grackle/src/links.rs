//! Paths through linked folders. The index has every file once, under its real path, so where
//! `~/Documents` is a link, nothing is found with `path:/home/me/Documents/`. The real path is added
//! just before a query is sent. The window does this, because the daemon would look with root's eyes.

use crate::units::{PREFIXES, terms};
use grackle_index::query::MAX_QUERY;
use std::path::Path;

/// `query`, where terms with a path through a link also have the path that it leads to.
pub fn add_real_paths(query: &str) -> String {
    let mut out: Vec<String> = query.chars().map(String::from).collect();
    for term in terms(query) {
        if let Some(new) = with_real_path(&term.text) {
            out[term.span.clone()].fill(String::new());
            out[term.span.start] = new;
        }
    }
    let out = out.concat();
    // the daemon refuses longer ones, and it was the user who typed this one
    if out.len() > MAX_QUERY { query.to_string() } else { out }
}

fn with_real_path(term: &str) -> Option<String> {
    let (not, term) = term.strip_prefix('!').map_or(("", term), |t| ("!", t));
    let mut start = 0;
    while !term[start..].starts_with('/') {
        let (key, rest) = term[start..].split_once(':')?;
        let key = key.to_ascii_lowercase();
        start = term.len() - rest.len();
        if matches!(key.as_str(), "under" | "parent") {
            // a folder, and nothing in the index is below a link
            let real = real(rest.starts_with('/').then_some(rest)?)?;
            return Some(format!("{not}\"{}{real}\"", &term[..start]));
        }
        // in a regex, a path can't be told from the rest
        if key == "regex" || !PREFIXES.contains(&key.as_str()) {
            return None;
        }
    }
    // only whole folders: `/home/me/Doc` may go on in many ways
    let path = &term[start..];
    let folder = path.find(['*', '?']).map_or(path, |wildcard| &path[..wildcard]);
    let folder = &folder[..folder.rfind('/')? + 1];
    let real = real(folder)?;
    let (keys, rest) = (&term[..start], &path[folder.len()..]);
    // what was typed can be a part of other paths, such as those in a backup
    Some(format!("{not}<\"{term}\"|\"{keys}{}/{rest}\">", real.trim_end_matches('/')))
}

/// Where a folder really is. None if that is where it says, or if a query can't hold the answer.
fn real(folder: &str) -> Option<String> {
    let real = Path::new(folder).canonicalize().ok().filter(|p| p.is_dir())?;
    let real = real.into_os_string().into_string().ok()?;
    (real != folder.trim_end_matches('/') && real != folder && !real.contains(['"', '*', '?'])).then_some(real)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::tests::Daemon;
    use grackle_index::proto::Request;
    use grackle_index::query::Query;
    use std::os::unix::fs::symlink;

    #[test]
    fn finds_files_through_a_link() {
        let files = [
            ("One Drive/Docs/plan.txt", 3),
            ("One Drive/Docs/deep/note.txt", 3),
            ("other/plan.txt", 3),
            ("backup/copy.txt", 3),
        ];
        let d = Daemon::start("links", &files);
        let dir = d.files().canonicalize().unwrap();
        symlink("One Drive/Docs", dir.join("Docs")).unwrap();
        symlink(dir.join("One Drive"), dir.join("Drive")).unwrap();
        let dir = dir.to_str().unwrap();
        let find = |q: &str| {
            let q = q.replace('~', dir);
            assert!(Query::parse(&add_real_paths(&q)).is_ok(), "{q}");
            let (_, resp) = d.search(&Request { q, ..Default::default() }).unwrap();
            let names = resp.hits.iter().filter(|h| !h.dir).map(|h| h.path.rsplit('/').next().unwrap());
            names.collect::<Vec<_>>().join(" ")
        };
        for q in [
            "path:~/Docs/",
            "~/Docs/",
            "path:~/Drive/Docs/",
            "path:~/Drive/../Docs/",
            "\"path:~/Docs/\"",
            "file:path:~/Docs/ txt",
            "<path:~/Docs/> txt",
            "<path:~/Docs/ txt >|<path:~/Docs/ file:>",
            "under:~/Docs",
            "under:~/Docs/ content:x",
            "path:~/Docs/ content:x",
            "~/Docs/*.txt",
        ] {
            assert_eq!(find(q), "note.txt plan.txt", "{q}");
        }
        assert_eq!(find("path:~/Docs/pl"), "plan.txt");
        assert_eq!(find("path:~/Docs/deep/"), "note.txt");
        assert_eq!(find("parent:~/Docs"), "plan.txt");
        assert_eq!(find("!path:~/Docs/ ext:txt"), "copy.txt plan.txt");
        assert_eq!(find("copy|path:~/Docs/ !note"), "copy.txt plan.txt");
        assert_eq!(find("case:path:~/docs/"), "", "no such folder");
    }

    #[test]
    fn leaves_the_rest() {
        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("grackle-links-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("real")).unwrap();
        symlink("real", dir.join("link")).unwrap();
        symlink("missing", dir.join("broken")).unwrap();
        let dir_text = dir.to_str().unwrap();
        for q in [
            "",
            "a/b",
            "path:a",
            "path:/",
            "/",
            "under:/",
            "under:",
            "path:~/real/",
            "under:~/real/",
            "path:~/link",
            "path:~/broken/",
            "path:~/missing/",
            "regex:~/link/",
            "content:~/link/",
            "foo:~/link/",
            "ext:~/link/",
        ] {
            let q = q.replace('~', dir_text);
            assert_eq!(add_real_paths(&q), q);
        }
        let long = format!("{}/link/ {}", dir_text, "a ".repeat((MAX_QUERY - dir_text.len()) / 2 - 10));
        assert_eq!(add_real_paths(&long), long, "it would be too long");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
