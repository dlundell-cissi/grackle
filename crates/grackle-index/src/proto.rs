// Modified for Grackle, 2026
//! Daemon wire format: one JSON object per line each way over the Unix socket.

use crate::query::Matching;
use crate::{Order, Sort};
use serde::{Deserialize, Serialize};

pub const DEFAULT_SOCKET: &str = "/run/grackle/sock";

pub fn socket_path() -> String {
    std::env::var("GRACKLE_SOCK").unwrap_or_else(|_| DEFAULT_SOCKET.into())
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Request {
    pub q: String,
    #[serde(default)]
    pub sort: Sort,
    #[serde(default)]
    pub desc: bool,
    /// Folders before files, whatever `desc` says.
    #[serde(default)]
    pub folders_first: bool,
    /// Sort numbers in names as numbers: 3, 20, 100.
    #[serde(default)]
    pub natural: bool,
    /// Every plain term as if `case:` was in front of it. The Rust names are Everything's.
    #[serde(default, rename = "case")]
    pub match_case: bool,
    /// Every plain term as if `regex:` was in front of it.
    #[serde(default, rename = "regex")]
    pub match_regex: bool,
    /// Plain terms match with and without accents: `e` and `é`. The opposite of Everything's
    /// `match_diacritics`, so that a request without it gets what it always got.
    #[serde(default)]
    pub ignore_diacritics: bool,
    #[serde(default)]
    pub offset: usize,
    /// `None` = all hits.
    #[serde(default)]
    pub limit: Option<usize>,
    /// Page through the previous result of the same query on this connection instead of re-running it.
    #[serde(default)]
    pub more: bool,
    /// Send `Progress` lines before the answer, while files are read for `content:`.
    #[serde(default)]
    pub progress: bool,
}

impl Request {
    pub fn order(&self) -> Order {
        Order {
            sort: self.sort,
            desc: self.desc,
            folders_first: self.folders_first,
            natural: self.natural,
        }
    }

    pub fn matching(&self) -> Matching {
        Matching {
            case: self.match_case,
            regex: self.match_regex,
            ignore_diacritics: self.ignore_diacritics,
        }
    }
}

/// How much of the reading is done, 0 to 1. Only for who asked for it.
#[derive(Serialize, Deserialize)]
pub struct Progress {
    pub progress: f32,
}

#[derive(Serialize, Deserialize, Default)]
pub struct Response {
    pub total: usize,
    /// Sum of file sizes over all hits (folder size for `under:` queries).
    #[serde(default)]
    pub bytes: u64,
    pub hits: Vec<Hit>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The daemon is up but its first scan hasn't finished; retry shortly.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub indexing: bool,
    /// The request's `case`, `regex` and `ignore_diacritics`, when they were applied. An older daemon
    /// ignores them, and doesn't send these.
    #[serde(default, rename = "case", skip_serializing_if = "std::ops::Not::not")]
    pub match_case: bool,
    #[serde(default, rename = "regex", skip_serializing_if = "std::ops::Not::not")]
    pub match_regex: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ignore_diacritics: bool,
}

// ponytail: paths go over the wire lossy-UTF-8; non-UTF-8 filenames show U+FFFD. Send bytes if that bites.
#[derive(Serialize, Deserialize)]
pub struct Hit {
    pub path: String,
    pub size: u64,
    pub mtime: i64,
    pub dir: bool,
}
