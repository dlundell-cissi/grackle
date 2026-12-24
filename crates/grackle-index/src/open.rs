//! Opening files and folders below an indexed root. Not from Kestrel.
//!
//! Their owners can swap them at any moment, so a path from the index may lead somewhere else by
//! the time it is opened. Nothing here follows a symbolic link or leaves the root's file system.
//!
//! RESOLVE_NO_XDEV would be the wrong tool for the latter: systemd's ProtectHome= and ProtectSystem=
//! give the daemon a second mount of the same file system on /home and elsewhere.

use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};

/// The root of an index, held open.
pub(crate) struct Base {
    fd: OwnedFd,
    root: PathBuf,
    dev: u64,
}

impl Base {
    pub(crate) fn new(root: &Path) -> io::Result<Base> {
        let f = std::fs::OpenOptions::new().read(true).custom_flags(libc::O_PATH | libc::O_DIRECTORY).open(root)?;
        let dev = f.metadata()?.dev();
        Ok(Base { fd: f.into(), root: root.to_path_buf(), dev })
    }

    /// Open `path`, which is the root or below it.
    fn open(&self, path: &Path, flags: i32) -> io::Result<std::fs::File> {
        let below = path.strip_prefix(&self.root).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))?;
        let below = if below.as_os_str().is_empty() { Path::new(".") } else { below };
        let c = std::ffi::CString::new(below.as_os_str().as_bytes())?;
        // SAFETY: open_how is plain integers, for which zero is valid
        let mut how: libc::open_how = unsafe { std::mem::zeroed() };
        how.flags = (flags | libc::O_CLOEXEC) as u64;
        how.resolve = libc::RESOLVE_NO_SYMLINKS;
        // SAFETY: a valid descriptor, a C string and an open_how of the size given
        let fd = unsafe { libc::syscall(libc::SYS_openat2, self.fd.as_raw_fd(), c.as_ptr(), &how, size_of_val(&how)) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the kernel just gave us this descriptor
        let f = unsafe { std::fs::File::from_raw_fd(fd as i32) };
        if f.metadata()?.dev() != self.dev {
            return Err(io::Error::from_raw_os_error(libc::EXDEV));
        }
        Ok(f)
    }

    pub(crate) fn folder(&self, path: &Path) -> io::Result<Folder> {
        self.open(path, libc::O_RDONLY | libc::O_DIRECTORY).map(Folder)
    }

    /// A regular file of at most `max` bytes, to read. It is looked at before it is really opened:
    /// that alone can wait forever (a pipe), or do something (a device).
    pub(crate) fn file(&self, path: &Path, max: u64) -> io::Result<std::fs::File> {
        let found = self.open(path, libc::O_PATH)?;
        let m = found.metadata()?;
        if !m.is_file() || m.len() > max {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        std::fs::File::open(format!("/proc/self/fd/{}", found.as_raw_fd()))
    }
}

/// An open folder. What is reached through `at()` is in this folder, whatever happens to its path.
pub(crate) struct Folder(std::fs::File);

impl Folder {
    pub(crate) fn at(&self) -> PathBuf {
        PathBuf::from(format!("/proc/self/fd/{}", self.0.as_raw_fd()))
    }

    pub(crate) fn metadata(&self) -> io::Result<std::fs::Metadata> {
        self.0.metadata()
    }
}
