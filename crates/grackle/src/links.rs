//! Paths through linked folders. The index has every file once, under its real path, so where
//! `~/Documents` is a link, nothing is found with `path:/home/me/Documents/`. The real path is added
//! just before a query is sent, and the results get the path that was typed. The window does this,
//! because the daemon would look with root's eyes. For a path that doesn't begin at the root, the
//! daemon does all this with the links in its index (`through.rs`).

use crate::units::{PREFIXES, terms};
use grackle_index::query::MAX_QUERY;
use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};

/// The linked folders that a query goes through.
#[derive(Debug, Default, PartialEq)]
pub struct Links(Vec<Link>);

/// Both without a slash at the end.
#[derive(Debug, PartialEq)]
struct Link {
    real: String,
    typed: String,
}

impl Links {
    /// Where a result is, seen from the folder that was typed.
    pub fn as_typed(&self, path: &mut String) {
        // a link can lead to a folder that it is in itself
        let there = |l: &Link| path.strip_prefix(&l.typed).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
        if self.0.iter().any(there) {
            return;
        }
        let below = |l: &&Link| path.strip_prefix(&l.real).is_some_and(|rest| rest.starts_with('/'));
        if let Some(link) = self.0.iter().filter(below).max_by_key(|l| l.real.len()) {
            path.replace_range(..link.real.len(), &link.typed);
        }
    }

    fn add(&mut self, real: &str, typed: &str) {
        let typed = typed.trim_end_matches('/');
        // `link/../other` works as a path, but nobody wants to read it
        let plain = typed.starts_with('/') && typed.split('/').skip(1).all(|part| !matches!(part, "" | "." | ".."));
        if plain && !self.0.iter().any(|l| l.real == real) {
            self.0.push(Link {
                real: real.into(),
                typed: typed.into(),
            });
        }
    }
}

/// `query`, where terms with a path through a link also have the path that it leads to. With `regex`, plain
/// terms are regexes.
pub fn add_real_paths(query: &str, regex: bool) -> (String, Links) {
    let mut links = Links::default();
    let shares = shares();
    let mut out: Vec<String> = query.chars().map(String::from).collect();
    let terms = terms(query);
    for term in &terms {
        if let Some(new) = with_real_path(&term.text, regex, &shares, &mut links) {
            out[term.span.clone()].fill(String::new());
            out[term.span.start] = new;
        }
    }
    let out = out.concat();
    // the daemon refuses longer ones, and it was the user who typed this one
    if out.len() > MAX_QUERY {
        return (query.to_string(), Links::default());
    }
    // who asks for the real folder as well gets to see that one
    let within = |path: &str, folder: &str| path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let paths: Vec<_> = terms.iter().filter_map(|t| Some(&t.text[t.text.find('/')?..])).collect();
    links.0.retain(|l| !paths.iter().any(|p| within(p, &l.real) && !within(p, &l.typed)));
    (out, links)
}

fn with_real_path(term: &str, regex: bool, shares: &[PathBuf], links: &mut Links) -> Option<String> {
    let (not, term) = term.strip_prefix('!').map_or(("", term), |t| ("!", t));
    // nothing is found by what a query excludes
    let mut ignored = Links::default();
    let links = if not.is_empty() { links } else { &mut ignored };
    let mut start = 0;
    while !term[start..].starts_with('/') {
        let (key, rest) = term[start..].split_once(':')?;
        let key = key.to_ascii_lowercase();
        start = term.len() - rest.len();
        if matches!(key.as_str(), "under" | "parent") {
            // a folder, and nothing in the index is below a link
            let folder = rest.starts_with('/').then_some(rest)?;
            let real = real(folder, shares)?;
            links.add(&real, folder);
            return Some(format!("{not}\"{}{real}\"", &term[..start]));
        }
        // in a regex, a path can't be told from the rest
        if key == "regex" || !PREFIXES.contains(&key.as_str()) {
            return None;
        }
    }
    if regex {
        return None;
    }
    let (keys, path) = term.split_at(start);
    let wildcard = path.find(['*', '?']);
    let folder = &path[..path[..wildcard.unwrap_or(path.len())].rfind('/')? + 1];
    let mut others = Vec::new();
    let mut other = |folder: &str, rest: &str| {
        let Some(real) = real(folder, shares) else { return };
        links.add(&real, folder);
        others.push(format!("|\"{keys}{}/{rest}\"", real.trim_end_matches('/')));
    };
    other(folder, &path[folder.len()..]);
    // Without a slash at the end it may go on in many ways: `/home/me/Doc`. But if it is the whole name
    // of a link, what is in there is meant too, as it would be for any other folder.
    if wildcard.is_none() && !path.ends_with('/') && is_link(Path::new(path), shares) {
        other(path, "");
    }
    // what was typed stays: it finds the link itself, and `/home/me/Docs-old`
    (!others.is_empty()).then(|| format!("{not}<\"{term}\"{}>", others.concat()))
}

/// Where a folder really is. None if that is where it says, or if a query can't hold the answer.
fn real(folder: &str, shares: &[PathBuf]) -> Option<String> {
    let real = resolve(Path::new(folder), shares)?.into_os_string().into_string().ok()?;
    (real != folder.trim_end_matches('/') && real != folder && !real.contains(['"', '*', '?'])).then_some(real)
}

fn is_link(path: &Path, shares: &[PathBuf]) -> bool {
    let folder = path.parent().and_then(|p| resolve(p, shares));
    let itself = folder.zip(path.file_name()).map(|(folder, name)| folder.join(name));
    itself.is_some() && resolve(path, shares) != itself
}

/// Is it on a network share, or a link to one? Asking for such a file can take forever.
pub fn is_remote(path: &Path) -> bool {
    let shares = shares();
    resolve(path, &shares).is_some_and(|real| shares.iter().any(|s| real.starts_with(s)))
}

/// Like `canonicalize`, but it doesn't touch the network shares: one that doesn't answer would keep
/// the search waiting, and the index still knows what was there. For the same reason, a folder that is
/// missing is no error. None if the links go round.
fn resolve(path: &Path, shares: &[PathBuf]) -> Option<PathBuf> {
    // the next one is at the end
    let mut todo: Vec<PathBuf> = path.components().rev().map(|c| PathBuf::from(c.as_os_str())).collect();
    let mut real = PathBuf::from("/");
    let mut links = 0;
    while let Some(part) = todo.pop() {
        match part.components().next() {
            Some(Component::ParentDir) => {
                real.pop();
                continue;
            }
            Some(Component::RootDir) => {
                real = part;
                continue;
            }
            Some(Component::Normal(_)) => {}
            _ => continue,
        }
        real.push(part);
        if shares.iter().any(|s| real.starts_with(s)) {
            continue;
        }
        if let Ok(target) = real.read_link() {
            links += 1;
            if links > MAX_LINKS {
                return None;
            }
            real.pop();
            todo.extend(target.components().rev().map(|c| PathBuf::from(c.as_os_str())));
        }
    }
    Some(real)
}

/// As in the kernel.
const MAX_LINKS: usize = 40;

/// Where network shares are, or will be mounted when somebody looks.
fn shares() -> Vec<PathBuf> {
    shares_in(&std::fs::read("/proc/self/mounts").unwrap_or_default())
}

fn shares_in(mounts: &[u8]) -> Vec<PathBuf> {
    let share = |line: &[u8]| {
        let mut fields = line.split(|&b| b == b' ').skip(1);
        let (at, kind) = (fields.next()?, fields.next()?);
        // `fuseblk` is a local disk, such as one with NTFS
        let remote = matches!(kind, b"nfs" | b"nfs4" | b"cifs" | b"smb3" | b"autofs" | b"9p" | b"ceph" | b"afs") || kind.starts_with(b"fuse.");
        remote.then(|| unescape(at))
    };
    mounts.split(|&b| b == b'\n').filter_map(share).collect()
}

/// A space is written as `\040` there.
fn unescape(path: &[u8]) -> PathBuf {
    let mut out = Vec::new();
    let mut rest = path;
    while let Some((&b, after)) = rest.split_first() {
        let octal = after.get(..3).filter(|d| b == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
        let code = octal.map(|d| d.iter().fold(0u32, |n, c| n * 8 + u32::from(c - b'0')) as u8);
        out.push(code.unwrap_or(b));
        rest = if code.is_some() { &after[3..] } else { after };
    }
    PathBuf::from(std::ffi::OsString::from_vec(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::tests::Daemon;
    use grackle_index::proto::{Hit, Request};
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
            assert!(Query::parse(&add_real_paths(&q, false).0).is_ok(), "{q}");
            let (_, resp) = d.search(&Request { q, ..Default::default() }).unwrap();
            // each of them can be opened under the path that is shown
            assert!(resp.hits.iter().all(|h| Path::new(&h.path).exists()));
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
            "path:~/Docs",
            "~/Drive/Docs",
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
    fn a_link_is_like_the_folder() {
        let files = [("disk/Docs/plan.txt", 3), ("disk/Docs/deep/note.txt", 3), ("other.txt", 3)];
        let d = Daemon::start_with("as-typed", &files, |dir| {
            symlink("disk/Docs", dir.join("Docs")).unwrap();
            symlink("Docs", dir.join("Again")).unwrap();
            symlink("disk/Docs/plan.txt", dir.join("plan")).unwrap();
        });
        let dir = d.files().canonicalize().unwrap();
        let dir = dir.to_str().unwrap();
        let find = |q: &str| {
            let req = Request {
                q: q.replace('~', dir),
                folders_first: true,
                ..Default::default()
            };
            let (_, resp) = d.search(&req).unwrap();
            let show = |h: &Hit| format!("{}{}", h.path.replace(dir, "~"), if h.dir { "/" } else { "" });
            resp.hits.iter().map(show).collect::<Vec<_>>().join(" ")
        };
        let inside = "~/Docs/deep/ ~/Docs/deep/note.txt ~/Docs/plan.txt";
        assert_eq!(find("~/Docs/"), inside);
        assert_eq!(find("under:~/Docs"), inside);
        assert_eq!(find("parent:~/Docs/"), "~/Docs/deep/ ~/Docs/plan.txt");
        assert_eq!(find("~/Docs"), "~/Docs/deep/ ~/Docs/ ~/Docs/deep/note.txt ~/Docs/plan.txt");
        assert_eq!(find("~/Again/deep/"), "~/Again/deep/note.txt", "a link to a link");
        assert_eq!(find("again/deep/"), "~/Again/deep/note.txt", "the daemon does these");
        assert_eq!(find("~/disk/Docs/"), inside.replace("/Docs", "/disk/Docs"), "the real path was typed");
        assert_eq!(find("~/disk/Docs/|~/Docs/"), inside.replace("/Docs", "/disk/Docs"), "both were");
        assert_eq!(find("~/disk/../Docs/ plan"), "~/disk/Docs/plan.txt", "not as typed");
        assert_eq!(find("~/plan"), "~/plan", "a link to a file");
        assert_eq!(find("folder: docs|again"), "~/Again/ ~/Docs/ ~/disk/Docs/");
    }

    /// Each file has one row, however often the links go round, and each path can be opened.
    #[test]
    fn links_that_go_round() {
        let d = Daemon::start_with("round", &[("top.txt", 3), ("sub/in.txt", 3), ("x/x.txt", 3), ("y/y.txt", 3)], |dir| {
            for (target, link) in [
                ("..", "sub/loop"),
                (".", "here"),
                ("b", "a"),
                ("a", "b"),
                ("../y", "x/to-y"),
                ("../x", "y/to-x"),
            ] {
                symlink(target, dir.join(link)).unwrap();
            }
        });
        let dir = d.files().canonicalize().unwrap();
        let dir = dir.to_str().unwrap();
        let find = |q: &str| {
            let (_, resp) = d
                .search(&Request {
                    q: q.replace('~', dir),
                    ..Default::default()
                })
                .unwrap();
            let mut paths: Vec<_> = resp.hits.iter().map(|h| h.path.clone()).collect();
            for p in &paths {
                assert!(p.ends_with("/a") || p.ends_with("/b") || Path::new(p).exists(), "{q}: {p}");
            }
            paths.sort();
            assert_eq!(resp.total, paths.len());
            let all = paths.len();
            paths.dedup();
            assert_eq!(paths.len(), all, "{q}: twice");
            paths.join(" ").replace(dir, "~")
        };
        assert_eq!(
            find("~/sub/loop/ .txt"),
            "~/sub/loop/sub/in.txt ~/sub/loop/top.txt ~/sub/loop/x/x.txt ~/sub/loop/y/y.txt"
        );
        assert_eq!(find("~/sub/loop loop"), "~/sub/loop", "the link itself, where it is");
        assert_eq!(find("~/sub/loop/sub/loop/ top"), "~/sub/loop/sub/loop/top.txt");
        assert_eq!(find("under:~/here in.txt"), "~/here/sub/in.txt");
        assert_eq!(find("parent:~/sub/loop .txt"), "~/sub/loop/top.txt");
        assert_eq!(find("~/x/to-y/"), "~/x/to-y/to-x ~/x/to-y/y.txt");
        assert_eq!(find("~/x/to-y/to-x/to-y/"), "~/x/to-y/to-x/to-y/to-x ~/x/to-y/to-x/to-y/y.txt");
        // these lead nowhere
        assert_eq!(find("~/a"), "~/a");
        assert_eq!(find("~/a/"), "");
        assert_eq!(find("under:~/b"), "");
        assert_eq!(find("folder: a|b|here|loop"), "~ ~/here ~/sub ~/sub/loop", "not a and b");
    }

    #[test]
    fn shares_are_left_alone() {
        let mounts = b"/dev/sda1 / ext4 rw 0 0\n//nas/x /mnt/my\\040nas cifs rw 0 0\nsystemd-1 /mnt/auto autofs rw 0 0\n\
            /dev/sdb1 /mnt/usb fuseblk rw 0 0\nremote: /mnt/cloud fuse.rclone rw 0 0\n";
        assert_eq!(shares_in(mounts), ["/mnt/my nas", "/mnt/auto", "/mnt/cloud"].map(PathBuf::from));

        let dir = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("grackle-share-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("nas")).unwrap();
        // whoever looks at the share would follow this one
        symlink("/", dir.join("nas/Photos")).unwrap();
        symlink("nas/Photos", dir.join("Pictures")).unwrap();
        symlink("gone/Photos", dir.join("Old")).unwrap();
        let shares = [dir.join("nas")];
        assert_eq!(resolve(&dir.join("Pictures/2026"), &shares), Some(dir.join("nas/Photos/2026")));
        assert_eq!(resolve(&dir.join("Pictures/2026"), &[]), Some("/2026".into()));
        // not mounted now, but the index can still have it
        assert_eq!(resolve(&dir.join("Old/x"), &shares), Some(dir.join("gone/Photos/x")));
        assert!(is_link(&dir.join("Pictures"), &shares) && !is_link(&dir.join("nas/Photos"), &shares));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_longest_folder_counts() {
        let mut links = Links::default();
        links.add("/disk", "/a");
        links.add("/disk/deep", "/b");
        links.add("/disk/other", "/c/../d");
        for (path, typed) in [
            ("/disk/x", "/a/x"),
            ("/disk/deep/x", "/b/x"),
            ("/disk/deeper/x", "/a/deeper/x"),
            ("/disk/other/x", "/a/other/x"),
            ("/disk", "/disk"),
            ("/disks/x", "/disks/x"),
        ] {
            let mut path = path.to_string();
            links.as_typed(&mut path);
            assert_eq!(path, typed);
        }
        // as with /bin, which leads to /usr/bin
        let dir = std::env::temp_dir().canonicalize().unwrap().join(format!("grackle-bin-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let inside = format!("{}{}", dir.display(), dir.join("bin").display());
        std::fs::create_dir_all(&inside).unwrap();
        symlink(&inside, dir.join("bin")).unwrap();
        let q = format!("{}/", dir.join("bin").display());
        let (sent, links) = add_real_paths(&q, false);
        assert_eq!(sent, format!("<\"{q}\"|\"{inside}/\">"));
        let mut path = format!("{inside}/ls");
        links.as_typed(&mut path);
        assert_eq!(path, format!("{q}ls"));
        assert_eq!(add_real_paths(&format!("{q}|{inside}/"), false).1, Links::default(), "both were typed");
        std::fs::remove_dir_all(&dir).unwrap();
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
            "path:~/missing/",
            "regex:~/link/",
            "content:~/link/",
            "foo:~/link/",
            "ext:~/link/",
        ] {
            let q = q.replace('~', dir_text);
            assert_eq!(add_real_paths(&q, false), (q.clone(), Links::default()));
        }
        let long = format!("{}/link/ {}", dir_text, "a ".repeat((MAX_QUERY - dir_text.len()) / 2 - 10));
        assert_eq!(add_real_paths(&long, false), (long.clone(), Links::default()), "it would be too long");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
