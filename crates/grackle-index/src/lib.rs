// Modified for Grackle, 2026
//! In-memory filesystem index: flat entry table + name arenas, Everything-style.

pub mod content;
mod open;
pub mod proto;
pub mod query;
pub mod scan;
pub mod snapshot;
pub mod through;

use rayon::prelude::*;
use std::borrow::Cow;
use std::ffi::OsStr;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use through::Through;

pub use query::Query;

pub const NO_PARENT: u32 = u32::MAX;

/// Case-folded name: ASCII fast path, Unicode lowercasing for the rest (non-UTF-8 stays ASCII-folded).
pub fn lowercase(name: &[u8]) -> Vec<u8> {
    match std::str::from_utf8(name) {
        Ok(s) if !s.is_ascii() => s.to_lowercase().into_bytes(),
        _ => name.to_ascii_lowercase(),
    }
}

/// The letter without its accents: `é` and `å` give `e` and `a`. Nothing for an accent on its own, as in
/// names that spell `é` with two characters. `æ` and `ø` are what Swedish writes as `ä` and `ö`, so they
/// give `a` and `o`, and `ß` gives `ss`. Unicode takes none of these three apart. Others that it doesn't
/// stay, such as `ł`, and so do signs of scripts where a mark makes another letter, such as `が`.
pub fn base_letters(c: char) -> impl Iterator<Item = char> {
    let accent = |c| matches!(c, '\u{300}'..='\u{36f}' | '\u{1ab0}'..='\u{1aff}' | '\u{1dc0}'..='\u{1dff}' | '\u{20d0}'..='\u{20ff}' | '\u{fe20}'..='\u{fe2f}');
    let (mut base, mut accents) = (None, false);
    if !c.is_ascii() {
        unicode_normalization::char::decompose_canonical(c, |part| {
            if accent(part) {
                accents = true;
            } else {
                base = base.or(Some(part));
            }
        });
    }
    // `ǿ` is an `ø` with an accent
    let letters = match if accents { base } else { Some(c) } {
        Some('æ') => [Some('a'), None],
        Some('Æ') => [Some('A'), None],
        Some('ø') => [Some('o'), None],
        Some('Ø') => [Some('O'), None],
        Some('ß') => [Some('s'); 2],
        Some('ẞ') => [Some('S'); 2],
        letter => [letter, None],
    };
    letters.into_iter().flatten()
}

/// Are two characters that stand side by side in the same word? If not, a whole word can begin or end
/// between them. Letters and digits make words, and `_` divides them, as in Everything 1.5.
pub fn same_word(before: char, after: char) -> bool {
    // an accent on its own belongs to its letter
    let in_word = |c: char| c.is_alphanumeric() || base_letters(c).next().is_none();
    in_word(before) && in_word(after)
}

/// Names that aren't UTF-8 stay as they are.
pub fn without_diacritics(name: &[u8]) -> Cow<'_, [u8]> {
    match std::str::from_utf8(name) {
        Ok(s) if !s.is_ascii() => Cow::Owned(s.chars().flat_map(base_letters).collect::<String>().into_bytes()),
        _ => Cow::Borrowed(name),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    Other,
    /// Removed by a live update; slot is dead until the next full rescan compacts it.
    Gone,
}

#[derive(Clone, Copy, Debug)]
pub struct Entry {
    name_off: u32,
    name_len: u16,
    /// The lowercased name has its own place: Unicode lowercasing can change the byte length.
    lname_len: u16,
    lname_off: u32,
    pub kind: Kind,
    pub parent: u32,
    first_child: u32,
    next_sibling: u32,
    pub size: u64,
    pub mtime: i64,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
    /// Access and birth (creation) times; 0 when the filesystem doesn't record them.
    pub atime: i64,
    pub btime: i64,
}

/// One POSIX ACL entry (`system.posix_acl_access`), as the kernel stores it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AclEntry {
    pub tag: u16,
    pub perm: u16,
    pub id: u32,
}

pub const ACL_USER_OBJ: u16 = 0x01;
pub const ACL_USER: u16 = 0x02;
pub const ACL_GROUP_OBJ: u16 = 0x04;
pub const ACL_GROUP: u16 = 0x08;
pub const ACL_MASK: u16 = 0x10;
pub const ACL_OTHER: u16 = 0x20;

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Sort {
    #[default]
    Name,
    Path,
    Size,
    Mtime,
    Ext,
}

/// How to put hits in order. The two flags are Grackle's; without them it is Kestrel's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Order {
    pub sort: Sort,
    pub desc: bool,
    /// Folders come before everything else, also when descending. By path, this holds in each folder.
    pub folders_first: bool,
    /// Numbers in names count as numbers: 3, 20, 100.
    pub natural: bool,
}

impl Order {
    fn text(&self, a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        if self.natural { natural(a, b) } else { a.cmp(b) }
    }

    /// Folder by folder, so that `/a/b` comes before `/a-b`.
    fn path(&self, a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        let (mut a, mut b) = (a.split(|&c| c == b'/'), b.split(|&c| c == b'/'));
        loop {
            let order = match (a.next(), b.next()) {
                (Some(a), Some(b)) => self.text(a, b),
                (None, None) => return std::cmp::Ordering::Equal,
                (a, b) => return a.is_some().cmp(&b.is_some()),
            };
            if order.is_ne() {
                return order;
            }
        }
    }
}

/// Where the folders of some hits come when sorted by path, so that sorting the hits only compares
/// numbers and names. Empty for every other order.
#[derive(Default)]
struct Places {
    /// By folder.
    folders: Vec<u32>,
    /// By the hit itself: a root, which has no folder in the index, and what is shown through a link.
    own: std::collections::HashMap<u32, u32>,
}

/// Like `cmp`, but digits that follow each other are one number, however long it is.
fn natural(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
    let (mut i, mut j) = (0, 0);
    loop {
        let (x, y) = (a.get(i), b.get(j));
        if let (Some(x), Some(y)) = (x, y)
            && x.is_ascii_digit()
            && y.is_ascii_digit()
        {
            let number = |s: &[u8], from: usize| {
                let end = s[from..].iter().position(|c| !c.is_ascii_digit()).map_or(s.len(), |n| from + n);
                (s[from..end].iter().position(|&c| c != b'0').map_or(end, |n| from + n), end)
            };
            let ((from_a, end_a), (from_b, end_b)) = (number(a, i), number(b, j));
            // without zeros in front, the longer number is the larger one
            let order = (end_a - from_a).cmp(&(end_b - from_b)).then_with(|| a[from_a..end_a].cmp(&b[from_b..end_b]));
            if order.is_ne() {
                return order;
            }
            (i, j) = (end_a, end_b);
            continue;
        }
        if x != y {
            return x.cmp(&y);
        }
        if x.is_none() {
            return a.cmp(b); // "1" and "01"
        }
        (i, j) = (i + 1, j + 1);
    }
}

/// Who is asking. uid 0 sees everything.
#[derive(Clone)]
pub struct Cred {
    pub uid: u32,
    pub gids: Vec<u32>,
}

impl Cred {
    /// `bits` is an rwx triplet (4=r, 2=w, 1=x), checked the way the kernel does: mode bits, or the
    /// POSIX ACL when the entry has one (owner, named user, then groups, then other).
    pub(crate) fn can(&self, (mode, uid, gid): (u32, u32, u32), acl: Option<&[AclEntry]>, bits: u32) -> bool {
        let ok = |perm: u32| perm & bits == bits;
        let Some(acl) = acl else {
            let shift = if uid == self.uid {
                6
            } else if self.gids.contains(&gid) {
                3
            } else {
                0
            };
            return ok(mode >> shift);
        };
        let find = |tag: u16, id: Option<u32>| acl.iter().find(|a| a.tag == tag && id.is_none_or(|i| a.id == i)).map(|a| a.perm as u32);
        if uid == self.uid {
            return ok(find(ACL_USER_OBJ, None).unwrap_or(0));
        }
        let mask = find(ACL_MASK, None).unwrap_or(7);
        if let Some(p) = find(ACL_USER, Some(self.uid)) {
            return ok(p & mask);
        }
        // any matching group entry that grants it wins; matching groups that don't means denied
        let mut matched = false;
        for a in acl {
            let hit = (a.tag == ACL_GROUP_OBJ && self.gids.contains(&gid)) || (a.tag == ACL_GROUP && self.gids.contains(&a.id));
            if hit {
                matched = true;
                if ok(a.perm as u32 & mask) {
                    return true;
                }
            }
        }
        !matched && ok(find(ACL_OTHER, None).unwrap_or(0))
    }
}

/// A user, and what the folders above each root let them do. A disk can be mounted inside a private
/// folder, and those folders aren't in its index.
pub struct Viewer<'a> {
    cred: &'a Cred,
    /// By root: may they list the folder it is mounted in, and may they pass through to it?
    above: std::collections::HashMap<u32, (bool, bool)>,
}

fn above(root: &Path, cred: &Cred) -> (bool, bool) {
    use std::os::unix::fs::MetadataExt;
    let Some(parent) = root.parent() else {
        return (true, true);
    };
    let Ok(parent) = parent.canonicalize() else {
        return (false, false);
    };
    let can =
        |dir: &Path, bits: u32| std::fs::symlink_metadata(dir).is_ok_and(|m| cred.can((m.mode(), m.uid(), m.gid()), scan::read_acl(dir).as_deref(), bits));
    let pass = parent.ancestors().all(|d| can(d, 1));
    (pass && can(&parent, 5), pass)
}

/// Entries looked at before the index is let go for a moment. A change that is waiting for it keeps
/// every other search waiting too.
const BLOCK: usize = 128 << 10;

/// How many links one path can go through, as in the kernel. It also ends those that go round.
const MAX_LINKS: usize = 40;

/// Start the threads that searches run on, while there is certainly room for them.
pub fn start_threads() {
    let _ = rayon::ThreadPoolBuilder::new().build_global();
}

/// The entries that match `q` and that `cred` may see, in no order, and the epoch of the index they
/// belong to. `index` is asked again for every block, and not held while files are read.
///
/// `within` can name the only entries to look at. Setting `cancel` ends it with too few hits.
/// `read` looks into files for `content:`: for each that `cred` can read, the entry and which of
/// `q.texts()` are in it, one bit each. This crate doesn't do that itself, because it can't know
/// whose rights it runs with. It is also told how far the reading was before these files; that starts
/// over if the index is replaced.
pub fn filter<G: std::ops::Deref<Target = Index>>(
    index: impl Fn() -> G,
    q: &Query,
    cred: Option<&Cred>,
    cancel: &std::sync::atomic::AtomicBool,
    within: impl Fn(&Index) -> Option<Vec<u32>>,
    mut read: impl FnMut(&[content::Unread], content::Reading) -> std::io::Result<Vec<(u32, u64)>>,
) -> std::io::Result<(u64, Vec<u32>, Through)> {
    use std::sync::atomic::Ordering::Relaxed;
    'again: loop {
        let ix = index();
        let epoch = ix.epoch;
        // under:/dir visits only that folder's entries (the Size column asks this per folder shown)
        let through = ix.through(q, cred.map(|c| ix.viewer(c)).as_ref());
        let all = within(&ix)
            .or_else(|| q.under().map(|(p, n)| ix.below(p, through.folders(n))))
            .unwrap_or_else(|| (0..ix.len() as u32).collect());
        drop(ix);
        // first all that can be told without reading, so that it is known how much there is to read
        let (mut hits, mut unread) = (Vec::new(), Vec::new());
        let mut reading = content::Reading { done: 0, total: 0 };
        for block in all.chunks(BLOCK) {
            if cancel.load(Relaxed) {
                break;
            }
            let ix = index();
            if ix.epoch != epoch {
                continue 'again; // replaced meanwhile: the entries are others now
            }
            let (found, open) = ix.sift(block, q, cred, &through, cancel);
            hits.extend(found);
            reading.total += open.iter().map(|&i| content::work(ix.entries[i as usize].size)).sum::<u64>();
            unread.extend(open);
        }
        for block in unread.chunks(BLOCK) {
            if cancel.load(Relaxed) {
                break;
            }
            let ix = index();
            if ix.epoch != epoch {
                continue 'again;
            }
            let files: Vec<_> = block.iter().map(|&i| ix.unread(i)).collect();
            drop(ix);
            let found = match read(&files, reading) {
                Err(_) if cancel.load(Relaxed) => break,
                found => found?,
            };
            reading.done += files.iter().map(|f| f.work).sum::<u64>();
            let ix = index();
            if ix.epoch != epoch {
                continue 'again;
            }
            let viewer = cred.map(|c| ix.viewer(c));
            hits.extend(
                found
                    .into_iter()
                    .filter(|&(i, bits)| ix.shows(i, viewer.as_ref()) && q.matches(&ix, i, viewer.as_ref(), &through, Some(bits)) == Some(true))
                    .map(|(i, _)| i),
            );
        }
        return Ok((epoch, hits, through));
    }
}

/// Names live in one arena, lowercased names in another (Unicode-aware, so "É" matches "é").
#[derive(Default)]
pub struct Index {
    pub entries: Vec<Entry>,
    names: Vec<u8>,
    lower: Vec<u8>,
    /// Directories that carry a POSIX ACL (rare): their entries, for the permission filter.
    pub acls: std::collections::HashMap<u32, Box<[AclEntry]>>,
    /// Where the symbolic links say they lead, as it is written in them.
    pub links: std::collections::HashMap<u32, Box<[u8]>>,
    roots: Vec<u32>,
    pub gone: usize,
    /// Changes when the whole index is replaced; entry ids from an older epoch are meaningless.
    pub epoch: u64,
}

impl Index {
    #[allow(clippy::too_many_arguments)]
    pub fn push(&mut self, parent: u32, name: &[u8], kind: Kind, size: u64, mtime: i64, mode: u32, uid: u32, gid: u32) -> u32 {
        let id = self.entries.len() as u32;
        let name_off = self.names.len() as u32;
        self.names.extend_from_slice(name);
        let lname_off = self.lower.len() as u32;
        self.lower.extend_from_slice(&lowercase(name));
        let lname_len = (self.lower.len() as u32 - lname_off) as u16;
        let next_sibling = if parent == NO_PARENT {
            NO_PARENT
        } else {
            self.entries[parent as usize].first_child
        };
        self.entries.push(Entry {
            name_off,
            name_len: name.len() as u16,
            lname_len,
            lname_off,
            kind,
            parent,
            first_child: NO_PARENT,
            next_sibling,
            size,
            mtime,
            mode,
            uid,
            gid,
            atime: 0,
            btime: 0,
        });
        if parent == NO_PARENT {
            self.roots.push(id);
        } else {
            self.entries[parent as usize].first_child = id;
        }
        id
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn live(&self) -> usize {
        self.len() - self.gone
    }

    pub fn name(&self, i: u32) -> &[u8] {
        let e = &self.entries[i as usize];
        &self.names[e.name_off as usize..e.name_off as usize + e.name_len as usize]
    }

    pub fn lname(&self, i: u32) -> &[u8] {
        let e = &self.entries[i as usize];
        &self.lower[e.lname_off as usize..e.lname_off as usize + e.lname_len as usize]
    }

    pub fn children(&self, dir: u32) -> impl Iterator<Item = u32> + '_ {
        let real = |c: u32| (c != NO_PARENT).then_some(c);
        std::iter::successors(real(self.entries[dir as usize].first_child), move |&c| {
            real(self.entries[c as usize].next_sibling)
        })
    }

    pub fn child(&self, dir: u32, name: &[u8]) -> Option<u32> {
        self.children(dir).find(|&c| self.name(c) == name)
    }

    /// Entry for an absolute path, via the deepest matching root.
    pub fn lookup(&self, path: &Path) -> Option<u32> {
        let (mut cur, rest) = self
            .roots
            .iter()
            .filter_map(|&r| path.strip_prefix(OsStr::from_bytes(self.name(r))).ok().map(|rest| (r, rest)))
            .max_by_key(|&(r, _)| self.name(r).len())?;
        for c in rest.components() {
            cur = self.child(cur, c.as_os_str().as_bytes())?;
        }
        Some(cur)
    }

    /// Detach `i` from its parent and mark it and everything under it Gone.
    pub fn remove(&mut self, i: u32) {
        let (p, next) = (self.entries[i as usize].parent, self.entries[i as usize].next_sibling);
        if p != NO_PARENT {
            if self.entries[p as usize].first_child == i {
                self.entries[p as usize].first_child = next;
            } else {
                let prev = self.children(p).find(|&c| self.entries[c as usize].next_sibling == i);
                if let Some(prev) = prev {
                    self.entries[prev as usize].next_sibling = next;
                }
            }
        }
        let mut stack = vec![i];
        while let Some(x) = stack.pop() {
            stack.extend(self.children(x));
            self.entries[x as usize].kind = Kind::Gone;
            self.links.remove(&x);
            self.gone += 1;
        }
    }

    fn join<'a>(&'a self, i: u32, part: impl Fn(u32) -> &'a [u8]) -> Vec<u8> {
        let mut chain = vec![i];
        let mut p = self.entries[i as usize].parent;
        while p != NO_PARENT {
            chain.push(p);
            p = self.entries[p as usize].parent;
        }
        let mut out = Vec::with_capacity(64);
        for &c in chain.iter().rev() {
            if !out.is_empty() && out.last() != Some(&b'/') {
                out.push(b'/');
            }
            out.extend_from_slice(part(c));
        }
        out
    }

    pub fn path(&self, i: u32) -> Vec<u8> {
        self.join(i, |c| self.name(c))
    }

    pub fn lpath(&self, i: u32) -> Vec<u8> {
        self.join(i, |c| self.lname(c))
    }

    /// Extension of a file (lowercased), `None` for dirs and dotfiles like `.bashrc`.
    pub fn ext(&self, i: u32) -> Option<&[u8]> {
        if self.entries[i as usize].kind == Kind::Dir {
            return None;
        }
        let n = self.lname(i);
        match memchr::memrchr(b'.', n) {
            Some(p) if p > 0 => Some(&n[p + 1..]),
            _ => None,
        }
    }

    /// Look up what the folders above the roots allow. It asks the disk, so it is never out of date.
    pub fn viewer<'a>(&self, cred: &'a Cred) -> Viewer<'a> {
        let above = match cred.uid {
            0 => Default::default(),
            _ => self
                .roots
                .iter()
                .map(|&r| (r, above(Path::new(OsStr::from_bytes(self.name(r))), cred)))
                .collect(),
        };
        Viewer { cred, above }
    }

    /// Could this user discover the entry with `ls`? Needs r+x on its directory and x on every
    /// ancestor, also those above the root.
    pub fn visible(&self, i: u32, viewer: &Viewer) -> bool {
        if viewer.cred.uid == 0 {
            return true;
        }
        let (mut cur, mut bits) = (i, 5);
        loop {
            let p = self.entries[cur as usize].parent;
            if p == NO_PARENT {
                return viewer.above.get(&cur).is_some_and(|&(list, pass)| if bits == 5 { list } else { pass });
            }
            let e = &self.entries[p as usize];
            if !viewer.cred.can((e.mode, e.uid, e.gid), self.acls.get(&p).map(|a| &a[..]), bits) {
                return false;
            }
            (cur, bits) = (p, 1);
        }
    }

    /// May the viewer know what is in this folder? That it has nothing in it is an answer too.
    pub(crate) fn lists(&self, dir: u32, viewer: Option<&Viewer>) -> bool {
        let e = &self.entries[dir as usize];
        viewer.is_none_or(|v| v.cred.uid == 0 || v.cred.can((e.mode, e.uid, e.gid), self.acls.get(&dir).map(|a| &a[..]), 4))
    }

    /// Does its name, or that of a folder it is in, begin with a dot? Where it really is counts, not the
    /// link it is found through.
    pub fn is_hidden(&self, mut i: u32) -> bool {
        loop {
            let (name, parent) = (self.name(i), self.entries[i as usize].parent);
            if parent == NO_PARENT {
                // a whole path
                return memchr::memmem::find(name, b"/.").is_some();
            }
            if name.starts_with(b".") {
                return true;
            }
            i = parent;
        }
    }

    /// Still there, and visible (to anyone, without a viewer)?
    pub fn shows(&self, i: u32, viewer: Option<&Viewer>) -> bool {
        self.entries[i as usize].kind != Kind::Gone && viewer.is_none_or(|v| self.visible(i, v))
    }

    /// The folder that `i` is, or that it leads to if it is a link. Links are followed in the index,
    /// not on the disk, where the daemon would look with root's eyes. If there is anything on the way
    /// that the viewer can't see, the answer is the same as if it weren't there.
    pub fn folder(&self, i: u32, viewer: Option<&Viewer>) -> Option<u32> {
        let kind = |i: u32| self.entries[i as usize].kind;
        match kind(i) {
            Kind::Dir => return Some(i),
            Kind::Symlink => {}
            _ => return None,
        }
        let find_root = |path: &[u8]| self.root_id(Path::new(OsStr::from_bytes(path)));
        // where the search is: its path, and its entry if there is one. Above a root there may be none.
        let parent = self.entries[i as usize].parent;
        let (mut path, mut at) = (self.path(parent), Some(parent));
        let mut todo: Vec<&[u8]> = Vec::new(); // the next one is at the end
        let mut link = Some(i);
        for _ in 0..=MAX_LINKS {
            let Some(l) = link.take() else {
                return at.filter(|&d| kind(d) == Kind::Dir && self.shows(d, viewer));
            };
            let target = self.links.get(&l)?;
            if target.starts_with(b"/") {
                path = b"/".to_vec();
                at = find_root(&path);
            }
            todo.extend(target.split(|&b| b == b'/').rev().filter(|p| !p.is_empty() && *p != b"."));
            while let Some(part) = todo.pop() {
                if part == b".." {
                    at.filter(|&d| kind(d) == Kind::Dir && self.shows(d, viewer))?;
                    path.truncate(memchr::memrchr(b'/', &path)?.max(1));
                    at = self.lookup(Path::new(OsStr::from_bytes(&path)));
                    continue;
                }
                let (before, len) = (at, path.len());
                if !path.ends_with(b"/") {
                    path.push(b'/');
                }
                path.extend_from_slice(part);
                at = find_root(&path).or_else(|| self.child(before?, part));
                if let Some(l) = at.filter(|&l| kind(l) == Kind::Symlink) {
                    if !self.shows(l, viewer) {
                        return None;
                    }
                    path.truncate(len);
                    (at, link) = (before, Some(l));
                    break;
                }
            }
        }
        None
    }

    /// `folder` for the links among `hits` that lead to one.
    fn folders(&self, hits: &[u32], viewer: Option<&Viewer>) -> std::collections::HashMap<u32, u32> {
        let links = hits.par_iter().filter(|&&i| self.entries[i as usize].kind == Kind::Symlink);
        links.filter_map(|&i| Some((i, self.folder(i, viewer)?))).collect()
    }

    /// The entries of a block that match, and those that depend on what is in the file.
    fn sift(&self, block: &[u32], q: &Query, cred: Option<&Cred>, through: &Through, cancel: &std::sync::atomic::AtomicBool) -> (Vec<u32>, Vec<u32>) {
        let viewer = cred.map(|c| self.viewer(c));
        let (found, unread): (Vec<_>, Vec<_>) = block
            .par_iter()
            .filter_map(|&i| {
                if cancel.load(std::sync::atomic::Ordering::Relaxed) || self.entries[i as usize].kind == Kind::Gone {
                    return None;
                }
                let sure = q.matches(self, i, viewer.as_ref(), through, None);
                (sure != Some(false) && !(q.skip_hidden && self.is_hidden(i)) && self.shows(i, viewer.as_ref())).then_some((i, sure.is_some()))
            })
            .partition(|&(_, sure)| sure);
        let ids = |v: Vec<(u32, bool)>| v.into_iter().map(|(i, _)| i).collect();
        (ids(found), ids(unread))
    }

    fn unread(&self, i: u32) -> content::Unread {
        let mut root = i;
        while self.entries[root as usize].parent != NO_PARENT {
            root = self.entries[root as usize].parent;
        }
        let path = |b: &[u8]| std::path::PathBuf::from(OsStr::from_bytes(b));
        content::Unread {
            id: i,
            root: path(self.name(root)),
            path: path(&self.path(i)),
            work: content::work(self.entries[i as usize].size),
        }
    }

    /// Detach a whole filesystem (unplugged drive).
    pub fn remove_root(&mut self, root: &Path) -> bool {
        let Some(pos) = self.roots.iter().position(|&r| self.name(r) == root.as_os_str().as_bytes()) else {
            return false;
        };
        let r = self.roots.remove(pos);
        self.remove(r);
        true
    }

    /// The deepest root that `path` is in.
    pub(crate) fn root_of(&self, path: &Path) -> Option<std::path::PathBuf> {
        let roots = self.roots().map(|r| Path::new(OsStr::from_bytes(r)));
        roots.filter(|r| path.starts_with(r)).max_by_key(|r| r.as_os_str().len()).map(Path::to_path_buf)
    }

    pub fn root_id(&self, root: &Path) -> Option<u32> {
        self.roots.iter().copied().find(|&r| self.name(r) == root.as_os_str().as_bytes())
    }

    /// Copy `root` (a root of `src`) and everything still under it into this index as a new root.
    pub fn graft(&mut self, src: &Index, root: u32) {
        let mut stack = vec![(root, NO_PARENT)];
        while let Some((s, parent)) = stack.pop() {
            let e = &src.entries[s as usize];
            let id = self.push(parent, src.name(s), e.kind, e.size, e.mtime, e.mode, e.uid, e.gid);
            let d = &mut self.entries[id as usize];
            (d.atime, d.btime) = (e.atime, e.btime);
            if let Some(a) = src.acls.get(&s) {
                self.acls.insert(id, a.clone());
            }
            if let Some(l) = src.links.get(&s) {
                self.links.insert(id, l.clone());
            }
            stack.extend(src.children(s).map(|c| (c, id)));
        }
    }

    pub fn roots(&self) -> impl Iterator<Item = &[u8]> + '_ {
        self.roots.iter().map(|&r| self.name(r))
    }

    /// Drop spare capacity left by Vec doubling during a scan.
    pub fn shrink(&mut self) {
        self.entries.shrink_to_fit();
        self.names.shrink_to_fit();
        self.lower.shrink_to_fit();
    }

    pub fn approx_bytes(&self) -> usize {
        self.entries.capacity() * size_of::<Entry>() + self.names.capacity() + self.lower.capacity()
    }

    // ponytail: sorts the match set per query; pre-sorted column arrays (Everything's trick) if huge result sets feel slow.
    pub fn search(&self, q: &Query, sort: Sort, desc: bool, cred: Option<&Cred>) -> Vec<u32> {
        self.search_top(q, sort, desc, cred, None, &std::sync::atomic::AtomicBool::new(false)).0
    }

    /// Every entry below the folder(s) whose lowercased path is `lpath` (which ends in `/`):
    /// found by walking down from the roots, then the subtree. Case-insensitive like `under:`, so
    /// `/data/Docs` and `/data/docs` both count. Also what is below the folders in `linked`.
    fn below(&self, lpath: &[u8], linked: impl Iterator<Item = u32>) -> Vec<u32> {
        let want = &lpath[..lpath.len() - 1];
        let mut dirs: Vec<u32> = Vec::new();
        for &r in &self.roots {
            let rl = self.lname(r);
            let rest = if want == rl || lpath == rl {
                Some(&b""[..])
            } else if want.starts_with(rl) && (rl.ends_with(b"/") || want.get(rl.len()) == Some(&b'/')) {
                Some(&want[rl.len()..])
            } else {
                None
            };
            let Some(rest) = rest else { continue };
            let mut level = vec![r];
            for part in rest.split(|&c| c == b'/').filter(|p| !p.is_empty()) {
                level = level
                    .iter()
                    .flat_map(|&d| self.children(d).filter(|&c| self.lname(c) == part).collect::<Vec<_>>())
                    .collect();
            }
            dirs.extend(level);
        }
        dirs.extend(linked);
        // a disk that is mounted in there is a root of its own
        let mounted = |&r: &u32| self.lname(r).starts_with(lpath) && self.lname(r) != lpath;
        let mut out: Vec<u32> = self.roots.iter().copied().filter(mounted).collect();
        for &d in &dirs {
            let path = self.path(d);
            let below = |&r: &u32| {
                self.name(r)
                    .strip_prefix(&path[..])
                    .is_some_and(|rest| rest.len() > 1 && (path == b"/" || rest[0] == b'/'))
            };
            out.extend(self.roots.iter().copied().filter(below));
        }
        dirs.extend(&out);
        dirs.sort_unstable();
        dirs.dedup();
        let mut stack: Vec<u32> = dirs.iter().flat_map(|&d| self.children(d)).collect();
        while let Some(i) = stack.pop() {
            out.push(i);
            stack.extend(self.children(i));
        }
        // one of them can be in another
        if dirs.len() > 1 {
            out.par_sort_unstable();
            out.dedup();
        }
        out
    }

    /// `search`, but only the first `top` hits are guaranteed in order: the rest all rank after
    /// them, unordered until `sort_rest`. A one-character query matches nearly everything, and
    /// fully sorting millions of hits to show 500 is what made typing `.` hang. Returns the hits
    /// and how many are sorted. Setting `cancel` makes it give up and return nothing. It opens no
    /// files: `content:` finds nothing here.
    pub fn search_top(
        &self,
        q: &Query,
        sort: Sort,
        desc: bool,
        cred: Option<&Cred>,
        top: Option<usize>,
        cancel: &std::sync::atomic::AtomicBool,
    ) -> (Vec<u32>, usize) {
        let (_, hits, through) = filter(|| self, q, cred, cancel, |_| None, |_, _| Ok(Vec::new())).unwrap();
        if cancel.load(std::sync::atomic::Ordering::Relaxed) {
            return (Vec::new(), 0);
        }
        self.rank(
            hits,
            q,
            &Order {
                sort,
                desc,
                ..Default::default()
            },
            cred,
            &through,
            top,
        )
    }

    /// Put the hits of `filter` in order, as `search_top` promises.
    pub fn rank(&self, mut hits: Vec<u32>, q: &Query, order: &Order, cred: Option<&Cred>, through: &Through, top: Option<usize>) -> (Vec<u32>, usize) {
        let links = self.links_for(order, &hits, cred);
        let places = self.places(q, order, &hits, through);
        let cmp = self.order(q, order, &links, &places);
        match top {
            // dupes regroup everything, which needs the full sort
            Some(k) if k < hits.len() && q.dupe.is_none() => {
                hits.select_nth_unstable_by(k, &cmp);
                hits[..k].par_sort_unstable_by(&cmp);
                return (hits, k);
            }
            _ => {}
        }
        hits.par_sort_unstable_by(&cmp);
        if let Some(d) = q.dupe {
            hits = self.dupes(hits, d);
        }
        let n = hits.len();
        (hits, n)
    }

    /// Finish the order `search_top` left partial: pass the unsorted tail.
    pub fn sort_rest(&self, tail: &mut [u32], q: &Query, order: &Order, cred: Option<&Cred>, through: &Through) {
        let links = self.links_for(order, tail, cred);
        let places = self.places(q, order, tail, through);
        tail.par_sort_unstable_by(self.order(q, order, &links, &places));
    }

    fn places(&self, q: &Query, order: &Order, hits: &[u32], through: &Through) -> Places {
        let mut places = Places::default();
        if order.sort != Sort::Path {
            return places;
        }
        places.folders = vec![0; self.entries.len()];
        let folder = |mut path: Vec<u8>| {
            path.truncate(memchr::memrchr(b'/', &path).unwrap_or(0));
            path
        };
        let shown = |&i: &u32| Some((folder(lowercase(&q.through_link(self, i, through)?)), i, true));
        // each folder once, and each hit with a place of its own
        let mut paths: Vec<_> = if through.is_empty() {
            Vec::new()
        } else {
            hits.par_iter().filter_map(shown).collect()
        };
        let linked: std::collections::HashSet<u32> = paths.iter().map(|p| p.1).collect();
        for &i in hits {
            let parent = self.entries[i as usize].parent;
            if !linked.is_empty() && linked.contains(&i) {
                continue;
            }
            if parent == NO_PARENT {
                paths.push((folder(self.lname(i).to_vec()), i, true));
            } else if std::mem::replace(&mut places.folders[parent as usize], 1) == 0 {
                paths.push((Vec::new(), parent, false));
            }
        }
        paths.par_iter_mut().filter(|p| !p.2).for_each(|p| {
            p.0 = self.lpath(p.1);
            // `/` has one part, like the others have one for each folder
            if p.0 == b"/" {
                p.0.clear();
            }
        });
        paths.par_sort_unstable_by(|a, b| order.path(&a.0, &b.0));
        let mut place = 0;
        for (n, (path, i, own)) in paths.iter().enumerate() {
            place += u32::from(n > 0 && paths[n - 1].0 != *path);
            if *own {
                places.own.insert(*i, place);
            } else {
                places.folders[*i as usize] = place;
            }
        }
        places
    }

    /// The links that have to be sorted as folders, if `order` makes a difference between the two.
    fn links_for(&self, order: &Order, hits: &[u32], cred: Option<&Cred>) -> std::collections::HashMap<u32, u32> {
        if !order.folders_first && matches!(order.sort, Sort::Name | Sort::Path) {
            return Default::default();
        }
        self.folders(hits, cred.map(|c| self.viewer(c)).as_ref())
    }

    /// Typed a type (`.deb`, `excel`): those rank first, each part keeping the chosen order.
    fn boosted(&self, q: &Query, i: u32) -> bool {
        !q.boost.is_empty() && self.ext(i).is_some_and(|e| q.boost.iter().any(|b| b == e))
    }

    /// Result order as one total comparator, so a partial sort and a full one agree.
    /// `links` lead to folders, and count as those.
    fn order<'a>(
        &'a self,
        q: &'a Query,
        order: &'a Order,
        links: &'a std::collections::HashMap<u32, u32>,
        places: &'a Places,
    ) -> impl Fn(&u32, &u32) -> std::cmp::Ordering + Sync + 'a {
        let real = |i: u32| {
            if self.entries[i as usize].kind == Kind::Symlink {
                *links.get(&i).unwrap_or(&i)
            } else {
                i
            }
        };
        let entry = move |i: u32| &self.entries[real(i) as usize];
        let ext = move |i: u32| if real(i) == i { self.ext(i) } else { None };
        let file = move |i: u32| entry(i).kind != Kind::Dir;
        let place = move |i: u32| match self.entries[i as usize].parent {
            _ if order.sort != Sort::Path => 0,
            _ if !places.own.is_empty() && places.own.contains_key(&i) => places.own[&i],
            parent => places.folders[parent as usize],
        };
        // a root's name is its whole path
        let name = move |i: u32| {
            let name = self.lname(i);
            if self.entries[i as usize].parent == NO_PARENT {
                &name[memchr::memrchr(b'/', name).map_or(0, |at| at + 1)..]
            } else {
                name
            }
        };
        move |&a, &b| {
            let base = match order.sort {
                Sort::Name => order.text(self.lname(a), self.lname(b)),
                Sort::Size => entry(a).size.cmp(&entry(b).size),
                Sort::Mtime => entry(a).mtime.cmp(&entry(b).mtime),
                Sort::Ext => ext(a).cmp(&ext(b)).then_with(|| order.text(self.lname(a), self.lname(b))),
                Sort::Path => order.text(name(a), name(b)),
            }
            .then(a.cmp(&b));
            let folders = if order.folders_first {
                file(a).cmp(&file(b))
            } else {
                std::cmp::Ordering::Equal
            };
            let place = place(a).cmp(&place(b));
            let turn = |o: std::cmp::Ordering| if order.desc { o.reverse() } else { o };
            self.boosted(q, b).cmp(&self.boosted(q, a)).then(turn(place)).then(folders).then(turn(base))
        }
    }

    /// Keep hits whose key another hit shares; stable-sort so each group sits together.
    fn dupes(&self, hits: Vec<u32>, d: query::Dupe) -> Vec<u32> {
        use query::Dupe;
        let key = |i: u32| -> Option<(&[u8], u64)> {
            let e = &self.entries[i as usize];
            match d {
                Dupe::Name => Some((self.lname(i), 0)),
                // size dupes only make sense for non-empty files
                Dupe::Size => (e.kind == Kind::File && e.size > 0).then_some((&[][..], e.size)),
                Dupe::NameSize => (e.kind == Kind::File).then_some((self.lname(i), e.size)),
            }
        };
        let mut count: std::collections::HashMap<(&[u8], u64), u32> = std::collections::HashMap::new();
        for &i in &hits {
            if let Some(k) = key(i) {
                *count.entry(k).or_default() += 1;
            }
        }
        let mut out: Vec<u32> = hits.into_iter().filter(|&i| key(i).is_some_and(|k| count[&k] > 1)).collect();
        out.sort_by_key(|&i| key(i));
        out
    }

    /// Folders between this entry and `/` (a mount root counts its own path segments).
    pub fn depth(&self, i: u32) -> usize {
        let mut d = 0;
        let mut cur = i;
        loop {
            let p = self.entries[cur as usize].parent;
            if p == NO_PARENT {
                return d + self.name(cur).split(|&b| b == b'/').filter(|s| !s.is_empty()).count();
            }
            d += 1;
            cur = p;
        }
    }
}
