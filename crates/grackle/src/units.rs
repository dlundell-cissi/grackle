//! Decimal sizes in the query. The daemon counts `size:>1mb` in powers of 1024, but takes plain
//! bytes too, so the units are turned into bytes just before a query is sent.

use std::ops::Range;

/// Modifiers that the daemon looks behind: `file:size:>1mb` is a size filter as well. After any
/// other one, the rest of the term is that one's value or literal text.
pub const PREFIXES: &[&str] = &[
    "case", "nocase", "regex", "path", "file", "files", "folder", "folders", "empty", // flags
    "audio", "video", "pic", "doc", "zip", "exe", "lib", "code", "font", "diagram", "cad", "gis", "data", "cert", // file types
];

/// `query` with every amount in a `size:` filter written in bytes, 1 KB being 1000. All else stays
/// as it is, also filters that the daemon will reject, so that its message shows what was typed.
pub fn sizes_to_bytes(query: &str) -> String {
    // by character, because an amount can have quotes inside, which must stay
    let mut out: Vec<String> = query.chars().map(String::from).collect();
    for term in terms(query) {
        for (start, end, bytes) in amounts(&term.text).unwrap_or_default() {
            for (i, at) in term.at[start..end].iter().enumerate() {
                out[*at] = if i == 0 { bytes.to_string() } else { String::new() };
            }
        }
    }
    out.concat()
}

/// A term without its quotes, or an operator.
#[derive(Default)]
pub struct Term {
    /// `|`, `<`, `>`, or `!` for `!<`. The text is empty then.
    pub op: Option<char>,
    pub text: String,
    /// Where in the query each of its characters is, and where all of it is, with the quotes.
    pub at: Vec<usize>,
    pub span: Range<usize>,
}

/// Split like `tokens` in the daemon's `query.rs`.
pub fn terms(query: &str) -> Vec<Term> {
    let mut out = Vec::new();
    let mut cur: Option<Term> = None;
    let mut quoted = false;
    let mut chars = query.chars().enumerate().peekable();
    while let Some((i, c)) = chars.next() {
        let closes = |next: Option<&(usize, char)>| next.is_none_or(|(_, n)| n.is_whitespace() || matches!(n, '|' | '>'));
        let text = cur.as_ref().map_or("", |t| &t.text);
        let op = |op: char, start: usize| Term {
            op: Some(op),
            span: start..i + 1,
            ..Default::default()
        };
        match c {
            '|' if !quoted => {
                out.extend(cur.take());
                out.push(op('|', i));
            }
            '<' if !quoted && matches!(text, "" | "!") => {
                let start = cur.as_ref().map_or(i, |t| t.span.start);
                out.push(op(if text == "!" { '!' } else { '<' }, start));
                cur = None;
            }
            '>' if !quoted && !text.ends_with(':') && closes(chars.peek()) => {
                out.extend(cur.take());
                out.push(op('>', i));
            }
            c if c.is_whitespace() && !quoted => out.extend(cur.take()),
            c => {
                let cur = cur.get_or_insert_with(|| Term {
                    span: i..i,
                    ..Default::default()
                });
                cur.span.end = i + 1;
                if c == '"' {
                    quoted = !quoted;
                } else {
                    cur.text.push(c);
                    cur.at.push(i);
                }
            }
        }
    }
    out.extend(cur);
    out
}

/// The amounts in a term that is a valid size filter: start, end and number of bytes. The offsets
/// count characters as well as bytes, because everything up to the end of a valid filter is ASCII.
fn amounts(term: &str) -> Option<Vec<(usize, usize, i64)>> {
    let mut start = usize::from(term.starts_with('!'));
    let value = loop {
        let (key, rest) = term[start..].split_once(':')?;
        start += key.len() + 1;
        let key = key.to_ascii_lowercase();
        if key == "size" {
            break rest;
        }
        if !PREFIXES.contains(&key.as_str()) {
            return None;
        }
    };
    let amount = |from: usize, to: usize| Some((start + from, start + to, bytes(&value[from..to])?));
    if let Some(dots) = value.find("..") {
        return Some(vec![amount(0, dots)?, amount(dots + 2, value.len())?]);
    }
    let op = [">=", "<=", ">", "<", "="].into_iter().find(|op| value.starts_with(op)).unwrap_or_default();
    Some(vec![amount(op.len(), value.len())?])
}

/// "1.5gb" -> 1500000000
fn bytes(amount: &str) -> Option<i64> {
    let split = amount.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(amount.len());
    let n: f64 = amount[..split].parse().ok()?;
    let unit = match amount[split..].to_ascii_lowercase().as_str() {
        "" | "b" => 1.,
        "k" | "kb" => 1e3,
        "m" | "mb" => 1e6,
        "g" | "gb" => 1e9,
        "t" | "tb" => 1e12,
        _ => return None,
    };
    Some((n * unit).round() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use grackle_index::query::Query;
    use grackle_index::{Index, Kind, NO_PARENT, Sort};

    #[test]
    fn converts() {
        for (typed, sent) in [
            ("size:>1mb", "size:>1000000"),
            ("size:>=1.5GB", "size:>=1500000000"),
            ("size:<2k", "size:<2000"),
            ("size:<=1t", "size:<=1000000000000"),
            ("size:=0.29gb", "size:=290000000"),
            ("size:1mb..10mb", "size:1000000..10000000"),
            ("size:500..1kb", "size:500..1000"),
            ("SIZE:3m å", "SIZE:3000000 å"),
            ("å !size:>1mb|size:<1kb b", "å !size:>1000000|size:<1000 b"),
            ("a <size:>1mb|b> c", "a <size:>1000000|b> c"),
            ("!<size:>1mb >", "!<size:>1000000 >"),
            ("ext:pdf <size:>1kb >", "ext:pdf <size:>1000 >"),
            ("file:size:>1mb pic:size:>1mb", "file:size:>1000000 pic:size:>1000000"),
            // quotes only protect spaces and operators
            (
                "\"size:>1mb\" size:\">1mb\" size:>1\"mb\"",
                "\"size:>1000000\" size:\">1000000\" size:>1000000\"\"",
            ),
        ] {
            assert_eq!(sizes_to_bytes(typed), sent);
        }
    }

    #[test]
    fn leaves_the_rest() {
        for q in [
            "",
            "1mb",
            "size",
            "size:",
            "size:>",
            "size:>lots",
            "size:1mb..",
            "size:1mb..lots",
            "size:>1mib",
            "size:>1å",
            "\"size:>1 mb\"",
            "size:large",
            "content:size:>1mb",
            "\"content:is size:>1mb\"",
            "foo:size:>1mb",
            "å:size:>1mb",
            "ext:size:1mb",
            "regex:1mb",
            "!!size:>1mb",
            "len:>1 dm:2026",
        ] {
            assert_eq!(sizes_to_bytes(q), q);
        }
    }

    /// The daemon's own parser has the last word on what a filter is. A file between the decimal
    /// and the binary megabyte tells the two apart.
    #[test]
    fn agrees_with_the_daemon() {
        let mut ix = Index::default();
        let root = ix.push(NO_PARENT, b"/", Kind::Dir, 0, 0, 0o755, 0, 0);
        for (name, size) in [("small.jpg", 999_999), ("between.jpg", 1_020_000), ("big.jpg", 1_100_000)] {
            ix.push(root, name.as_bytes(), Kind::File, size, 0, 0o644, 0, 0);
        }
        let found = |q: &str| {
            let hits = ix.search(&Query::parse(q).unwrap(), Sort::Size, false, None);
            hits.into_iter().map(|i| String::from_utf8_lossy(ix.name(i)).into_owned()).collect::<Vec<_>>()
        };
        assert_eq!(found("size:>1mb"), ["big.jpg"], "the daemon counts in decimal itself now");
        let mut filters = vec![
            "size:>1mb".to_string(),
            "\"size:>1mb\"".into(),
            "size:>\"1mb\"".into(),
            "<size:>1mb>".into(),
            "<x|size:>1mb >".into(),
        ];
        // the daemon would take the prefix for literal text if it didn't know it, and find nothing
        let any = ["case", "nocase", "regex", "path", "file", "files", "pic"];
        filters.extend(any.map(|p| format!("{p}:size:>1mb")));
        for q in filters {
            assert_eq!(found(&sizes_to_bytes(&q)), ["between.jpg", "big.jpg"], "{q}");
        }
        assert_eq!(found(&sizes_to_bytes("file: !size:>1mb")), ["small.jpg"]);
        for p in PREFIXES {
            // only a size filter is refused for a bad size
            let error = Query::parse(&format!("{p}:size:lots")).err();
            assert_eq!(error.as_deref(), Some("bad size: lots"), "{p}");
        }
    }
}
