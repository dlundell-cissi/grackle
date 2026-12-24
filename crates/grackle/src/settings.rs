//! What a Preferences dialog will change. Nothing does yet, so these are always the defaults.

use gpui_kit::Global;

pub struct Settings {
    /// Esc closes the window. Otherwise it clears the search.
    pub esc_closes: bool,
    /// Remember the last searches. Otherwise none are saved or recalled; those that were saved before
    /// stay until they are cleared.
    pub keep_history: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            esc_closes: true,
            keep_history: true,
        }
    }
}

impl Global for Settings {}
