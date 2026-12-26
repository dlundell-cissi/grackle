//! The colours of showcase: how a window's are made from a terminal's, and how well they can be told apart.
//!
//! The generator (`xtask`), showcase's `build.rs` and showcase itself use the same code, so that they agree.

mod color;
mod derive;
#[cfg(feature = "files")]
pub mod files;

pub use color::Color;
pub use derive::{DISTINCT, GRAPHICS, TEXT, TerminalPalette, UiColors, light, readable, readable_towards, shade, text_on};

#[cfg(test)]
mod tests;
