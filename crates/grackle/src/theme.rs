//! Colours and font, following the desktop's settings through xdg-desktop-portal.

use ashpd::desktop::settings::{ColorScheme, Settings};
use futures::channel::{mpsc, oneshot};
use futures::{StreamExt, future, pin_mut};
use gpui_kit::component as kit;
use gpui_kit::{App, Div, Global, Rgba, SharedString, Styled, Task, px, rgb};
use std::time::Duration;

const DEFAULT_ACCENT: u32 = 0x0078d4;

const GNOME: (&str, &str) = ("org.gnome.desktop.interface", "font-name");
const KDE: (&str, &str) = ("org.kde.kdeglobals.General", "font");

/// What the desktop asks for. The default is what to use without a portal.
#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub dark: bool,
    pub accent: Rgba,
    /// As the desktop writes it, with size and style: "Inter 11", or "Inter,11,-1,5,…" on KDE.
    pub font: Option<String>,
}

impl Default for System {
    fn default() -> Self {
        System {
            dark: true,
            accent: rgb(DEFAULT_ACCENT),
            font: None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub window: Rgba,
    /// Behind the results and the search entry.
    pub base: Rgba,
    pub text: Rgba,
    pub strong_text: Rgba,
    pub dim_text: Rgba,
    pub error_text: Rgba,
    /// The letters that match the search, in a normal and in the selected row.
    pub match_text: Rgba,
    pub match_selected: Rgba,
    pub border: Rgba,
    pub progress: Rgba,
    pub hover: Rgba,
    pub header_sorted: Rgba,
    pub sorted_column: Rgba,
    pub row_hover: Rgba,
    pub row_selected: Rgba,
    /// The one with the focus, if it is selected.
    pub row_focused: Rgba,
    /// Both of them, while the keyboard is in the search entry.
    pub row_selected_dim: Rgba,
    pub row_focused_dim: Rgba,
    pub text_selected: Rgba,
    pub thumb: Rgba,
    pub thumb_dragged: Rgba,
    pub folder: Rgba,
    pub file: Rgba,
}

impl Colors {
    pub fn new(dark: bool, accent: Rgba) -> Colors {
        let base = if dark { rgb(0x000000) } else { rgb(0xffffff) };
        let text = if dark { rgb(0xf0f0f0) } else { rgb(0x1f1f1f) };
        // Text is drawn on these. An accent can be any colour, so only part of it is used: as much
        // as keeps the text readable.
        let most = (0..=60).rev().map(|t| t as f32 / 100.).find(|t| contrast(text, mix(base, accent, *t)) >= 4.5);
        let most = most.unwrap_or(0.).min(if dark { 0.6 } else { 0.5 });
        let row = |part: f32| mix(base, accent, most * part);
        let (row_focused, row_selected, row_focused_dim, row_selected_dim) = (row(1.), row(0.86), row(0.6), row(0.48));
        let text_selected = mix(base, accent, if dark { 0.45 } else { 0.4 });
        let strong_text = if dark { rgb(0xffffff) } else { rgb(0x000000) };
        let row_hover = if dark { rgb(0x2a2a2a) } else { rgb(0xededed) };
        let match_text = match_color(accent, strong_text, &[base, row_hover]);
        let match_selected = match_color(accent, strong_text, &[row_selected, row_focused, row_selected_dim, row_focused_dim]);
        if dark {
            Colors {
                window: rgb(0x202020),
                base,
                text,
                strong_text,
                dim_text: rgb(0xa8a8a8),
                error_text: rgb(0xff9b8a),
                match_text,
                match_selected,
                border: rgb(0x3c3c3c),
                progress: accent,
                hover: rgb(0x444444),
                header_sorted: rgb(0x383838),
                sorted_column: rgb(0x191919),
                row_hover,
                row_selected,
                row_focused,
                row_selected_dim,
                row_focused_dim,
                text_selected,
                thumb: rgb(0x808080),
                thumb_dragged: rgb(0xb0b0b0),
                folder: rgb(0xffca4b),
                file: rgb(0xd0d0d0),
            }
        } else {
            Colors {
                window: rgb(0xf3f3f3),
                base,
                text,
                strong_text,
                dim_text: rgb(0x5f5f5f),
                error_text: rgb(0xb3261e),
                match_text,
                match_selected,
                border: rgb(0xd4d4d4),
                progress: accent,
                hover: rgb(0xd9d9d9),
                header_sorted: rgb(0xe4e4e4),
                sorted_column: rgb(0xf7f7f7),
                row_hover,
                row_selected,
                row_focused,
                row_selected_dim,
                row_focused_dim,
                text_selected,
                thumb: rgb(0x8f8f8f),
                thumb_dragged: rgb(0x606060),
                folder: rgb(0xe0a100),
                file: rgb(0x707070),
            }
        }
    }
}

/// The colour of the letters that match the search: the accent, moved towards black or white until
/// it can be read on every one of `backs`. The letters are bold too, but GPUI can't get a bold face
/// out of a variable font, so the colour has to be enough on its own.
fn match_color(accent: Rgba, strong_text: Rgba, backs: &[Rgba]) -> Rgba {
    (0..10)
        .map(|step| mix(accent, strong_text, step as f32 / 10.))
        .find(|c| backs.iter().all(|b| contrast(*c, *b) >= 4.5))
        .unwrap_or(strong_text)
}

/// WCAG contrast ratio, 1 to 21. Text needs 4.5.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let lum = |c: Rgba| {
        let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
    };
    let (a, b) = (lum(a) + 0.05, lum(b) + 0.05);
    a.max(b) / a.min(b)
}

/// `t` of `b` over `a`.
fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let m = |a: f32, b: f32| a + (b - a) * t;
    Rgba {
        r: m(a.r, b.r),
        g: m(a.g, b.g),
        b: m(a.b, b.b),
        a: 1.,
    }
}

pub struct Theme {
    pub colors: Colors,
    pub font: SharedString,
}

impl Global for Theme {}

pub fn colors(cx: &App) -> Colors {
    cx.global::<Theme>().colors
}

/// The text style of a window's outermost element.
pub fn text(d: Div, cx: &App) -> Div {
    let Theme { colors, font } = cx.global();
    d.text_color(colors.text).font_family(font.clone()).text_size(px(14.)).line_height(px(20.))
}

/// Restyle the open windows.
pub fn apply(system: &System, cx: &mut App) {
    let installed = cx.text_system().all_font_names();
    let theme = Theme {
        colors: Colors::new(system.dark, system.accent),
        font: ui_font(system.font.as_deref(), &installed),
    };
    apply_to_kit(&theme, system.dark, cx);
    cx.set_global(theme);
    cx.refresh_windows();
}

/// Give gpui-kit's components the same colours and font.
fn apply_to_kit(theme: &Theme, dark: bool, cx: &mut App) {
    kit::Theme::change(if dark { kit::ThemeMode::Dark } else { kit::ThemeMode::Light }, None, cx);
    let (c, font) = (theme.colors, theme.font.clone());
    kit::Theme::update(cx, |t| {
        t.font_family = font;
        t.window_radius = px(crate::frame::RADIUS);
        t.background = c.window.into();
        t.foreground = c.text.into();
        t.muted_foreground = c.dim_text.into();
        t.border = c.border.into();
        t.popover = c.window.into();
        t.popover_foreground = c.text.into();
        t.window_border = c.border.into();
        t.ring = c.progress.into();
        t.selection = c.text_selected.into();
        t.caret = c.strong_text.into();
        // the rows and the sorted column have their own backgrounds
        t.table = gpui_kit::transparent_black();
        t.table_hover = gpui_kit::transparent_black();
        t.table_head = c.window.into();
        t.table_head_foreground = c.text.into();
        // between the headers; the rows have none
        t.table_row_border = c.border.into();
        // the button that Enter presses
        t.button_primary = c.row_focused.into();
        t.button_primary_hover = c.row_selected.into();
        t.button_primary_active = c.row_selected.into();
        t.button_primary_foreground = c.text.into();
    });
}

/// The installed family that `desktop` names, or else one that comes with most desktops. GPUI's own
/// ".SystemUIFont" doesn't look at the desktop's setting, and may lack the bold face the highlighting needs.
fn ui_font(desktop: Option<&str>, installed: &[String]) -> SharedString {
    let find = |name: &str| installed.iter().find(|i| i.eq_ignore_ascii_case(name)).cloned();
    // family names have spaces too, so drop words from the end ("Bold 11") until one is installed
    let named = desktop.and_then(|d| {
        let words: Vec<_> = d.split(',').next()?.split_whitespace().collect();
        (1..=words.len()).rev().find_map(|n| find(&words[..n].join(" ")))
    });
    let common = ["Noto Sans", "Adwaita Sans", "Cantarell", "Ubuntu", "DejaVu Sans", "Liberation Sans"];
    named
        .or_else(|| common.into_iter().find_map(find))
        .unwrap_or_else(|| ".SystemUIFont".into())
        .into()
}

/// Apply the desktop's settings now and whenever they change. The task ends when the theme is
/// settled, so that a window opened after it doesn't flash in the wrong colours.
pub fn follow_system(cx: &mut App) -> Task<()> {
    apply(&System::default(), cx);

    let (tx, mut rx) = mpsc::unbounded();
    cx.background_executor()
        .spawn(async move {
            if let Err(e) = listen(tx).await {
                eprintln!("grackle: can't read the desktop's appearance settings, using the defaults: {e}");
            }
        })
        .detach();

    let (settled, wait) = oneshot::channel();
    cx.spawn(async move |cx| {
        let mut settled = Some(settled);
        let mut current = System::default();
        while let Some(system) = rx.next().await {
            if system != current {
                cx.update(|cx| apply(&system, cx));
                current = system;
            }
            if let Some(s) = settled.take() {
                let _ = s.send(());
            }
        }
    })
    .detach();

    let timeout = cx.background_executor().timer(Duration::from_millis(500));
    cx.background_executor().spawn(async move {
        pin_mut!(timeout);
        future::select(wait, timeout).await;
    })
}

async fn listen(tx: mpsc::UnboundedSender<System>) -> ashpd::Result<()> {
    let settings = Settings::new().await?;
    // subscribe before reading, or a change in between is lost
    let changes = settings.receive_setting_changed().await?;
    pin_mut!(changes);
    let _ = tx.unbounded_send(read(&settings).await);
    while let Some(change) = changes.next().await {
        let key = (change.namespace(), change.key());
        let ours = key == GNOME || key == KDE || matches!(key, ("org.freedesktop.appearance", "color-scheme" | "accent-color"));
        if ours && tx.unbounded_send(read(&settings).await).is_err() {
            break;
        }
    }
    Ok(())
}

/// Desktops leave out settings they don't have, and those get the default.
async fn read(settings: &Settings) -> System {
    let default = System::default();
    let dark = match settings.color_scheme().await {
        Ok(ColorScheme::PreferDark) => true,
        // "no preference" is what GNOME calls its normal, light style
        Ok(ColorScheme::PreferLight | ColorScheme::NoPreference) => false,
        Err(_) => default.dark,
    };
    let accent = settings.accent_color().await.ok().and_then(|c| accent(c.red(), c.green(), c.blue()));
    // KDE's portal is the only one with KDE's key; the GNOME one can be there too, but stale
    let font = match settings.read::<String>(KDE.0, KDE.1).await {
        Ok(font) => Some(font),
        Err(_) => settings.read::<String>(GNOME.0, GNOME.1).await.ok(),
    };
    System {
        dark,
        accent: accent.unwrap_or(default.accent),
        font,
    }
}

/// The portal says "no accent colour" with values outside 0 to 1.
fn accent(r: f64, g: f64, b: f64) -> Option<Rgba> {
    [r, g, b].iter().all(|c| (0. ..=1.).contains(c)).then_some(Rgba {
        r: r as f32,
        g: g as f32,
        b: b as f32,
        a: 1.,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_readable_on_any_accent() {
        for dark in [true, false] {
            for accent in [0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff, DEFAULT_ACCENT] {
                let c = Colors::new(dark, rgb(accent));
                for (text, back) in [
                    (c.text, c.base),
                    (c.text, c.window),
                    (c.text, c.row_selected),
                    (c.text, c.row_hover),
                    (c.match_text, c.base),
                    (c.match_text, c.row_hover),
                    (c.match_selected, c.row_selected),
                    (c.text, c.row_focused),
                    (c.match_selected, c.row_focused),
                    (c.text, c.row_selected_dim),
                    (c.match_selected, c.row_selected_dim),
                    (c.match_selected, c.row_focused_dim),
                    (c.strong_text, c.text_selected),
                    (c.dim_text, c.window),
                    (c.error_text, c.window),
                ] {
                    assert!(contrast(text, back) >= 4.5, "{text:?} on {back:?}, accent {accent:06x}, dark {dark}");
                }
            }
        }
    }

    #[test]
    fn font_names() {
        let installed = ["Inter", "Noto Sans", "Noto Sans Mono"].map(String::from);
        let font = |d| ui_font(d, &installed);
        assert_eq!(font(Some("Inter  11")), "Inter");
        assert_eq!(font(Some("Noto Sans Mono Bold 11")), "Noto Sans Mono");
        assert_eq!(font(Some("Inter,11,-1,5,400,0,0,0,0,0,0,0,0,0,0,1,,0,0")), "Inter");
        assert_eq!(font(Some("Not Installed 11")), "Noto Sans");
        assert_eq!(font(None), "Noto Sans");
        assert_eq!(ui_font(None, &[]), ".SystemUIFont");
    }

    #[test]
    fn accent_outside_the_range_is_unset() {
        assert_eq!(accent(1., 0., 0.), Some(rgb(0xff0000)));
        assert_eq!(accent(-1., -1., -1.), None);
        assert_eq!(accent(0., 0., 1.1), None);
        assert_eq!(accent(f64::NAN, 0., 0.), None);
    }
}
