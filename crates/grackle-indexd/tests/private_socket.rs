//! The daemon itself, without root: `--no-watch`, one folder of made-up files, and a socket and a
//! saved index of its own (docs/protocol.md, "Running a test daemon"). It never touches the
//! installed service, and only stops the processes that it started.

use grackle_index::proto::{Progress, Request, Response};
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
        Daemon::start_as(dir, Command::new(env!("CARGO_BIN_EXE_grackle-indexd")))
    }

    /// As root, with only the capabilities that the systemd unit leaves it, and without those in
    /// `less`. What works for a root that may do everything can fail in the service.
    fn start_as_service(dir: &Path, less: &[&str]) -> Daemon {
        use std::os::unix::process::CommandExt;
        const NUMBERS: [(&str, i32); 5] =
            [("CAP_DAC_READ_SEARCH", 2), ("CAP_KILL", 5), ("CAP_SETGID", 6), ("CAP_SETUID", 7), ("CAP_SYS_ADMIN", 21)];
        let unit = include_str!("../../../packaging/grackle-indexd.service");
        let line = unit.lines().find_map(|l| l.strip_prefix("CapabilityBoundingSet=")).unwrap();
        let number = |name: &str| NUMBERS.iter().find(|n| n.0 == name).unwrap_or_else(|| panic!("{name}")).1;
        let keep: Vec<i32> = line.split_whitespace().filter(|c| !less.contains(c)).map(number).collect();
        let mut c = Command::new(env!("CARGO_BIN_EXE_grackle-indexd"));
        let limit = move || unsafe {
            for cap in (0..64).filter(|cap| !keep.contains(cap)) {
                libc::prctl(libc::PR_CAPBSET_DROP, cap, 0, 0, 0); // fails for numbers that don't exist
            }
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
            Ok(())
        };
        // SAFETY: only system calls, between fork and exec
        unsafe { c.pre_exec(limit) };
        Daemon::start_as(dir, c)
    }

    fn start_as(dir: &Path, mut command: Command) -> Daemon {
        let sock = dir.join("sock");
        let child = command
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

/// The reply to `line` as it was sent, and the names in it.
fn raw(mut s: &UnixStream, line: &str) -> (String, String) {
    s.write_all(format!("{line}\n").as_bytes()).unwrap();
    let mut reply = String::new();
    BufReader::new(s).read_line(&mut reply).unwrap();
    let r: Response = serde_json::from_str(&reply).unwrap();
    (reply, names(&r.hits.into_iter().map(|h| h.path).collect::<Vec<_>>()))
}

#[test]
fn case_and_regex_are_confirmed() {
    let f = Folder::new("matching", &["Alpha.txt", "alpha.md"]);
    let d = Daemon::start(&f.0);
    d.search("alpha");
    let s = UnixStream::connect(&d.sock).unwrap();
    // nothing about matching, unless it was asked for
    let (old, found) = raw(&s, r#"{"q":"alpha"}"#);
    assert_eq!(found, "alpha.md Alpha.txt");
    assert!(old.starts_with(r#"{"total":2,"bytes":17,"hits":[{"path":"#) && old.ends_with("}]}\n"), "{old}");
    assert_eq!(raw(&s, r#"{"q":"alpha","case":false,"regex":false,"diacritics":false,"path":false,"whole_words":false}"#).0, old);
    for (q, fields, names, echo) in [
        ("alpha", r#""case":true"#, "alpha.md", r#""case":true,"#),
        ("^a.*t$", r#""regex":true"#, "Alpha.txt", r#""regex":true,"#),
        ("^a", r#""regex":true,"case":true"#, "alpha.md", r#""case":true,"regex":true,"#),
        ("álpha", r#""case":false"#, "alpha.md Alpha.txt", ""),
        ("álpha", r#""diacritics":true"#, "", r#""diacritics":true,"#),
        ("files alpha.t", r#""path":true"#, "Alpha.txt", r#""path":true,"#),
        ("alp", r#""whole_words":true"#, "", r#""whole_words":true,"#),
        ("alpha", r#""whole_words":true,"path":true"#, "alpha.md Alpha.txt", r#""path":true,"whole_words":true,"#),
    ] {
        let (reply, found) = raw(&s, &format!(r#"{{"q":"{q}",{fields}}}"#));
        assert_eq!(found, names, "{q}");
        assert!(reply.contains(&format!(r#",{echo}"hits":["#)), "{reply}");
    }
    // errors too, or an invalid regex would look like an old daemon's; the connection stays usable
    for q in ["(", "[a", r"\\w{1000}"] {
        let r = ask(&s, &format!(r#"{{"q":"{q}","regex":true}}"#)).unwrap();
        let error = r.error.unwrap();
        assert!(error.starts_with("regex parse error") || error.contains("size limit"), "{error}");
        assert_eq!((r.match_case, r.match_regex, r.total), (false, true, 0));
    }
    let r = ask(&s, r#"{"q":"size:>lots"}"#).unwrap();
    assert!(r.error.is_some() && !r.match_case && !r.match_regex);
    assert_eq!(raw(&s, r#"{"q":"alpha"}"#).0, old);
}

/// Neither the result kept for paging nor the user's last search may answer for another way to match.
#[test]
fn case_and_regex_get_their_own_results() {
    // enough others that the last search is used at all
    let mut files: Vec<String> = (0..40).map(|i| format!("other-{i}")).collect();
    files.extend(["Leaf(b)c", "leaf(b)c", "leafbc", "Leafbc", "léaf(b)c", "xleaf(b)c"].map(String::from));
    let f = Folder::new("toggle", &files.iter().map(String::as_str).collect::<Vec<_>>());
    let d = Daemon::start(&f.0);
    d.search("leaf");
    let modes = ["", r#","case":true"#, r#","regex":true"#, r#","case":true,"regex":true"#, r#","diacritics":true"#, r#","path":true"#, r#","whole_words":true"#];
    let all = "Leaf(b)c leaf(b)c léaf(b)c xleaf(b)c";
    let expected = [
        all,
        "leaf(b)c léaf(b)c xleaf(b)c",
        "Leafbc leafbc",
        "leafbc",
        "Leaf(b)c leaf(b)c xleaf(b)c",
        all,
        "Leaf(b)c leaf(b)c léaf(b)c",
    ];
    let sorted = |names: String| {
        let mut v: Vec<_> = names.split(' ').collect();
        v.sort();
        v.join(" ")
    };
    for (from, _) in modes.iter().enumerate() {
        for (to, _) in modes.iter().enumerate() {
            // paging, on one connection
            let s = UnixStream::connect(&d.sock).unwrap();
            for (mode, more) in [(from, ""), (to, r#","more":true"#), (from, r#","more":true"#)] {
                let (_, found) = raw(&s, &format!(r#"{{"q":"leaf(b)"{}{more}}}"#, modes[mode]));
                assert_eq!(sorted(found), expected[mode], "{from} {to} {mode}");
            }
            // typing on, on a new one
            raw(&s, &format!(r#"{{"q":"leaf(b)"{}}}"#, modes[from]));
            let s = UnixStream::connect(&d.sock).unwrap();
            let (_, found) = raw(&s, &format!(r#"{{"q":"leaf(b)c"{}}}"#, modes[to]));
            assert_eq!(sorted(found), expected[to], "typing, {from} {to}");
        }
    }
}

/// Also in the results that are kept, for paging and for typing on.
#[test]
fn hidden_files_are_left_out_when_asked() {
    // enough others that the last search is used at all
    let mut files: Vec<String> = (0..40).map(|i| format!("other-{i}")).collect();
    files.extend(["leafy", ".leafy"].map(String::from));
    let f = Folder::new("hidden", &files.iter().map(String::as_str).collect::<Vec<_>>());
    std::fs::create_dir(f.0.join("files/.d")).unwrap();
    std::fs::write(f.0.join("files/.d/leafy.txt"), "x").unwrap();
    let d = Daemon::start(&f.0);
    d.search("leaf");
    let modes = [("", ".leafy leafy leafy.txt"), (r#","skip_hidden":true"#, "leafy")];
    for (from, to) in [(0, 1), (1, 0)] {
        let s = UnixStream::connect(&d.sock).unwrap();
        for (mode, more) in [(from, ""), (to, r#","more":true"#), (from, r#","more":true"#)] {
            let (reply, found) = raw(&s, &format!(r#"{{"q":"leaf"{}{more}}}"#, modes[mode].0));
            assert_eq!(found, modes[mode].1);
            assert_eq!(reply.contains(r#","skip_hidden":true,"hits":["#), mode == 1, "{reply}");
        }
        raw(&s, &format!(r#"{{"q":"leaf"{}}}"#, modes[from].0));
        let s = UnixStream::connect(&d.sock).unwrap();
        assert_eq!(raw(&s, &format!(r#"{{"q":"leafy"{}}}"#, modes[to].0)).1, modes[to].1, "typing");
    }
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

/// The daemon has both halves, so they can be alternatives.
#[test]
fn content_combines_with_names() {
    let f = Folder::new("combine", &["report.txt", "x-ray.txt", "other.txt"]);
    std::fs::write(f.0.join("files/other.txt"), "an X in it").unwrap();
    std::fs::write(f.0.join("files/report.txt"), "").unwrap();
    std::fs::write(f.0.join("files/x-ray.txt"), "").unwrap();
    let d = Daemon::start(&f.0);
    let names = |q: &str| names(&d.search(q));
    assert_eq!(names("report|content:x"), "other.txt report.txt");
    assert_eq!(names("!<report|content:x> file:"), "x-ray.txt");
    assert_eq!(names("content:x"), "other.txt");
    assert_eq!(names("case:content:x"), "");
}

/// Files that take long to read, and take up no room.
fn slow_files(f: &Folder) {
    for i in 0..3000 {
        let file = std::fs::File::create(f.0.join(format!("files/{i}.img"))).unwrap();
        file.set_len(60 << 20).unwrap();
    }
}

/// The value of a line in the status of a process.
fn status(pid: u32, key: &str) -> Option<String> {
    let text = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
    let line = text.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix(':'))?;
    Some(line.split_whitespace().collect::<Vec<_>>().join(" "))
}

impl Daemon {
    fn helpers(&self) -> Vec<u32> {
        let me = self.child.id().to_string();
        let pids = std::fs::read_dir("/proc").unwrap().filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok());
        pids.filter(|&p| status(p, "PPid").as_deref() == Some(&me)).collect()
    }

    /// Wait until there are helpers, or none.
    fn wait_for_helpers(&self, some: bool) -> Vec<u32> {
        let start = Instant::now();
        loop {
            let pids = self.helpers();
            // it becomes the user a moment after it starts, and seccomp comes last
            let ready = pids.iter().all(|&p| status(p, "Seccomp").as_deref() == Some("2"));
            if pids.is_empty() != some && ready {
                return pids;
            }
            assert!(start.elapsed() < Duration::from_secs(5), "helpers: {pids:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

#[test]
fn cancelling_stops_the_helper() {
    let f = Folder::new("cancel", &["alpha.txt"]);
    slow_files(&f);
    let d = Daemon::start(&f.0);
    d.search("alpha");
    assert_eq!(d.helpers(), [0; 0], "no helper without content:");
    let search = || {
        let mut s = UnixStream::connect(&d.sock).unwrap();
        s.write_all(b"{\"q\":\"content:nowhere\"}\n").unwrap();
        (s, d.wait_for_helpers(true)[0])
    };
    let (s, _) = search();
    drop(s);
    d.wait_for_helpers(false);

    // its user can stop it, but not make the daemon keep it
    let (s, pid) = search();
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGSTOP) }, 0);
    drop(s);
    d.wait_for_helpers(false);

    // nor make a search that broke off look complete
    let (s, pid) = search();
    assert_eq!(unsafe { libc::kill(pid as i32, libc::SIGKILL) }, 0);
    let mut reply = String::new();
    BufReader::new(&s).read_line(&mut reply).unwrap();
    assert!(reply.contains("can't look into files"), "{reply}");
    assert_eq!(d.search("alpha").len(), 1);
}

#[test]
fn progress_only_when_asked_for() {
    let f = Folder::new("progress", &["alpha.txt"]);
    slow_files(&f);
    let d = Daemon::start(&f.0);
    d.search("alpha");
    let s = UnixStream::connect(&d.sock).unwrap();
    (&s).write_all(b"{\"q\":\"content:nowhere\",\"progress\":true}\n").unwrap();
    let mut lines = BufReader::new(&s).lines();
    let parts: Vec<f32> = (0..4).map(|_| serde_json::from_str::<Progress>(&lines.next().unwrap().unwrap()).unwrap().progress).collect();
    assert!(parts.is_sorted() && parts[0] < parts[3] && parts[0] >= 0. && parts[3] <= 1., "{parts:?}");
    drop(lines);
    drop(s);

    let mut s = UnixStream::connect(&d.sock).unwrap();
    s.set_read_timeout(Some(Duration::from_millis(500))).unwrap();
    s.write_all(b"{\"q\":\"content:nowhere\"}\n").unwrap();
    assert!(BufReader::new(&s).read_line(&mut String::new()).is_err(), "nothing yet");
}

/// The tests below need several users. They run once more as root of a user namespace, where this
/// user's subordinate uids are the others. Returns whether this is that run.
fn in_namespace(test: &str) -> bool {
    if std::env::var_os("GRACKLE_TEST_NAMESPACE").is_some() {
        return true;
    }
    let unshare = |program: &std::ffi::OsStr, args: &[&str]| {
        let mut c = Command::new("unshare");
        c.args(["--user", "--map-root-user", "--map-auto", "--"]).arg(program).args(args).env("GRACKLE_TEST_NAMESPACE", "1");
        c.output()
    };
    if !unshare("true".as_ref(), &[]).is_ok_and(|o| o.status.success()) {
        eprintln!("skipping {test}: no user namespace with several users here");
        return false;
    }
    let out = unshare(std::env::current_exe().unwrap().as_os_str(), &["--exact", test, "--nocapture"]).unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    false
}

const USER: u32 = 1234;
const GROUPS: [u32; 3] = [7, 2000, 3000];

/// A connection from another user: the kernel notes who a thread is when it connects. The raw calls
/// change this thread alone, unlike those of the C library.
fn connect_as_user(sock: &Path) -> UnixStream {
    std::thread::scope(|s| {
        let connect = || unsafe {
            assert_eq!(libc::syscall(libc::SYS_setgroups, GROUPS.len(), GROUPS.as_ptr()), 0);
            assert_eq!(libc::syscall(libc::SYS_setresgid, USER, USER, USER), 0);
            assert_eq!(libc::syscall(libc::SYS_setresuid, USER, USER, USER), 0);
            let stream = UnixStream::connect(sock).unwrap();
            stream.set_read_timeout(Some(Duration::from_secs(20))).unwrap(); // a failure, not a hang
            stream
        };
        s.spawn(connect).join().unwrap()
    })
}

fn names(paths: &[String]) -> String {
    paths.iter().map(|p| p.rsplit('/').next().unwrap()).collect::<Vec<_>>().join(" ")
}

/// The helper isn't root's, so root alone doesn't give the daemon the right to end it. The service
/// once waited for it for good, after every search.
#[test]
fn the_service_can_end_helpers_of_others() {
    if !in_namespace("the_service_can_end_helpers_of_others") {
        return;
    }
    let f = Folder::new("service", &["alpha.txt"]);
    // more searches than a user can have at once, so none of them may leave anything behind
    let search = |d: &Daemon| {
        for _ in 0..3 {
            let r = ask(&connect_as_user(&d.sock), r#"{"q":"content:alpha"}"#).expect("an answer in time");
            assert_eq!((r.error, r.total), (None, 1));
        }
        d.wait_for_helpers(false);
    };
    // with the unit of an older version there is no CAP_KILL; the helper then ends by itself
    let d = Daemon::start_as_service(&f.0, &["CAP_KILL"]);
    d.search("alpha");
    search(&d);
    d.stop();

    slow_files(&f);
    let d = Daemon::start_as_service(&f.0, &[]);
    while d.search("2999.img").is_empty() {
        std::thread::sleep(Duration::from_millis(20));
    }
    for signal in [0, libc::SIGSTOP, 0] {
        let mut s = connect_as_user(&d.sock);
        s.write_all(b"{\"q\":\"content:nowhere\"}\n").unwrap();
        let pid = d.wait_for_helpers(true)[0];
        assert_eq!(unsafe { libc::kill(pid as i32, signal) }, 0);
        drop(s);
        d.wait_for_helpers(false);
    }
    let r = ask(&connect_as_user(&d.sock), r#"{"q":"ext:txt content:alpha"}"#).expect("an answer in time");
    assert_eq!((r.error, r.total), (None, 1));
}

#[test]
fn the_helper_is_the_caller() {
    if !in_namespace("the_helper_is_the_caller") {
        return;
    }
    let f = Folder::new("caller", &["alpha.txt"]);
    slow_files(&f);
    let d = Daemon::start_as_service(&f.0, &[]);
    d.search("alpha");
    let mut s = connect_as_user(&d.sock);
    s.write_all(b"{\"q\":\"content:nowhere\"}\n").unwrap();
    let pid = d.wait_for_helpers(true)[0];
    let is = |key: &str| status(pid, key).unwrap();
    assert_eq!(status(d.child.id(), "Uid").unwrap(), "0 0 0 0");
    // real, effective, saved, and for files
    assert_eq!(is("Uid"), std::array::from_fn::<_, 4, _>(|_| USER.to_string()).join(" "));
    assert_eq!(is("Gid"), is("Uid"));
    assert_eq!(is("Groups"), "7 2000 3000");
    for caps in ["CapInh", "CapPrm", "CapEff", "CapAmb"] {
        assert_eq!(is(caps), "0000000000000000", "{caps}");
    }
    assert_eq!((is("NoNewPrivs"), is("Seccomp")), ("1".into(), "2".into()));
    // who searches for what is nobody else's business
    let line = std::fs::read(format!("/proc/{pid}/cmdline")).unwrap();
    assert_eq!(line, b"grackle-indexd\0--read-files\0");
}

/// Nothing that only root can read matches, whichever way it is asked.
#[test]
fn root_only_files_never_match() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    if !in_namespace("root_only_files_never_match") {
        return;
    }
    let f = Folder::new("rootonly", &["open.txt", "secret.txt", "swapped.txt", "borrowed.txt", "group.txt", "sub-file.txt"]);
    let file = |name: &str| f.0.join("files").join(name);
    let mode = |p: &Path, mode: u32| std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)).unwrap();
    std::fs::create_dir(file("sub")).unwrap();
    std::fs::rename(file("sub-file.txt"), file("sub/inner.txt")).unwrap();
    for name in ["open.txt", "secret.txt", "swapped.txt", "borrowed.txt", "group.txt", "sub/inner.txt"] {
        std::fs::write(file(name), "needle").unwrap();
    }
    mode(&file("secret.txt"), 0o600);
    // one that only a supplementary group gives access to
    mode(&file("group.txt"), 0o640);
    std::os::unix::fs::chown(file("group.txt"), Some(0), Some(GROUPS[1])).unwrap();
    let d = Daemon::start_as_service(&f.0, &[]);
    d.search("open");
    let as_user = |q: &str| {
        let r = ask(&connect_as_user(&d.sock), &serde_json::to_string(&query(q)).unwrap()).unwrap();
        assert_eq!(r.error, None);
        names(&r.hits.into_iter().map(|h| h.path).collect::<Vec<_>>())
    };
    assert_eq!(as_user("content:needle"), "borrowed.txt group.txt inner.txt open.txt swapped.txt");

    // the daemon doesn't watch here, so it still names the files as they were
    let private = f.0.join("private");
    std::fs::create_dir(&private).unwrap();
    std::fs::write(private.join("inner.txt"), "needle").unwrap();
    mode(&private, 0o700);
    std::fs::remove_file(file("swapped.txt")).unwrap();
    symlink(file("secret.txt"), file("swapped.txt")).unwrap();
    std::fs::remove_file(file("borrowed.txt")).unwrap();
    symlink(file("open.txt"), file("borrowed.txt")).unwrap();
    std::fs::remove_dir_all(file("sub")).unwrap();
    symlink(&private, file("sub")).unwrap();
    assert_eq!(as_user("content:needle"), "group.txt open.txt");
    // that the text isn't in it would tell something too
    assert_eq!(as_user("file: !content:absent"), "group.txt open.txt");
    assert_eq!(as_user("secret|content:needle"), "group.txt open.txt secret.txt", "by its name");
    // root itself may read the file, so it is the helper's rights that stopped it. Links aren't
    // followed for root either
    assert_eq!(names(&d.search("content:needle")), "group.txt open.txt secret.txt");
}

/// A user makes links to folders that they can't read. Nothing they can ask tells more than the disk
/// does: not what is in there, and where the way there is closed, not even that it exists.
#[test]
fn links_open_no_folders() {
    use std::os::unix::fs::{PermissionsExt, chown, symlink};
    if !in_namespace("links_open_no_folders") {
        return;
    }
    let f = Folder::new("links", &[]);
    let dir = f.0.join("files");
    let at = |path: &str| dir.join(path);
    let mode = |path: &str, mode: u32| std::fs::set_permissions(at(path), std::fs::Permissions::from_mode(mode)).unwrap();
    for folder in ["mine", "open/inside", "locked/deep", "vault/hidden/deep", "other", "bare"] {
        std::fs::create_dir_all(at(folder)).unwrap();
    }
    for file in ["open/inside/treasure-0", "locked/treasure-1", "locked/deep/treasure-2", "vault/hidden/treasure-3", "vault/hidden/deep/treasure-4"] {
        std::fs::write(at(file), "treasure").unwrap();
    }
    for (target, link) in [
        ("open", "mine/to-open"),
        ("locked", "mine/to-locked"),
        ("locked/deep", "mine/to-deep"),
        ("vault/hidden", "mine/to-hidden"),
        ("vault/absent", "mine/to-absent"), // as long as the one before
        ("vault/hidden/../../open", "mine/by-hidden"),
        ("vault/absent/../../open", "mine/by-absent"),
        ("mine/to-hidden", "mine/to-to-hidden"),
        ("mine/to-hidden/deep", "mine/to-hidden-deep"),
        ("vault/way", "mine/to-way"),
        ("bare", "mine/to-bare"),
        ("open", "vault/way"),
        ("open", "other/to-open"),
    ] {
        symlink(at(target), at(link)).unwrap();
    }
    chown(at("mine"), Some(USER), Some(USER)).unwrap();
    // closed itself; closed above; a folder whose names can't be listed
    for folder in ["locked", "vault", "bare"] {
        mode(folder, 0o700);
    }
    mode("other", 0o711);

    let d = Daemon::start_as_service(&f.0, &[]);
    d.search("open");
    let root = dir.to_str().unwrap();
    let ask_as_user = |q: &str, sort: &str| {
        let line = serde_json::json!({"q": q.replace('~', root), "sort": sort, "folders_first": true, "limit": 100}).to_string();
        let r = ask(&connect_as_user(&d.sock), &line).unwrap();
        assert_eq!(r.error, None, "{q}");
        assert_eq!(r.total, r.hits.len(), "{q}: the total tells of hidden ones");
        r
    };
    let paths = |q: &str| {
        let mut v: Vec<_> = ask_as_user(q, "name").hits.into_iter().map(|h| h.path.replace(root, "~")).collect();
        v.sort();
        v.join(" ")
    };
    // root sees them, so they are in the index
    assert_eq!(d.search("treasure").len(), 5);
    for q in ["treasure", "content:treasure", "file: treasure", "regex:treasure-[0-9]", "~/ treasure"] {
        assert_eq!(paths(q), "~/open/inside/treasure-0", "{q}");
    }
    for fields in [r#""case":true"#, r#""regex":true"#, r#""case":true,"regex":true"#, r#""diacritics":true"#, r#""path":true"#, r#""whole_words":true"#] {
        for q in ["treasure", "/treasure", "content:treasure"] {
            let r = ask(&connect_as_user(&d.sock), &format!(r#"{{"q":"{q}",{fields}}}"#)).unwrap();
            // from the root there is no /treasure
            let from_root = q == "/treasure" && !r.match_regex;
            assert_eq!((r.error, r.total), (None, usize::from(!from_root)), "{q} {fields}");
        }
    }
    // by the link, by where it leads, and both, as the window asks
    for (link, target) in [
        ("to-locked", "locked"),
        ("to-deep", "locked/deep"),
        ("to-hidden", "vault/hidden"),
        ("to-to-hidden", "vault/hidden"),
        ("to-hidden-deep", "vault/hidden/deep"),
        ("to-bare", "bare"),
    ] {
        for q in [
            format!("~/mine/{link}/"),
            format!("mine/{link}/"),
            format!("mine/{link} treasure"),
            format!("*/{link}/* content:treasure"),
            format!("~/{target}/"),
            format!("<\"path:~/mine/{link}/\"|\"path:~/{target}/\">"),
            format!("under:~/mine/{link}"),
            format!("under:~/{target}"),
            format!("parent:~/mine/{link}"),
            format!("parent:~/{target}"),
        ] {
            let r = ask_as_user(&q, "name");
            assert_eq!((r.total, r.bytes), (0, 0), "{q}");
        }
    }
    // what can be read is still found
    assert_eq!(paths("under:~/open treasure"), "~/open/inside/treasure-0");
    for q in ["~/mine/to-open/ treasure", "under:~/mine/to-open treasure", "parent:~/mine/to-open/inside"] {
        assert_eq!(paths(q), "~/mine/to-open/inside/treasure-0", "{q}");
    }
    for q in ["~/mine/by-hidden/", "~/mine/by-absent/", "~/mine/to-hidden/../../open/", "~/mine/to-way/", "under:~/vault/way", "~/other/to-open/"] {
        assert_eq!(paths(q), "", "{q}");
    }
    assert_eq!(paths("mine/to-open/ treasure"), "~/mine/to-open/inside/treasure-0");
    assert_eq!(paths("mine/to-open/ content:treasure"), "~/mine/to-open/inside/treasure-0");
    for q in ["mine/by-hidden/", "mine/by-absent/", "mine/to-way/", "other/to-open/", "vault/way/", "path:way treasure"] {
        assert_eq!(paths(q), "", "{q}");
    }
    // `ls` shows that these are folders, but not where they are closed above
    assert_eq!(paths("folder: under:~/mine"), "~/mine/to-bare ~/mine/to-locked ~/mine/to-open");
    // hidden and absent give the same answer, whatever is asked
    for (hidden, absent) in [("to-hidden", "to-absent"), ("by-hidden", "by-absent")] {
        for filter in ["", "folder:", "file:", "empty:", "!empty:", "size:>0", "size:<9999", "dm:today", "dc:today", "da:today"] {
            let hit = |name: &str| {
                let r = ask_as_user(&format!("{filter} under:~/mine {name}"), "mtime");
                let h: Vec<_> = r.hits.iter().filter(|h| h.path.ends_with(&format!("/{name}"))).map(|h| (h.dir, h.size)).collect();
                assert!(h.iter().all(|h| !h.0), "{filter} {name}");
                (h, r.bytes)
            };
            assert_eq!(hit(hidden), hit(absent), "{filter}");
        }
    }
    // a link in a closed folder is no way either, and one in a folder that can't be listed has no name
    assert_eq!(paths("to-way folder:"), "");
    assert_eq!(paths("under:~/other"), "");
    // not even that nothing is in there
    assert_eq!(paths("empty:"), "");
    assert_eq!(names(&d.search("empty: bare")), "bare to-bare", "root may know");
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
