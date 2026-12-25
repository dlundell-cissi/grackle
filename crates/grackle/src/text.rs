//! Turning hits into display text.

use jiff::Timestamp;
use jiff::tz::TimeZone;
use std::ops::Range;
use std::path::Path;

/// File name and folder of an absolute path.
pub fn split_path(path: &str) -> (&str, &str) {
    match path.rsplit_once('/') {
        Some(("", name)) if !name.is_empty() => (name, "/"),
        Some((dir, name)) if !name.is_empty() => (name, dir),
        _ => (path, ""),
    }
}

/// What "the same type" means: the extension in lower case, empty if there is none, or a folder.
#[derive(Clone, Debug, PartialEq)]
pub enum Kind {
    Folder,
    File(String),
}

pub fn kind(path: &str, dir: bool) -> Kind {
    if dir {
        return Kind::Folder;
    }
    let ext = Path::new(path).extension().unwrap_or_default();
    Kind::File(ext.to_string_lossy().to_lowercase())
}

/// What the Type column says: "Folder", "PDF File" or, without an extension, "File".
pub fn type_name(kind: &Kind) -> String {
    match kind {
        Kind::Folder => "Folder".to_string(),
        Kind::File(ext) if ext.is_empty() => "File".to_string(),
        Kind::File(ext) => format!("{} File", printable(&ext.to_uppercase())),
    }
}

/// Limit `query` to results of `kind`. The answer can hold other kinds too: a query can't say "no
/// extension", or hold every character that an extension can.
pub fn of_kind(query: &str, kind: &Kind) -> String {
    let filter = match kind {
        Kind::Folder => "folder:".to_string(),
        Kind::File(ext) if !ext.is_empty() && ext.chars().all(char::is_alphanumeric) => format!("ext:{ext}"),
        Kind::File(_) => "file:".to_string(),
    };
    if query.trim().is_empty() {
        filter
    } else {
        // the space keeps an unfinished `size:` from swallowing the bracket
        format!("{filter} <{query} >")
    }
}

/// File names may contain newlines and other control characters; one row is one line.
pub fn printable(s: &str) -> String {
    s.chars().map(|c| if c.is_control() { '\u{fffd}' } else { c }).collect()
}

/// 1234567 -> "1 234 567"
pub fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out
}

/// Whole KB of 1000 bytes, rounded up, like Everything's size column.
pub fn size_kb(bytes: u64) -> String {
    format!("{} KB", thousands(bytes.div_ceil(1000)))
}

/// Three significant digits, for the status bar: "63.3 KB", "138 GB".
pub fn size_short(bytes: u64) -> String {
    let mut n = bytes as f64;
    let mut unit = "bytes";
    for u in ["KB", "MB", "GB", "TB", "PB"] {
        if n < 1000. {
            break;
        }
        n /= 1000.;
        unit = u;
    }
    let decimals = match n {
        _ if unit == "bytes" => 0,
        n if n < 10. => 2,
        n if n < 100. => 1,
        _ => 0,
    };
    format!("{n:.decimals$} {unit}")
}

/// Local time; empty for 0, which the daemon uses for unknown.
pub fn date(seconds: i64) -> String {
    if seconds == 0 {
        return String::new();
    }
    Timestamp::from_second(seconds)
        .map(|t| t.to_zoned_datetime(TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string())
        .unwrap_or_default()
}

/// The plain words of a query, lowercased, to show in bold in the names. Modifiers, negations and
/// path terms don't say which part of the name matched, so they are left out.
pub fn highlight_terms(query: &str) -> Vec<Vec<char>> {
    let mut quoted = false;
    query
        .split(|c: char| {
            quoted ^= c == '"';
            !quoted && (c.is_whitespace() || matches!(c, '|' | '<' | '>'))
        })
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.starts_with('!') && !t.contains([':', '/']))
        .flat_map(|t| t.split(['*', '?']).map(str::to_string).collect::<Vec<_>>())
        .filter(|t| !t.is_empty())
        .map(|t| t.chars().map(lower).collect())
        .collect()
}

/// One char in, one char out, so positions in the lowercased text are positions in the original.
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Byte ranges of `name` that match any of `terms`, merged and in order.
pub fn highlights(name: &str, terms: &[Vec<char>]) -> Vec<Range<usize>> {
    let chars: Vec<(usize, char)> = name.char_indices().map(|(i, c)| (i, lower(c))).collect();
    let mut hit = vec![false; chars.len()];
    for t in terms {
        for start in 0..(chars.len() + 1).saturating_sub(t.len()) {
            if chars[start..start + t.len()].iter().map(|(_, c)| c).eq(t.iter()) {
                hit[start..start + t.len()].fill(true);
            }
        }
    }
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, _) in hit.iter().enumerate().filter(|(_, h)| **h) {
        let start = chars[i].0;
        let end = chars.get(i + 1).map_or(name.len(), |c| c.0);
        match out.last_mut() {
            Some(r) if r.end == start => r.end = end,
            _ => out.push(start..end),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(name: &str, query: &str) -> Vec<String> {
        highlights(name, &highlight_terms(query)).into_iter().map(|r| name[r].to_string()).collect()
    }

    #[test]
    fn kinds() {
        assert_eq!(kind("/d.x/A.PDF", false), Kind::File("pdf".into()));
        assert_eq!(kind("/d.x/Makefile", false), Kind::File("".into()));
        assert_eq!(kind("/d/a.pdf", true), Kind::Folder);
        let types = [("/d/A.pdf", false), ("/d/.hidden", false), ("/d/x.d", true)].map(|(path, dir)| type_name(&kind(path, dir)));
        assert_eq!(types, ["PDF File", "File", "Folder"]);
        assert_eq!(of_kind("a|b", &kind("/a.pdf", false)), "ext:pdf <a|b >");
        assert_eq!(of_kind(" ", &kind("/a.pdf", false)), "ext:pdf");
        assert_eq!(of_kind("a", &kind("/a.x y", false)), "file: <a >");
        assert_eq!(of_kind("a", &Kind::Folder), "folder: <a >");
    }

    #[test]
    fn highlighting() {
        assert_eq!(bold("Kapten Haddocks samlade svordomar.txt", "hadd"), ["Hadd"]);
        assert_eq!(bold("Årsmöte.pdf", "års MÖTE ext:pdf"), ["Årsmöte"]);
        assert_eq!(bold("aaa", "aa"), ["aaa"]);
        assert_eq!(bold("my file.txt", "\"my file\" !txt"), ["my file"]);
        assert_eq!(bold("my file.txt", "my\" \"file"), ["my file"]);
        assert_eq!(bold("report.pdf", "re|pdf *port*"), ["report", "pdf"]);
        assert!(bold("x", "").is_empty());
        assert!(bold("", "x").is_empty());
    }

    #[test]
    fn paths() {
        assert_eq!(split_path("/home/me/a.txt"), ("a.txt", "/home/me"));
        assert_eq!(split_path("/home"), ("home", "/"));
        assert_eq!(split_path("/"), ("/", ""));
    }

    #[test]
    fn dates() {
        assert_eq!(date(0), "");
        // the time zone is the computer's, so only what is the same in all of them
        assert_eq!(date(1_798_200_000).len(), "2026-12-25 13:00".len());
        assert!(date(1_798_200_000).starts_with("2026-12-2"));
        assert_eq!(date(i64::MAX), "");
    }

    #[test]
    fn sizes() {
        assert_eq!(size_kb(1), "1 KB");
        assert_eq!(size_kb(91_445_248), "91\u{a0}446 KB");
        assert_eq!(size_short(63_283), "63.3 KB");
        assert_eq!(size_short(512), "512 bytes");
        assert_eq!(size_short(4_703_286_229_754), "4.70 TB");
    }
}
