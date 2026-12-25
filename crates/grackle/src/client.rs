//! Blocking grackle-indexd client (see docs/protocol.md). Call it from the background executor.

use crate::{links, units};
use grackle_index::proto::{self, Request, Response, socket_path};
use std::io::{self, BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone, PartialEq)]
pub enum Error {
    /// The daemon isn't reachable, or hung up: retry with a delay.
    Down,
    /// The first scan is still running: retry in a second or two.
    Indexing,
    /// The query didn't parse. Normal while typing.
    Query(String),
}

/// Lets the UI thread abandon a search that a background thread is blocked on. Hanging up is the
/// protocol's only way to cancel.
#[derive(Clone, Default)]
pub struct Cancel(Arc<Mutex<CancelState>>);

#[derive(Default)]
struct CancelState {
    cancelled: bool,
    stream: Option<UnixStream>,
}

impl Cancel {
    pub fn cancel(&self) {
        let mut s = self.0.lock().unwrap();
        s.cancelled = true;
        if let Some(stream) = s.stream.take() {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    /// Register the stream to hang up on; false if cancelled before the connection was made.
    fn arm(&self, stream: UnixStream) -> bool {
        let mut s = self.0.lock().unwrap();
        s.stream = Some(stream);
        !s.cancelled
    }
}

/// How much of the files a running `content:` search has read, for the UI thread to look at.
#[derive(Clone, Default)]
pub struct Progress(Arc<Mutex<Option<f32>>>);

impl Progress {
    /// 0 to 1. None until the daemon has told.
    pub fn get(&self) -> Option<f32> {
        *self.0.lock().unwrap()
    }

    pub fn set(&self, part: f32) {
        *self.0.lock().unwrap() = Some(part.clamp(0., 1.));
    }
}

const OLD_DAEMON: &str = "The search service is too old to match case or regex. Install the new one";
/// Nothing found is wrong then, so this is no error.
pub const FINDS_EXACT_ACCENTS: &str = "The search service is too old to ignore diacritics. Install the new one";

pub struct Conn(BufReader<UnixStream>);

impl Conn {
    /// Run `req` on a connection of its own, so it never queues behind a slower search. The
    /// connection comes back with the answer: the daemon keeps the result on it for paging.
    pub fn search(req: &Request, cancel: &Cancel, progress: &Progress) -> Result<(Conn, Response), Error> {
        Self::search_at(socket_path().as_ref(), req, cancel, progress)
    }

    fn search_at(socket: &Path, req: &Request, cancel: &Cancel, progress: &Progress) -> Result<(Conn, Response), Error> {
        let stream = UnixStream::connect(socket).map_err(|_| Error::Down)?;
        if !cancel.arm(stream.try_clone().map_err(|_| Error::Down)?) {
            return Err(Error::Down);
        }
        let mut conn = Conn(BufReader::new(stream));
        let resp = conn.ask(req, progress)?;
        Ok((conn, resp))
    }

    /// Sizes in `req` are decimal, and `req` stays as it was typed; only what is sent has them in
    /// bytes. Files behind a linked folder come back with the path that was typed. After
    /// `Error::Down`, drop the connection.
    pub fn ask(&mut self, req: &Request, progress: &Progress) -> Result<Response, Error> {
        let (q, links) = links::add_real_paths(&units::sizes_to_bytes(&req.q), req.match_regex);
        let req = Request {
            q,
            progress: true,
            ..req.clone()
        };
        let mut reply = self.round_trip(&req).map_err(|_| Error::Down)?;
        // an older daemon sends none
        while let Ok(p) = serde_json::from_slice::<proto::Progress>(&reply) {
            progress.set(p.progress);
            reply = self.read_line().map_err(|_| Error::Down)?;
        }
        let mut resp: Response = serde_json::from_slice(&reply).map_err(|e| Error::Query(format!("Unexpected answer from the search service: {e}")))?;
        // `error` is set while indexing too, so this check comes first
        if resp.indexing {
            return Err(Error::Indexing);
        }
        match resp.error {
            Some(e) => Err(Error::Query(e)),
            // it ignored them, so these are the hits of another search
            None if (resp.match_case, resp.match_regex) != (req.match_case, req.match_regex) => Err(Error::Query(OLD_DAEMON.into())),
            None => {
                resp.hits.iter_mut().for_each(|h| links.as_typed(&mut h.path));
                Ok(resp)
            }
        }
    }

    fn round_trip(&mut self, req: &Request) -> io::Result<Vec<u8>> {
        let mut line = serde_json::to_vec(req)?;
        line.push(b'\n');
        self.0.get_mut().write_all(&line)?;
        self.read_line()
    }

    fn read_line(&mut self) -> io::Result<Vec<u8>> {
        let mut reply = Vec::new();
        self.0.read_until(b'\n', &mut reply)?;
        // no newline: the daemon went away before or partway through the answer
        if reply.last() != Some(&b'\n') {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        Ok(reply)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use grackle_index::Sort;
    use std::path::PathBuf;
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    #[test]
    fn sends_sizes_in_bytes() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        let daemon = std::thread::spawn(move || {
            let mut line = String::new();
            BufReader::new(&theirs).read_line(&mut line).unwrap();
            (&theirs).write_all(b"{\"total\":0,\"hits\":[]}\n").unwrap();
            serde_json::from_str::<Request>(&line).unwrap().q
        });
        let req = Request {
            q: "size:>1mb".into(),
            ..Default::default()
        };
        Conn(BufReader::new(ours)).ask(&req, &Progress::default()).unwrap();
        assert_eq!(daemon.join().unwrap(), "size:>1000000");
    }

    #[test]
    fn an_old_daemon_cant_match_case() {
        for (answer, ok) in [
            (&b"{\"total\":7,\"hits\":[]}\n"[..], false),
            (b"{\"total\":7,\"case\":true,\"hits\":[]}\n", true),
        ] {
            let (ours, theirs) = UnixStream::pair().unwrap();
            (&theirs).write_all(answer).unwrap();
            let req = Request {
                match_case: true,
                ..query("x")
            };
            let answer = Conn(BufReader::new(ours)).ask(&req, &Progress::default());
            match answer {
                Ok(_) => assert!(ok),
                Err(e) => assert_eq!((e, ok), (Error::Query(OLD_DAEMON.into()), false)),
            }
        }
    }

    #[test]
    fn progress_comes_before_the_answer() {
        let (ours, theirs) = UnixStream::pair().unwrap();
        (&theirs)
            .write_all(b"{\"progress\":0.25}\n{\"progress\":0.5}\n{\"total\":7,\"hits\":[]}\n")
            .unwrap();
        let progress = Progress::default();
        assert_eq!(progress.get(), None);
        let resp = Conn(BufReader::new(ours)).ask(&query("content:x"), &progress).unwrap();
        assert_eq!((resp.total, progress.get()), (7, Some(0.5)));
    }

    /// The real grackle-indexd, without root: it indexes one folder of made-up files and answers on a
    /// socket of its own, so the installed service isn't touched.
    pub struct Daemon {
        child: Child,
        dir: PathBuf,
    }

    impl Daemon {
        pub fn start(name: &str, files: &[(&str, usize)]) -> Daemon {
            Self::start_with(name, files, |_| {})
        }

        /// `prepare` gets the folder before it is indexed.
        pub fn start_with(name: &str, files: &[(&str, usize)], prepare: impl FnOnce(&Path)) -> Daemon {
            // cargo only offers a binary's path to tests in its own package, so ask for it
            let mut build = Command::new(env!("CARGO"));
            build.args(["build", "--quiet", "--locked", "-p", "grackle-indexd", "--message-format=json"]);
            if !cfg!(debug_assertions) {
                build.arg("--release");
            }
            let built = build.current_dir(env!("CARGO_MANIFEST_DIR")).output().unwrap();
            assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
            let exe = String::from_utf8(built.stdout)
                .unwrap()
                .lines()
                .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
                .find_map(|m| m["executable"].as_str().map(PathBuf::from))
                .expect("cargo names the daemon it built");

            let dir = std::env::temp_dir().join(format!("grackle-client-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for (path, size) in files {
                let path = dir.join("files").join(path);
                std::fs::create_dir_all(path.parent().unwrap()).unwrap();
                std::fs::write(path, vec![b'x'; *size]).unwrap();
            }
            prepare(&dir.join("files"));
            let child = Command::new(exe)
                .arg("--no-watch")
                .env("GRACKLE_ROOT", dir.join("files"))
                .env("GRACKLE_SOCK", dir.join("sock"))
                .env("GRACKLE_STATE", dir.join("index.bin"))
                .stderr(Stdio::null())
                .spawn()
                .unwrap();
            Daemon { child, dir }
        }

        /// Waits until the daemon listens and has indexed the folder.
        pub fn search(&self, req: &Request) -> Result<(Conn, Response), Error> {
            let start = Instant::now();
            loop {
                match Conn::search_at(&self.dir.join("sock"), req, &Cancel::default(), &Progress::default()) {
                    Err(Error::Down | Error::Indexing) if start.elapsed() < Duration::from_secs(20) => std::thread::sleep(Duration::from_millis(20)),
                    answer => return answer,
                }
            }
        }

        /// The folder that is indexed.
        pub fn files(&self) -> PathBuf {
            self.dir.join("files")
        }

        fn names(&self, req: &Request) -> Vec<String> {
            names(&self.search(req).unwrap_or_else(|e| panic!("{}: {e:?}", req.q)).1)
        }
    }

    impl Drop for Daemon {
        fn drop(&mut self) {
            let _ = self.child.kill();
            let _ = self.child.wait();
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn names(resp: &Response) -> Vec<String> {
        resp.hits.iter().map(|h| h.path.rsplit('/').next().unwrap().to_string()).collect()
    }

    fn query(q: &str) -> Request {
        Request {
            q: q.into(),
            limit: Some(100),
            ..Default::default()
        }
    }

    #[test]
    fn folders_first_and_natural_order() {
        let d = Daemon::start("order", &[("100.mp3", 1), ("20.mp3", 1), ("3.mp3", 1), ("z.mp3.d/x", 1)]);
        let req = Request {
            folders_first: true,
            natural: true,
            ..query("mp3")
        };
        assert_eq!(d.names(&req), ["z.mp3.d", "3.mp3", "20.mp3", "100.mp3"]);
        assert_eq!(d.names(&query("mp3")), ["100.mp3", "20.mp3", "3.mp3", "z.mp3.d"]);
        // a page that comes later has to be of the same order
        let (mut conn, _) = d.search(&req).unwrap();
        let more = Request {
            more: true,
            offset: 1,
            natural: false,
            ..req
        };
        assert_eq!(names(&conn.ask(&more, &Progress::default()).unwrap()), ["100.mp3", "20.mp3", "3.mp3"]);
    }

    #[test]
    fn searches_our_daemon() {
        let d = Daemon::start("search", &[("alpha.txt", 10), ("sub/beta.txt", 1_000_000), ("sub/gamma.pdf", 1_048_576)]);
        assert_eq!(d.names(&query("alpha")), ["alpha.txt"]);
        assert_eq!(d.names(&query("ext:pdf")), ["gamma.pdf"]);
        let by_size = Request {
            sort: Sort::Size,
            desc: true,
            ..query("file:")
        };
        assert_eq!(d.names(&by_size), ["gamma.pdf", "beta.txt", "alpha.txt"]);
        // decimal: the daemon's own 1 MB would leave only the larger file
        assert_eq!(d.names(&query("size:>=1mb")), ["beta.txt", "gamma.pdf"]);
        assert!(matches!(d.search(&query("size:>lots")), Err(Error::Query(_))));
    }

    #[test]
    fn matches_case_and_regex() {
        let d = Daemon::start("matching", &[("IMG_1.jpg", 1), ("img_2.jpg", 1), ("sub/IMG_x.jpg", 1)]);
        std::os::unix::fs::symlink("sub", d.files().join("link")).unwrap();
        let folder = d.files().canonicalize().unwrap().display().to_string();
        let find = |q: &str, match_case, match_regex| {
            let req = Request {
                match_case,
                match_regex,
                ..query(&q.replace('~', &folder))
            };
            d.names(&req).join(" ")
        };
        assert_eq!(find("IMG_ ext:jpg", false, false), "IMG_1.jpg img_2.jpg IMG_x.jpg");
        assert_eq!(find("IMG_ ext:jpg", true, false), "IMG_1.jpg IMG_x.jpg");
        assert_eq!(find("^img_\\d", false, true), "IMG_1.jpg img_2.jpg");
        assert_eq!(find("^img_\\d size:<1kb", true, true), "img_2.jpg");
        // a path in a regex is left alone, but not the folder of a modifier
        assert_eq!(find("~/link/.*jpg", false, true), "");
        assert_eq!(find("under:~/link jpg$", false, true), "IMG_x.jpg");
    }

    #[test]
    fn pages_on_one_connection() {
        let files: Vec<String> = (0..25).map(|i| format!("leaf-{i:02}.txt")).collect();
        let d = Daemon::start("page", &files.iter().map(|f| (f.as_str(), 1)).collect::<Vec<_>>());
        let first = Request {
            limit: Some(10),
            ..query("leaf-")
        };
        let (mut conn, resp) = d.search(&first).unwrap();
        assert_eq!((resp.total, resp.bytes), (25, 25));
        let mut got = names(&resp);
        for offset in [10, 20] {
            let more = Request {
                offset,
                more: true,
                ..first.clone()
            };
            got.extend(names(&conn.ask(&more, &Progress::default()).unwrap()));
        }
        assert_eq!(got, files);
    }

    #[test]
    fn a_stopped_daemon_is_down() {
        let mut d = Daemon::start("stop", &[("alpha.txt", 1)]);
        let (mut conn, _) = d.search(&query("alpha")).unwrap();
        d.child.kill().unwrap();
        d.child.wait().unwrap();
        assert!(matches!(conn.ask(&query("alpha"), &Progress::default()), Err(Error::Down)));
        assert!(matches!(
            Conn::search_at(&d.dir.join("sock"), &query("alpha"), &Cancel::default(), &Progress::default()),
            Err(Error::Down)
        ));
    }
}
