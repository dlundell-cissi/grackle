#![doc = include_str!("../README.md")]

mod color;
mod derive;
mod gogh;
#[cfg(feature = "gpui")]
pub mod gpui;
#[cfg(feature = "portal")]
pub mod portal;
mod user;

pub use color::Color;
pub use derive::{GRAPHICS, TEXT, UiColors, readable, text_on};
pub use gogh::{TerminalPalette, Theme, parse};
pub use user::{read_dir, user_dir};

use std::borrow::Cow;

/// The themes that come with plumage, by name.
pub static THEMES: &[Theme] = include!(concat!(env!("OUT_DIR"), "/themes.rs"));

/// The themes that come with plumage together with the user's, by name. One of the user's replaces one with the
/// same name. Also returns what couldn't be read, one message for each file.
pub fn themes() -> (Vec<Theme>, Vec<String>) {
    let (own, problems) = user_dir().map(|dir| read_dir(&dir)).unwrap_or_default();
    (merge(own), problems)
}

fn merge(own: Vec<Theme>) -> Vec<Theme> {
    let key = |t: &Theme| t.name.to_lowercase();
    let mut all: Vec<_> = own.into_iter().chain(THEMES.iter().cloned()).collect();
    // stable, so the user's stay first
    all.sort_by_key(key);
    all.dedup_by_key(|t| key(t));
    all
}

#[cfg(test)]
mod tests;
