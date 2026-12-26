// Modified for Grackle, 2026
//! Everything-style query language.
//!
//! `a b` AND, `a|b` OR (binds tighter than AND), `!a` NOT, `"a b"` literal with spaces.
//! Wildcards `*` `?` match the whole name. A term containing `/` matches the full path,
//! from its start if the term begins with `/`.
//! Modifiers: `case:` `nocase:` `regex:` `path:` `file:` `folder:` `ext:a;b` `size:` `dm:`,
//! macros `audio:` `video:` `pic:` `doc:` `zip:` `exe:` `diagram:` `cad:` `gis:` `data:` `cert:` `lib:` `code:` `font:`, `parent:/dir` (direct
//! children), `under:/dir` (everything below), `depth:2` `depth:<3`, `empty:` (empty folders),
//! `content:text` (reads files; slow), `dupe:` (same name), `sizedupe:` (same size),
//! `namesizedupe:` (both).
//! `Matching` puts `case:`, `regex:` or `path:` in front of every term, and says whether accents count and
//! whether only whole words match.
//! A bare `.deb` ranks .deb files first; bare `pdf` `word` `excel` `powerpoint` (and
//! `spreadsheet` `presentation`) also match files of that type and rank them first.
//! Ranges: `size:>1gb` `size:1mb..10mb` `size:empty|tiny|small|medium|large|huge|gigantic`,
//! `dm:today|yesterday|thisweek|thismonth|thisyear|last<N><day|week|month|year>s|2026|2026-10|2026-10-25`.

use crate::through::Through;
use crate::{Index, Kind, Viewer, base_letters, same_word, without_diacritics};
use jiff::civil::Date;
use jiff::tz::{AmbiguousOffset, TimeZone};
use jiff::{ToSpan, ZonedDateTime};
use memchr::memmem::Finder;
use regex::bytes::{Regex, RegexBuilder};
use std::borrow::Cow;

/// How plain terms match, unless a term says otherwise.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Matching {
    /// As if `case:` was in front of every term.
    pub case: bool,
    /// As if `regex:` was in front of every term.
    pub regex: bool,
    /// Without it, `e` matches `é`, and the other way round. They always differ in regexes and `content:`.
    pub diacritics: bool,
    /// As if `path:` was in front of every term.
    pub path: bool,
    /// A term matches whole words only. Not in regexes and `content:`. One with wildcards is for the
    /// whole name anyway.
    pub whole_words: bool,
}

pub struct Query {
    root: Node,
    /// Keep only hits sharing this key with another hit, grouped together.
    pub dupe: Option<Dupe>,
    /// What `texts` returns.
    contents: Vec<Text>,
    /// Extensions the user typed as a type (`.deb`, `excel`): those hits rank first.
    pub boost: Vec<Vec<u8>>,
    /// Find no hidden files. Isn't in the text, so whoever parses that sets it.
    pub skip_hidden: bool,
}

impl Query {
    /// Does it look inside files?
    pub fn reads(&self) -> bool {
        !self.contents.is_empty()
    }

    /// The texts to look for in files, and whether case counts (if not, they are lowercased).
    pub fn texts(&self) -> impl ExactSizeIterator<Item = (&[u8], bool)> {
        self.contents.iter().map(|(t, case)| (&t[..], *case))
    }

    /// The `under:` folder every hit must be below (lowercased, ending in `/`), when the query is
    /// that or an AND containing it: the search then only visits that folder's entries. With its number.
    pub(crate) fn under(&self) -> Option<(&[u8], usize)> {
        fn leaf(n: &Node) -> Option<(&[u8], usize)> {
            match n {
                Node::Leaf(Leaf::Under(p, n)) => Some((p.as_slice(), *n)),
                _ => None,
            }
        }
        match &self.root {
            Node::All(v) => v.iter().find_map(leaf),
            n => leaf(n),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dupe {
    Name,
    Size,
    NameSize,
}

/// Files bigger than this are skipped by `content:`.
pub const CONTENT_MAX: u64 = 64 << 20;

/// What one query may cost. Any local user can send one, and the daemon answers everybody.
pub const MAX_QUERY: usize = 8 * 1024;
const MAX_DEPTH: usize = 50;
const MAX_REGEXES: usize = 4;
/// One bit each in the answer of `content.rs`.
const MAX_CONTENTS: usize = 64;
/// Bytes one compiled `regex:` may take, and its cache in every thread that uses it.
const REGEX_SIZE: usize = 2 << 20;
const REGEX_CACHE: usize = 512 << 10;

type Text = (Vec<u8>, bool);

/// What the terms of a query add to, besides the tree.
#[derive(Default)]
struct Found {
    matching: Matching,
    dupe: Option<Dupe>,
    contents: Vec<Text>,
    regexes: usize,
    paths: usize,
}

// built once per query, a handful of nodes: boxing the big variants would only add indirection
#[allow(clippy::large_enum_variant)]
enum Node {
    All(Vec<Node>),
    Any(Vec<Node>),
    Not(Box<Node>),
    Leaf(Leaf),
}

enum Leaf {
    /// The flag: without diacritics, which the pattern then doesn't have either.
    Name(Pat, bool),
    /// And which path of the query it is.
    Path(Pat, bool, usize),
    Ext(Vec<Vec<u8>>),
    Size(i64, i64),
    Mtime(i64, i64),
    Folder(bool),
    /// Direct children of this (lowercased) folder path. The number is as in `Path`.
    Parent(Vec<u8>, usize),
    /// Anything below this (lowercased) folder path, with trailing `/`.
    Under(Vec<u8>, usize),
    Depth(i64, i64),
    EmptyDir,
    /// The text at this place in `Query::contents`.
    Content(usize),
    Created(i64, i64),
    Accessed(i64, i64),
    /// Name length in characters.
    Len(i64, i64),
}

#[allow(clippy::large_enum_variant)]
/// The first flag says that case counts, and the second that only whole words match.
enum Pat {
    Sub(Finder<'static>, bool, bool),
    /// A path from the root on.
    Start(Vec<u8>, bool, bool),
    Glob(Vec<u8>, bool),
    Re(Regex),
}

impl Pat {
    fn case(&self) -> bool {
        !matches!(self, Pat::Sub(_, false, _) | Pat::Start(_, false, _) | Pat::Glob(_, false))
    }

    fn is_match(&self, s: &[u8]) -> bool {
        match self {
            Pat::Sub(f, _, false) => f.find(s).is_some(),
            Pat::Sub(f, _, true) => {
                let mut from = 0;
                while let Some(at) = f.find(&s[from..]) {
                    let (start, end) = (from + at, from + at + f.needle().len());
                    if word_edge(s, start) && word_edge(s, end) {
                        return true;
                    }
                    from = start + 1;
                }
                false
            }
            Pat::Start(p, _, whole) => s.starts_with(p) && (!whole || word_edge(s, p.len())),
            Pat::Glob(p, _) => glob(p, s),
            Pat::Re(r) => r.is_match(s),
        }
    }

}

/// Can a whole word begin or end at this place in the text?
pub(crate) fn word_edge(s: &[u8], at: usize) -> bool {
    let (before, after) = s.split_at(at);
    let before = (1..=before.len().min(4)).find_map(|n| std::str::from_utf8(&before[before.len() - n..]).ok()).and_then(|c| c.chars().next());
    let after = (1..=after.len().min(4)).find_map(|n| std::str::from_utf8(&after[..n]).ok()).and_then(|c| c.chars().next());
    // no letter at the ends of the text, or where it isn't UTF-8
    before.zip(after).is_none_or(|(b, a)| !same_word(b, a))
}

/// For the three kinds of paths.
impl Leaf {
    /// The path of an entry as this one compares it.
    fn path_of(&self, ix: &Index, i: u32) -> Vec<u8> {
        if matches!(self, Leaf::Path(p, ..) if p.case()) { ix.path(i) } else { ix.lpath(i) }
    }

    fn has(&self, path: &[u8]) -> bool {
        match self {
            Leaf::Path(p, true, _) => p.is_match(&without_diacritics(path)),
            Leaf::Path(p, false, _) => p.is_match(path),
            Leaf::Under(p, _) => path.starts_with(p),
            Leaf::Parent(p, _) => path != b"/" && *p == path[..memchr::memrchr(b'/', path).map_or(0, |at| at.max(1))],
            _ => false,
        }
    }

    /// Does it name a folder, or only a part of a name, as `path:x` does?
    fn is_path(&self) -> bool {
        match self {
            Leaf::Path(Pat::Sub(f, ..), ..) => f.needle().contains(&b'/'),
            Leaf::Path(Pat::Glob(p, _), ..) => p.contains(&b'/'),
            Leaf::Path(Pat::Re(_), ..) => false,
            _ => true,
        }
    }

    fn typed(&self) -> Option<Typed<'_>> {
        let (text, kind, case, fold, words) = match self {
            Leaf::Path(Pat::Sub(f, case, words), fold, _) => (f.needle(), Match::Start, *case, *fold, *words),
            Leaf::Path(Pat::Start(p, case, words), fold, _) => (&p[..], Match::Start, *case, *fold, *words),
            Leaf::Path(Pat::Glob(p, case), fold, _) => (&p[..], Match::Glob, *case, *fold, false),
            Leaf::Under(p, _) => (&p[..p.len() - 1], Match::Below, false, false, false),
            Leaf::Parent(p, _) => (p.strip_suffix(b"/").unwrap_or(p), Match::Child, false, false, false),
            _ => return None,
        };
        let from_root = text.starts_with(b"/");
        let text = match kind {
            // a pattern is for the whole path, so it needs a `*` in front to begin anywhere
            Match::Glob if !from_root => &text[text.iter().position(|&c| c != b'*').filter(|&n| n > 0)?..],
            Match::Below | Match::Child if !from_root => return None,
            _ => text,
        };
        let plain = if kind == Match::Glob { text.iter().position(|c| b"*?".contains(c)).unwrap_or(text.len()) } else { text.len() };
        Some(Typed { text, plain, kind, from_root, case, fold, words })
    }
}

/// What the rest of a path has to be, behind the links in a typed one.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Match {
    /// It begins with what is left.
    Start,
    Glob,
    /// Nothing is left, and it is anywhere below the folder.
    Below,
    /// The same, but right in the folder.
    Child,
}

/// A path as it was typed.
pub(crate) struct Typed<'a> {
    pub text: &'a [u8],
    /// How much of it comes before the first wildcard.
    pub plain: usize,
    pub kind: Match,
    /// Or can it begin anywhere?
    pub from_root: bool,
    pub case: bool,
    /// Without diacritics.
    pub fold: bool,
    /// Whole words only.
    pub words: bool,
}

impl Typed<'_> {
    /// Is it a whole folder, and not the beginning of a name?
    pub fn is_folder(&self) -> bool {
        matches!(self.kind, Match::Below | Match::Child)
    }

    /// Is `rest` of a path what is `left` of this one?
    pub fn fits(&self, left: &[u8], rest: &[u8]) -> bool {
        if self.kind == Match::Glob {
            glob(left, rest)
        } else {
            rest.starts_with(left) && (!self.words || word_edge(rest, left.len()))
        }
    }

    pub fn compared<'a>(&self, name: &'a [u8]) -> Cow<'a, [u8]> {
        if self.fold { without_diacritics(name) } else { Cow::Borrowed(name) }
    }
}

impl Node {
    /// Each path in it, with its number, and whether it is one to find and not to leave out.
    fn paths<'a>(&'a self, wanted: bool, each: &mut impl FnMut(&'a Leaf, usize, bool)) {
        match self {
            Node::All(v) | Node::Any(v) => v.iter().for_each(|n| n.paths(wanted, each)),
            Node::Not(n) => n.paths(!wanted, each),
            Node::Leaf(leaf @ (Leaf::Path(_, _, n) | Leaf::Parent(_, n) | Leaf::Under(_, n))) => each(leaf, *n, wanted),
            Node::Leaf(_) => {}
        }
    }
}

impl Query {
    pub fn parse(s: &str) -> Result<Query, String> {
        Query::parse_as(s, Matching::default())
    }

    pub fn parse_as(s: &str, matching: Matching) -> Result<Query, String> {
        if s.len() > MAX_QUERY {
            return Err(format!("the search is too long (at most {MAX_QUERY} bytes)"));
        }
        let mut found = Found { matching, ..Default::default() };
        let toks = tokens(s);
        let mut boost = Vec::new();
        // `case:excel`, `regex:excel` and `path:excel` are no type words, so neither is `excel` here
        let types = if !matching.case && !matching.regex && !matching.path { &toks[..] } else { &[] };
        for t in types {
            let t = t.to_lowercase();
            match t.strip_prefix('.') {
                Some(e) if !e.is_empty() && e.bytes().all(|b| b.is_ascii_alphanumeric()) => boost.push(e.as_bytes().to_vec()),
                _ => boost.extend(type_word(&t).map(ext_list).unwrap_or_default()),
            }
        }
        let root = Node::All(seq(&mut toks.into_iter(), &mut found, 0)?);
        Ok(Query {
            contents: found.contents,
            root,
            dupe: found.dupe,
            boost,
            skip_hidden: false,
        })
    }

    /// `read`: which of `contents` are in the file, one bit each. None = not read yet; the answer is
    /// then None too if it depends on that.
    pub(crate) fn matches(&self, ix: &Index, i: u32, viewer: Option<&Viewer>, through: &Through, read: Option<u64>) -> Option<bool> {
        eval(&self.root, ix, i, viewer, through, read)
    }

    /// The paths in it, in the order of their numbers. None for a regex, where a path can't be told from
    /// the rest.
    pub(crate) fn typed(&self) -> Vec<Option<Typed<'_>>> {
        let mut paths = Vec::new();
        self.root.paths(true, &mut |leaf, n, _| {
            if paths.len() <= n {
                paths.resize_with(n + 1, || None);
            }
            paths[n] = leaf.typed();
        });
        paths
    }

    /// The path to show for a hit: through the link that was typed, unless its real one was typed too.
    pub fn shown(&self, ix: &Index, i: u32, through: &Through) -> Vec<u8> {
        self.through_link(ix, i, through).unwrap_or_else(|| ix.path(i))
    }

    pub(crate) fn through_link(&self, ix: &Index, i: u32, through: &Through) -> Option<Vec<u8>> {
        if through.is_empty() {
            return None;
        }
        let (mut way, mut real) = (None, false);
        self.root.paths(true, &mut |leaf, n, wanted| {
            if !wanted {
                return;
            }
            let path = leaf.path_of(ix, i);
            if leaf.is_path() && leaf.has(&path) {
                real = true;
            } else if way.is_none() && let Some(typed) = leaf.typed() {
                way = through.way(ix, n, &typed, i, &path);
            }
        });
        way.filter(|_| !real).map(|w| w.show(&ix.path(i)))
    }
}

/// Can `new`'s hits be found by filtering `old`'s instead of searching again? True when both are
/// plain words (name substrings ANDed together) and `new` only adds letters or words to `old`:
/// `repo` → `repor` → `repor 2026`. Anything with syntax (`|`, `!`, `ext:`, `/`, wildcards) or a
/// type word (`pdf`, `excel`, which also match by type) searches afresh.
pub fn narrows(old: &str, new: &str) -> bool {
    let (old, new) = (old.trim_start(), new.trim_start());
    new.len() > old.len() && new.starts_with(old) && plain(old) && plain(new)
}

/// Only plain words: name substrings ANDed together, no syntax and no type words.
pub fn plain(s: &str) -> bool {
    !s.trim().is_empty()
        && s.chars()
            .all(|c| c.is_alphanumeric() || c.is_whitespace() || matches!(c, '.' | '-' | '_' | ',' | '\'' | '(' | ')' | '[' | ']' | '+' | '&' | '#' | '@'))
        && s.split_whitespace().all(|w| type_word(&w.to_lowercase()).is_none())
}

/// Terms up to the end (or the `>` closing this group): AND of terms, `|` binding tighter.
/// `depth` counts the groups it is in. Reading, matching and dropping the tree all recurse, and a
/// stack that runs out ends the whole daemon.
fn seq(toks: &mut std::vec::IntoIter<String>, found: &mut Found, depth: usize) -> Result<Vec<Node>, String> {
    if depth > MAX_DEPTH {
        return Err(format!("too many groups inside each other (at most {MAX_DEPTH})"));
    }
    let mut items: Vec<Node> = Vec::new();
    let mut or_next = false;
    while let Some(t) = toks.next() {
        let n = match t.as_str() {
            "|" => {
                or_next = !items.is_empty();
                continue;
            }
            ">" if depth > 0 => break,
            ">" => continue, // stray close: ignore
            "<" | "!<" => {
                let inner = Node::All(seq(toks, found, depth + 1)?);
                if t == "!<" { Node::Not(Box::new(inner)) } else { inner }
            }
            _ => match term(&t, found)? {
                Some(n) => n,
                None => continue,
            },
        };
        if or_next {
            let prev = items.pop().unwrap();
            items.push(match prev {
                Node::Any(mut v) => {
                    v.push(n);
                    Node::Any(v)
                }
                p => Node::Any(vec![p, n]),
            });
            or_next = false;
        } else {
            items.push(n);
        }
    }
    // cheap name checks first, path reconstruction later, file reads last
    items.sort_by_key(cost);
    Ok(items)
}

fn cost(n: &Node) -> u8 {
    match n {
        Node::Leaf(Leaf::Content(..)) => 3,
        Node::Leaf(Leaf::Path(..) | Leaf::Parent(..) | Leaf::Under(..)) => 2,
        Node::Leaf(Leaf::Name(Pat::Re(_), _)) => 1,
        Node::Leaf(_) => 0,
        Node::Not(n) => cost(n),
        Node::All(v) | Node::Any(v) => v.iter().map(cost).max().unwrap_or(0),
    }
}

fn eval(n: &Node, ix: &Index, i: u32, viewer: Option<&Viewer>, through: &Through, read: Option<u64>) -> Option<bool> {
    // the first child that says `stop` decides; else an unknown one leaves it open
    let first = |v: &[Node], stop: bool| {
        let mut all = Some(!stop);
        for n in v {
            match eval(n, ix, i, viewer, through, read) {
                Some(b) if b == stop => return Some(stop),
                Some(_) => {}
                None => all = None,
            }
        }
        all
    };
    match n {
        Node::All(v) => first(v, false),
        Node::Any(v) => first(v, true),
        Node::Not(n) => eval(n, ix, i, viewer, through, read).map(|b| !b),
        Node::Leaf(l) => {
            let e = &ix.entries[i as usize];
            // a link to a folder counts as that folder, with its dates
            let folder = || ix.folder(i, viewer);
            let dated = || folder().map_or(e, |f| &ix.entries[f as usize]);
            Some(match l {
                Leaf::Name(p, fold) => {
                    let name = if p.case() { ix.name(i) } else { ix.lname(i) };
                    if *fold { p.is_match(&without_diacritics(name)) } else { p.is_match(name) }
                }
                Leaf::Path(_, _, n) | Leaf::Parent(_, n) | Leaf::Under(_, n) => {
                    let path = l.path_of(ix, i);
                    l.has(&path) || l.typed().is_some_and(|t| through.way(ix, *n, &t, i, &path).is_some())
                }
                Leaf::Ext(list) => ix.ext(i).is_some_and(|x| list.iter().any(|l| l == x)) && folder().is_none(),
                Leaf::Size(lo, hi) => (*lo..*hi).contains(&(e.size as i64)) && folder().is_none(),
                Leaf::Mtime(lo, hi) => (*lo..*hi).contains(&dated().mtime),
                Leaf::Created(lo, hi) => {
                    let btime = dated().btime;
                    btime != 0 && (*lo..*hi).contains(&btime)
                }
                Leaf::Accessed(lo, hi) => (*lo..*hi).contains(&dated().atime),
                Leaf::Len(lo, hi) => {
                    let n = ix.name(i);
                    let chars = std::str::from_utf8(n).map_or(n.len(), |s| s.chars().count());
                    (*lo..*hi).contains(&(chars as i64))
                }
                Leaf::Folder(want) => folder().is_some() == *want,
                Leaf::Depth(lo, hi) => (*lo..*hi).contains(&(ix.depth(i) as i64)),
                Leaf::EmptyDir => folder().is_some_and(|f| ix.lists(f, viewer) && ix.children(f).next().is_none()),
                Leaf::Content(n) => {
                    if e.kind != Kind::File || e.size > CONTENT_MAX {
                        false
                    } else {
                        return read.map(|bits| bits & (1 << n) != 0);
                    }
                }
            })
        }
    }
}

/// Split on whitespace and `|`, keeping quotes together. `<` opening a word and `>` closing one
/// are group brackets (`<a|b> c`); inside a word (`size:>1mb`, `dm:<2026`) they're comparisons.
fn tokens(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let (mut quoted, mut any) = (false, false);
    let flush = |cur: &mut String, any: &mut bool, out: &mut Vec<String>| {
        if *any {
            out.push(std::mem::take(cur));
        }
        *any = false;
    };
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        let boundary = |n: Option<&char>| n.is_none_or(|n| n.is_whitespace() || *n == '|' || *n == '>');
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            '|' if !quoted => {
                flush(&mut cur, &mut any, &mut out);
                out.push("|".into());
            }
            '<' if !quoted && (cur.is_empty() || cur == "!") => {
                let neg = cur == "!";
                cur.clear();
                any = false;
                out.push(if neg { "!<".into() } else { "<".into() });
            }
            '>' if !quoted && !cur.ends_with(':') && boundary(chars.peek()) => {
                flush(&mut cur, &mut any, &mut out);
                out.push(">".into());
            }
            c if c.is_whitespace() && !quoted => flush(&mut cur, &mut any, &mut out),
            c => {
                cur.push(c);
                any = true;
            }
        }
    }
    flush(&mut cur, &mut any, &mut out);
    out
}

fn macro_exts(m: &str) -> Option<&'static str> {
    Some(match m {
        "audio" => concat!(
            "mp3;flac;wav;ogg;opus;m4a;aac;wma;aiff;aif;mpc;ra;amr;ac3;dts;ape;wv;tak;tta;shn;caf;w64;rf64;pcm;dsf;dff;",
            "mid;midi;kar;mod;xm;it;s3m;nsf;spc;sid;sf2;sfz;",
            "als;flp;logicx;ardour;rpp;ptx;cpr;mmpz;mscz;musicxml;mxl;gp;gp5"
        ),
        "video" => concat!(
            "mp4;mkv;avi;mov;webm;wmv;m4v;mpg;mpeg;ts;m2ts;mts;ogv;3gp;3g2;asf;flv;vob;rm;rmvb;divx;f4v;m3u8;mpd;",
            "mxf;braw;r3d;ari;crm;y4m;yuv;prproj;drp;fcpxml;kdenlive;mlt;osp;aep;edl;otio;",
            "srt;vtt;sub;ass;ssa;idx;sup;pgs;ttml;dfxp"
        ),
        "pic" => concat!(
            "jpg;jpeg;png;gif;bmp;webp;heic;heif;tif;tiff;svg;svgz;avif;jxl;jp2;apng;tga;pcx;ico;icns;",
            "hdr;exr;dpx;cin;fits;dng;cr2;cr3;nef;arw;raf;orf;rw2;pef;iiq;3fr;x3f;eps;ai;cdr;wmf;emf;cgm;",
            "psd;psb;xcf;afphoto;afdesign;kra;ora;clip;procreate;sketch;indd;idml;sla"
        ),
        "doc" => concat!(
            "pdf;doc;docx;odt;txt;md;rtf;xls;xlsx;ods;ppt;pptx;odp;csv;tsv;wpd;pages;abw;wps;rst;adoc;org;",
            "tex;bib;typ;dvi;ps;lyx;roff;man;xlsb;numbers;wk1;wks;dif;gnumeric;key;pps;ppsx;",
            "epub;mobi;azw3;fb2;djvu;lit;chm;cbz;cbr;cb7;cbt"
        ),
        "zip" => concat!(
            "zip;7z;rar;tar;gz;xz;bz2;zst;tgz;ace;arj;lzh;lha;arc;zoo;sit;sitx;pea;cab;lz4;lz;lzma;z;br;cpio;",
            "z01;001;par;par2;iso;img;dmg;qcow2;vmdk;vdi;vhd;vhdx;squashfs;cue;mdf;mds;nrg"
        ),
        "exe" => concat!(
            "sh;appimage;deb;rpm;run;bin;exe;msi;app;com;scr;wasm;efi;out;elf;pkg;flatpak;flatpakref;snap;apk;ipk;msix;appx;ebuild;",
            "rom;uf2;hex;bit;gbr;gerber;kicad_pcb"
        ),
        "lib" => "dll;so;dylib;ko;sys;a;lib;o;obj;jar;whl;pyc;class;war;ear;nupkg;gem;beam;rlib",
        "code" => concat!(
            "sh;bash;zsh;fish;ps1;bat;cmd;awk;sed;mk;dockerfile;containerfile;justfile;",
            "c;h;cpp;cc;hpp;rs;go;zig;cs;java;kt;swift;dart;v;sv;vhd;vhdl;",
            "py;ipynb;js;mjs;ts;lua;rb;php;pl;r;jl;tcl;",
            "html;htm;css;scss;sass;less;jsx;tsx;vue;svelte;astro;wasm"
        ),
        "font" => "ttf;otf;ttc;woff;woff2;eot;bdf;pcf",
        "diagram" => {
            "excalidraw;fig;rtb;tldraw;tldr;canvas;one;onepkg;xopp;jam;drawio;dio;vsdx;vsd;omni;graffle;dia;gliffy;mmd;mermaid;puml;iuml;gv;dot;d2;xmind;mm;mmap;opml;smmx"
        }
        "cad" => concat!(
            "dwg;dxf;step;stp;iges;igs;sat;x_t;x_b;fcstd;scad;sldprt;sldasm;ipt;iam;rvt;ifc;3dm;catpart;prt;skp;pln;",
            "stl;obj;3mf;gcode;bgcode;amf;ctb;goo;blend;fbx;gltf;glb;usd;usda;usdc;usdz;abc;dae;ply;vdb"
        ),
        "gis" => "kml;kmz;gpx;geojson;shp;shx;dbf;geotiff;las;laz;osm;pbf;kap;bsb;s57;s63;fpl",
        "data" => concat!(
            "json;jsonc;json5;yaml;yml;xml;toml;ini;env;hcl;tf;nix;kdl;plist;conf;cfg;",
            "parquet;avro;orc;arrow;feather;protobuf;pb;msgpack;cbor;bson;hdf5;h5;nc;",
            "db;sqlite;sqlite3;sql;mdb;accdb;dbf;frm;ibd;wal;shm;rrd"
        ),
        "cert" => "pem;crt;cer;key;pub;pfx;p12;der;csr;asc;gpg;pgp;kdbx;age",
        _ => return None,
    })
}

/// File types people search for by name: a bare word that also means "files of this type".
fn type_word(w: &str) -> Option<&'static str> {
    Some(match w {
        "pdf" => "pdf",
        "word" => "doc;docx;docm;dot;dotx;odt;rtf",
        "excel" | "spreadsheet" | "spreadsheets" => "xls;xlsx;xlsm;xlsb;xlt;xltx;ods;csv",
        "powerpoint" | "presentation" | "presentations" => "ppt;pptx;pptm;pps;ppsx;odp",
        _ => return None,
    })
}

fn ext_list(v: &str) -> Vec<Vec<u8>> {
    v.split(';')
        .filter(|s| !s.is_empty())
        .map(|s| s.trim_start_matches('.').to_lowercase().into_bytes())
        .collect()
}

fn term(t: &str, found: &mut Found) -> Result<Option<Node>, String> {
    let (neg, mut t) = match t.strip_prefix('!') {
        Some(r) => (true, r),
        None => (false, t),
    };
    let (mut case, mut re, mut path) = (found.matching.case, found.matching.regex, found.matching.path);
    let mut leaves = Vec::new();
    while let Some((k, v)) = t.split_once(':') {
        // `ext:` / `dm:` / `size:`… with nothing after it is a half-typed term: ignore it while typing
        const VALUED: &[&str] = &[
            "ext",
            "size",
            "dm",
            "datemodified",
            "dc",
            "datecreated",
            "da",
            "dateaccessed",
            "len",
            "depth",
            "content",
            "parent",
            "under",
        ];
        if v.is_empty() && VALUED.contains(&k.to_ascii_lowercase().as_str()) {
            t = "";
            break;
        }
        match k.to_ascii_lowercase().as_str() {
            "case" => case = true,
            "nocase" => case = false,
            "regex" => re = true,
            "path" => path = true,
            "file" | "files" => leaves.push(Leaf::Folder(false)),
            "folder" | "folders" => leaves.push(Leaf::Folder(true)),
            "ext" => {
                leaves.push(Leaf::Ext(ext_list(v)));
                t = "";
                break;
            }
            "size" => {
                let (lo, hi) = size(v).ok_or_else(|| format!("bad size: {v}"))?;
                leaves.push(Leaf::Size(lo, hi));
                t = "";
                break;
            }
            "dupe" | "sizedupe" | "namesizedupe" if v.is_empty() || k.eq_ignore_ascii_case("dupe") => {
                found.dupe = Some(match (k.to_ascii_lowercase().as_str(), v.to_ascii_lowercase().as_str()) {
                    ("sizedupe", _) | ("dupe", "size") => Dupe::Size,
                    ("namesizedupe", _) | ("dupe", "namesize" | "name;size") => Dupe::NameSize,
                    _ => Dupe::Name,
                });
                t = "";
                break;
            }
            "empty" => {
                leaves.push(Leaf::EmptyDir);
                t = v;
                continue;
            }
            "depth" => {
                let (lo, hi) = range(v, |s| s.parse::<i64>().ok().map(|n| (n, n.saturating_add(1)))).ok_or_else(|| format!("bad depth: {v}"))?;
                leaves.push(Leaf::Depth(lo, hi));
                t = "";
                break;
            }
            "content" => {
                let p = if case { v.to_string() } else { v.to_ascii_lowercase() };
                if p.is_empty() {
                    return Err("content: needs text".into());
                }
                if found.contents.len() == MAX_CONTENTS {
                    return Err(format!("too many content: terms (at most {MAX_CONTENTS})"));
                }
                leaves.push(Leaf::Content(found.contents.len()));
                found.contents.push((p.as_bytes().to_vec(), case));
                t = "";
                break;
            }
            "parent" | "under" => {
                let p = v.trim_end_matches('/').to_lowercase();
                let p = if p.is_empty() { "/".to_string() } else { p };
                let n = found.paths;
                found.paths += 1;
                leaves.push(if k.eq_ignore_ascii_case("parent") {
                    Leaf::Parent(p.into_bytes(), n)
                } else {
                    Leaf::Under(format!("{}/", p.trim_end_matches('/')).into_bytes(), n)
                });
                t = "";
                break;
            }
            kk @ ("dm" | "datemodified" | "dc" | "datecreated" | "da" | "dateaccessed") => {
                let (lo, hi) = range(v, date).ok_or_else(|| format!("bad date: {v}"))?;
                leaves.push(match kk {
                    "dm" | "datemodified" => Leaf::Mtime(lo, hi),
                    "dc" | "datecreated" => Leaf::Created(lo, hi),
                    _ => Leaf::Accessed(lo, hi),
                });
                t = "";
                break;
            }
            "len" => {
                let (lo, hi) = range(v, |s| s.parse::<i64>().ok().map(|n| (n, n.saturating_add(1)))).ok_or_else(|| format!("bad length: {v}"))?;
                leaves.push(Leaf::Len(lo, hi));
                t = "";
                break;
            }
            m => match macro_exts(m) {
                Some(exts) => {
                    leaves.push(Leaf::Folder(false));
                    leaves.push(Leaf::Ext(ext_list(exts)));
                }
                None => break, // not a modifier: `foo:bar` is literal text
            },
        }
        t = v;
    }
    // a bare type word: the name containing it, or a file of that type
    let typed = (!re && !path && !case && leaves.is_empty()).then(|| type_word(&t.to_lowercase())).flatten();
    if !t.is_empty() {
        let mut fold = false;
        let pat = if re {
            let src = if case { t.to_string() } else { format!("(?i){t}") };
            found.regexes += 1;
            if found.regexes > MAX_REGEXES {
                return Err(format!("too many regex: terms (at most {MAX_REGEXES})"));
            }
            let re = RegexBuilder::new(&src).size_limit(REGEX_SIZE).dfa_size_limit(REGEX_CACHE).build();
            Pat::Re(re.map_err(|e| e.to_string())?)
        } else {
            let mut p = if case { t.to_string() } else { t.to_lowercase() };
            if !found.matching.diacritics {
                let folded: String = p.chars().flat_map(base_letters).collect();
                // an accent alone would leave nothing, which is in every name
                if !folded.is_empty() {
                    (p, fold) = (folded, true);
                }
            }
            let words = found.matching.whole_words;
            if p.contains(['*', '?']) {
                Pat::Glob(p.into_bytes(), case)
            } else if p.starts_with('/') {
                Pat::Start(p.into_bytes(), case, words)
            } else {
                Pat::Sub(Finder::new(p.as_bytes()).into_owned(), case, words)
            }
        };
        leaves.push(if path || t.contains('/') {
            found.paths += 1;
            Leaf::Path(pat, fold, found.paths - 1)
        } else {
            Leaf::Name(pat, fold)
        });
    }
    if leaves.is_empty() {
        return Ok(None); // a pure flag like `dupe:`
    }
    let mut node = if leaves.len() == 1 {
        Node::Leaf(leaves.pop().unwrap())
    } else {
        Node::All(leaves.into_iter().map(Node::Leaf).collect())
    };
    if let Some(exts) = typed {
        node = Node::Any(vec![
            node,
            Node::All(vec![Node::Leaf(Leaf::Folder(false)), Node::Leaf(Leaf::Ext(ext_list(exts)))]),
        ]);
    }
    if neg {
        node = Node::Not(Box::new(node));
    }
    Ok(Some(node))
}

/// `a..b`, `>a`, `>=a`, `<a`, `<=a`, `=a`, `a`, where `f` maps a value to its half-open span.
fn range(v: &str, f: impl Fn(&str) -> Option<(i64, i64)>) -> Option<(i64, i64)> {
    if let Some((a, b)) = v.split_once("..") {
        return Some((f(a)?.0, f(b)?.1));
    }
    for (op, pick) in [(">=", 0), ("<=", 1), (">", 2), ("<", 3), ("=", 4)] {
        if let Some(r) = v.strip_prefix(op) {
            let (a, b) = f(r)?;
            return Some(match pick {
                0 => (a, i64::MAX),
                1 => (i64::MIN, b),
                2 => (b, i64::MAX),
                3 => (i64::MIN, a),
                _ => (a, b),
            });
        }
    }
    f(v)
}

const K: i64 = 1024;

fn size(v: &str) -> Option<(i64, i64)> {
    Some(match v.to_ascii_lowercase().as_str() {
        "empty" => (0, 1),
        "tiny" => (0, 10 * K),
        "small" => (10 * K, 100 * K),
        "medium" => (100 * K, K * K),
        "large" => (K * K, 16 * K * K),
        "huge" => (16 * K * K, 128 * K * K),
        "gigantic" => (128 * K * K, i64::MAX),
        v => return range(v, |s| size_value(s).map(|n| (n, n.saturating_add(1)))),
    })
}

fn size_value(s: &str) -> Option<i64> {
    let s = s.to_ascii_lowercase();
    let split = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    let n: f64 = s[..split].parse().ok()?;
    let unit = match &s[split..] {
        "" | "b" => 1,
        "k" | "kb" => K,
        "m" | "mb" => K * K,
        "g" | "gb" => K * K * K,
        "t" | "tb" => K * K * K * K,
        _ => return None,
    };
    Some((n * unit as f64) as i64)
}

/// The start of a day in seconds, where the clock skips midnight the first moment after it. Counted
/// without a `Timestamp`, because those end two days before the last date.
fn midnight(d: Date, tz: &TimeZone) -> i64 {
    let offset = match tz.to_ambiguous_timestamp(d.at(0, 0, 0, 0)).offset() {
        AmbiguousOffset::Unambiguous { offset } => offset,
        AmbiguousOffset::Gap { before, .. } | AmbiguousOffset::Fold { before, .. } => before,
    };
    d.duration_since(Date::constant(1970, 1, 1)).as_secs() - i64::from(offset.seconds())
}

fn date(v: &str) -> Option<(i64, i64)> {
    date_at(v, &ZonedDateTime::now())
}

fn date_at(v: &str, now: &ZonedDateTime) -> Option<(i64, i64)> {
    let today = now.date();
    let tz = now.time_zone();
    // from the start of the first day to the end of the last; jiff has no day after 9999-12-31
    let span = |first: Date, last: Date| {
        let end = last.tomorrow().map_or_else(|_| midnight(last, tz) + 86_400, |d| midnight(d, tz));
        (midnight(first, tz), end)
    };
    let v = v.to_ascii_lowercase();
    Some(match v.as_str() {
        "today" => span(today, today),
        "yesterday" => {
            let d = today.yesterday().ok()?;
            span(d, d)
        }
        "thisweek" => {
            let mon = today.checked_sub(i64::from(today.weekday().to_monday_zero_offset()).days()).ok()?;
            span(mon, mon.saturating_add(6.days()))
        }
        "thismonth" => span(today.first_of_month(), today.last_of_month()),
        "thisyear" => span(today.first_of_year(), today.last_of_year()),
        v if v.starts_with("last") => {
            let r = &v[4..];
            let split = r.find(|c: char| !c.is_ascii_digit()).unwrap_or(r.len());
            let n: i64 = if split == 0 { 1 } else { r[..split].parse().ok()? };
            let days = match r[split..].trim_end_matches('s') {
                "day" => 1,
                "week" => 7,
                "month" => 30,
                "year" => 365,
                _ => return None,
            };
            (now.timestamp().as_second().saturating_sub(n.saturating_mul(days * 86_400)), i64::MAX)
        }
        v => {
            let p: Vec<&str> = v.split('-').collect();
            // years are 0 to 9999: a minus sign is a separator here, and jiff refuses later ones
            let y: i16 = p.first()?.parse().ok()?;
            match p.len() {
                1 => {
                    let d = Date::new(y, 1, 1).ok()?;
                    span(d, d.last_of_year())
                }
                2 => {
                    let d = Date::new(y, p[1].parse().ok()?, 1).ok()?;
                    span(d, d.last_of_month())
                }
                3 => {
                    let d = Date::new(y, p[1].parse().ok()?, p[2].parse().ok()?).ok()?;
                    span(d, d)
                }
                _ => return None,
            }
        }
    })
}

fn glob(p: &[u8], s: &[u8]) -> bool {
    let (mut pi, mut si, mut star, mut mark) = (0, 0, None, 0);
    while si < s.len() {
        if pi < p.len() && (p[pi] == b'?' || p[pi] == s[si]) {
            pi += 1;
            si += 1;
        } else if pi < p.len() && p[pi] == b'*' {
            star = Some(pi);
            mark = si;
            pi += 1;
        } else if let Some(sp) = star {
            pi = sp + 1;
            mark += 1;
            si = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == b'*' {
        pi += 1;
    }
    pi == p.len()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{NO_PARENT, Order, Sort};

    fn fixture() -> Index {
        let now = jiff::Timestamp::now().as_second();
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let home = ix.push(root, b"home", Kind::Dir, 0, 0, 0o755, 0, 0);
        let alex = ix.push(home, b"alex", Kind::Dir, 0, 0, 0o700, 1000, 1000);
        ix.push(alex, b"notes.txt", Kind::File, 100, now, 0o644, 1000, 1000);
        ix.push(alex, b"Photo.JPG", Kind::File, 2 << 20, 0, 0o644, 1000, 1000);
        ix.push(alex, b"my file.txt", Kind::File, 0, 0, 0o644, 1000, 1000);
        let proj = ix.push(alex, b"proj", Kind::Dir, 0, 0, 0o755, 1000, 1000);
        ix.push(proj, b"main.rs", Kind::File, 10, 0, 0o644, 1000, 1000);
        let etc = ix.push(root, b"etc", Kind::Dir, 0, 0, 0o755, 0, 0);
        ix.push(etc, b"hosts", Kind::File, 200, 0, 0o644, 0, 0);
        ix
    }

    fn names(ix: &Index, q: &str) -> Vec<String> {
        let q = Query::parse(q).unwrap();
        ix.search(&q, Sort::Name, false, None)
            .into_iter()
            .map(|i| String::from_utf8_lossy(ix.name(i)).into_owned())
            .collect()
    }

    #[test]
    fn hidden_files() {
        let mut ix = fixture();
        let alex = ix.lookup(std::path::Path::new("/home/alex")).unwrap();
        let config = ix.push(alex, b".config", Kind::Dir, 0, 0, 0o755, 1000, 1000);
        let app = ix.push(config, b"app", Kind::Dir, 0, 0, 0o755, 1000, 1000);
        ix.push(app, b"notes.toml", Kind::File, 1, 0, 0o644, 1000, 1000);
        ix.push(alex, b".notes", Kind::File, 1, 0, 0o644, 1000, 1000);
        ix.push(alex, b"a.notes", Kind::File, 1, 0, 0o644, 1000, 1000);
        for (root, name) in [(&b"/mnt/.disk"[..], &b"notes 1"[..]), (b"/mnt/a.disk", b"notes 2")] {
            let root = ix.push(NO_PARENT, root, Kind::Dir, 0, 0, 0o755, 0, 0);
            ix.push(root, name, Kind::File, 1, 0, 0o644, 1000, 1000);
        }
        assert_eq!(names(&ix, "notes"), [".notes", "a.notes", "notes 1", "notes 2", "notes.toml", "notes.txt"]);
        let mut q = Query::parse("notes").unwrap();
        q.skip_hidden = true;
        let found = ix.search(&q, Sort::Name, false, None);
        assert_eq!(found.iter().map(|&i| ix.name(i)).collect::<Vec<_>>(), [&b"a.notes"[..], b"notes 2", b"notes.txt"]);
    }

    #[test]
    fn queries() {
        let ix = fixture();
        assert_eq!(ix.path(7), b"/home/alex/proj/main.rs");
        assert_eq!(names(&ix, "notes"), ["notes.txt"]);
        assert_eq!(names(&ix, "ext:jpg"), ["Photo.JPG"]);
        assert_eq!(names(&ix, "pic:"), ["Photo.JPG"]);
        for m in [
            "audio", "video", "pic", "doc", "zip", "exe", "diagram", "cad", "gis", "data", "cert", "lib", "code", "font",
        ] {
            let l = ext_list(macro_exts(m).unwrap());
            assert!(l.iter().all(|e| !e.is_empty() && !e.contains(&b' ')), "{m}: stray separator");
            assert_eq!(l.iter().collect::<std::collections::HashSet<_>>().len(), l.len(), "{m}: duplicate");
        }
        assert!(names(&ix, "cad: | gis: | cert:").is_empty());
        assert!(names(&ix, "case:photo").is_empty());
        assert_eq!(names(&ix, "case:Photo"), ["Photo.JPG"]);
        assert_eq!(names(&ix, "*.rs"), ["main.rs"]);
        assert!(names(&ix, "*.r").is_empty(), "wildcards match the whole name");
        assert_eq!(names(&ix, "proj/main"), ["main.rs"]);
        assert_eq!(names(&ix, "path:alex ext:rs"), ["main.rs"]);
        assert_eq!(names(&ix, "notes | hosts"), ["hosts", "notes.txt"]);
        assert_eq!(names(&ix, "notes|hosts"), ["hosts", "notes.txt"]);
        assert_eq!(names(&ix, "file: !ext:txt"), ["hosts", "main.rs", "Photo.JPG"]);
        assert_eq!(names(&ix, "size:>1mb"), ["Photo.JPG"]);
        assert_eq!(names(&ix, "size:10..100"), ["main.rs", "notes.txt"]);
        assert_eq!(names(&ix, "size:empty"), ["my file.txt"]);
        assert_eq!(names(&ix, "folder: al"), ["alex"]);
        assert_eq!(names(&ix, r"regex:^m.*\.rs$"), ["main.rs"]);
        assert_eq!(names(&ix, "dm:today"), ["notes.txt"]);
        assert_eq!(names(&ix, "dm:last2days"), ["notes.txt"]);
        assert_eq!(
            names(&ix, "dm:<2000"),
            ["/", "alex", "etc", "home", "hosts", "main.rs", "my file.txt", "Photo.JPG", "proj"]
        );
        assert_eq!(names(&ix, "\"my file\""), ["my file.txt"]);
        assert_eq!(names(&ix, "foo:bar").len(), 0);
        assert!(Query::parse("size:>lots").is_err());
        assert!(Query::parse("regex:(").is_err());
        assert_eq!(names(&ix, "").len(), ix.len());
        assert_eq!(names(&ix, "parent:/home/alex file:"), ["my file.txt", "notes.txt", "Photo.JPG"]);
        assert_eq!(names(&ix, "under:/home/alex/ ext:rs"), ["main.rs"]);
        // a slash in front is the root
        assert_eq!(names(&ix, "/home/alex/proj"), ["main.rs", "proj"]);
        assert_eq!(names(&ix, "/HOME/alex/pr file:"), ["main.rs"]);
        for q in ["/alex", "/alex/", "path:/alex/", "case:/Home", "!/ho /home", "/proj/*", "\"/alex/my file\""] {
            assert_eq!(names(&ix, q).len(), 0, "{q}");
        }
        assert_eq!(names(&ix, "alex/proj/").len(), 1);
        assert_eq!(names(&ix, "*/proj/*"), ["main.rs"], "anywhere");
        assert_eq!(names(&ix, "/").len(), ix.len());
        assert_eq!(names(&ix, "under:/home/al").len(), 0, "under: is a folder, not a prefix");
        assert_eq!(names(&ix, "parent:/").len(), 2);
        assert_eq!(names(&ix, "notes ext:"), ["notes.txt"], "empty value is ignored, not match-nothing");
        assert_eq!(names(&ix, "notes dm: size:"), ["notes.txt"]);
        // grouping
        assert_eq!(names(&ix, "<notes|hosts> file:"), ["hosts", "notes.txt"]);
        assert_eq!(names(&ix, "<ext:txt> !<my>"), ["notes.txt"]);
        assert_eq!(names(&ix, "size:>1mb"), ["Photo.JPG"], "> inside a word is still a comparison");
        assert_eq!(names(&ix, "<<notes>>"), ["notes.txt"], "nested groups");
        assert_eq!(names(&ix, "len:5"), ["hosts"]);
        assert_eq!(names(&ix, "len:4 folder:"), ["alex", "home", "proj"]);
        assert_eq!(names(&ix, "len:<4 folder:"), ["/", "etc"]);
    }

    const PLAIN: Matching = Matching { case: false, regex: false, diacritics: true, path: false, whole_words: false };
    const CASE: Matching = Matching { case: true, ..PLAIN };
    const REGEX: Matching = Matching { regex: true, ..PLAIN };
    const BOTH: Matching = Matching { case: true, ..REGEX };

    fn names_as(ix: &Index, q: &str, matching: Matching) -> Vec<String> {
        let q = Query::parse_as(q, matching).unwrap_or_else(|e| panic!("{q}: {e}"));
        let hits = ix.search(&q, Sort::Name, false, None);
        hits.into_iter().map(|i| String::from_utf8_lossy(ix.name(i)).into_owned()).collect()
    }

    /// Two spellings of each name, and names with signs that mean something in a query.
    fn spellings() -> Index {
        let now = jiff::Timestamp::now().as_second();
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let dir = ix.push(root, b"Docs", Kind::Dir, 0, 0, 0o755, 0, 0);
        for (name, size, mtime) in [
            ("Report.TXT", 5000, now),
            ("report.txt", 10, 0),
            ("\u{c9}cole.md", 1, 0),
            ("\u{e9}cole.md", 1, 0),
            ("size:9", 1, 0),
            ("table.xlsx", 1, 0),
            ("excel.md", 1, 0),
        ] {
            ix.push(dir, name.as_bytes(), Kind::File, size, mtime, 0o644, 0, 0);
        }
        ix
    }

    #[test]
    fn match_case() {
        let ix = spellings();
        let (plain, case) = (|q: &str| names_as(&ix, q, Matching::default()), |q: &str| names_as(&ix, q, CASE));
        assert_eq!(plain("Report"), ["Report.TXT", "report.txt"]);
        assert_eq!(case("Report"), ["Report.TXT"]);
        assert_eq!(case("report"), ["report.txt"]);
        assert_eq!(plain("École").len(), 2);
        assert_eq!(case("École"), ["École.md"]);
        assert_eq!(case("école"), ["école.md"]);
        assert_eq!(case("*.TXT"), ["Report.TXT"], "wildcards");
        assert_eq!(case("Docs/rep"), ["report.txt"], "paths");
        assert_eq!(case("/docs/"), [""; 0], "paths from the root");
        assert_eq!(case("!<report|école> file: !xl !excel !size\\:"), ["Report.TXT", "size:9", "École.md"]);
        // a term can still say otherwise
        assert_eq!(case("nocase:report"), ["Report.TXT", "report.txt"]);
        assert_eq!(case("nocase:docs/ Report"), ["Report.TXT"], "only that term");
        // these never had a case
        assert_eq!(case("ext:txt"), ["Report.TXT", "report.txt"]);
        assert_eq!(case("under:/docs report"), ["report.txt"]);
        // as after `case:`
        assert_eq!(plain("excel"), ["table.xlsx", "excel.md"]);
        assert_eq!(case("excel"), plain("case:excel"));
        assert_eq!(case("nocase:excel"), plain("nocase:excel"));
        let texts = |q: &str| Query::parse_as(q, CASE).unwrap().texts().map(|(t, case)| (t.to_vec(), case)).collect::<Vec<_>>();
        assert_eq!(texts("content:Ab nocase:content:Ab"), [(b"Ab".to_vec(), true), (b"ab".to_vec(), false)]);
    }

    #[test]
    fn match_regex() {
        let ix = spellings();
        let (plain, regex, both) =
            (|q: &str| names_as(&ix, q, Matching::default()), |q: &str| names_as(&ix, q, REGEX), |q: &str| names_as(&ix, q, BOTH));
        assert_eq!(regex("^rep"), ["Report.TXT", "report.txt"]);
        assert_eq!(regex("^port"), [""; 0]);
        assert_eq!(regex(r"\.md$ ^é"), ["École.md", "école.md"], "each term is one");
        assert_eq!(regex("regex:^é"), regex("^é"));
        // with a slash, the path; one in front isn't the root, unlike in a plain term
        assert_eq!(regex("^/docs/r.*t$"), ["Report.TXT", "report.txt"]);
        assert_eq!(regex("/report"), ["Report.TXT", "report.txt"]);
        assert_eq!(regex("path:^/docs$"), ["Docs"]);
        // modifiers
        assert_eq!(regex("^r size:>1kb"), ["Report.TXT"]);
        assert_eq!(regex("^r size:<1kb"), ["report.txt"]);
        assert_eq!(regex("^[^e] ext:md"), ["École.md", "école.md"]);
        assert_eq!(regex("t$ dm:today"), ["Report.TXT"]);
        assert_eq!(regex("^. parent:/ file:"), [""; 0]);
        assert_eq!(regex("^r under:/docs"), ["Report.TXT", "report.txt"]);
        assert_eq!(regex("doc:^r"), ["Report.TXT", "report.txt"]);
        assert_eq!(regex("^r dm: size:").len(), 2, "still being typed");
        // `!`, groups and `|`
        assert_eq!(regex("!^r ext:txt"), [""; 0]);
        assert_eq!(regex("file: !<^r|^é|^size> !^t"), ["excel.md"]);
        assert_eq!(regex("<^r|^t> !txt$"), ["table.xlsx"]);
        for q in ["report|école", "report | cole", "table|excel ext:md"] {
            assert_eq!(regex(q), plain(q), "{q}");
        }
        assert_eq!(regex("\"^(rep|tab)\""), ["Report.TXT", "report.txt", "table.xlsx"], "quoted, | is the regex's");
        // what looks like a modifier
        assert_eq!(regex(r"size\:"), ["size:9"]);
        assert_eq!(regex(r"^size\:\d$"), ["size:9"]);
        assert_eq!(regex("size:9"), [""; 0], "a size");
        assert!(Query::parse_as("size:x", REGEX).is_err());
        // no file types
        assert_eq!(regex("excel"), ["excel.md"]);
        // with case
        assert_eq!(both("^Rep"), ["Report.TXT"]);
        assert_eq!(both("^É"), ["École.md"]);
        assert_eq!(both("^/Docs/r"), ["report.txt"]);
        assert_eq!(both("^/docs/r"), [""; 0]);
        assert_eq!(both("nocase:^rep"), ["Report.TXT", "report.txt"]);
        assert_eq!(names_as(&ix, "regex:^rep", CASE), ["report.txt"]);
    }

    #[test]
    fn ignoring_diacritics() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let dir = ix.push(root, "Mötén".as_bytes(), Kind::Dir, 0, 0, 0o755, 0, 0);
        // the third spells é with two characters
        for name in ["resume.txt", "R\u{e9}sum\u{e9}.txt", "re\u{301}sume\u{301}.odt", "Ångström.pdf", "Smørbrød", "smörgås", "Ærlig", "ärlig", "Straße", "strasse", "Łódź", "が", "か", "각", "table.xlsx"] {
            ix.push(dir, name.as_bytes(), Kind::File, 1, 0, 0o644, 0, 0);
        }
        let run = |q: &str, case, regex| names_as(&ix, q, Matching { case, regex, ..Default::default() });
        let find = |q: &str| run(q, false, false);
        for q in ["resume", "résumé", "RÉSUMÉ", "re\u{301}sume\u{301}", "r?s?m?.*"] {
            assert_eq!(find(q).len(), 3, "{q}");
        }
        assert_eq!(names(&ix, "resume").len(), 3, "without any flag");
        assert_eq!(names_as(&ix, "resume", PLAIN), ["resume.txt"]);
        assert_eq!(names_as(&ix, "résumé", PLAIN), ["Résumé.txt"]);
        assert_eq!(find("angstrom"), ["Ångström.pdf"]);
        assert_eq!(find("!resume !ang ext:txt;pdf"), [""; 0]);
        assert_eq!(find("moten/ang"), ["Ångström.pdf"], "paths");
        assert_eq!(find("/moten/res").len(), 3, "from the root");
        // letters of their own
        for q in ["ærlig", "ärlig", "arlig"] {
            assert_eq!(find(q), ["ärlig", "Ærlig"], "{q}");
        }
        for q in ["smø", "smö", "smo", "SMǾ"] {
            assert_eq!(find(q), ["smörgås", "Smørbrød"], "{q}");
        }
        for q in ["straße", "strasse", "STRAẞE", "stras"] {
            assert_eq!(find(q), ["strasse", "Straße"], "{q}");
        }
        assert_eq!(run("Ærl", true, false), ["Ærlig"]);
        assert_eq!(find("aerlig"), [""; 0]);
        assert_eq!((find("lodz").len(), find("łodz").len()), (0, 1));
        assert_eq!((find("か"), find("が"), find("가")), (vec!["か".into()], vec!["が".into()], vec![]));
        assert_eq!(find("\u{301}"), ["re\u{301}sume\u{301}.odt"], "an accent alone is not in everything");
        assert_eq!(find("excel"), ["table.xlsx"], "still a type");
        // with the others
        assert_eq!(run("Resume", true, false), ["Résumé.txt"]);
        assert_eq!(run("^resume", false, true), ["resume.txt"], "a regex says exactly what it means");
        assert_eq!(find("regex:^resume"), ["resume.txt"]);
        // folders by their name
        assert_eq!(find("under:/moten"), [""; 0]);
        let q = Query::parse_as("content:é", Matching::default()).unwrap();
        assert_eq!(q.texts().next().unwrap().0, "é".as_bytes());
    }

    #[test]
    fn match_path() {
        let ix = spellings();
        let path = |q: &str| names_as(&ix, q, Matching { path: true, ..Default::default() });
        assert_eq!(path("docs report"), ["Report.TXT", "report.txt"]);
        assert_eq!(path("docs"), names(&ix, "path:docs"));
        assert_eq!(path("!docs"), ["/"]);
        assert_eq!(path("*/r*.txt"), ["Report.TXT", "report.txt"]);
        assert_eq!(path("r*.txt"), [""; 0], "wildcards are for the whole path");
        assert_eq!(path("docs ext:md excel"), ["excel.md"], "no file types, as after `path:`");
        assert_eq!(names_as(&ix, "^/docs$", Matching { path: true, regex: true, ..Default::default() }), ["Docs"]);
        assert_eq!(names_as(&ix, "docs", Matching { path: true, case: true, ..Default::default() }), [""; 0]);
    }

    #[test]
    fn match_whole_words() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let dir = ix.push(root, b"my docs", Kind::Dir, 0, 0, 0o755, 0, 0);
        for name in ["rep.txt", "report.txt", "my_rep-2.txt", "a re\u{301}p", "rep\u{301} b", "arep rep", "réps", "a-a", "ba-a-a", "straße"] {
            ix.push(dir, name.as_bytes(), Kind::File, 1, 0, 0o644, 0, 0);
        }
        ix.push(dir, b"rep\xff", Kind::File, 1, 0, 0o644, 0, 0);
        let as_ = |q: &str, m: Matching| names_as(&ix, q, Matching { whole_words: true, ..m });
        let find = |q: &str| as_(q, Matching::default());
        let reps = ["a re\u{301}p", "arep rep", "my_rep-2.txt", "rep.txt", "rep\u{301} b", "rep\u{fffd}"];
        assert_eq!(find("rep"), reps, "`_` is no letter");
        assert_eq!(find("rép"), reps);
        assert_eq!(as_("rep", PLAIN), ["arep rep", "my_rep-2.txt", "rep.txt", "rep\u{fffd}"], "an accent on its own is part of the word");
        assert_eq!(find("report"), ["report.txt"]);
        assert_eq!(find("eport"), [""; 0]);
        assert_eq!(find("\"arep rep\""), ["arep rep"]);
        assert_eq!(find("\"rep re\""), [""; 0]);
        assert_eq!(find("a-a"), ["a-a", "ba-a-a"], "matches that overlap");
        assert_eq!(find("strasse"), ["straße"]);
        assert_eq!(find("stras"), [""; 0]);
        assert_eq!(find(".txt rep"), ["my_rep-2.txt", "rep.txt"], "a sign is an edge of its own");
        assert_eq!(find("!rep .txt"), ["report.txt"]);
        // paths
        assert_eq!(find("docs/rep"), ["rep.txt", "rep\u{301} b", "rep\u{fffd}"]);
        assert_eq!(find("ocs/rep"), [""; 0]);
        assert_eq!(find("/my").len(), 12);
        assert_eq!(find("/m"), [""; 0]);
        assert_eq!(as_("docs report", Matching { path: true, ..Default::default() }), ["report.txt"]);
        // these are left alone
        assert_eq!(find("rep*.txt"), ["rep.txt", "report.txt"]);
        assert_eq!(as_("^repo", Matching { regex: true, ..Default::default() }), ["report.txt"]);
        assert_eq!(find("ext:txt under:\"/my docs\" report"), ["report.txt"]);
    }

    #[test]
    fn costly_queries_are_refused() {
        let nested = |n: usize| Query::parse(&format!("{}a{}", "<".repeat(n), ">".repeat(n)));
        assert!(nested(MAX_DEPTH).is_ok());
        assert!(nested(MAX_DEPTH + 1).is_err());
        assert!(nested(MAX_QUERY / 2 - 1).is_err());
        assert!(Query::parse(&"!<".repeat(4000)).is_err());
        assert!(Query::parse(&"a".repeat(MAX_QUERY)).is_ok());
        assert!(Query::parse(&"a".repeat(MAX_QUERY + 1)).is_err());
        assert!(Query::parse(&"regex:x ".repeat(MAX_REGEXES)).is_ok());
        assert!(Query::parse(&"regex:x ".repeat(MAX_REGEXES + 1)).is_err());
        assert!(Query::parse(r"regex:\w{20}").is_ok());
        assert!(Query::parse(r"regex:\w{1000}").is_err());
        assert!(Query::parse_as(r"\w{1000}", REGEX).err().unwrap().contains("size limit"));
        assert!(Query::parse_as(&"x ".repeat(MAX_REGEXES), REGEX).is_ok());
        assert!(Query::parse_as(&"x ".repeat(MAX_REGEXES + 1), REGEX).is_err());
        assert!(Query::parse_as(&"(".repeat(MAX_QUERY), REGEX).is_err());
        assert!(Query::parse(&"content:x ".repeat(MAX_CONTENTS)).is_ok());
        assert!(Query::parse(&"content:x ".repeat(MAX_CONTENTS + 1)).is_err());
    }

    #[test]
    fn extreme_numbers_dont_panic() {
        for q in [
            "dm:262142-12-31",
            "dm:262142",
            "dm:-262143-01-01",
            "dm:-262143",
            "dm:2147483647",
            "dm:>99999-12",
        ] {
            assert!(Query::parse(q).is_err(), "{q}");
        }
        for q in [
            "dm:0000-01-01",
            "dm:9999-12-31",
            "dm:9999",
            "dm:last9223372036854775807years",
            "size:9223372036854775807",
            "size:99999999999999999999tb",
            "len:9223372036854775807",
            "depth:<=9223372036854775807",
        ] {
            assert!(Query::parse(q).is_ok(), "{q}");
        }
    }

    #[test]
    fn dates() {
        // Friday; Stockholm is at +01:00 in winter and +02:00 in summer
        let at = |now: &str, v: &str| date_at(v, &now.parse().unwrap());
        let sthlm = |v: &str| at("2026-12-25T10:00[Europe/Stockholm]", v);
        let day = 86_400;
        let today = 1_798_153_200; // 2026-12-25 00:00 +01:00
        assert_eq!(sthlm("today"), Some((today, today + day)));
        assert_eq!(sthlm("Yesterday"), Some((today - day, today)));
        assert_eq!(sthlm("thisweek"), Some((today - 4 * day, today + 3 * day)));
        assert_eq!(sthlm("thismonth"), Some((today - 24 * day, today + 7 * day)));
        assert_eq!(sthlm("thisyear"), Some((today - 358 * day, today + 7 * day)));
        assert_eq!(sthlm("2026"), sthlm("thisyear"));
        assert_eq!(sthlm("2026-12"), sthlm("thismonth"));
        assert_eq!(sthlm("2026-12-25"), sthlm("today"));
        assert_eq!(sthlm("last2weeks"), Some((today + 10 * 3600 - 14 * day, i64::MAX)));
        let hours = |r: Option<(i64, i64)>| r.map(|(a, b)| (b - a) / 3600);
        assert_eq!(hours(sthlm("2026-03-29")), Some(23), "summer time begins");
        assert_eq!(hours(sthlm("2026-10-25")), Some(25), "summer time ends");
        assert_eq!(hours(sthlm("2024-02")), Some(29 * 24));
        assert_eq!(hours(sthlm("9999-12-31")), Some(24), "the last day there is");
        assert_eq!(sthlm("9999").unwrap().1, 253_402_297_200);
        // in Beirut, summer time begins at midnight, so the day begins at 01:00
        assert_eq!(at("2026-03-29T12:00[Asia/Beirut]", "today"), Some((1_774_735_200, 1_774_818_000)));
        for v in ["2026-02-29", "2026-13", "2026-00", "10000", "-1", "2026-1-1-1", "lastfortnight", ""] {
            assert_eq!(sthlm(v), None, "{v}");
        }
    }

    #[test]
    fn dupes_depth_empty() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let a = ix.push(root, b"a", Kind::Dir, 0, 0, 0o755, 0, 0);
        let b = ix.push(root, b"b", Kind::Dir, 0, 0, 0o755, 0, 0);
        ix.push(root, b"void", Kind::Dir, 0, 0, 0o755, 0, 0);
        ix.push(a, b"Report.pdf", Kind::File, 500, 0, 0o644, 0, 0);
        ix.push(b, b"report.pdf", Kind::File, 500, 0, 0o644, 0, 0);
        ix.push(b, b"other.bin", Kind::File, 500, 0, 0o644, 0, 0);
        ix.push(a, b"unique.txt", Kind::File, 7, 0, 0o644, 0, 0);
        let mounted = ix.push(NO_PARENT, b"/boot/efi", Kind::Dir, 0, 0, 0o755, 0, 0);
        let efi = ix.push(mounted, b"BOOTX64.EFI", Kind::File, 9, 0, 0o644, 0, 0);
        let n = |q: &str| names(&ix, q);
        assert_eq!(n("dupe:"), ["Report.pdf", "report.pdf"], "case-insensitive name dupes");
        assert_eq!(n("sizedupe:").len(), 3);
        assert_eq!(
            n("dupe:size ext:bin|txt"),
            Vec::<String>::new(),
            "a single 500-byte .bin has no dupe among these hits"
        );
        assert_eq!(n("namesizedupe: report"), ["Report.pdf", "report.pdf"]);
        assert_eq!(n("empty:"), ["void"]);
        assert_eq!(n("depth:1 folder:"), ["a", "b", "void"]);
        assert_eq!(
            n("depth:>1"),
            ["/boot/efi", "BOOTX64.EFI", "other.bin", "Report.pdf", "report.pdf", "unique.txt"]
        );
        assert_eq!((ix.depth(mounted), ix.depth(efi)), (2, 3));
    }

    #[test]
    fn unicode_and_times() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let c = ix.push(root, "Écoles CAFÉ.txt".as_bytes(), Kind::File, 1, 0, 0o644, 0, 0);
        ix.push(root, "straße.md".as_bytes(), Kind::File, 1, 0, 0o644, 0, 0);
        let now = jiff::Timestamp::now().as_second();
        ix.entries[c as usize].btime = now;
        ix.entries[c as usize].atime = now;
        let n = |q: &str| names_as(&ix, q, PLAIN);
        assert_eq!(n("école"), ["Écoles CAFÉ.txt"], "Unicode case-insensitive");
        assert_eq!(n("café"), ["Écoles CAFÉ.txt"]);
        assert_eq!(n("STRASSE"), Vec::<String>::new(), "lowercasing, not full folding: ß stays ß");
        assert_eq!(n("STRAßE"), ["straße.md"]);
        assert_eq!(n("case:café"), Vec::<String>::new());
        assert_eq!(n("dc:today"), ["Écoles CAFÉ.txt"]);
        assert_eq!(n("da:today file:"), ["Écoles CAFÉ.txt"]);
        assert_eq!(n("dc:<2000"), Vec::<String>::new(), "unknown birth time never matches");
        assert_eq!(n("len:9"), ["straße.md"], "characters, not bytes");
    }

    #[test]
    fn narrowing_only_for_plain_words() {
        assert!(narrows("repo", "repor"));
        assert!(narrows("repo", "repo 2026"));
        assert!(!narrows("repo", "repo"), "same query: nothing to narrow");
        assert!(!narrows("repo", "repo|x"), "OR widens");
        assert!(!narrows("repo", "repo/src"), "a / turns it into a path match");
        assert!(!narrows("pic", "pic:"), "a modifier is not a name");
        assert!(!narrows("pd", "pdf"), "type words also match by type");
        assert!(!narrows("a b", "a c"));
        assert!(!narrows("", "a"));
    }

    #[test]
    fn typed_types_rank_first() {
        let now = jiff::Timestamp::now().as_second();
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        for n in ["a.iso.xml", "b.iso", "Budget.XLSX", "excel tips.txt", "password.txt", "report.docx", "z.iso"] {
            ix.push(root, n.as_bytes(), Kind::File, 1, now, 0o644, 0, 0);
        }
        ix.push(root, b"word", Kind::Dir, 0, now, 0o755, 0, 0);
        let run = |q: &str| -> Vec<String> {
            let q = Query::parse(q).unwrap();
            ix.search(&q, Sort::Name, false, None)
                .into_iter()
                .map(|i| String::from_utf8_lossy(ix.name(i)).into_owned())
                .collect()
        };
        assert_eq!(run(".iso"), ["b.iso", "z.iso", "a.iso.xml"]);
        assert_eq!(run("excel"), ["Budget.XLSX", "excel tips.txt"]);
        assert_eq!(run("budget excel"), ["Budget.XLSX"]);
        assert_eq!(run("word"), ["report.docx", "password.txt", "word"]);
        assert_eq!(run("case:word"), ["password.txt", "word"], "modifiers turn type words off");
        assert_eq!(run("!excel"), ["/", "a.iso.xml", "b.iso", "password.txt", "report.docx", "word", "z.iso"]);
    }

    #[test]
    fn partial_sort_matches_full() {
        let ix = fixture();
        let none = std::sync::atomic::AtomicBool::new(false);
        for qs in ["", ".txt", "excel"] {
            let q = Query::parse(qs).unwrap();
            for sort in [Sort::Name, Sort::Path, Sort::Size, Sort::Mtime, Sort::Ext] {
                for desc in [false, true] {
                    let full = ix.search(&q, sort, desc, None);
                    for top in 0..full.len() {
                        let (mut hits, sorted) = ix.search_top(&q, sort, desc, None, Some(top), &none);
                        assert_eq!(hits[..sorted], full[..sorted], "{qs:?} {sort:?} {desc} top {top}");
                        ix.sort_rest(&mut hits[sorted..], &q, &Order { sort, desc, ..Default::default() }, None, &Default::default());
                        assert_eq!(hits, full, "{qs:?} {sort:?} {desc} top {top} rest");
                    }
                }
            }
        }
        let (hits, _) = ix.search_top(&Query::parse("").unwrap(), Sort::Name, false, None, None, &std::sync::atomic::AtomicBool::new(true));
        assert!(hits.is_empty(), "cancelled");
    }

    /// By the folder that a hit is in, then by name, with folders first in each folder.
    #[test]
    fn sorting_by_path() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        let dir = |ix: &mut Index, parent, name: &str| ix.push(parent, name.as_bytes(), Kind::Dir, 0, 0, 0o755, 0, 0);
        let file = |ix: &mut Index, parent, name: &str| ix.push(parent, name.as_bytes(), Kind::File, 0, 0, 0o644, 0, 0);
        let home = dir(&mut ix, root, "home");
        let me = dir(&mut ix, home, "me");
        let old = dir(&mut ix, home, "me-old");
        let data = dir(&mut ix, root, "Data");
        let sub = dir(&mut ix, me, "sub");
        for (parent, name) in [(sub, "s"), (old, "o"), (me, "10"), (me, "9"), (data, "d2"), (data, "d1"), (root, "a")] {
            file(&mut ix, parent, name);
        }
        // a disk with an index of its own
        let disk = ix.push(NO_PARENT, b"/home/disk", Kind::Dir, 0, 0, 0o755, 0, 0);
        file(&mut ix, disk, "f");
        let q = Query::parse("").unwrap();
        let all: Vec<u32> = (0..ix.len() as u32).collect();
        let sorted = |desc, folders_first| {
            let order = Order { sort: Sort::Path, desc, folders_first, natural: true };
            let (hits, _) = ix.rank(all.clone(), &q, &order, None, &Default::default(), None);
            for top in 1..all.len() {
                let (mut part, n) = ix.rank(all.clone(), &q, &order, None, &Default::default(), Some(top));
                ix.sort_rest(&mut part[n..], &q, &order, None, &Default::default());
                assert_eq!(part, hits, "{order:?} top {top}");
            }
            hits.into_iter().map(|i| String::from_utf8_lossy(&ix.path(i)).into_owned()).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            sorted(false, true),
            "/ /Data /home /a /Data/d1 /Data/d2 /home/disk /home/me /home/me-old /home/disk/f \
             /home/me/sub /home/me/9 /home/me/10 /home/me/sub/s /home/me-old/o"
        );
        assert_eq!(
            sorted(true, false),
            "/home/me-old/o /home/me/sub/s /home/me/sub /home/me/10 /home/me/9 /home/disk/f \
             /home/me-old /home/me /home/disk /Data/d2 /Data/d1 /home /Data /a /"
        );
    }

    #[test]
    fn folders_first_and_natural() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        for name in ["100.mp3", "20.mp3", "3.mp3", "03.mp3", "x.mp3", "3a.mp3", "v1.10", "v1.9", "99999999999999999999999.mp3"] {
            ix.push(root, name.as_bytes(), Kind::File, 1, 0, 0o644, 0, 0);
        }
        for name in ["d20", "d3", "~z"] {
            ix.push(root, name.as_bytes(), Kind::Dir, 4096, 0, 0o755, 0, 0);
        }
        let q = Query::parse("").unwrap();
        let all: Vec<u32> = (1..ix.len() as u32).collect();
        let sorted = |order: Order| {
            let (hits, _) = ix.rank(all.clone(), &q, &order, None, &Default::default(), None);
            // a partial sort must agree
            for top in [1, 4, 8] {
                let (mut part, n) = ix.rank(all.clone(), &q, &order, None, &Default::default(), Some(top));
                ix.sort_rest(&mut part[n..], &q, &order, None, &Default::default());
                assert_eq!(part, hits, "{order:?} top {top}");
            }
            hits.into_iter().map(|i| String::from_utf8_lossy(ix.name(i)).into_owned()).collect::<Vec<_>>()
        };
        let (folders, files) = (
            ["d3", "d20", "~z"].map(String::from),
            ["03.mp3", "3.mp3", "3a.mp3", "20.mp3", "100.mp3", "99999999999999999999999.mp3", "v1.9", "v1.10", "x.mp3"].map(String::from),
        );
        let back = |names: &[String]| names.iter().rev().cloned().collect::<Vec<_>>();
        for sort in [Sort::Name, Sort::Path] {
            let both = Order { sort, folders_first: true, natural: true, ..Default::default() };
            assert_eq!(sorted(both), [&folders[..], &files[..]].concat());
            // backwards, the folders stay in front
            assert_eq!(sorted(Order { desc: true, ..both }), [back(&folders), back(&files)].concat());
            // without the flags, it is the plain order
            assert_eq!(sorted(Order { sort, ..Default::default() })[..4], ["03.mp3", "100.mp3", "20.mp3", "3.mp3"]);
            assert_eq!(sorted(Order { sort, natural: true, ..Default::default() }).last().unwrap(), "~z");
        }
    }

    #[test]
    fn sorting() {
        let ix = fixture();
        let q = Query::parse("file:").unwrap();
        let by_size: Vec<_> = ix.search(&q, Sort::Size, true, None).into_iter().map(|i| ix.entries[i as usize].size).collect();
        assert_eq!(by_size, [2 << 20, 200, 100, 10, 0]);
        let by_path: Vec<_> = ix
            .search(&q, Sort::Path, false, None)
            .into_iter()
            .map(|i| String::from_utf8_lossy(&ix.path(i)).into_owned())
            .collect();
        assert_eq!(
            by_path,
            [
                "/etc/hosts",
                "/home/alex/my file.txt",
                "/home/alex/notes.txt",
                "/home/alex/Photo.JPG",
                "/home/alex/proj/main.rs"
            ]
        );
    }

    #[test]
    fn visibility() {
        use crate::Cred;
        let ix = fixture();
        let q = Query::parse("file:").unwrap();
        let count = |c: Cred| ix.search(&q, Sort::Name, false, Some(&c)).len();
        assert_eq!(count(Cred { uid: 0, gids: vec![0] }), 5);
        assert_eq!(count(Cred { uid: 1000, gids: vec![1000] }), 5);
        // alex/ is 0700: another user sees /etc/hosts only, nothing under alex/ (incl. proj/main.rs)
        assert_eq!(count(Cred { uid: 1001, gids: vec![1001] }), 1);
        let dirs = Query::parse("folder: alex").unwrap();
        assert_eq!(
            ix.search(&dirs, Sort::Name, false, Some(&Cred { uid: 1001, gids: vec![] })).len(),
            1,
            "the 0700 dir itself is listable from home/"
        );
        for matching in [CASE, REGEX, BOTH] {
            let q = Query::parse_as("s", matching).unwrap();
            let count = |uid| ix.search(&q, Sort::Name, false, Some(&Cred { uid, gids: vec![uid] })).len();
            assert_eq!((count(1000), count(1001)), (3, 1), "{matching:?}: notes.txt, main.rs and hosts, or only hosts");
        }
    }
}
