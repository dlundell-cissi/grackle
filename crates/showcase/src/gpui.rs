//! The themes as gpui-kit's own type, to use with its `Theme::apply_config`.

use crate::{Color, Theme};
use gpui_kit::component::ThemeConfig;
use gpui_kit::{Hsla, Rgba, rgb};

impl Theme {
    pub fn config(&self) -> ThemeConfig {
        serde_json::from_str(self.json).expect("the build has checked it")
    }
}

/// `Color` belongs to another crate, so these can't be `From`.
pub fn rgba(c: Color) -> Rgba {
    rgb((c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32)
}

/// Without its opacity. The way through `Hsla` rounds, and this gives back what was in the file.
pub fn color(c: Hsla) -> Color {
    let c = Rgba::from(c);
    let [r, g, b] = [c.r, c.g, c.b].map(|v| (v * 255.).round() as u8);
    Color { r, g, b }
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
            let json: serde_json::Value = serde_json::from_str(theme.json).unwrap();
            let mut kit = KitTheme::default();
            kit.apply_config(&Rc::new(theme.config()));
            assert_eq!(kit.theme_name().as_ref(), theme.name);
            assert_eq!(kit.mode, if theme.dark { ThemeMode::Dark } else { ThemeMode::Light });
            for (key, found) in [
                ("background", kit.background),
                ("popover.background", kit.popover),
                ("foreground", kit.foreground),
                ("muted.foreground", kit.muted_foreground),
                ("border", kit.border),
                ("primary.background", kit.primary),
                ("selection.background", kit.selection),
                ("list.highlight.foreground", kit.list_highlight_foreground),
                ("list.active.background", kit.list_active),
                ("base.red", kit.red),
                ("base.red.light", kit.red_light),
            ] {
                // gpui-kit's own leave some out, or have gradients and names there
                let Some((wanted, opacity)) = json["colors"][key].as_str().and_then(Color::parse_with_opacity) else {
                    continue;
                };
                // gpui-kit shows no more of this one
                let opacity = if key == "list.active.background" { opacity.min(0.2) } else { opacity };
                assert_eq!(color(found), wanted, "{}: {key}", theme.name);
                assert!((found.a - opacity).abs() < 0.001, "{}: {key}", theme.name);
            }
            let keyword = kit.highlight_theme.style.syntax.style("keyword").unwrap();
            if let Some((wanted, _)) = json["highlight"]["syntax"]["keyword"]["color"].as_str().and_then(Color::parse_with_opacity) {
                assert_eq!(color(keyword.color.unwrap()), wanted, "{}", theme.name);
            }
        }
    }
}
