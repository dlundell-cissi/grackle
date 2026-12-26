#![doc = include_str!("../README.md")]

#[cfg(feature = "gpui")]
pub mod gpui;
#[cfg(feature = "portal")]
pub mod portal;

pub use showcase_core::*;

/// A theme, with the hand-made changes in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    /// What a list shows. A light and a dark theme that belong together have the same, such as "Ayu" for "Ayu Light" and
    /// "Ayu Dark". For the others it is `name`.
    pub family: &'static str,
    /// Whether it is one of gpui-kit's own.
    pub gpui_kit: bool,
    /// Who made the colours. `None` if the file names nobody.
    pub author: Option<&'static str>,
    pub url: Option<&'static str>,
    /// What the file says about it. In a few themes the background is so bright that the text is black all the same.
    pub dark: bool,
    /// One theme in gpui-kit's JSON format, what it calls a `ThemeConfig`.
    pub json: &'static str,
}

impl Theme {
    /// The themes with this `family`: the light one and the dark one, or the only one.
    pub fn styles(family: &str) -> impl Iterator<Item = &'static Theme> {
        THEMES.iter().filter(move |t| t.family == family)
    }
}

/// All themes, by family, and the light one first.
pub static THEMES: &[Theme] = include!(concat!(env!("OUT_DIR"), "/themes.rs"));
