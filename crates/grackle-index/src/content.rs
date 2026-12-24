//! Reading files for `content:`, as the user who asks. Not from Kestrel, except for the switch to
//! that user (`as_caller`).

use crate::open::Base;
use crate::query::{CONTENT_MAX, Text};
use crate::{Cred, scan};
use std::fs::File;
use std::io::{self, Read};
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// A file that a search has to look into, with what is needed to do so without the index.
pub(crate) struct Unread {
    pub id: u32,
    pub root: PathBuf,
    pub path: PathBuf,
    pub mode: u32,
    pub uid: u32,
    pub gid: u32,
}

/// Files are read on threads of their own: a disk that doesn't answer must not hold up the threads
/// that every search needs. None if they couldn't be started.
pub(crate) static THREADS: LazyLock<Option<rayon::ThreadPool>> = LazyLock::new(|| {
    let n = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
    rayon::ThreadPoolBuilder::new().num_threads(n).build().ok()
});

/// Do something with this thread's filesystem uid, gid and groups switched to the caller's, so that
/// the kernel enforces their permissions even if the index's copy of the file's mode is a moment
/// stale. On Linux these are per-thread, and root's file-access capabilities drop while the fsuid
/// isn't 0. Needs CAP_SETUID/CAP_SETGID; if the switch doesn't take, nothing is done.
fn as_caller<T>(cred: Option<&Cred>, act: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    // only root has more access than the caller; anyone else already reads with their own rights
    let as_root = unsafe { libc::geteuid() } == 0;
    let Some(c) = cred.filter(|c| c.uid != 0 && as_root) else {
        return act();
    };
    let gid = c.gids.first().copied().unwrap_or(65534);
    let denied = || io::Error::from(io::ErrorKind::PermissionDenied);
    // SAFETY: plain syscalls on this thread's credentials; every path below restores them
    unsafe {
        let n = libc::getgroups(0, std::ptr::null_mut());
        let mut old = vec![0 as libc::gid_t; n.max(0) as usize];
        if libc::getgroups(n, old.as_mut_ptr()) < 0 {
            return Err(denied());
        }
        // raw syscall: glibc's setgroups() would change every thread in the process
        let set = |g: &[u32]| libc::syscall(libc::SYS_setgroups, g.len(), g.as_ptr()) == 0;
        if !set(&c.gids) {
            return Err(denied());
        }
        libc::setfsgid(gid);
        libc::setfsuid(c.uid);
        // setfsuid() reports the previous value: asking again tells whether the switch happened
        let switched = libc::setfsuid(c.uid) as u32 == c.uid && libc::setfsgid(gid) as u32 == gid;
        let done = if switched { act() } else { Err(denied()) };
        libc::setfsuid(0);
        libc::setfsgid(0);
        set(&old);
        done
    }
}

/// Which of `texts` are in the file, one bit each. None if the caller may not read it, or if it
/// isn't the regular file that was indexed any more.
pub(crate) fn look_into(f: &Unread, cred: Option<&Cred>, texts: &[Text], cancel: &AtomicBool) -> Option<u64> {
    // never open what the caller couldn't: the index's view first, then the kernel's
    if cred.is_some_and(|c| c.uid != 0 && !c.can((f.mode, f.uid, f.gid), scan::read_acl(&f.path).as_deref(), 4)) {
        return None;
    }
    let file = as_caller(cred, || Base::new(&f.root)?.file(&f.path, CONTENT_MAX)).ok()?;
    find(file, texts, cancel).ok()
}

/// Read piece by piece, keeping just enough of the last one to find a text that spans two.
fn find(file: File, texts: &[Text], cancel: &AtomicBool) -> io::Result<u64> {
    const PIECE: usize = 256 << 10;
    let overlap = texts.iter().map(|(t, _)| t.needle().len()).max().unwrap_or(1).saturating_sub(1);
    let all = u64::MAX >> (64 - texts.len().clamp(1, 64));
    // the size was checked, but the file can grow while it is read
    let mut file = file.take(CONTENT_MAX);
    let (mut buf, mut lower, mut found) = (Vec::with_capacity(overlap + PIECE), Vec::new(), 0);
    while found != all && !cancel.load(Relaxed) {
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
    use memchr::memmem::Finder;
    use std::os::unix::fs::MetadataExt;

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let d = std::env::temp_dir().join(format!("grackle-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Dir(d)
        }

        fn look(&self, name: &str, texts: &[(&str, bool)]) -> Option<u64> {
            let texts: Vec<Text> = texts.iter().map(|&(t, case)| (Finder::new(t).into_owned(), case)).collect();
            let m = std::fs::metadata(&self.0).unwrap();
            let f = Unread { id: 0, root: self.0.clone(), path: self.0.join(name), mode: 0o100644, uid: m.uid(), gid: m.gid() };
            look_into(&f, None, &texts, &AtomicBool::new(false))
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
    fn switching_needs_root() {
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        if uid == 0 {
            return;
        }
        // not root: nothing to drop, reads go through with our own rights and creds stay put
        assert_eq!(as_caller(Some(&Cred { uid: uid + 1, gids: vec![gid] }), || Ok(1)).unwrap(), 1);
        assert_eq!(unsafe { libc::setfsuid(u32::MAX) } as u32, uid);
    }
}
