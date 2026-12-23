//! The daemon itself, without root: `--no-watch`, one folder of made-up files, and a socket and a
//! saved index of its own (docs/protocol.md, "Running a test daemon"). It never touches the
//! installed service, and only stops the processes that it started.

use grackle_index::proto::{Request, Response, ShareState};
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str, files: &[&str]) -> Folder {
        let dir = std::env::temp_dir().join(format!("grackle-indexd-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("files")).unwrap();
        for f in files {
            std::fs::write(dir.join("files").join(f), f).unwrap();
        }
        Folder(dir)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Daemon {
    child: Child,
    sock: PathBuf,
}

impl Daemon {
    fn start(dir: &Path, env: &[(&str, &Path)]) -> Daemon {
        let sock = dir.join("sock");
        let child = Command::new(env!("CARGO_BIN_EXE_grackle-indexd"))
            .arg("--no-watch")
            .env("GRACKLE_ROOT", dir.join("files"))
            .env("GRACKLE_SOCK", &sock)
            .env("GRACKLE_STATE", dir.join("index.bin"))
            .envs(env.iter().copied())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        Daemon { child, sock }
    }

    /// The paths of `q`'s hits, once there is an index.
    fn search(&self, q: &str) -> Vec<String> {
        let start = Instant::now();
        loop {
            let resp = UnixStream::connect(&self.sock)
                .ok()
                .and_then(|s| ask(&s, &serde_json::to_string(&query(q)).unwrap()));
            match resp {
                Some(r) if !r.indexing => {
                    assert_eq!(r.error, None);
                    return r.hits.into_iter().map(|h| h.path).collect();
                }
                _ if start.elapsed() > Duration::from_secs(20) => panic!("no answer to {q}"),
                _ => std::thread::sleep(Duration::from_millis(20)),
            }
        }
    }

    /// As systemd does it, which saves the index.
    fn stop(mut self) {
        unsafe { libc::kill(self.child.id() as i32, libc::SIGTERM) };
        self.child.wait().unwrap();
    }
}

impl Drop for Daemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn query(q: &str) -> Request {
    Request {
        q: q.into(),
        limit: Some(100),
        ..Default::default()
    }
}

/// None if the daemon hung up.
fn ask(mut s: &UnixStream, line: &str) -> Option<Response> {
    s.write_all(format!("{line}\n").as_bytes()).ok()?;
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).ok()?;
    serde_json::from_str(&reply).ok()
}

#[test]
fn a_connection_outlives_bad_requests() {
    let f = Folder::new("errors", &["alpha.txt"]);
    let d = Daemon::start(&f.0, &[]);
    assert_eq!(d.search("alpha").len(), 1);
    let s = UnixStream::connect(&d.sock).unwrap();
    assert!(ask(&s, "{").unwrap().error.unwrap().starts_with("bad request:"));
    assert!(ask(&s, r#"{"q":"size:>lots"}"#).unwrap().error.unwrap().contains("lots"));
    assert_eq!(ask(&s, r#"{"q":"alpha"}"#).unwrap().total, 1);
}

#[test]
fn one_user_gets_32_connections() {
    let f = Folder::new("limit", &["alpha.txt"]);
    let d = Daemon::start(&f.0, &[]);
    d.search("alpha");
    // the connections of `search` are closed, but the daemon may still be counting the last one
    std::thread::sleep(Duration::from_millis(200));
    let open: Vec<_> = (0..32).map(|_| UnixStream::connect(&d.sock).unwrap()).collect();
    assert!(open.iter().all(|s| ask(s, r#"{"q":"alpha"}"#).is_some()));
    let over = UnixStream::connect(&d.sock).unwrap();
    assert!(ask(&over, r#"{"q":"alpha"}"#).is_none(), "the 33rd is hung up on");
}

#[test]
fn a_restart_has_the_saved_index_and_the_new_files() {
    let f = Folder::new("restart", &["before.txt"]);
    let d = Daemon::start(&f.0, &[]);
    assert_eq!(d.search("before").len(), 1);
    d.stop();
    assert!(std::fs::read(f.0.join("index.bin")).unwrap().starts_with(b"GRCKIDX\0"));

    std::fs::write(f.0.join("files/after.txt"), "").unwrap();
    let d = Daemon::start(&f.0, &[]);
    let start = Instant::now();
    while d.search("after").is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20), "the rescan finds it");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(d.search("before").len(), 1);
}

#[test]
fn shares_opt_in_with_our_own_option() {
    let f = Folder::new("shares", &["alpha.txt"]);
    let fstab = f.0.join("fstab");
    std::fs::write(
        &fstab,
        "//nas/ours /nonexistent/ours cifs x-grackle 0 0\n//nas/theirs /nonexistent/theirs cifs x-kestrel 0 0\n",
    )
    .unwrap();
    let d = Daemon::start(&f.0, &[("GRACKLE_FSTAB", &fstab)]);
    d.search("alpha");
    let resp = ask(&UnixStream::connect(&d.sock).unwrap(), r#"{"q":"","shares":true}"#).unwrap();
    let paths: Vec<_> = resp.shares.iter().map(|s| s.path.as_str()).collect();
    assert_eq!(paths, ["/nonexistent/ours"]);
    assert!(matches!(resp.shares[0].state, ShareState::Waiting | ShareState::Offline));
}

#[test]
fn unknown_options_start_nothing() {
    let f = Folder::new("options", &["alpha.txt"]);
    let sock = f.0.join("sock");
    let mut child = Command::new(env!("CARGO_BIN_EXE_grackle-indexd"))
        .args(["--no-watch", "--add-share"])
        .env("GRACKLE_ROOT", f.0.join("files"))
        .env("GRACKLE_SOCK", &sock)
        .env("GRACKLE_STATE", f.0.join("index.bin"))
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let status = loop {
        match child.try_wait().unwrap() {
            Some(status) => break Some(status),
            None if start.elapsed() > Duration::from_secs(5) => break None,
            None => std::thread::sleep(Duration::from_millis(20)),
        }
    };
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(status.and_then(|s| s.code()), Some(2));
    assert!(!sock.exists());
}
