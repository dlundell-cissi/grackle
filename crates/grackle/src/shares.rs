//! Network shares, which can keep whoever looks at them waiting for good.

use std::os::unix::ffi::OsStringExt;
use std::path::{Component, Path, PathBuf};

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
    use std::os::unix::fs::symlink;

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
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
