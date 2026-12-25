//! Turning hits into display text.

use grackle_index::base_letters;
use grackle_index::query::Matching;
use jiff::Timestamp;
use jiff::tz::TimeZone;
use regex::{Regex, RegexBuilder};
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

/// What to show in bold in the names.
#[derive(Default)]
pub struct Terms {
    /// Lowercased, unless `case`.
    words: Vec<Vec<char>>,
    regexes: Vec<Regex>,
    case: bool,
    /// The words have none.
    ignore_diacritics: bool,
}

/// The plain words of a query, or its regexes. Modifiers, negations and path terms don't say which part of
/// the name matched, so they are left out.
pub fn highlight_terms(query: &str, matching: Matching) -> Terms {
    let mut quoted = false;
    let terms = query
        .split(|c: char| {
            quoted ^= c == '"';
            !quoted && (c.is_whitespace() || matches!(c, '|' | '<' | '>'))
        })
        .map(|t| t.replace('"', ""))
        .filter(|t| !t.is_empty() && !t.starts_with('!') && !t.contains('/'));
    let case = matching.case;
    if matching.regex {
        // `(?:a|b)` and `size\:` have a colon too, but no modifier before it
        let modifier = |t: &str| t.split_once(':').is_some_and(|(key, _)| key.chars().all(char::is_alphanumeric));
        let regexes = terms.filter(|t| !modifier(t));
        // the daemon has already accepted them
        let regexes = regexes.filter_map(|t| RegexBuilder::new(&t).case_insensitive(!case).build().ok());
        return Terms {
            regexes: regexes.collect(),
            ..Terms::default()
        };
    }
    let words = terms
        .filter(|t| !t.contains(':'))
        .flat_map(|t| t.split(['*', '?']).map(str::to_string).collect::<Vec<_>>());
    let words = words.filter(|t| !t.is_empty()).map(|t| t.chars().flat_map(|c| letters(c, matching)).collect());
    Terms {
        words: words.collect(),
        case,
        ignore_diacritics: matching.ignore_diacritics,
        ..Terms::default()
    }
}

/// As it is compared. None for an accent that is ignored, and two for `ß`.
fn letters(c: char, matching: Matching) -> impl Iterator<Item = char> {
    let (without, same) = if matching.ignore_diacritics {
        (Some(base_letters(c)), None)
    } else {
        (None, Some(c))
    };
    let letters = without.into_iter().flatten().chain(same);
    letters.map(move |c| if matching.case { c } else { lower(c) })
}

/// One char in, one char out, so positions in the lowercased text are positions in the original.
fn lower(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// Byte ranges of `name` that match any of `terms`, merged and in order.
pub fn highlights(name: &str, terms: &Terms) -> Vec<Range<usize>> {
    let matching = Matching {
        case: terms.case,
        ignore_diacritics: terms.ignore_diacritics,
        ..Matching::default()
    };
    // each letter with the place of its character
    let mut chars: Vec<(Range<usize>, char)> = Vec::new();
    for (i, c) in name.char_indices() {
        let end = i + c.len_utf8();
        let before = chars.len();
        chars.extend(letters(c, matching).map(|l| (i..end, l)));
        if chars.len() == before
            && let Some((place, _)) = chars.last_mut()
        {
            // an accent goes with the letter before it
            place.end = end;
        }
    }
    let mut hit = vec![false; chars.len()];
    for t in &terms.words {
        for start in 0..(chars.len() + 1).saturating_sub(t.len()) {
            if chars[start..start + t.len()].iter().map(|(_, c)| c).eq(t.iter()) {
                hit[start..start + t.len()].fill(true);
            }
        }
    }
    for found in terms.regexes.iter().flat_map(|r| r.find_iter(name)) {
        for (hit, (at, _)) in hit.iter_mut().zip(&chars) {
            *hit |= found.range().contains(&at.start);
        }
    }
    let mut out: Vec<Range<usize>> = Vec::new();
    for (i, _) in hit.iter().enumerate().filter(|(_, h)| **h) {
        let place = &chars[i].0;
        match out.last_mut() {
            Some(r) if r.end >= place.start => r.end = r.end.max(place.end),
            _ => out.push(place.clone()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bold(name: &str, query: &str) -> Vec<String> {
        bold_as(name, query, false, false)
    }

    fn bold_as(name: &str, query: &str, case: bool, regex: bool) -> Vec<String> {
        let terms = highlight_terms(
            query,
            Matching {
                case,
                regex,
                ignore_diacritics: false,
            },
        );
        highlights(name, &terms).into_iter().map(|r| name[r].to_string()).collect()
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

        assert_eq!(bold_as("Report report.pdf", "report", true, false), ["report"]);
        assert_eq!(bold_as("Årsmöte 2026.pdf", "^årsm.te \\d+ ext:pdf !x", false, true), ["Årsmöte", "2026"]);
        assert_eq!(bold_as("Årsmöte 2026.pdf", "års pdf$", true, true), ["pdf"]);
        assert_eq!(bold_as("a:b (c).txt", "\"(?:a|x)\" a\\: x* a/b", false, true), ["a:", "x"]);
        assert!(bold_as("x(", "(", false, true).is_empty());
    }

    #[test]
    fn highlighting_without_diacritics() {
        let bold = |name: &str, query: &str| {
            let matching = Matching {
                ignore_diacritics: true,
                ..Default::default()
            };
            highlights(name, &highlight_terms(query, matching))
                .into_iter()
                .map(|r| name[r].to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(bold("Årsmöte.pdf", "ars mote"), ["Årsmöte"]);
        assert_eq!(bold("resume.txt", "résumé"), ["resume"]);
        // é as two characters
        assert_eq!(bold("a re\u{301}sume\u{301}.txt", "RESUME"), ["re\u{301}sume\u{301}"]);
        // ß is two letters, and one of them is enough
        assert_eq!(bold("Straße.txt", "strasse"), ["Straße"]);
        assert_eq!(bold("Straße.txt", "stras"), ["Straß"]);
        assert_eq!(bold("strasse", "ß"), ["ss"]);
        assert_eq!(bold("Smørbrød", "smö"), ["Smø"]);
        assert!(bold("x", "\u{301}").is_empty());
        assert!(bold_as("Årsmöte.pdf", "ars", false, false).is_empty());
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
