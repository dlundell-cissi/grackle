//! What the desktop says about its look, from xdg-desktop-portal.

use crate::Color;
use ashpd::desktop::settings::{ColorScheme, Settings};

/// What is None is something that the desktop doesn't tell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Appearance {
    pub dark: Option<bool>,
    pub accent: Option<Color>,
}

impl Appearance {
    /// Asks the portal. For more than one question, or to hear of changes, keep a `Settings` and use `of`.
    pub async fn read() -> ashpd::Result<Appearance> {
        Ok(Appearance::of(&Settings::new().await?).await)
    }

    pub async fn of(settings: &Settings) -> Appearance {
        Appearance {
            // "no preference" is what GNOME calls its normal, light style
            dark: settings.color_scheme().await.ok().map(|s| s == ColorScheme::PreferDark),
            accent: settings.accent_color().await.ok().and_then(|c| color(c.red(), c.green(), c.blue())),
        }
    }
}

/// The portal says "no accent colour" with values outside 0 to 1.
fn color(r: f64, g: f64, b: f64) -> Option<Color> {
    let [r, g, b] = [r, g, b].map(|c| (0. ..=1.).contains(&c).then(|| (c * 255.).round() as u8));
    Some(Color { r: r?, g: g?, b: b? })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_outside_the_range_is_unset() {
        assert_eq!(color(1., 0., 0.2), Some(Color::hex(0xff0033)));
        assert_eq!(color(-1., -1., -1.), None);
        assert_eq!(color(0., 0., 1.1), None);
        assert_eq!(color(f64::NAN, 0., 0.), None);
    }
}
