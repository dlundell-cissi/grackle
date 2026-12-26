//! Colours for gpui-kit, to use with its `Theme::apply_config`.

use crate::{Color, GRAPHICS, TEXT, Theme, readable, text_on};
use gpui_kit::component::ThemeConfig;
use gpui_kit::{Hsla, Rgba, rgb};
use serde_json::json;

impl From<Color> for Rgba {
    fn from(c: Color) -> Rgba {
        rgb((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32)
    }
}

impl From<Color> for Hsla {
    fn from(c: Color) -> Hsla {
        Rgba::from(c).into()
    }
}

/// The theme for gpui-kit. It mixes some colours itself from these, such as those of a button under the mouse.
pub fn theme_config(theme: &Theme) -> ThemeConfig {
    let p = &theme.palette;
    let c = p.derive();
    let backs = [c.surface, c.raised_surface];
    let text = |color| readable(color, &backs, TEXT).to_string();
    let on = |back| text_on(back, &[c.surface, c.text]).to_string();
    let [surface, raised, border, selection] = [c.surface, c.raised_surface, c.border, c.selection].map(|c| c.to_string());
    let [foreground, muted, accent, accent_text] = [c.text, c.muted_text, c.accent, c.accent_text].map(|c| c.to_string());
    let [error, warning, success] = [c.error, c.warning, c.success].map(|c| c.to_string());
    let [blue, magenta, cyan] = [4, 5, 6].map(|ix| text(p.ansi[ix]));
    let info = readable(p.ansi[6], &backs, TEXT);
    // through its file format, because the structs have private fields
    let config = json!({
        "name": theme.name,
        "mode": if c.dark { "dark" } else { "light" },
        "colors": {
            "background": surface,
            "foreground": foreground,
            "border": border,
            "input.border": border,
            "muted.background": raised,
            "muted.foreground": muted,
            "primary.background": accent,
            "primary.foreground": accent_text,
            "secondary.background": raised,
            "secondary.foreground": foreground,
            // what gpui-kit calls accent is behind the item under the mouse
            "accent.background": selection,
            "accent.foreground": foreground,
            "danger.background": error,
            "danger.foreground": on(c.error),
            "warning.background": warning,
            "warning.foreground": on(c.warning),
            "success.background": success,
            "success.foreground": on(c.success),
            "info.background": info.to_string(),
            "info.foreground": on(info),
            "popover.background": raised,
            "popover.foreground": foreground,
            "title_bar.background": raised,
            "sidebar.background": raised,
            "selection.background": selection,
            "scrollbar.thumb.background": border,
            "caret": readable(p.cursor, &backs, GRAPHICS).to_string(),
            "link": text(c.accent),
            "list.highlight.foreground": text(c.accent),
            "ring": accent,
            "base.red": error,
            "base.green": success,
            "base.yellow": warning,
            "base.blue": blue,
            "base.magenta": magenta,
            "base.cyan": cyan,
        },
    });
    serde_json::from_value(config).expect("gpui-kit reads its own format")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::THEMES;
    use gpui_kit::component::{Theme as KitTheme, ThemeMode};
    use std::rc::Rc;

    #[test]
    fn gpui_kit_reads_every_theme() {
        for theme in THEMES {
            let ui = theme.palette.derive();
            let mut kit = KitTheme::default();
            kit.apply_config(&Rc::new(theme_config(theme)));
            assert_eq!(kit.theme_name().as_ref(), theme.name);
            assert_eq!(kit.mode, if ui.dark { ThemeMode::Dark } else { ThemeMode::Light });
            // these come out as they went in, up to the rounding of Hsla
            for (what, found, wanted) in [
                ("background", kit.background, ui.surface),
                ("popover", kit.popover, ui.raised_surface),
                ("foreground", kit.foreground, ui.text),
                ("muted", kit.muted_foreground, ui.muted_text),
                ("border", kit.border, ui.border),
                ("primary", kit.primary, ui.accent),
                ("primary text", kit.primary_foreground, ui.accent_text),
                ("selection", kit.selection, ui.selection),
                ("red", kit.red, ui.error),
                ("yellow", kit.yellow, ui.warning),
                ("green", kit.green, ui.success),
            ] {
                let (a, b) = (Rgba::from(found), Rgba::from(wanted));
                let off = [a.r - b.r, a.g - b.g, a.b - b.b, a.a - 1.].map(f32::abs);
                assert!(off.iter().all(|o| *o < 0.003), "{}: {what} is {a:?} and not {b:?}", theme.name);
            }
        }
    }
}
