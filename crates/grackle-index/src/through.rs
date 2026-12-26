//! Paths through links to folders. The index has every file once, under its real path. Where
//! `/home/me/Docs` is a link, `/home/me/Docs/` and `me/Docs/` also find what is in the folder that it
//! leads to, and show it as `/home/me/Docs/…`. Not from Kestrel.
//!
//! Only links in the typed part count: `me/` doesn't go into all the links in `/home/me`.

use crate::query::{Match, Query, Typed, word_edge};
use crate::{Index, Kind, MAX_LINKS, NO_PARENT, Viewer, lowercase, without_diacritics};
use rayon::prelude::*;
use std::collections::{HashMap, HashSet};
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// For each path of a query, the linked folders that it goes into.
#[derive(Default)]
pub struct Through {
    paths: Vec<HashMap<u32, Vec<Way>>>,
    /// By root: the folder that it is mounted in.
    mounts: HashMap<u32, u32>,
}

/// A way into a folder, through a link.
pub(crate) struct Way {
    /// How much is left of what was typed, behind the link.
    left: usize,
    /// The path that leads there through the link.
    shown: Vec<u8>,
    /// Where the rest of a path begins, from its `/` on: in `path`, and in the one that is compared.
    start: usize,
    compared: usize,
}

impl Through {
    pub fn is_empty(&self) -> bool {
        self.paths.iter().all(HashMap::is_empty)
    }

    /// The linked folders that path `n` goes into.
    pub(crate) fn folders(&self, n: usize) -> impl Iterator<Item = u32> + '_ {
        self.paths.get(n).into_iter().flat_map(|f| f.keys().copied())
    }

    /// The way on which the entry matches path `n`, which is `typed`. `path` is that of the entry, in
    /// lowercase if case doesn't count.
    pub(crate) fn way(&self, ix: &Index, n: usize, typed: &Typed, i: u32, path: &[u8]) -> Option<&Way> {
        let folders = self.paths.get(n).filter(|f| !f.is_empty())?;
        let above = |i: u32| match ix.entries[i as usize].parent {
            NO_PARENT => self.mounts.get(&i).copied(),
            p => Some(p),
        };
        let fits = |w: &&Way| {
            path.get(w.compared..).is_some_and(|rest| {
                let left = &typed.text[typed.text.len() - w.left..];
                if typed.fold { typed.fits(left, &without_diacritics(rest)) } else { typed.fits(left, rest) }
            })
        };
        let depth = if typed.kind == Match::Child { 1 } else { usize::MAX };
        std::iter::successors(above(i), |&f| above(f)).take(depth).find_map(|f| folders.get(&f)?.iter().find(fits))
    }
}

impl Way {
    pub(crate) fn show(&self, path: &[u8]) -> Vec<u8> {
        [&self.shown, path.get(self.start..).unwrap_or_default()].concat()
    }
}

impl Index {
    /// The linked folders that the paths in `q` go into, as far as the viewer can see the links and
    /// where they lead. It holds as long as the index isn't replaced.
    pub fn through(&self, q: &Query, viewer: Option<&Viewer>) -> Through {
        let paths: Vec<_> = q.typed().iter().map(|t| t.as_ref().map_or_else(HashMap::new, |t| self.ways(t, viewer))).collect();
        let mut through = Through { paths, ..Default::default() };
        if !through.is_empty() {
            through.mounts = self.roots.iter().filter_map(|&r| Some((r, self.mounted_in(r)?))).collect();
        }
        through
    }

    fn mounted_in(&self, root: u32) -> Option<u32> {
        self.lookup(Path::new(OsStr::from_bytes(self.name(root))).parent()?)
    }

    fn ways(&self, typed: &Typed, viewer: Option<&Viewer>) -> HashMap<u32, Vec<Way>> {
        let mut walk = Walk { ix: self, typed, viewer, seen: HashSet::new(), ways: HashMap::new() };
        let plain = &typed.text[..typed.plain];
        if typed.from_root {
            for &r in &self.roots {
                let root = self.text(typed, r);
                let at = if root == b"/" { 0 } else { root.len() };
                if plain.starts_with(&root) && plain[at..].starts_with(b"/") {
                    walk.go_on(vec![(r, self.path(r))], at, None);
                }
            }
            return walk.ways;
        }
        // where a link can end in it; more would only cost time
        let whole = (!plain.ends_with(b"/")).then_some(plain.len());
        let ends: Vec<usize> = memchr::memchr_iter(b'/', plain).chain(whole).filter(|&e| e > 0).take(MAX_LINKS).collect();
        let mut links: Vec<(Vec<u8>, u32, usize)> = self
            .links
            .par_iter()
            .flat_map_iter(|(&l, _)| {
                let name = typed.compared(if typed.case { self.name(l) } else { self.lname(l) });
                // most of them end here, without their whole path
                let named = |e: usize| name.ends_with(&plain[memchr::memrchr(b'/', &plain[..e]).map_or(0, |at| at + 1)..e]);
                let ends: Vec<usize> = ends.iter().copied().filter(|&e| named(e)).collect();
                let path = if ends.is_empty() || !self.shows(l, viewer) { Vec::new() } else { self.text(typed, l) };
                // a whole word has to begin there; behind the link comes a `/`, which ends one
                let begins = move |e: usize| path.ends_with(&plain[..e]) && (!typed.words || word_edge(&path, path.len() - e));
                ends.into_iter().filter(move |&e| begins(e)).map(move |e| (self.path(l), l, e))
            })
            .collect();
        // of several links to one folder, the shortest is shown
        links.sort_unstable_by(|a, b| (a.0.len(), a).cmp(&(b.0.len(), b)));
        for (shown, link, end) in links {
            walk.follow(link, shown, end, 0);
        }
        walk.ways
    }

    fn text(&self, typed: &Typed, i: u32) -> Vec<u8> {
        typed.compared(&if typed.case { self.path(i) } else { self.lpath(i) }).into_owned()
    }
}

/// Along a typed path, folder by folder.
struct Walk<'a> {
    ix: &'a Index,
    typed: &'a Typed<'a>,
    viewer: Option<&'a Viewer<'a>>,
    /// Where it has been, with the place in the typed path: links can go round.
    seen: HashSet<(u32, usize)>,
    ways: HashMap<u32, Vec<Way>>,
}

impl Walk<'_> {
    /// Go where `link` leads. The typed path has come to `end`.
    fn follow(&mut self, link: u32, shown: Vec<u8>, end: usize, depth: usize) {
        let Some(folder) = self.ix.folder(link, self.viewer) else { return };
        if !self.typed.from_root {
            // a link up to a folder that it is in, such as one to the whole home folder: `x/` would find
            // everything in there, and all of that has a shorter path
            let real = self.ix.path(folder);
            if real == b"/" || self.ix.path(link).strip_prefix(&real[..]).is_some_and(|rest| rest.starts_with(b"/")) {
                return;
            }
            // then the real path matches as well
            let real = self.ix.text(self.typed, folder);
            if real.ends_with(&self.typed.text[..end]) && (!self.typed.words || word_edge(&real, real.len() - end)) {
                return;
            }
        }
        self.enter(folder, shown, end, depth);
    }

    /// Add a folder that isn't where the typed path says, and go on from there.
    fn enter(&mut self, folder: u32, shown: Vec<u8>, end: usize, depth: usize) {
        if depth == MAX_LINKS || !self.seen.insert((folder, end)) {
            return;
        }
        if !self.typed.is_folder() || end == self.typed.text.len() {
            self.add(folder, shown.clone(), end);
        }
        self.go_on(vec![(folder, shown)], end, Some(depth + 1));
    }

    fn add(&mut self, folder: u32, shown: Vec<u8>, end: usize) {
        let ix = self.ix;
        // the path of `/` is only the slash that comes next
        let start = |path: &[u8]| if path == b"/" { 0 } else { path.len() };
        self.ways.entry(folder).or_default().push(Way {
            left: self.typed.text.len() - end,
            start: start(&ix.path(folder)),
            compared: start(&if self.typed.case { ix.path(folder) } else { ix.lpath(folder) }),
            shown: shown[..start(&shown)].to_vec(),
        });
    }

    /// Follow the links that the rest of the typed path goes through. `depth` is None before the first.
    fn go_on(&mut self, mut folders: Vec<(u32, Vec<u8>)>, mut at: usize, depth: Option<usize>) {
        let (ix, typed) = (self.ix, self.typed);
        let deeper = depth.unwrap_or(0);
        while !folders.is_empty() && typed.text[at..typed.plain].starts_with(b"/") {
            let next = memchr::memchr(b'/', &typed.text[at + 1..typed.plain]).map_or(typed.plain, |n| at + 1 + n);
            let part = &typed.text[at + 1..next];
            // `/home/me/.` can still become `/home/me/.config`
            let whole = next < typed.plain || typed.is_folder();
            let mut inside = Vec::new();
            for (folder, shown) in folders {
                match part {
                    b"" | b"." if whole => self.enter(folder, shown, next, deeper),
                    b".." if whole => {
                        let above = match ix.entries[folder as usize].parent {
                            NO_PARENT => ix.mounted_in(folder).unwrap_or(folder),
                            p => p,
                        };
                        self.enter(above, ix.path(above), next, deeper);
                    }
                    b"" => {}
                    _ => {
                        for (c, name) in self.named(folder, part) {
                            let slash = if shown == b"/" { &b""[..] } else { b"/" };
                            let shown = [&shown, slash, &name].concat();
                            if ix.entries[c as usize].kind == Kind::Symlink {
                                self.follow(c, shown, next, deeper);
                            } else {
                                inside.push((c, shown));
                            }
                        }
                    }
                }
            }
            (folders, at) = (inside, next);
        }
        // a folder below a linked one
        if typed.is_folder() && at == typed.text.len() && depth.is_some() {
            for (folder, shown) in folders {
                if self.seen.insert((folder, at)) {
                    self.add(folder, shown, at);
                }
            }
        }
    }

    /// The folders and links in a folder that have this name, also a disk that is mounted there.
    fn named(&self, folder: u32, part: &[u8]) -> Vec<(u32, Vec<u8>)> {
        let (ix, typed) = (self.ix, self.typed);
        let same = |name: &[u8]| *typed.compared(name) == *part;
        let kind = |c: u32| ix.entries[c as usize].kind;
        let mut found: Vec<(u32, Vec<u8>)> = ix
            .children(folder)
            .filter(|&c| matches!(kind(c), Kind::Dir | Kind::Symlink) && same(if typed.case { ix.name(c) } else { ix.lname(c) }))
            .map(|c| (c, ix.name(c).to_vec()))
            .collect();
        let path = ix.path(folder);
        for &r in &ix.roots {
            let Some(name) = ix.name(r).strip_prefix(path.strip_suffix(b"/").unwrap_or(&path)).and_then(|n| n.strip_prefix(b"/")) else {
                continue;
            };
            if !name.is_empty() && same(&if typed.case { name.to_vec() } else { lowercase(name) }) {
                found.push((r, name.to_vec()));
            }
        }
        found.retain(|&(c, _)| ix.shows(c, self.viewer));
        found
    }
}

#[cfg(test)]
mod tests {
    use crate::{Index, Order, Sort, scan::scan, query::Query};
    use std::os::unix::fs::symlink;

    #[test]
    fn paths_that_begin_in_the_middle() {
        let d = std::env::temp_dir().join(format!("grackle-through-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for dir in ["home/me/old/me/Docs", "disk/files/deep", "disk/more", "home/long-name/me", "home/me/Photos-2"] {
            std::fs::create_dir_all(d.join(dir)).unwrap();
        }
        for file in ["disk/files/Plan.txt", "disk/files/deep/note.txt", "disk/more/extra.txt", "home/me/old/me/Docs/copy.txt", "home/me/Photos-2/p.txt"] {
            std::fs::write(d.join(file), "x").unwrap();
        }
        for (target, link) in [
            ("../../disk/files", "home/me/Docs"),
            ("../../../disk/files", "home/long-name/me/Docs"),
            ("../more", "disk/files/More"),
            ("..", "disk/files/loop"),
            ("../me/Docs", "home/me/Again"),
            ("../../disk", "home/me/Whole"),
            ("nowhere", "home/me/Gone"),
            ("../../disk/files", "home/me/Résumés"),
        ] {
            symlink(target, d.join(link)).unwrap();
        }
        // `disk/more` is another disk
        let mut ix = Index::default();
        scan(&mut ix, &d, &[d.join("disk/more")]).unwrap();
        scan(&mut ix, &d.join("disk/more"), &[]).unwrap();
        let root = d.to_str().unwrap();
        let find_as = |q: &str, matching| {
            let q = Query::parse_as(q, matching).unwrap();
            let (_, hits, through) = crate::filter(|| &ix, &q, None, &Default::default(), |_| None, |_, _| Ok(Vec::new())).unwrap();
            let order = Order { sort: Sort::Path, ..Default::default() };
            let (hits, _) = ix.rank(hits, &q, &order, None, &through, None);
            let paths: Vec<_> = hits.iter().map(|&i| String::from_utf8(q.shown(&ix, i, &through)).unwrap().replace(root, "~")).collect();
            let folder = |p: &String| p.to_lowercase().rsplit_once('/').map(|p| p.0.replace('/', "\0"));
            assert!(paths.is_sorted_by_key(folder), "in the order that is shown: {paths:?}");
            paths.join(" ")
        };
        let find = |q: &str| find_as(q, Default::default());
        let inside = "~/home/me/Docs/loop ~/home/me/Docs/More ~/home/me/Docs/Plan.txt ~/home/me/Docs/deep/note.txt";
        let old = "~/home/me/old/me/Docs/copy.txt";
        // the folder itself, what is in it, and another with the same name
        assert_eq!(find("me/Docs/ file:"), format!("{} {old}", inside.replace("~/home/me/Docs/loop ~/home/me/Docs/More ", "")));
        assert_eq!(find("me/docs/"), format!("~/home/me/Docs/deep {inside} {old}"));
        assert_eq!(find("*/me/docs/* !path:old"), format!("~/home/me/Docs/deep {inside}"));
        assert_eq!(
            find("me/Docs folder:"),
            "~/home/long-name/me/Docs ~/home/me/Docs ~/home/me/Docs/deep ~/home/me/Docs/loop ~/home/me/Docs/More ~/home/me/old/me/Docs"
        );
        assert_eq!(find("me/Docs/pl"), "~/home/me/Docs/Plan.txt");
        assert_eq!(find("me/Docs/deep/"), "~/home/me/Docs/deep/note.txt");
        assert_eq!(find("me/Docs/*.txt !path:old"), "", "a pattern is for the whole path");
        assert_eq!(find("*me/Docs/*.txt !path:old"), "~/home/me/Docs/Plan.txt ~/home/me/Docs/deep/note.txt");
        assert_eq!(find("e/again/plan"), "~/home/me/Again/Plan.txt", "a link to a link");
        assert_eq!(find("path:again plan"), "~/home/me/Again/Plan.txt");
        // through a second link, to another disk
        assert_eq!(find("me/Docs/More/"), "~/home/me/Docs/More/extra.txt");
        assert_eq!(find("me/Docs/More extra"), "~/home/me/Docs/More/extra.txt");
        assert_eq!(find("me/Whole/ extra"), "~/home/me/Whole/more/extra.txt", "a disk in a linked folder");
        // a link up to a folder that it is in
        assert_eq!(find("files/loop/"), "");
        assert_eq!(find("me/Docs/loop/"), "");
        // the real path was typed too, or matches by itself
        assert_eq!(find("me/Docs/ disk/files plan"), "~/disk/files/Plan.txt");
        assert_eq!(find("me/Docs/|disk/files/ plan"), "~/disk/files/Plan.txt");
        assert_eq!(find("files/pl"), "~/disk/files/Plan.txt");
        // the links in a typed folder aren't followed
        assert_eq!(find("home/me/ .txt"), "~/home/me/old/me/Docs/copy.txt ~/home/me/Photos-2/p.txt");
        assert_eq!(find("!me/Docs/ .txt"), "~/disk/more/extra.txt ~/home/me/Photos-2/p.txt");
        assert_eq!(find("me/Gone/"), "");
        assert_eq!(find("case:me/docs/"), "");
        assert_eq!(find("case:me/Docs/P"), "~/home/me/Docs/Plan.txt");
        assert_eq!(find("me/resumes/pl"), "~/home/me/Résumés/Plan.txt");
        let exact = crate::query::Matching { diacritics: true, ..Default::default() };
        assert_eq!(find_as("me/resumes/pl", exact), "");
        let words = crate::query::Matching { whole_words: true, ..Default::default() };
        assert_eq!(find_as("me/Docs/plan", words), "~/home/me/Docs/Plan.txt");
        assert_eq!(find_as("me/Docs/pl", words), "");
        assert_eq!(find_as("e/Docs/plan", words), "", "it begins in a word");
        assert_eq!(find_as("e/again/plan", words), "");
        assert_eq!(find_as(&format!("{root}/home/me/Docs/plan"), words), "~/home/me/Docs/Plan.txt");
        assert_eq!(find_as(&format!("{root}/home/me/Docs/pl"), words), "");
        let paths = crate::query::Matching { path: true, ..words };
        assert_eq!(find_as("again plan", paths), "~/home/me/Again/Plan.txt");
        assert_eq!(find_as("gain plan", paths), "");
        // from the root, with a disk that is mounted in the folder
        assert_eq!(find(&format!("{root}/home/me/Docs/")), format!("~/home/me/Docs/deep {inside}"));
        assert_eq!(find(&format!("{root}/HOME/me/docs/*.txt")), "~/home/me/Docs/Plan.txt ~/home/me/Docs/deep/note.txt");
        assert_eq!(find(&format!("{root}/home/me/./Docs/deep/../pl")), "~/home/me/Docs/Plan.txt".replace("/home/me/Docs", "/disk/files"));
        assert_eq!(find(&format!("{root}/home/me/Docs/.")), "", "it can become `.config`");
        assert_eq!(find(&format!("{root}/home/me/Docs/loop/more/")), "~/home/me/Docs/loop/more/extra.txt");
        let whole = "~/home/me/Whole/files ~/home/me/Whole/more";
        assert_eq!(find(&format!("parent:{root}/home/me/Whole")), whole);
        assert_eq!(find(&format!("parent:{root}/disk")), "~/disk/files ~/disk/more");
        assert_eq!(find(&format!("under:{root}/disk extra|more")), "~/disk/more ~/disk/files/More ~/disk/more/extra.txt");
        assert_eq!(find(&format!("under:{root}/home/me/Whole/more")), "~/home/me/Whole/more/extra.txt");
        assert_eq!(find(&format!("under:{root}/home/me/Docs/More")), "~/home/me/Docs/More/extra.txt");
        assert_eq!(find(&format!("under:{root}/home/me/Whole|under:{root}/disk extra")), "~/disk/more/extra.txt");
        assert_eq!(find(&format!("under:{root}/home/me/Do")), "", "not a folder");
        assert_eq!(find("under:/ extra"), "~/disk/more/extra.txt");
        // it ends, and soon
        find(&format!("{root}/disk/{}", "files/loop/".repeat(700)));
        find(&"loop/files/".repeat(700));
        std::fs::remove_dir_all(&d).unwrap();
    }
}
