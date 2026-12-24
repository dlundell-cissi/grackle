//! The daemon itself, without root: `--no-watch`, one folder of made-up files, and a socket and a
//! saved index of its own (docs/protocol.md, "Running a test daemon"). It never touches the
//! installed service, and only stops the processes that it started.

use grackle_index::proto::{Request, Response};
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
    fn start(dir: &Path) -> Daemon {
        let sock = dir.join("sock");
        let child = Command::new(env!("CARGO_BIN_EXE_grackle-indexd"))
            .arg("--no-watch")
            .env("GRACKLE_ROOT", dir.join("files"))
            .env("GRACKLE_SOCK", &sock)
            .env("GRACKLE_STATE", dir.join("index.bin"))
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
    let d = Daemon::start(&f.0);
    assert_eq!(d.search("alpha").len(), 1);
    let s = UnixStream::connect(&d.sock).unwrap();
    assert!(ask(&s, "{").unwrap().error.unwrap().starts_with("bad request:"));
    assert!(ask(&s, r#"{"q":"size:>lots"}"#).unwrap().error.unwrap().contains("lots"));
    assert_eq!(ask(&s, r#"{"q":"alpha"}"#).unwrap().total, 1);
}

/// Each of these ended the daemon, or left it with fewer connections to give.
#[test]
fn hostile_queries_are_only_errors() {
    let f = Folder::new("hostile", &["alpha.txt"]);
    let d = Daemon::start(&f.0);
    d.search("alpha");
    for q in ["<".repeat(20_000), "<".repeat(5_000), "dm:262142-12-31".into(), r"regex:\w{100} ".repeat(500)] {
        for _ in 0..40 {
            let s = UnixStream::connect(&d.sock).unwrap();
            let r = ask(&s, &serde_json::to_string(&query(&q)).unwrap()).expect("an answer");
            assert!(r.error.is_some());
        }
    }
    assert_eq!(d.search("alpha").len(), 1);
}

/// The indexed file has become a pipe that nobody writes into.
#[test]
fn a_pipe_doesnt_hold_up_the_daemon() {
    let f = Folder::new("pipe", &["alpha.txt", "beta.txt"]);
    let d = Daemon::start(&f.0);
    d.search("alpha");
    let path = f.0.join("files/alpha.txt");
    std::fs::remove_file(&path).unwrap();
    let c = std::ffi::CString::new(path.to_str().unwrap()).unwrap();
    assert_eq!(unsafe { libc::mkfifo(c.as_ptr(), 0o644) }, 0);
    assert_eq!(d.search("content:txt").len(), 1, "beta.txt");
    d.stop();
}

/// More hits than are written at a time, and than fit in the socket: whole, in order, and not in
/// the way of others while they aren't read.
#[test]
fn long_replies_are_written_in_parts() {
    let names: Vec<String> = (0..5_000).map(|i| format!("leaf-{i:04}")).collect();
    let f = Folder::new("long", &names.iter().map(String::as_str).collect::<Vec<_>>());
    let d = Daemon::start(&f.0);
    d.search("leaf-0000");
    let mut s = UnixStream::connect(&d.sock).unwrap();
    s.write_all(b"{\"q\":\"leaf-\"}\n").unwrap();
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(d.search("leaf-0001").len(), 1);
    let mut reply = String::new();
    BufReader::new(&s).read_line(&mut reply).unwrap();
    let r: Response = serde_json::from_str(&reply).unwrap();
    assert_eq!((r.total, r.bytes), (5_000, 45_000));
    assert!(r.hits.iter().map(|h| h.path.rsplit('/').next().unwrap()).eq(&names));
    let page = ask(&s, r#"{"q":"leaf-","offset":4998,"limit":10,"more":true}"#).unwrap();
    assert_eq!((page.total, page.hits.len()), (5_000, 2));
    assert_eq!(ask(&s, r#"{"q":"leaf-","offset":9999,"more":true}"#).unwrap().hits.len(), 0);
}

#[test]
fn one_user_gets_32_connections() {
    let f = Folder::new("limit", &["alpha.txt"]);
    let d = Daemon::start(&f.0);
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
    let d = Daemon::start(&f.0);
    assert_eq!(d.search("before").len(), 1);
    d.stop();
    assert!(std::fs::read(f.0.join("index.bin")).unwrap().starts_with(b"GRCKIDX\0"));

    std::fs::write(f.0.join("files/after.txt"), "").unwrap();
    let d = Daemon::start(&f.0);
    let start = Instant::now();
    while d.search("after").is_empty() {
        assert!(start.elapsed() < Duration::from_secs(20), "the rescan finds it");
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(d.search("before").len(), 1);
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
