//! The process that reads files for `content:`. Not from Kestrel.
//!
//! The daemon is root and never opens a file for a search. It starts itself again as this helper,
//! one per search. Before it opens anything, the helper becomes the user who asks, for good, and
//! gives up all it doesn't need. So the kernel decides what it may read, and a fault in it, or a
//! file made to exploit one, gains nothing that this user didn't have.
//!
//! The daemon writes who asks and the texts to look for, and then paths. For every path it gets an
//! `Answer` back, never what is in the file. All of it goes through pipes: other users can read a
//! command line.

use grackle_index::content::{Texts, Unread, look_into};
use grackle_index::{Cred, Query};
use std::io::{self, BufReader, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

/// The option that makes the program this helper.
pub const ARG: &str = "--read-files";

/// Files at once. A user can have two helpers (`slots.rs`).
const THREADS: usize = 4;
/// Paths sent before waiting for the answers.
const BATCH: usize = 512;
/// The place of the path in its batch (4 bytes), whether the file could be read (1), and which of
/// the texts are in it, one bit each (8).
const ANSWER: usize = 13;

/// What the helper says first: 0 when it is ready, or else where it stopped.
const STOPPED_AT: [&str; 4] = ["", "taking on the user's rights", "Landlock", "seccomp"];

// ---- the daemon's side

pub struct Helper {
    child: Child,
    /// To it and from it. None only while it is dropped.
    pipes: Option<(ChildStdin, ChildStdout)>,
}

impl Helper {
    pub fn start(cred: &Cred, q: &Query, cancel: &AtomicBool) -> io::Result<Helper> {
        // a new process, not a fork: it never has the index, with everybody's file names
        let mut child = Command::new("/proc/self/exe")
            .arg0("grackle-indexd")
            .arg(ARG)
            .env_clear()
            .current_dir("/")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?;
        let (to, from) = (child.stdin.take().unwrap(), child.stdout.take().unwrap());
        let fds = [to.as_raw_fd(), from.as_raw_fd()];
        let mut helper = Helper { child, pipes: Some((to, from)) };
        for fd in fds {
            // SAFETY: a plain flag on descriptors that are ours
            if unsafe { libc::fcntl(fd, libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
                return Err(io::Error::last_os_error());
            }
        }
        let mut hello = Vec::new();
        put(&mut hello, cred.uid);
        put(&mut hello, cred.gids.len() as u32);
        cred.gids.iter().for_each(|&g| put(&mut hello, g));
        let texts = q.texts();
        put(&mut hello, texts.len() as u32);
        for (text, case) in texts {
            put(&mut hello, case as u32);
            put_bytes(&mut hello, text);
        }
        match helper.exchange(&hello, 1, cancel, |_| Ok(()))?[0] {
            0 => Ok(helper),
            n => {
                let at = STOPPED_AT.get(n as usize).unwrap_or(&"?");
                Err(io::Error::other(format!("the helper stopped at {at}")))
            }
        }
    }

    /// Which texts are in each file, one bit each, by id. Files that can't be read are left out.
    /// `done` hears the `work` of each file as soon as there is an answer for it.
    pub fn look(
        &mut self,
        files: &[Unread],
        cancel: &AtomicBool,
        mut done: impl FnMut(u64) -> io::Result<()>,
    ) -> io::Result<Vec<(u32, u64)>> {
        let mut found = Vec::new();
        for batch in files.chunks(BATCH) {
            let mut paths = Vec::new();
            for (n, f) in batch.iter().enumerate() {
                put(&mut paths, n as u32);
                put_bytes(&mut paths, f.root.as_os_str().as_bytes());
                put_bytes(&mut paths, f.path.as_os_str().as_bytes());
            }
            let mut left: Vec<Option<u32>> = batch.iter().map(|f| Some(f.id)).collect();
            let mut answered = 0;
            self.exchange(&paths, batch.len() * ANSWER, cancel, |got| {
                let answers = got.as_chunks::<ANSWER>().0;
                for a in &answers[answered..] {
                    let n = u32::from_le_bytes(a[..4].try_into().unwrap()) as usize;
                    // the helper belongs to the user, so it isn't trusted: one answer for each path
                    let id = left.get_mut(n).and_then(Option::take).ok_or(io::ErrorKind::InvalidData)?;
                    if a[4] == 1 {
                        found.push((id, u64::from_le_bytes(a[5..].try_into().unwrap())));
                    }
                    done(batch[n].work)?;
                }
                answered = answers.len();
                Ok(())
            })?;
        }
        Ok(found)
    }

    /// Send all of `out` and receive `want` bytes, both at once so that neither side waits for the
    /// other for good. `seen` gets all that was received so far, each time that there is more.
    fn exchange(
        &mut self,
        mut out: &[u8],
        want: usize,
        cancel: &AtomicBool,
        mut seen: impl FnMut(&[u8]) -> io::Result<()>,
    ) -> io::Result<Vec<u8>> {
        let (to, from) = self.pipes.as_mut().unwrap();
        let mut got = vec![0; want];
        let mut n = 0;
        while !out.is_empty() || n < want {
            if cancel.load(Relaxed) {
                return Err(io::ErrorKind::Interrupted.into());
            }
            let mut fds = [
                // a negative descriptor is skipped
                libc::pollfd { fd: if out.is_empty() { -1 } else { to.as_raw_fd() }, events: libc::POLLOUT, revents: 0 },
                libc::pollfd { fd: from.as_raw_fd(), events: libc::POLLIN, revents: 0 },
            ];
            // SAFETY: two valid pollfds. The timeout is how late a cancelled search can notice
            unsafe { libc::poll(fds.as_mut_ptr(), 2, 10) };
            if fds[1].revents != 0 {
                match from.read(&mut got[n..]) {
                    Ok(0) => return Err(io::Error::other("the helper has stopped")),
                    Ok(more) => {
                        n += more;
                        seen(&got[..n])?;
                    }
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e),
                }
            }
            if fds[0].revents != 0 {
                match to.write(out) {
                    Ok(sent) => out = &out[sent..],
                    Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                    Err(e) => return Err(e),
                }
            }
        }
        Ok(got)
    }
}

/// Also when the search is cancelled. The search keeps its slot until the helper is really gone, so
/// that a disk that doesn't answer can't collect them.
impl Drop for Helper {
    fn drop(&mut self) {
        // this needs CAP_KILL, because the helper isn't root's. Without it, the closed pipes make the
        // helper stop by itself, after the files that it is reading
        let _ = self.child.kill();
        self.pipes = None;
        let _ = self.child.wait();
    }
}

fn put(out: &mut Vec<u8>, n: u32) {
    out.extend(n.to_le_bytes());
}

fn put_bytes(out: &mut Vec<u8>, b: &[u8]) {
    put(out, b.len() as u32);
    out.extend(b);
}

// ---- the helper's side

/// Answer until the daemon closes the pipe.
pub fn run() -> ! {
    // SAFETY: nothing here has opened a descriptor yet. Rust gives the daemon's O_CLOEXEC; this is
    // for any that was forgotten
    unsafe { libc::syscall(libc::SYS_close_range, 3u32, u32::MAX, 0u32) };
    // SAFETY: the pipes, which only this function uses. `std::io::stdout` would keep back answers
    let (stdin, stdout) = unsafe { (OwnedFd::from_raw_fd(0), OwnedFd::from_raw_fd(1)) };
    let mut input = BufReader::new(std::fs::File::from(stdin));
    let mut out = std::fs::File::from(stdout);
    let Ok((cred, texts)) = read_hello(&mut input) else { std::process::exit(1) };
    let stopped_at = if !become_user(&cred) {
        1
    } else if !only_read_files() {
        2
    } else if !few_system_calls() {
        3
    } else {
        0
    };
    if out.write_all(&[stopped_at]).is_err() || stopped_at != 0 {
        std::process::exit(1);
    }
    let input = Mutex::new(input);
    let work = || {
        loop {
            let next = read_path(&mut *input.lock().unwrap());
            // the end, normally. The other threads may be reading a large file; that is no use now
            let Ok((n, root, path)) = next else { std::process::exit(0) };
            let found = look_into(&root, &path, &texts);
            let mut answer = [0; ANSWER];
            answer[..4].copy_from_slice(&n.to_le_bytes());
            answer[4] = found.is_some() as u8;
            answer[5..].copy_from_slice(&found.unwrap_or(0).to_le_bytes());
            // so short a write to a pipe is never mixed with another
            if (&out).write_all(&answer).is_err() {
                std::process::exit(0);
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 1..THREADS {
            // without them it is only slower
            let _ = std::thread::Builder::new().spawn_scoped(s, work);
        }
        work()
    })
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_bytes(r: &mut impl Read) -> io::Result<Vec<u8>> {
    let mut b = vec![0; read_u32(r)? as usize];
    r.read_exact(&mut b)?;
    Ok(b)
}

fn read_hello(r: &mut impl Read) -> io::Result<(Cred, Texts)> {
    let uid = read_u32(r)?;
    let gids = (0..read_u32(r)?).map(|_| read_u32(r)).collect::<io::Result<_>>()?;
    let texts = (0..read_u32(r)?).map(|_| Ok((read_u32(r)? != 0, read_bytes(r)?))).collect::<io::Result<Vec<_>>>()?;
    Ok((Cred { uid, gids }, Texts::new(texts.iter().map(|(case, text)| (&text[..], *case)))))
}

fn read_path(r: &mut impl Read) -> io::Result<(u32, PathBuf, PathBuf)> {
    let path = |b: Vec<u8>| PathBuf::from(std::ffi::OsString::from(std::ffi::OsStr::from_bytes(&b)));
    Ok((read_u32(r)?, path(read_bytes(r)?), path(read_bytes(r)?)))
}

/// Take on the caller's uid, gid and groups, with no way back, and check that it worked. Must be
/// called while there is one thread.
fn become_user(cred: &Cred) -> bool {
    // `peer_cred` puts the gid first, and then the supplementary groups
    let Some((&gid, groups)) = cred.gids.split_first() else { return false };
    let uid = cred.uid;
    let done = || {
        let mut groups = groups.to_vec();
        groups.sort_unstable();
        ids() == Some(([uid; 3], [gid; 3], groups))
    };
    // SAFETY: plain system calls. The order matters: without uid 0 the first two aren't allowed
    unsafe {
        // a daemon that isn't root only has its own user's rights to give, and needs no switch
        let switched = done()
            || libc::setgroups(groups.len(), groups.as_ptr()) == 0
                && libc::setresgid(gid, gid, gid) == 0
                && libc::setresuid(uid, uid, uid) == 0;
        // its own user must not be able to attach to it either, and take its place
        switched && done() && keep_capabilities(uid == 0) && libc::prctl(libc::PR_SET_DUMPABLE, 0, 0, 0, 0) == 0
    }
}

/// Real, effective and saved uid; the same for the gid; and the other groups, in order.
type Ids = ([u32; 3], [u32; 3], Vec<u32>);

fn ids() -> Option<Ids> {
    let (mut u, mut g) = ([0; 3], [0; 3]);
    // SAFETY: every pointer is to enough room for what is written there
    unsafe {
        let [r, e, s] = &mut u;
        let [rg, eg, sg] = &mut g;
        let n = libc::getgroups(0, std::ptr::null_mut());
        let mut groups = vec![0; n.max(0) as usize];
        if n < 0 || libc::getresuid(r, e, s) != 0 || libc::getresgid(rg, eg, sg) != 0 || libc::getgroups(n, groups.as_mut_ptr()) != n {
            return None;
        }
        groups.sort_unstable();
        Some((u, g, groups))
    }
}

/// Drop all capabilities. When root itself asks, the one to read every file stays.
fn keep_capabilities(root: bool) -> bool {
    const VERSION_3: u32 = 0x2008_0522;
    const DAC_READ_SEARCH: u32 = 1 << 2;
    let header = [VERSION_3, 0];
    // effective, permitted and inheritable, for the first 32 capabilities and for the others
    let mut sets = [0u32; 6];
    // SAFETY: the two layouts that capget(2) describes
    unsafe {
        if libc::syscall(libc::SYS_capget, header.as_ptr(), sets.as_mut_ptr()) != 0 {
            return false;
        }
        let keep = if root { sets[1] & DAC_READ_SEARCH } else { 0 };
        let want = [keep, keep, 0, 0, 0, 0];
        libc::syscall(libc::SYS_capset, header.as_ptr(), want.as_ptr()) == 0
            && libc::syscall(libc::SYS_capget, header.as_ptr(), sets.as_mut_ptr()) == 0
            && sets == want
    }
}

/// Landlock: files can be read, and nothing else can be done with the file system. No TCP either.
fn only_read_files() -> bool {
    const VERSION: u32 = 1;
    const RULE_PATH_BENEATH: u32 = 1;
    const READ_FILE: u64 = 1 << 2;
    #[repr(C)]
    struct Ruleset {
        fs: u64,
        net: u64,
        scoped: u64,
    }
    #[repr(C, packed)]
    struct Beneath {
        allowed: u64,
        parent: i32,
    }
    // SAFETY: the structures of linux/landlock.h, with their sizes
    unsafe {
        // no new rights through a program with setuid; the kernel wants this first
        if libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0) != 0 {
            return false;
        }
        let version = libc::syscall(libc::SYS_landlock_create_ruleset, std::ptr::null::<Ruleset>(), 0usize, VERSION);
        // all that this kernel knows: naming a right that it doesn't know is an error
        let fs = match version {
            ..=0 => return false,
            1 => (1 << 13) - 1,
            2 => (1 << 14) - 1,
            3 | 4 => (1 << 15) - 1,
            _ => (1 << 16) - 1,
        };
        let net = if version >= 4 { 0b11 } else { 0 };
        let scoped = if version >= 6 { 0b11 } else { 0 };
        let rules = Ruleset { fs, net, scoped };
        let fd = libc::syscall(libc::SYS_landlock_create_ruleset, &rules, size_of::<Ruleset>(), 0u32);
        if fd < 0 {
            return false;
        }
        let rules = OwnedFd::from_raw_fd(fd as i32);
        // everything below /, because one of the indexed roots is / itself
        let root = libc::open(c"/".as_ptr(), libc::O_PATH | libc::O_CLOEXEC);
        if root < 0 {
            return false;
        }
        let root = OwnedFd::from_raw_fd(root);
        let beneath = Beneath { allowed: READ_FILE, parent: root.as_raw_fd() };
        libc::syscall(libc::SYS_landlock_add_rule, rules.as_raw_fd(), RULE_PATH_BENEATH, &beneath, 0u32) == 0
            && libc::syscall(libc::SYS_landlock_restrict_self, rules.as_raw_fd(), 0u32) == 0
    }
}

#[cfg(target_arch = "x86_64")]
const ARCH: u32 = 0xc000_003e;
#[cfg(target_arch = "aarch64")]
const ARCH: u32 = 0xc000_00b7;
#[cfg(target_arch = "riscv64")]
const ARCH: u32 = 0xc000_00f3;

/// seccomp: only the system calls that reading files and threads need. So no sockets, no signals to
/// other processes, no other programs, and no changes to files, such as their mode.
fn few_system_calls() -> bool {
    let allowed = [
        libc::SYS_read,
        libc::SYS_write,
        libc::SYS_openat,
        libc::SYS_openat2,
        libc::SYS_close,
        libc::SYS_fcntl,
        libc::SYS_statx,
        libc::SYS_fstat,
        libc::SYS_lseek,
        // memory
        libc::SYS_brk,
        libc::SYS_mmap,
        libc::SYS_munmap,
        libc::SYS_mremap,
        libc::SYS_mprotect,
        libc::SYS_madvise,
        // threads
        libc::SYS_futex,
        libc::SYS_rseq,
        libc::SYS_set_robust_list,
        libc::SYS_sigaltstack,
        libc::SYS_rt_sigprocmask,
        libc::SYS_rt_sigaction,
        libc::SYS_rt_sigreturn,
        libc::SYS_sched_getaffinity,
        libc::SYS_sched_yield,
        libc::SYS_gettid,
        libc::SYS_getrandom,
        libc::SYS_restart_syscall,
        libc::SYS_exit,
        libc::SYS_exit_group,
    ];
    let refuse = |e: i32| libc::SECCOMP_RET_ERRNO | e as u32;
    let op = |code: u32, k: u32| (code as u16, 0, 0, k);
    // the next instruction if it is so, or else skip `other`
    let test = |code: u32, k: u32, other: u8| ((libc::BPF_JMP | code | libc::BPF_K) as u16, 0, other, k);
    let load = |at: u32| op(libc::BPF_LD | libc::BPF_W | libc::BPF_ABS, at);
    let answer = |k: u32| op(libc::BPF_RET | libc::BPF_K, k);
    // struct seccomp_data: the number at 0, the architecture at 4, the first argument at 16
    let mut filter = vec![
        load(4),
        test(libc::BPF_JEQ, ARCH, 1),
        test(libc::BPF_JA, 1, 0),
        answer(libc::SECCOMP_RET_KILL_PROCESS),
        load(0),
    ];
    for n in allowed {
        filter.extend([test(libc::BPF_JEQ, n as u32, 1), answer(libc::SECCOMP_RET_ALLOW)]);
    }
    filter.extend([
        // its flags can't be looked at here. Without it, the C library uses clone
        test(libc::BPF_JEQ, libc::SYS_clone3 as u32, 1),
        answer(refuse(libc::ENOSYS)),
        // threads, but no processes
        test(libc::BPF_JEQ, libc::SYS_clone as u32, 3),
        load(16),
        test(libc::BPF_JSET, libc::CLONE_THREAD as u32, 1),
        answer(libc::SECCOMP_RET_ALLOW),
        answer(refuse(libc::EPERM)),
    ]);
    let mut filter: Vec<_> = filter.into_iter().map(|(code, jt, jf, k)| libc::sock_filter { code, jt, jf, k }).collect();
    let program = libc::sock_fprog { len: filter.len() as u16, filter: filter.as_mut_ptr() };
    // SAFETY: a valid program, which the kernel checks and copies
    unsafe { libc::syscall(libc::SYS_seccomp, libc::SECCOMP_SET_MODE_FILTER, 0u32, &program) == 0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The limits are per thread, so a thread of the test can have them.
    #[test]
    fn can_read_files_and_nothing_else() {
        let d = std::env::temp_dir().join(format!("grackle-sandbox-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("f");
        std::fs::write(&f, "a text").unwrap();
        let file = f.clone();
        let c = std::ffi::CString::new(f.to_str().unwrap()).unwrap();
        let tries = std::thread::spawn(move || {
            assert!(only_read_files());
            let write = || std::fs::OpenOptions::new().write(true).open(&file).is_ok();
            let list = || std::fs::read_dir(file.parent().unwrap()).is_ok();
            // these two are Landlock's work alone
            let mut tries = vec![("write", write()), ("create", std::fs::write(file.with_extension("new"), "").is_ok()), ("list", list())];
            assert!(few_system_calls());
            // SAFETY: plain system calls. A fork that worked would end here
            unsafe {
                tries.push(("chmod", libc::chmod(c.as_ptr(), 0o777) == 0));
                tries.push(("remove", libc::unlink(c.as_ptr()) == 0));
                tries.push(("signal", libc::kill(libc::getppid(), 0) == 0));
                tries.push(("unix socket", libc::socket(libc::AF_UNIX, libc::SOCK_STREAM, 0) >= 0));
                tries.push(("inet socket", libc::socket(libc::AF_INET, libc::SOCK_STREAM, 0) >= 0));
                let pid = libc::fork();
                if pid == 0 {
                    libc::_exit(0);
                }
                tries.push(("fork", pid > 0));
            }
            let texts = Texts::new([(&b"text"[..], true)]);
            tries.push(("not read", look_into(file.parent().unwrap(), &file, &texts) != Some(1)));
            tries.push(("no threads", std::thread::spawn(|| ()).join().is_err()));
            tries
        });
        let tries = tries.join().unwrap();
        std::fs::remove_dir_all(&d).unwrap();
        for (what, worked) in tries {
            assert!(!worked, "{what}");
        }
    }

    #[test]
    fn only_root_can_become_someone_else() {
        // SAFETY: only asks
        let (uid, gid) = unsafe { (libc::getuid(), libc::getgid()) };
        if uid != 0 {
            assert!(!become_user(&Cred { uid: uid + 1, gids: vec![gid] }));
            assert!(!become_user(&Cred { uid, gids: vec![gid + 1] }));
        }
        assert!(!become_user(&Cred { uid, gids: vec![] }));
    }
}
