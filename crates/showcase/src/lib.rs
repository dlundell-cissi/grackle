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
    /// Who made the colours. `None` if the file names nobody.
    pub author: Option<&'static str>,
    pub url: Option<&'static str>,
    /// What the file says about it. In a few themes the background is so bright that the text is black all the same.
    pub dark: bool,
    /// One theme in gpui-kit's JSON format, what it calls a `ThemeConfig`.
    pub json: &'static str,
}

/// All themes, by name.
pub static THEMES: &[Theme] = include!(concat!(env!("OUT_DIR"), "/themes.rs"));
