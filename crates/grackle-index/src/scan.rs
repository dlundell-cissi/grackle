// Modified for Grackle, 2026
//! Full scans of local filesystems, plus applying single-path changes from the live watcher.

use crate::open::Base;
use crate::{AclEntry, Index, Kind, NO_PARENT};
use std::collections::HashMap;
use std::fs::{FileType, Metadata};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

const LOCAL_FS: &[&str] = &["ext4", "ext3", "ext2", "btrfs", "xfs", "f2fs", "vfat", "exfat", "ntfs3", "ntfs", "fuseblk"];

/// Used when `/etc/grackle/excludes` is missing. Timeshift snapshots repeat the whole system per
/// snapshot; container storage holds millions of image-layer files (4.4M on Alex's laptop).
pub const DEFAULT_EXCLUDES: &[&str] = &["/timeshift", "/var/lib/docker", "/var/lib/containers"];

/// One absolute path per line; blank lines and `#` comments ignored.
pub fn load_excludes(file: &Path) -> Vec<PathBuf> {
    match std::fs::read_to_string(file) {
        Ok(t) => t.lines().map(str::trim).filter(|l| l.starts_with('/')).map(PathBuf::from).collect(),
        Err(_) => DEFAULT_EXCLUDES.iter().map(PathBuf::from).collect(),
    }
}

fn excluded(p: &Path, excludes: &[PathBuf]) -> bool {
    excludes.iter().any(|x| p.starts_with(x))
}

/// Mount points of local disk filesystems, one per device (bind mounts dropped), sorted.
/// GRACKLE_ROOT replaces them with one folder: a small index for tests.
pub fn local_mounts(excludes: &[PathBuf]) -> Vec<PathBuf> {
    if let Some(r) = std::env::var_os("GRACKLE_ROOT") {
        return vec![PathBuf::from(r)];
    }
    let text = std::fs::read_to_string("/proc/self/mounts").unwrap_or_default();
    let mut by_dev: HashMap<u64, PathBuf> = HashMap::new();
    for line in text.lines() {
        let f: Vec<&str> = line.split(' ').collect();
        if f.len() < 3 || !LOCAL_FS.contains(&f[2]) {
            continue;
        }
        let mp = PathBuf::from(unescape(f[1]));
        let Ok(m) = std::fs::metadata(&mp) else { continue };
        if excluded(&mp, excludes) {
            continue;
        }
        by_dev
            .entry(m.dev())
            .and_modify(|p| {
                if mp.as_os_str().len() < p.as_os_str().len() {
                    *p = mp.clone();
                }
            })
            .or_insert(mp);
    }
    let mut v: Vec<_> = by_dev.into_values().collect();
    v.sort();
    v
}

/// Network filesystems send no change events, so they're re-listed on a timer instead of watched.
pub const NETWORK_FS: &[&str] = &["cifs", "smb3", "nfs", "nfs4"];

/// Network shares in /etc/fstab that opt in with the `x-grackle` option (systemd ignores `x-`
/// options; GRACKLE_FSTAB overrides the file), minus excludes. Opt-in: a big share over a VPN
/// shouldn't be re-listed every few hours unasked. None under
/// GRACKLE_ROOT unless GRACKLE_FSTAB is set too, so tests never wander onto the real NAS.
pub fn network_shares(excludes: &[PathBuf]) -> Vec<PathBuf> {
    let file = match (std::env::var_os("GRACKLE_FSTAB"), std::env::var_os("GRACKLE_ROOT")) {
        (Some(f), _) => PathBuf::from(f),
        (None, Some(_)) => return Vec::new(),
        (None, None) => PathBuf::from("/etc/fstab"),
    };
    shares_in(&std::fs::read_to_string(file).unwrap_or_default(), excludes)
}

fn shares_in(fstab: &str, excludes: &[PathBuf]) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fstab
        .lines()
        .map(|l| l.split_whitespace().collect::<Vec<_>>())
        .filter(|f| f.len() >= 4 && !f[0].starts_with('#') && NETWORK_FS.contains(&f[2]))
        .filter(|f| f[3].split(',').any(|o| o == "x-grackle"))
        .map(|f| PathBuf::from(unescape(f[1])))
        .filter(|p| p.is_absolute() && !excluded(p, excludes))
        .collect();
    v.sort();
    v.dedup();
    v
}

/// Is a network filesystem mounted at exactly `p` right now?
pub fn network_mounted(p: &Path) -> bool {
    std::fs::read_to_string("/proc/self/mounts").unwrap_or_default().lines().any(|l| {
        let f: Vec<&str> = l.split(' ').collect();
        f.len() >= 3 && NETWORK_FS.contains(&f[2]) && Path::new(&unescape(f[1])) == p
    })
}

/// `/proc/mounts` escapes space, tab, newline, backslash as `\ooo`.
pub fn unescape(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'\\' && i + 3 < b.len() && b[i + 1..i + 4].iter().all(|c| (b'0'..=b'7').contains(c)) {
            out.push((b[i + 1] - b'0') * 64 + (b[i + 2] - b'0') * 8 + (b[i + 3] - b'0'));
            i += 4;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[derive(Clone, Debug, Default)]
pub struct Meta {
    size: u64,
    mtime: i64,
    atime: i64,
    btime: i64,
    mode: u32,
    uid: u32,
    gid: u32,
    /// Directories only (files' ACLs are read when `content:` needs them).
    acl: Option<Box<[AclEntry]>>,
    /// Symbolic links only: what they say.
    link: Option<Box<[u8]>>,
}

impl From<&Metadata> for Meta {
    fn from(m: &Metadata) -> Self {
        Meta {
            size: m.size(),
            mtime: m.mtime(),
            atime: m.atime(),
            btime: m
                .created()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs() as i64),
            acl: None,
            link: None,
            mode: m.mode(),
            uid: m.uid(),
            gid: m.gid(),
        }
    }
}

fn kind(ft: FileType) -> Kind {
    if ft.is_symlink() {
        Kind::Symlink
    } else if ft.is_dir() {
        Kind::Dir
    } else if ft.is_file() {
        Kind::File
    } else {
        Kind::Other
    }
}

fn push(ix: &mut Index, parent: u32, name: &[u8], k: Kind, m: &Meta) -> u32 {
    let id = ix.push(parent, name, k, m.size, m.mtime, m.mode, m.uid, m.gid);
    update(ix, id, m);
    id
}

fn update(ix: &mut Index, id: u32, m: &Meta) {
    let e = &mut ix.entries[id as usize];
    (e.size, e.mtime, e.atime, e.btime, e.mode, e.uid, e.gid) = (m.size, m.mtime, m.atime, m.btime, m.mode, m.uid, m.gid);
    match &m.acl {
        Some(a) => ix.acls.insert(id, a.clone()),
        None => ix.acls.remove(&id),
    };
    match &m.link {
        Some(l) => ix.links.insert(id, l.clone()),
        None => ix.links.remove(&id),
    };
}

/// The `system.posix_acl_access` xattr, if this path has an extended ACL (most don't). One that can't
/// be read lets nobody in: an ACL without entries.
pub fn read_acl(p: &Path) -> Option<Box<[AclEntry]>> {
    let nobody = || Some(Box::default());
    let Ok(c) = std::ffi::CString::new(p.as_os_str().as_bytes()) else {
        return nobody();
    };
    let get = |buf: &mut [u8]| unsafe { libc::lgetxattr(c.as_ptr(), c"system.posix_acl_access".as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
    let (mut few, mut many) = ([0u8; 4 + 8 * 32], Vec::new());
    let mut buf = &mut few[..];
    let mut n = get(buf);
    if n < 0 && std::io::Error::last_os_error().raw_os_error() == Some(libc::ERANGE) {
        many.resize(64 << 10, 0); // XATTR_SIZE_MAX: the kernel has no larger ones
        buf = &mut many[..];
        n = get(buf);
    }
    if n < 0 {
        return match std::io::Error::last_os_error().raw_os_error() {
            Some(libc::ENODATA | libc::EOPNOTSUPP) => None,
            _ => nobody(),
        };
    }
    if n < 4 || u32::from_le_bytes(buf[0..4].try_into().unwrap()) != 2 {
        return nobody();
    }
    let v: Vec<AclEntry> = buf[4..n as usize]
        .as_chunks::<8>()
        .0
        .iter()
        .map(|c| AclEntry {
            tag: u16::from_le_bytes([c[0], c[1]]),
            perm: u16::from_le_bytes([c[2], c[3]]),
            id: u32::from_le_bytes(c[4..8].try_into().unwrap()),
        })
        .collect();
    Some(v.into())
}

/// Only what the link says. Nothing is looked up there.
fn read_link(path: &Path) -> Option<Box<[u8]>> {
    std::fs::read_link(path).ok().map(|l| l.into_os_string().into_encoded_bytes().into())
}

fn meta_of(m: &Metadata, path: &Path) -> Meta {
    let mut meta: Meta = m.into();
    if m.is_dir() {
        meta.acl = read_acl(path);
    } else if m.is_symlink() {
        meta.link = read_link(path);
    }
    meta
}

#[derive(Debug, Default)]
pub struct ScanStats {
    pub entries: usize,
    pub errors: usize,
}

/// Index a whole filesystem rooted at `root` as a new root entry.
pub fn scan(ix: &mut Index, root: &Path, excludes: &[PathBuf]) -> std::io::Result<ScanStats> {
    scan_root(ix, root, excludes, true)
}

/// Index a network share: like `scan`, minus the ACL lookups. Over SMB each is another round trip
/// per folder, and shares rarely carry any.
pub fn scan_share(ix: &mut Index, root: &Path, excludes: &[PathBuf]) -> std::io::Result<ScanStats> {
    scan_root(ix, root, excludes, false)
}

fn scan_root(ix: &mut Index, root: &Path, excludes: &[PathBuf], acls: bool) -> std::io::Result<ScanStats> {
    let m = std::fs::symlink_metadata(root)?;
    let id = push(ix, NO_PARENT, root.as_os_str().as_bytes(), Kind::Dir, &meta_of(&m, root));
    let mut s = scan_under(ix, id, root, &Base::new(root)?, m.dev(), excludes, acls);
    s.entries += 1;
    Ok(s)
}

/// Fresh index of every local mount.
pub fn scan_all(excludes: &[PathBuf]) -> (Index, ScanStats) {
    let mut ix = Index {
        epoch: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64),
        ..Default::default()
    };
    let mut total = ScanStats::default();
    for r in local_mounts(excludes) {
        if let Ok(s) = scan(&mut ix, &r, excludes) {
            total.entries += s.entries;
            total.errors += s.errors;
        }
    }
    (ix, total)
}

/// One folder's listing, read on a worker thread.
struct Listing {
    id: u32,
    path: PathBuf,
    /// The folder's own, from the folder that was listed. None = it couldn't be read.
    meta: Option<Meta>,
    items: Vec<(std::ffi::OsString, Kind, Meta)>,
}

/// Read and stat one folder. Subfolders on another filesystem or excluded are left out entirely
/// (they're indexed as their own root, or deliberately skipped).
///
/// The folder may have been swapped since its parent was listed. So it is opened without following
/// links, and its names go with its own permissions, not with those of what was there before.
fn list_dir(base: &Base, path: PathBuf, id: u32, dev: u64, excludes: &[PathBuf], acls: bool) -> Listing {
    let mut items = Vec::new();
    let opened = base.folder(&path).and_then(|f| Ok((f.metadata()?, std::fs::read_dir(f.at())?, f)));
    let Ok((m, rd, folder)) = opened else {
        return Listing { id, path, meta: None, items };
    };
    let mut meta: Meta = (&m).into();
    if acls {
        // the dot: `at()` is a link itself, and an ACL is read without following those
        meta.acl = read_acl(&folder.at().join("."));
    }
    for e in rd.flatten() {
        // DirEntry::metadata is an lstat relative to the open folder: no symlink following
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() && (m.dev() != dev || excluded(&path.join(e.file_name()), excludes)) {
            continue;
        }
        let mut meta: Meta = (&m).into();
        if m.is_symlink() {
            meta.link = read_link(&e.path()); // through the open folder too
        }
        items.push((e.file_name(), kind(m.file_type()), meta));
    }
    Listing { id, path, meta: Some(meta), items }
}

/// Walk `dir` (already indexed as `dir_id`) without crossing filesystems.
///
/// Worker threads list folders; this thread files each listing into the index and hands the new
/// subfolders back out as jobs. Nothing waits for tree order (jwalk did, buffering everything its
/// threads had read ahead: ~600 MB at peak on 2M files), so only listings in flight are held.
fn scan_under(ix: &mut Index, dir_id: u32, dir: &Path, base: &Base, dev: u64, excludes: &[PathBuf], acls: bool) -> ScanStats {
    use std::sync::{Arc, Mutex, mpsc};
    let mut stats = ScanStats::default();
    let (job_tx, job_rx) = mpsc::channel::<(PathBuf, u32)>();
    let job_rx = Arc::new(Mutex::new(job_rx));
    let (res_tx, res_rx) = mpsc::channel::<Listing>();
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16);
    std::thread::scope(|sc| {
        let mut started = 0;
        for _ in 0..workers {
            let (rx, tx) = (job_rx.clone(), res_tx.clone());
            // no room for more threads is no reason to stop: this one can do it too, only slower
            let worker = std::thread::Builder::new().spawn_scoped(sc, move || {
                loop {
                    let job = rx.lock().unwrap().recv();
                    let Ok((path, id)) = job else { break };
                    if tx.send(list_dir(base, path, id, dev, excludes, acls)).is_err() {
                        break;
                    }
                }
            });
            started += worker.is_ok() as usize;
        }
        drop(res_tx);
        let _ = job_tx.send((dir.to_path_buf(), dir_id));
        let mut pending = 1usize;
        while pending > 0 {
            let l = if started > 0 {
                res_rx.recv().ok()
            } else {
                let job = job_rx.lock().unwrap().recv();
                job.ok().map(|(path, id)| list_dir(base, path, id, dev, excludes, acls))
            };
            let Some(l) = l else { break };
            pending -= 1;
            match l.meta {
                Some(m) => update(ix, l.id, &m),
                None => {
                    stats.errors += 1;
                    // its ACL is unknown, and files may be added to it later
                    ix.acls.insert(l.id, Box::default());
                }
            }
            for (name, k, meta) in l.items {
                let id = push(ix, l.id, name.as_bytes(), k, &meta);
                stats.entries += 1;
                if k == Kind::Dir {
                    let _ = job_tx.send((l.path.join(&name), id));
                    pending += 1;
                }
            }
        }
        // workers see the closed channel and exit; scope joins them
        drop(job_tx);
    });
    stats
}

/// Bring one path in line with the disk after a watcher event. `fresh` = it was created or moved
/// in, so any existing entry (and subtree) is replaced rather than updated in place.
// ponytail: a moved directory is removed + rescanned, not relinked; FAN_RENAME pairing if big moves get slow.
pub fn reconcile(ix: &mut Index, path: &Path, fresh: bool, excludes: &[PathBuf]) {
    let (Some(dir_path), Some(name)) = (path.parent(), path.file_name()) else {
        return;
    };
    if excluded(path, excludes) {
        return;
    }
    // the root of a disk: another disk may have the folder that it is mounted in
    if let (Some(root), false) = (ix.root_id(path), fresh)
        && let Ok(m) = std::fs::symlink_metadata(path)
    {
        update(ix, root, &meta_of(&m, path));
        return;
    }
    // unknown parent: it is new too, and its own event rescans it
    let Some(dir) = ix.lookup(dir_path) else { return };
    let name = name.as_bytes();
    let existing = ix.child(dir, name);
    // not by its path, in which any folder may have been swapped for a link since the event
    let Some(Ok(base)) = ix.root_of(dir_path).map(|r| Base::new(&r)) else { return };
    let opened = base.folder(dir_path).and_then(|f| {
        let at = f.at().join(path.file_name().unwrap_or_default());
        Ok((f.metadata()?, std::fs::symlink_metadata(&at)?, at, f))
    });
    let Ok((parent, m, at, _folder)) = opened else {
        if let Some(i) = existing {
            ix.remove(i);
        }
        return;
    };
    let k = kind(m.file_type());
    let meta = meta_of(&m, &at);
    if let Some(i) = existing {
        if !fresh && ix.entries[i as usize].kind == k {
            update(ix, i, &meta);
            return;
        }
        ix.remove(i);
    }
    if k == Kind::Dir && parent.dev() != m.dev() {
        return; // a new mount point
    }
    let id = push(ix, dir, name, k, &meta);
    if k == Kind::Dir {
        scan_under(ix, id, path, &base, m.dev(), excludes, true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Query, Sort};
    use std::fs;

    #[test]
    fn mount_unescape() {
        assert_eq!(unescape(r"/media/my\040disk"), "/media/my disk");
        assert_eq!(unescape(r"/plain"), "/plain");
    }

    #[test]
    fn fstab_network_shares() {
        let fstab = "# //nas/x /mnt/old cifs\n\
                     UUID=1 / ext4 defaults 0 1\n\
                     //nas.local/alex /mnt/nas cifs credentials=/etc/x,x-systemd.automount,x-grackle 0 0\n\
                     srv:/export /mnt/my\\040nfs nfs4 x-grackle 0 0\n\
                     //nas/media /mnt/media cifs defaults,x-grackleish 0 0\n\
                     //nas/kestrel /mnt/kestrel cifs x-kestrel 0 0\n\
                     //nas/skip /mnt/skip cifs x-grackle 0 0\n";
        assert_eq!(
            shares_in(fstab, &[PathBuf::from("/mnt/skip")]),
            [PathBuf::from("/mnt/my nfs"), PathBuf::from("/mnt/nas")]
        );
    }

    #[test]
    fn graft_copies_a_share() {
        let d = std::env::temp_dir().join(format!("grackle-graft-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("Photos/2024")).unwrap();
        fs::write(d.join("Photos/2024/beach.jpg"), "xyz").unwrap();
        let mut share = Index::default();
        scan(&mut share, &d, &[]).unwrap();
        let mut ix = Index::default();
        let id = share.root_id(&d).unwrap();
        ix.graft(&share, id);
        // a refresh: drop the old copy, graft the new listing
        assert!(ix.remove_root(&d));
        ix.graft(&share, id);
        let q = Query::parse("beach.jpg").unwrap();
        let hits = ix.search(&q, Sort::Name, false, None);
        assert_eq!(hits.len(), 1, "old copy gone, one live copy");
        assert_eq!(ix.path(hits[0]), d.join("Photos/2024/beach.jpg").as_os_str().as_bytes());
        assert_eq!(ix.entries[hits[0] as usize].size, 3);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn excludes_file() {
        assert_eq!(load_excludes(Path::new("/nonexistent"))[0], PathBuf::from("/timeshift"));
        assert!(excluded(Path::new("/timeshift/snapshots/x"), &[PathBuf::from("/timeshift")]));
        assert!(!excluded(Path::new("/timeshifted"), &[PathBuf::from("/timeshift")]));
    }

    #[test]
    fn scan_parents_are_right() {
        // every entry's parent link must be right: each path rebuilds to a real file
        let d = std::env::temp_dir().join(format!("grackle-tree-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for i in 0..20 {
            fs::create_dir_all(d.join(format!("d{i}/sub{}/deep", i % 3))).unwrap();
            fs::write(d.join(format!("d{i}/f{i}.txt")), "x").unwrap();
            fs::write(d.join(format!("d{i}/sub{}/deep/g{i}", i % 3)), "x").unwrap();
        }
        let mut ix = Index::default();
        let s = scan(&mut ix, &d, &[]).unwrap();
        assert_eq!(s.errors, 0);
        assert_eq!(ix.len(), 1 + 20 * 5);
        for i in 0..ix.len() as u32 {
            let p = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(&ix.path(i)));
            assert!(p.symlink_metadata().is_ok(), "{} doesn't exist", p.display());
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn live_reconcile() {
        let d = std::env::temp_dir().join(format!("grackle-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a/b")).unwrap();
        fs::create_dir_all(d.join("skip/deep")).unwrap();
        fs::write(d.join("a/b/one.txt"), "x").unwrap();
        fs::write(d.join("skip/deep/hidden.txt"), "x").unwrap();
        let ex = [d.join("skip")];
        let mut ix = Index::default();
        scan(&mut ix, &d, &ex).unwrap();
        let n = |ix: &Index, q: &str| ix.search(&Query::parse(q).unwrap(), Sort::Name, false, None).len();

        assert_eq!(n(&ix, "one.txt"), 1);
        assert_eq!(n(&ix, "hidden"), 0, "excluded at scan");
        assert_eq!(n(&ix, "skip"), 0);

        fs::write(d.join("a/two.txt"), "yy").unwrap();
        reconcile(&mut ix, &d.join("a/two.txt"), true, &ex);
        assert_eq!(n(&ix, "two.txt size:2"), 1, "create");

        fs::write(d.join("a/two.txt"), "yyyy").unwrap();
        reconcile(&mut ix, &d.join("a/two.txt"), false, &ex);
        assert_eq!(n(&ix, "two.txt size:4"), 1, "modify");
        assert_eq!(n(&ix, "two.txt"), 1, "no duplicate");

        fs::rename(d.join("a/b"), d.join("a/c")).unwrap();
        reconcile(&mut ix, &d.join("a/b"), false, &ex);
        reconcile(&mut ix, &d.join("a/c"), true, &ex);
        assert_eq!(n(&ix, "a/c/one.txt"), 1, "dir rename keeps contents");
        assert_eq!(n(&ix, "a/b"), 0);

        fs::remove_file(d.join("a/two.txt")).unwrap();
        reconcile(&mut ix, &d.join("a/two.txt"), false, &ex);
        assert_eq!(n(&ix, "two.txt"), 0, "delete");

        fs::write(d.join("skip/new.txt"), "x").unwrap();
        reconcile(&mut ix, &d.join("skip/new.txt"), true, &ex);
        assert_eq!(n(&ix, "new.txt"), 0, "excluded live");

        // a whole new tree arriving in one go (mv from elsewhere, tar -x)
        fs::create_dir_all(d.join("t/u/v")).unwrap();
        fs::write(d.join("t/u/v/leaf.rs"), "").unwrap();
        reconcile(&mut ix, &d.join("t/u/v/leaf.rs"), true, &ex); // parent unknown yet: ignored
        reconcile(&mut ix, &d.join("t"), true, &ex);
        assert_eq!(n(&ix, "leaf.rs"), 1);
        assert!(ix.gone > 0);

        // permissions: changed on disk, picked up by a non-fresh event (fanotify reports them as ATTRIB)
        let leaf = d.join("t/u/v/leaf.rs");
        fs::set_permissions(&leaf, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
        reconcile(&mut ix, &leaf, false, &ex);
        let id = ix.lookup(&leaf).unwrap();
        assert_eq!(ix.entries[id as usize].mode & 0o777, 0o600);
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn acl_deny_hides_entries() {
        use crate::Cred;
        let d = std::env::temp_dir().join(format!("grackle-acl-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("shared")).unwrap();
        fs::write(d.join("shared/report.txt"), "x").unwrap();
        // mode 0755 lets everyone in, but the ACL gives user 4242 nothing; it is a long one
        let mut acl = 2u32.to_le_bytes().to_vec();
        let users = (1000..1100u32).chain([4242]).map(|id| (0x02, 0, id));
        for (tag, perm, id) in [(0x01u16, 7u16, u32::MAX)].into_iter().chain(users).chain([
            (0x04, 5, u32::MAX),
            (0x10, 5, u32::MAX),
            (0x20, 5, u32::MAX),
        ]) {
            acl.extend(tag.to_le_bytes());
            acl.extend(perm.to_le_bytes());
            acl.extend(id.to_le_bytes());
        }
        let c = std::ffi::CString::new(d.join("shared").as_os_str().as_bytes()).unwrap();
        let r = unsafe { libc::lsetxattr(c.as_ptr(), c"system.posix_acl_access".as_ptr(), acl.as_ptr().cast(), acl.len(), 0) };
        if r != 0 {
            eprintln!("skipping: no POSIX ACL support here ({})", std::io::Error::last_os_error());
            fs::remove_dir_all(&d).unwrap();
            return;
        }
        let mut ix = Index::default();
        scan(&mut ix, &d, &[]).unwrap();
        let shared = ix.lookup(&d.join("shared")).unwrap();
        assert!(ix.acls.contains_key(&shared), "ACL read at scan time");
        let q = Query::parse("report").unwrap();
        let me = std::os::unix::fs::MetadataExt::uid(&fs::metadata(&d).unwrap());
        let see = |uid: u32| ix.search(&q, Sort::Name, false, Some(&Cred { uid, gids: vec![uid] })).len();
        assert_eq!(see(4242), 0, "named-user ACL entry with no perms hides the file");
        assert_eq!(see(4243), 1, "everyone else falls through to other:r-x");
        assert_eq!(see(me), 1, "owner");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn an_acl_that_cant_be_read_lets_nobody_in() {
        assert_eq!(read_acl(Path::new("/nonexistent")).as_deref(), Some(&[][..]));
        let me = crate::Cred { uid: 1, gids: vec![1] };
        assert!(!me.can((0o777, 1, 1), Some(&[]), 1), "not even the owner");
    }

    #[test]
    fn a_private_folder_hides_the_disk_mounted_in_it() {
        use crate::Cred;
        use std::os::unix::fs::PermissionsExt;
        let d = std::env::temp_dir().join(format!("grackle-above-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("private/disk/sub")).unwrap();
        fs::write(d.join("private/disk/sub/file.txt"), "x").unwrap();
        let mut ix = Index::default();
        scan(&mut ix, &d.join("private/disk"), &[]).unwrap();
        let q = Query::parse("").unwrap();
        let me = fs::metadata(&d).unwrap().uid();
        let see = |mode: u32, uid: u32| {
            fs::set_permissions(d.join("private"), PermissionsExt::from_mode(mode)).unwrap();
            ix.search(&q, Sort::Name, false, Some(&Cred { uid, gids: vec![uid] })).len()
        };
        assert_eq!(see(0o755, 4242), 3);
        assert_eq!(see(0o711, 4242), 2, "all but the disk's own name");
        assert_eq!(see(0o700, 4242), 0);
        assert_eq!(see(0o700, me), 3);
        fs::remove_dir_all(&d).unwrap();
    }

    /// A folder can be swapped for a link at any moment, and the names behind it aren't its owner's.
    #[test]
    fn swapped_folders_are_not_followed() {
        let d = std::env::temp_dir().join(format!("grackle-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("secret/deep")).unwrap();
        fs::write(d.join("secret/deep/plan.txt"), "x").unwrap();
        fs::create_dir_all(d.join("mine/folder")).unwrap();
        let mut ix = Index::default();
        scan(&mut ix, &d.join("mine"), &[]).unwrap();
        fs::remove_dir(d.join("mine/folder")).unwrap();
        std::os::unix::fs::symlink(d.join("secret"), d.join("mine/folder")).unwrap();

        let base = Base::new(&d.join("mine")).unwrap();
        let dev = fs::metadata(&d).unwrap().dev();
        let l = list_dir(&base, d.join("mine/folder"), 1, dev, &[], true);
        assert!(l.meta.is_none() && l.items.is_empty(), "while scanning");
        let l = list_dir(&base, d.join("mine/folder/deep"), 1, dev, &[], true);
        assert!(l.meta.is_none() && l.items.is_empty(), "below it");
        // an event that was on its way
        reconcile(&mut ix, &d.join("mine/folder/deep"), true, &[]);
        assert_eq!(ix.live(), 2, "the root and the folder that was");
        reconcile(&mut ix, &d.join("mine/folder"), false, &[]);
        assert_eq!(ix.entries[ix.lookup(&d.join("mine/folder")).unwrap() as usize].kind, Kind::Symlink);
        fs::remove_dir_all(&d).unwrap();
    }

    /// The names go with the permissions of the folder they came from.
    #[test]
    fn a_folder_has_the_permissions_it_was_listed_with() {
        let d = std::env::temp_dir().join(format!("grackle-relist-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("a")).unwrap();
        let base = Base::new(&d).unwrap();
        fs::set_permissions(d.join("a"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
        let l = list_dir(&base, d.join("a"), 1, fs::metadata(&d).unwrap().dev(), &[], true);
        assert_eq!(l.meta.unwrap().mode & 0o777, 0o700);
        fs::remove_dir_all(&d).unwrap();
    }

    /// They are followed in the index, and only as far as the viewer can see.
    #[test]
    fn links_to_folders() {
        use std::os::unix::fs::symlink;
        let d = std::env::temp_dir().join(format!("grackle-links-to-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for dir in ["real/deep", "private/inside", "disk/files", "empty"] {
            fs::create_dir_all(d.join(dir)).unwrap();
        }
        fs::write(d.join("real/file.txt"), "x").unwrap();
        for (target, link) in [
            ("real", "a-link"),
            ("a-link/deep", "b-through"),
            ("a-link", "c-again"),
            ("./real//deep/../", "d-dots"),
            ("empty", "e.d"),
            ("real/file.txt", "f-file"),
            ("missing", "g-broken"),
            ("missing/../real", "h-broken"),
            ("j-round", "i-round"),
            ("i-round", "j-round"),
            ("private/inside", "k-private"),
            ("private/inside/../../real", "l-private"),
            ("private/nothing/../../real", "m-private"),
            ("private/link", "n-private"),
        ] {
            symlink(target, d.join(link)).unwrap();
        }
        symlink("../real", d.join("private/link")).unwrap();
        symlink(d.join("real"), d.join("o-absolute")).unwrap();
        symlink(d.join("disk/files"), d.join("p-disk")).unwrap();
        fs::set_permissions(d.join("private"), std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();

        // two disks, one of them in a folder of the other
        let mut ix = Index::default();
        scan(&mut ix, &d, &[d.join("disk/files")]).unwrap();
        scan(&mut ix, &d.join("disk/files"), &[]).unwrap();
        let me = fs::metadata(&d).unwrap().uid();
        let find = |ix: &Index, q: &str, uid: u32| {
            let cred = crate::Cred { uid, gids: vec![uid] };
            let hits = ix.search(&Query::parse(q).unwrap(), Sort::Name, false, Some(&cred));
            let letter = |&i: &u32| (ix.entries[i as usize].kind == Kind::Symlink).then(|| ix.name(i)[0] as char);
            hits.iter().filter_map(letter).collect::<String>()
        };
        assert_eq!(find(&ix, "folder:", me), "abcdekllnop", "the second l is private/link");
        assert_eq!(find(&ix, "folder:", 4242), "abcdeop", "nothing tells what is in private");
        assert_eq!(find(&ix, "file:", me), "fghijm");
        assert_eq!(find(&ix, "empty:", me), "bekp");
        assert_eq!(find(&ix, "ext:d", me), "", "a folder has no extension");
        assert_eq!(find(&ix, "size:>0", me), "fghijm", "and no size");
        // another folder takes the place of the one that was there
        fs::remove_dir(d.join("empty")).unwrap();
        reconcile(&mut ix, &d.join("empty"), false, &[]);
        assert_eq!(find(&ix, "folder: e.d", me), "");
        fs::create_dir(d.join("empty")).unwrap();
        reconcile(&mut ix, &d.join("empty"), true, &[]);
        assert_eq!(find(&ix, "folder: e.d", me), "e");
        // the saved index has them too
        let file = d.join("index.bin");
        crate::snapshot::save(&ix, &file).unwrap();
        assert_eq!(find(&crate::snapshot::load(&file).unwrap(), "folder: -", me), "abcdklnop");

        // in the results they are among the folders, with a folder's date
        let old = fs::FileTimes::new().set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1000));
        fs::File::open(d.join("empty")).unwrap().set_times(old).unwrap();
        reconcile(&mut ix, &d.join("empty"), false, &[]);
        let q = Query::parse("e.d|f-file|file.txt|deep").unwrap();
        let sorted = |sort, folders_first| {
            let order = crate::Order { sort, folders_first, ..Default::default() };
            let (hits, _) = ix.rank(ix.search(&q, Sort::Name, false, None), &q, &order, None, &Default::default(), None);
            hits.iter().map(|&i| String::from_utf8_lossy(ix.name(i)).into_owned()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(sorted(Sort::Name, false), "deep e.d f-file file.txt");
        assert_eq!(sorted(Sort::Path, true), "e.d f-file deep file.txt");
        assert!(sorted(Sort::Mtime, false).starts_with("e.d "));
        assert_eq!(find(&ix, "dm:<1971", me), "e");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Links into another disk and into a share, which stay folders while the share is away.
    #[test]
    fn links_to_other_disks_and_shares() {
        use std::os::unix::fs::symlink;
        let d = std::env::temp_dir().join(format!("grackle-links-share-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        for dir in ["home", "disk/Music", "nas/Photos/2026"] {
            fs::create_dir_all(d.join(dir)).unwrap();
        }
        for (target, link) in [
            ("disk", "a-root"),
            ("disk/Music", "b-inside"),
            ("nas/Photos", "c-share"),
            ("nas/Photos/2026/../../Photos", "d-dots"),
            ("nas/Videos", "e-missing"),
            ("other/Photos", "f-not-indexed"),
        ] {
            symlink(d.join(target), d.join("home").join(link)).unwrap();
        }
        symlink("../../../home/b-inside", d.join("nas/Photos/2026/g-back")).unwrap();
        let mut ix = Index::default();
        scan(&mut ix, &d.join("home"), &[]).unwrap();
        scan(&mut ix, &d.join("disk"), &[]).unwrap();
        let folders = |ix: &Index| {
            let hits = ix.search(&Query::parse("folder: -").unwrap(), Sort::Name, false, None);
            let links = hits.iter().filter(|&&i| ix.entries[i as usize].kind == Kind::Symlink);
            links.map(|&i| ix.name(i)[0] as char).collect::<String>()
        };
        assert_eq!(folders(&ix), "ab", "the share was never listed");
        let mut share = Index::default();
        scan_share(&mut share, &d.join("nas"), &[]).unwrap();
        ix.graft(&share, share.root_id(&d.join("nas")).unwrap());
        // offline: nothing of it is on the disk, and nobody looks there
        fs::remove_dir_all(d.join("nas")).unwrap();
        assert_eq!(folders(&ix), "abcdg");
        // unplugged, and taken out of fstab
        assert!(ix.remove_root(&d.join("disk")) && ix.remove_root(&d.join("nas")));
        assert_eq!(folders(&ix), "");
        fs::remove_dir_all(&d).unwrap();
    }

    /// Whoever wants to change the index gets their turn while a search is still running.
    #[test]
    fn a_search_lets_the_index_go() {
        use std::sync::{RwLock, atomic::AtomicBool};
        let mut ix = Index { epoch: 1, ..Default::default() };
        let root = ix.push(NO_PARENT, b"/nowhere", Kind::Dir, 0, 0, 0o755, 0, 0);
        for i in 0..300_000 {
            ix.push(root, format!("f{i}").as_bytes(), Kind::File, 0, 0, 0o644, 0, 0);
        }
        let ix = RwLock::new(ix);
        let asked = std::cell::Cell::new(0);
        let read = || {
            // between two blocks nobody holds it; the first time, another index takes its place
            asked.set(asked.get() + 1);
            let mut w = ix.try_write().expect("the search has let go");
            if asked.get() == 3 {
                let root = w.push(NO_PARENT, b"/new", Kind::Dir, 0, 0, 0o755, 0, 0);
                w.push(root, b"f-new", Kind::File, 0, 0, 0o644, 0, 0);
                w.epoch = 2;
            }
            drop(w);
            ix.read().unwrap()
        };
        let q = Query::parse("f").unwrap();
        let (epoch, hits, _) = crate::filter(read, &q, None, &AtomicBool::new(false), |_| None, |_, _| unreachable!()).unwrap();
        assert_eq!((epoch, hits.len()), (2, 300_001), "it started again with the new one");
    }
}
