//! Reads a theme of Gogh's. These files are YAML, but only lines such as `color_01: '#090300' # Black`, so this
//! reads only that and no other YAML. `build.rs` uses this file too.

use crate::color::Color;
use std::borrow::Cow;
use std::collections::HashMap;

/// The colours of a terminal.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TerminalPalette {
    /// Black, red, green, yellow, blue, magenta, cyan and white, and then the bright ones in the same order.
    pub ansi: [Color; 16],
    pub background: Color,
    pub foreground: Color,
    pub cursor: Color,
}

/// A palette with its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: Cow<'static, str>,
    /// As Gogh has it, usually with a web address. Empty if nobody is named.
    pub author: Cow<'static, str>,
    pub palette: TerminalPalette,
}

/// Reads the text of a theme file. The error says what is wrong with it.
pub fn parse(text: &str) -> Result<Theme, String> {
    let mut values = HashMap::new();
    for line in text.trim_start_matches('\u{feff}').lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') || line == "---" {
            continue;
        }
        let (key, rest) = line.split_once(':').ok_or_else(|| format!("no key in the line {line:?}"))?;
        let value = value(rest.trim()).ok_or_else(|| format!("no closing quote for {key}"))?;
        if values.insert(key.trim(), value).is_some() {
            return Err(format!("{key} is there twice"));
        }
    }
    let color = |key: &str| {
        let value = values.get(key).ok_or_else(|| format!("{key} is missing"))?;
        Color::parse(value).ok_or_else(|| format!("{key} is {value:?} and not a colour such as #1d1f21"))
    };
    let mut ansi = [Color::BLACK; 16];
    for (i, c) in ansi.iter_mut().enumerate() {
        *c = color(&format!("color_{:02}", i + 1))?;
    }
    let palette = TerminalPalette {
        ansi,
        background: color("background")?,
        foreground: color("foreground")?,
        cursor: color("cursor")?,
    };
    let name = values.remove("name").filter(|n| !n.is_empty()).ok_or("name is missing")?;
    Ok(Theme {
        name: name.into(),
        author: values.remove("author").unwrap_or_default().into(),
        palette,
    })
}

/// Without its quotes and the comment behind it. None if a quote isn't closed.
fn value(text: &str) -> Option<String> {
    let Some(quote) = text.chars().next().filter(|c| ['\'', '"'].contains(c)) else {
        let end = if text.starts_with('#') { Some(0) } else { text.find(" #") };
        return Some(text[..end.unwrap_or(text.len())].trim().into());
    };
    let mut value = String::new();
    let mut rest = text[1..].chars().peekable();
    loop {
        match rest.next()? {
            // a quote in single quotes is written twice
            c if c == quote && quote == '\'' && rest.peek() == Some(&'\'') => value.extend(rest.next()),
            c if c == quote => return Some(value),
            c => value.push(c),
        }
    }
}
