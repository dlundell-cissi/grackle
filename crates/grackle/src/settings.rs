//! What a Preferences dialog will change. Nothing does yet, so these are always the defaults.

use gpui_kit::Global;

pub struct Settings {
    /// Esc closes the window. Otherwise it clears the search.
    pub esc_closes: bool,
    /// Remember the last searches. Otherwise none are saved or recalled; those that were saved before
    /// stay until they are cleared.
    pub keep_history: bool,
    /// When folders come before files, with Everything's numbers: 0 when ascending, 1 always, 2 never,
    /// 3 when descending.
    pub folders_first: u8,
    /// Numbers in names are sorted as numbers: 3, 20, 100.
    pub natural_sort: bool,
}

impl Settings {
    pub fn folders_first(&self, desc: bool) -> bool {
        match self.folders_first {
            0 => !desc,
            1 => true,
            2 => false,
            _ => desc,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            esc_closes: true,
            keep_history: true,
            folders_first: 0,
            natural_sort: true,
        }
    }
}

impl Global for Settings {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders() {
        for (folders_first, up, down) in [(0, true, false), (1, true, true), (2, false, false), (3, false, true)] {
            let s = Settings {
                folders_first,
                ..Default::default()
            };
            assert_eq!((s.folders_first(false), s.folders_first(true)), (up, down));
        }
    }
}
