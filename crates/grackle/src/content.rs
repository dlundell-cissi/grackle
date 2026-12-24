//! `content:`, which finds text in files. The daemon never opens files, so the window does it, with
//! the rights of its own user: the daemon gets the rest of the query, and what it finds is read here.

use crate::client::{Cancel, Conn, Error};
use crate::units::{Term, terms};
use grackle_index::proto::{Hit, Request, socket_path};
use memchr::memmem::Finder;
use rustix::fs::{CWD, FileType, Mode, OFlags, ResolveFlags, fstat, openat2};
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read};
use std::os::fd::AsRawFd;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Larger files are skipped.
const MAX_SIZE: u64 = 64 << 20;
/// One bit each in the answer of `look_into`.
const MAX_TEXTS: usize = 64;
const MAX_DEPTH: usize = 50;
/// Names to get from the daemon at a time.
pub const NAMES: usize = 5000;

/// What the files have to contain.
#[derive(Default)]
pub struct Filter {
    texts: Vec<Text>,
    all: Vec<Cond>,
}

/// A text, and whether case counts. If not, it is in lower case.
type Text = (Finder<'static>, bool);

#[derive(Debug, PartialEq)]
enum Cond {
    Has(usize),
    Not(Box<Cond>),
    All(Vec<Cond>),
    Any(Vec<Cond>),
}

impl Cond {
    fn holds(&self, found: u64) -> bool {
        match self {
            Cond::Has(n) => found & (1 << n) != 0,
            Cond::Not(c) => !c.holds(found),
            Cond::All(v) => v.iter().all(|c| c.holds(found)),
            Cond::Any(v) => v.iter().any(|c| c.holds(found)),
        }
    }
}

/// Part of a query, all of which has to match.
struct Item {
    /// Its characters in the query.
    at: Vec<usize>,
    kind: Kind,
}

enum Kind {
    /// For the daemon.
    Name,
    /// For us.
    Files(Cond),
    /// Some of each.
    Both(Vec<Item>),
}

/// Take the `content:` terms out of a query: what is left for the daemon, and the filter for the
/// files that it finds. None if there are no such terms.
pub fn split(query: &str) -> Result<Option<(String, Filter)>, String> {
    let mut filter = Filter::default();
    let items = sequence(&mut terms(query).into_iter(), &mut filter.texts, 0)?.0;
    if filter.texts.is_empty() {
        return Ok(None);
    }
    let mut left: Vec<Option<char>> = query.chars().map(Some).collect();
    take_out(items, &mut left, &mut filter.all);
    Ok(Some((left.into_iter().flatten().collect(), filter)))
}

fn take_out(items: Vec<Item>, left: &mut [Option<char>], all: &mut Vec<Cond>) {
    for item in items {
        match item.kind {
            Kind::Name => {}
            Kind::Both(items) => take_out(items, left, all),
            Kind::Files(cond) => {
                item.at.iter().for_each(|&i| left[i] = None);
                all.push(cond);
            }
        }
    }
}

/// Read terms like `seq` in the daemon's `query.rs`, up to the end or the `>` of this group. Also
/// returns where that is.
fn sequence(toks: &mut std::vec::IntoIter<Term>, texts: &mut Vec<Text>, depth: usize) -> Result<(Vec<Item>, Option<usize>), String> {
    // whether a name matches is only known to the daemon, so the two can't be alternatives
    let mixed = || "content: can only be added to other terms with a space, not with | or !<…>".to_string();
    if depth > MAX_DEPTH {
        return Err(format!("too many groups inside each other (at most {MAX_DEPTH})"));
    }
    let mut items: Vec<Item> = Vec::new();
    let mut end = None;
    let mut or_next = false;
    while let Some(t) = toks.next() {
        end = Some(t.span.end);
        let item = match t.op {
            Some('|') => {
                or_next = !items.is_empty();
                continue;
            }
            Some('>') if depth > 0 => break,
            Some('>') => continue,
            Some(op) => {
                let (inner, inner_end) = sequence(toks, texts, depth + 1)?;
                end = inner_end.or(end);
                let at = (t.span.start..end.unwrap()).collect();
                let kind = if inner.iter().all(|i| matches!(i.kind, Kind::Name)) {
                    Kind::Name
                } else if inner.iter().all(|i| matches!(i.kind, Kind::Files(_))) {
                    let conds = inner.into_iter().filter_map(|i| if let Kind::Files(c) = i.kind { Some(c) } else { None });
                    let all = Cond::All(conds.collect());
                    Kind::Files(if op == '!' { Cond::Not(Box::new(all)) } else { all })
                } else if op == '!' {
                    return Err(mixed());
                } else {
                    Kind::Both(inner)
                };
                Item { at, kind }
            }
            None => match term(&t, texts)? {
                Some(item) => item,
                None => continue,
            },
        };
        if !std::mem::take(&mut or_next) {
            items.push(item);
            continue;
        }
        let first = items.pop().unwrap();
        let kind = match (first.kind, item.kind) {
            (Kind::Name, Kind::Name) => Kind::Name,
            (Kind::Files(Cond::Any(mut v)), Kind::Files(c)) => {
                v.push(c);
                Kind::Files(Cond::Any(v))
            }
            (Kind::Files(a), Kind::Files(b)) => Kind::Files(Cond::Any(vec![a, b])),
            _ => return Err(mixed()),
        };
        // with the bar between them
        items.push(Item {
            at: (first.at[0]..item.at[item.at.len() - 1] + 1).collect(),
            kind,
        });
    }
    Ok((items, end))
}

/// None for `content:` without a text: it is still being typed, and the daemon ignores it too.
fn term(t: &Term, texts: &mut Vec<Text>) -> Result<Option<Item>, String> {
    let whole = || t.span.clone().collect();
    let name = Ok(Some(Item { at: whole(), kind: Kind::Name }));
    let not = t.text.starts_with('!');
    let mut start = usize::from(not);
    let (mut case, mut others) = (false, false);
    let text = loop {
        let Some((key, rest)) = t.text[start..].split_once(':') else {
            return name;
        };
        match key.to_ascii_lowercase().as_str() {
            "content" => break rest,
            "case" => case = true,
            "nocase" => case = false,
            // these say nothing about a text in a file
            "regex" | "path" => {}
            key if crate::units::PREFIXES.contains(&key) => others = true,
            _ => return name,
        }
        start += key.len() + 1;
    };
    if text.is_empty() {
        return Ok(None);
    }
    if texts.len() == MAX_TEXTS {
        return Err(format!("too many content: terms (at most {MAX_TEXTS})"));
    }
    let cond = Cond::Has(texts.len());
    let text = if case { text.to_string() } else { text.to_ascii_lowercase() };
    texts.push((Finder::new(text.as_bytes()).into_owned(), case));
    if !others {
        let kind = Kind::Files(if not { Cond::Not(Box::new(cond)) } else { cond });
        return Ok(Some(Item { at: whole(), kind }));
    }
    if not {
        return Err("content: can't be in the same negated term as another filter".into());
    }
    // `pic:content:x`: `pic:` stays, and so do the quotes, which `at` leaves out. All before it is ASCII
    let at = t.at[start..].to_vec();
    let kind = Kind::Both(vec![Item { at, kind: Kind::Files(cond) }]);
    Ok(Some(Item { at: whole(), kind }))
}

/// Which of `texts` are in the file, one bit each. None if it can't be read, or if it isn't a regular
/// file: it can have become something else since it was indexed.
fn look_into(path: &str, texts: &[Text], cancel: &Cancel) -> Option<u64> {
    // Look at it before opening it: a pipe can make that wait forever. No links, also not in the
    // folders above: somebody else could have put one there, to a file of ours or a device
    let flags = OFlags::PATH | OFlags::CLOEXEC;
    let found = openat2(CWD, path, flags, Mode::empty(), ResolveFlags::NO_SYMLINKS).ok()?;
    let stat = fstat(&found).ok()?;
    if !FileType::from_raw_mode(stat.st_mode).is_file() || stat.st_size as u64 > MAX_SIZE {
        return None;
    }
    let file = File::open(format!("/proc/self/fd/{}", found.as_raw_fd())).ok()?;
    find(file, texts, cancel).ok()
}

/// Read piece by piece, keeping just enough of the last one to find a text that spans two.
fn find(file: impl Read, texts: &[Text], cancel: &Cancel) -> io::Result<u64> {
    const PIECE: u64 = 256 << 10;
    let overlap = texts.iter().map(|(t, _)| t.needle().len()).max().unwrap_or(1) - 1;
    let all = u64::MAX >> (64 - texts.len());
    // the size was checked, but the file can grow while it is read
    let mut file = file.take(MAX_SIZE);
    let (mut buf, mut lower, mut found) = (Vec::new(), Vec::new(), 0);
    while found != all {
        if cancel.is_cancelled() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let kept = buf.len().min(overlap);
        buf.drain(..buf.len() - kept);
        if file.by_ref().take(PIECE).read_to_end(&mut buf)? == 0 {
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

/// A search in files, under way. The results keep the order of the daemon's.
pub struct Search {
    req: Request,
    cancel: Cancel,
    socket: PathBuf,
    conn: Option<Conn>,
    /// Hits of the daemon, and how many of them it was asked for so far.
    total: usize,
    asked: usize,
    waiting: VecDeque<Hit>,
    /// Files to read in one step.
    step: usize,
    jobs: Sender<(usize, String)>,
    answers: Receiver<(usize, bool)>,
}

pub struct Found {
    pub hits: Vec<Hit>,
    pub done: bool,
}

impl Search {
    /// `names` is the query that `split` left, with the sort order.
    pub fn new(names: Request, filter: Filter, cancel: Cancel) -> Search {
        let (jobs, queue) = channel::<(usize, String)>();
        let (sender, answers) = channel();
        let (queue, filter) = (Arc::new(Mutex::new(queue)), Arc::new(filter));
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).min(8);
        // threads of their own, not the window's: where a network share doesn't answer, reading can
        // hang for good. They end when `jobs` is dropped
        for _ in 0..threads {
            let (queue, filter, cancel, sender) = (queue.clone(), filter.clone(), cancel.clone(), sender.clone());
            let work = move || {
                loop {
                    let job = queue.lock().unwrap().recv();
                    let Ok((n, path)) = job else { return };
                    if cancel.is_cancelled() {
                        return;
                    }
                    let found = look_into(&path, &filter.texts, &cancel);
                    let matches = found.is_some_and(|f| filter.all.iter().all(|c| c.holds(f)));
                    if sender.send((n, matches)).is_err() {
                        return;
                    }
                }
            };
            // with fewer threads it is slower; with none, `next` reports it
            let _ = std::thread::Builder::new().name("content".into()).spawn(work);
        }
        Search {
            req: Request {
                offset: 0,
                limit: Some(NAMES),
                more: false,
                ..names
            },
            cancel,
            socket: socket_path().into(),
            conn: None,
            total: 0,
            asked: 0,
            waiting: VecDeque::new(),
            step: 32,
            jobs,
            answers,
        }
    }

    #[cfg(test)]
    fn at(self, socket: PathBuf) -> Search {
        Search { socket, ..self }
    }

    /// Read some more files; blocks for about a tenth of a second, or until it is cancelled.
    pub fn next(&mut self) -> Result<Found, Error> {
        if self.waiting.is_empty() {
            self.get_names()?;
        }
        let started = Instant::now();
        let batch: Vec<Hit> = self.waiting.drain(..self.step.min(self.waiting.len())).collect();
        let mut matches = vec![false; batch.len()];
        let mut left = 0;
        for (n, hit) in batch.iter().enumerate().filter(|(_, h)| !h.dir && h.size <= MAX_SIZE) {
            // fails only without any thread
            self.jobs.send((n, hit.path.clone())).map_err(|_| no_threads())?;
            left += 1;
        }
        while left > 0 {
            match self.answers.recv_timeout(Duration::from_millis(10)) {
                Ok((n, m)) => {
                    matches[n] = m;
                    left -= 1;
                }
                Err(RecvTimeoutError::Timeout) if !self.cancel.is_cancelled() => {}
                Err(RecvTimeoutError::Disconnected) if !self.cancel.is_cancelled() => return Err(no_threads()),
                Err(_) => return Err(Error::Down),
            }
        }
        match started.elapsed().as_millis() {
            0..50 => self.step = (self.step * 2).min(NAMES),
            200.. => self.step = (self.step / 2).max(8),
            _ => {}
        }
        Ok(Found {
            hits: batch.into_iter().zip(matches).filter(|(_, m)| *m).map(|(h, _)| h).collect(),
            done: self.waiting.is_empty() && self.asked >= self.total,
        })
    }

    fn get_names(&mut self) -> Result<(), Error> {
        let resp = match &mut self.conn {
            None => {
                let (conn, resp) = Conn::search_at(&self.socket, &self.req, &self.cancel)?;
                self.conn = Some(conn);
                self.total = resp.total;
                resp
            }
            Some(conn) => {
                (self.req.offset, self.req.more) = (self.asked, true);
                conn.ask(&self.req)?
            }
        };
        if resp.total != self.total {
            return Err(Error::Replaced);
        }
        self.asked += NAMES;
        self.waiting = resp.hits.into();
        Ok(())
    }
}

fn no_threads() -> Error {
    Error::Query("Can't read files: too many threads are running".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client::tests::Daemon;
    use grackle_index::Sort;
    use grackle_index::query::Query;
    use std::os::unix::fs::{PermissionsExt, symlink};
    use std::path::Path;

    fn texts(list: &[(&str, bool)]) -> Vec<Text> {
        list.iter().map(|&(t, case)| (Finder::new(t).into_owned(), case)).collect()
    }

    #[test]
    fn splits_queries() {
        use Cond::*;
        let not = |c| Not(Box::new(c));
        for (query, names, all) in [
            ("content:x", "", vec![Has(0)]),
            ("report ext:pdf content:x", "report ext:pdf ", vec![Has(0)]),
            ("å content:x b", "å  b", vec![Has(0)]),
            ("a \"content:two words\" b", "a  b", vec![Has(0)]),
            ("a content:\"two words\"", "a ", vec![Has(0)]),
            ("a !content:x content:y", "a  ", vec![not(Has(0)), Has(1)]),
            ("content:x|content:y a|b", " a|b", vec![Any(vec![Has(0), Has(1)])]),
            ("content:x | content:y | content:z", "", vec![Any(vec![Has(0), Has(1), Has(2)])]),
            ("a <content:x content:y>|content:z", "a ", vec![Any(vec![All(vec![Has(0), Has(1)]), Has(2)])]),
            ("a !<content:x content:y> b", "a  b", vec![not(All(vec![Has(0), Has(1)]))]),
            // a folder to search in, as docs/protocol.md advises
            ("\"under:/my docs\" <a content:x >", "\"under:/my docs\" <a  >", vec![Has(0)]),
            ("pic:content:x", "pic:", vec![Has(0)]),
            ("\"file:content:two words\" a", "\"file:\" a", vec![Has(0)]),
            ("Case:CONTENT:x", "", vec![Has(0)]),
            // half typed
            ("a <content:x", "a ", vec![All(vec![Has(0)])]),
            ("a content:x|", "a |", vec![Has(0)]),
            ("a content:x|content:", "a |content:", vec![Has(0)]),
        ] {
            let (left, filter) = split(query).unwrap().unwrap_or_else(|| panic!("{query}"));
            assert_eq!((left.as_str(), filter.all), (names, all), "{query}");
            assert!(Query::parse(&left).is_ok(), "the daemon takes {left:?}");
        }
        for query in [
            "",
            "a b",
            "content",
            "content:",
            "a|content:",
            "foo:content:x",
            "ext:content:x",
            "size:>1mb a|<b c>",
        ] {
            assert!(split(query).unwrap().is_none(), "{query}");
        }
        for query in [
            "a|content:x",
            "content:x|a",
            "!<a content:x>",
            "<a content:x>|b",
            "!pic:content:x",
            "pic:content:x|content:y",
        ] {
            assert!(split(query).is_err(), "{query}");
        }
        assert!(split(&"<".repeat(5000)).is_err());
        assert!(split(&"content:x ".repeat(MAX_TEXTS)).is_ok());
        assert!(split(&"content:x ".repeat(MAX_TEXTS + 1)).is_err());
    }

    #[test]
    fn finds_texts_across_pieces() {
        let mut text = vec![b'.'; (256 << 10) - 3];
        text.extend(b"Needle");
        text.extend(vec![b'.'; 300 << 10]);
        text.extend(b"last");
        let wanted = texts(&[("needle", false), ("needle", true), ("Needle", true), ("last", true), ("none", false)]);
        assert_eq!(find(&text[..], &wanted, &Cancel::default()).unwrap(), 0b01101);
        assert_eq!(find(&b""[..], &wanted, &Cancel::default()).unwrap(), 0);
    }

    struct Dir(PathBuf);

    impl Dir {
        fn new(name: &str) -> Dir {
            let dir = std::env::temp_dir().join(format!("grackle-content-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir.canonicalize().unwrap())
        }

        fn look(&self, name: &str) -> Option<u64> {
            look_into(self.0.join(name).to_str().unwrap(), &texts(&[("text", false)]), &Cancel::default())
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn skips_what_it_cant_or_shouldnt_read() {
        let d = Dir::new("skips");
        std::fs::create_dir(d.0.join("real")).unwrap();
        std::fs::write(d.0.join("real/file"), "a Text").unwrap();
        assert_eq!(d.look("real/file"), Some(1));
        symlink("real/file", d.0.join("link")).unwrap();
        symlink("real", d.0.join("linked")).unwrap();
        symlink("/dev/zero", d.0.join("zero")).unwrap();
        rustix::fs::mkfifoat(CWD, d.0.join("pipe"), Mode::RWXU).unwrap();
        File::create(d.0.join("big")).unwrap().set_len(MAX_SIZE + 1).unwrap();
        for name in ["link", "linked/file", "zero", "pipe", "big", "real", "missing"] {
            assert_eq!(d.look(name), None, "{name}");
        }
        // root could read it anyway
        if !rustix::process::geteuid().is_root() {
            std::fs::set_permissions(d.0.join("real/file"), std::fs::Permissions::from_mode(0o000)).unwrap();
            assert_eq!(d.look("real/file"), None, "unreadable");
        }
    }

    fn start(d: &Daemon, query: &str, sort: Sort) -> (Search, Cancel) {
        let (q, filter) = split(query).unwrap().unwrap();
        let cancel = Cancel::default();
        let req = Request { q, sort, ..Default::default() };
        // waits until there is an index
        d.search(&Request::default()).unwrap();
        (Search::new(req, filter, cancel.clone()).at(d.socket()), cancel)
    }

    fn names(hits: &[Hit]) -> Vec<&str> {
        hits.iter().map(|h| h.path.rsplit('/').next().unwrap()).collect()
    }

    fn all(d: &Daemon, query: &str, sort: Sort) -> Vec<Hit> {
        let (mut search, _) = start(d, query, sort);
        let mut hits = Vec::new();
        loop {
            let found = search.next().unwrap();
            hits.extend(found.hits);
            if found.done {
                return hits;
            }
        }
    }

    #[test]
    fn searches_in_files() {
        // more than one step, and in the daemon's order
        let many: Vec<String> = (0..300).map(|i| format!("many/{i:03}.log")).collect();
        let files: Vec<_> = many
            .iter()
            .map(|f| (f.as_str(), 3))
            .chain([("a.txt", 5), ("b.txt", 9), ("c.md", 7), ("d.md", 2)])
            .collect();
        let d = Daemon::start("content", &files);
        let write = |name: &str, text: &str| std::fs::write(d.files().join(name), text).unwrap();
        write("a.txt", "red..");
        write("b.txt", "Red blue.");
        write("c.md", "blue...");

        let find = |q: &str| names(&all(&d, q, Sort::Name)).join(" ");
        assert_eq!(find("content:red"), "a.txt b.txt");
        assert_eq!(find("case:content:Red"), "b.txt");
        assert_eq!(find("ext:md content:red|content:blue"), "c.md");
        assert_eq!(find("ext:md;txt !content:red"), "c.md d.md");
        assert_eq!(find("content:nowhere"), "");
        assert_eq!(names(&all(&d, "ext:md;txt content:e", Sort::Size)), ["a.txt", "c.md", "b.txt"]);
        let logs = all(&d, "content:xxx", Sort::Name);
        assert!(
            names(&logs)
                .iter()
                .eq(many.iter().map(|f| f.strip_prefix("many/").unwrap()).collect::<Vec<_>>().iter())
        );
    }

    /// The daemon doesn't watch here, so it still names the files as they were.
    #[test]
    fn a_link_in_the_place_of_a_file_is_not_followed() {
        let d = Daemon::start("swapped", &[("alpha.txt", 3), ("beta.txt", 3), ("sub/gamma.txt", 3), ("delta.txt", 3)]);
        assert_eq!(names(&all(&d, "content:x", Sort::Name)), ["alpha.txt", "beta.txt", "delta.txt", "gamma.txt"]);
        let swap = |name: &str, to: &Path| {
            let file = d.files().join(name);
            if file.is_dir() {
                std::fs::remove_dir_all(&file)
            } else {
                std::fs::remove_file(&file)
            }
            .unwrap();
            symlink(to, &file).unwrap();
        };
        // one that only root can read, and two that this user can: so it isn't the kernel that stops it
        let secret = Dir::new("secret");
        std::fs::write(secret.0.join("gamma.txt"), "xxx").unwrap();
        swap("alpha.txt", Path::new("/etc/shadow"));
        swap("beta.txt", &secret.0.join("gamma.txt"));
        swap("sub", &secret.0);
        assert_eq!(names(&all(&d, "content:x", Sort::Name)), ["delta.txt"]);
        // not even that it lacks the text
        assert_eq!(names(&all(&d, "file: !content:q", Sort::Name)), ["delta.txt"]);
    }

    #[test]
    fn cancelling_stops_the_reading() {
        let files: Vec<String> = (0..3000).map(|i| format!("{i:04}")).collect();
        let d = Daemon::start("cancel", &files.iter().map(|f| (f.as_str(), 1)).collect::<Vec<_>>());
        let (mut search, cancel) = start(&d, "content:x", Sort::Name);
        let first = search.next().unwrap();
        assert!(!first.hits.is_empty() && !first.done);
        cancel.cancel();
        assert!(search.next().is_err());
        assert!(search.waiting.len() > 1000, "most files were never looked at");

        // also in the middle of a file that has no end
        struct Endless<'a>(&'a Cancel, usize);
        impl Read for Endless<'_> {
            fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
                self.1 += 1;
                if self.1 == 3 {
                    self.0.cancel();
                }
                buf.fill(b'.');
                Ok(buf.len())
            }
        }
        let cancel = Cancel::default();
        let mut endless = Endless(&cancel, 0);
        let end = find(&mut endless, &texts(&[("x", true)]), &cancel);
        assert_eq!(end.unwrap_err().kind(), io::ErrorKind::Interrupted);
        assert!(endless.1 < 30);
    }
}
