//! What a Preferences dialog will change. Nothing does yet, so these are always the defaults.

use gpui::Global;

pub struct Settings {
    /// Esc closes the window. Otherwise it clears the search.
    pub esc_closes: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { esc_closes: true }
    }
}

impl Global for Settings {}
