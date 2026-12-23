//! Blocking kestrel-indexd client (see docs/protocol.md). Call it from the background executor.

use crate::units;
use kestrel_index::proto::{Request, Response, socket_path};
use std::io::{self, BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::UnixStream;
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

pub struct Conn(BufReader<UnixStream>);

impl Conn {
    /// Run `req` on a connection of its own, so it never queues behind a slower search. The
    /// connection comes back with the answer: the daemon keeps the result on it for paging.
    pub fn search(req: &Request, cancel: &Cancel) -> Result<(Conn, Response), Error> {
        let stream = UnixStream::connect(socket_path()).map_err(|_| Error::Down)?;
        if !cancel.arm(stream.try_clone().map_err(|_| Error::Down)?) {
            return Err(Error::Down);
        }
        let mut conn = Conn(BufReader::new(stream));
        let resp = conn.ask(req)?;
        Ok((conn, resp))
    }

    /// Sizes in `req` are decimal, and `req` stays as it was typed; only what is sent has them in
    /// bytes. After `Error::Down`, drop the connection.
    pub fn ask(&mut self, req: &Request) -> Result<Response, Error> {
        let req = Request {
            q: units::sizes_to_bytes(&req.q),
            ..req.clone()
        };
        let reply = self.round_trip(&req).map_err(|_| Error::Down)?;
        let resp: Response = serde_json::from_slice(&reply).map_err(|e| Error::Query(format!("Unexpected answer from the search service: {e}")))?;
        // `error` is set while indexing too, so this check comes first
        if resp.indexing {
            return Err(Error::Indexing);
        }
        match resp.error {
            Some(e) => Err(Error::Query(e)),
            None => Ok(resp),
        }
    }

    fn round_trip(&mut self, req: &Request) -> io::Result<Vec<u8>> {
        let mut line = serde_json::to_vec(req)?;
        line.push(b'\n');
        self.0.get_mut().write_all(&line)?;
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
mod tests {
    use super::*;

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
        Conn(BufReader::new(ours)).ask(&req).unwrap();
        assert_eq!(daemon.join().unwrap(), "size:>1000000");
    }
}
