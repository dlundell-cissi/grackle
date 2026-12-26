//! From the colours of a terminal to those of a user interface.

use crate::{Color, TerminalPalette};

/// WCAG's level AA for text.
pub const TEXT: f32 = 4.5;
/// WCAG's level AA for what isn't text: lines, icons and controls.
pub const GRAPHICS: f32 = 3.;
/// How far a selection has to be from what is around it. WCAG has no number for this.
const SELECTED: f32 = 1.2;

/// Colours by what they are for.
///
/// Whatever the palette is, all texts have a contrast of at least 4.5 to `surface` and `raised_surface`, and
/// `border` and `accent` one of at least 3. `text` also has 4.5 on `selection`, and `accent_text` on `accent`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UiColors {
    /// Whether `surface` is dark. What a theme says about itself doesn't count.
    pub dark: bool,
    /// Behind lists, documents and text fields.
    pub surface: Color,
    /// Behind bars, menus and dialogs.
    pub raised_surface: Color,
    pub border: Color,
    pub text: Color,
    pub muted_text: Color,
    /// For what is active or has the focus, and for icons.
    pub accent: Color,
    /// Text on `accent`.
    pub accent_text: Color,
    /// Behind selected text and rows.
    pub selection: Color,
    pub error: Color,
    pub warning: Color,
    pub success: Color,
}

impl TerminalPalette {
    /// Makes the colours for a user interface, and moves those that would be hard to see.
    pub fn derive(&self) -> UiColors {
        let surface = self.background;
        let dark = surface.is_dark();
        // the one that can be read on the surface, and the one that can't
        let (strong, weak) = if dark { (Color::WHITE, Color::BLACK) } else { (Color::BLACK, Color::WHITE) };
        let mut raised_surface = surface.mix(strong, 0.07);
        if raised_surface.contrast(strong) < TEXT {
            raised_surface = surface.mix(weak, 0.07);
        }
        let backs = [surface, raised_surface];
        let accent = readable(accent(self), &backs, GRAPHICS);
        let (text, selection) = text_and_selection(readable(self.foreground, &backs, TEXT), surface, accent);
        // Towards the text and not towards white or black, which would lose its hue. With little contrast it can end
        // up as the text itself.
        let mut mutes = (12..=20).map(|part| surface.mix(text, part as f32 / 20.));
        let muted_text = mutes.find(|c| backs.iter().all(|b| c.contrast(*b) >= TEXT)).unwrap_or(text);
        // the normal or the bright one, whichever can be read as it is
        let signal = |ix: usize| {
            let both = [self.ansi[ix], self.ansi[ix + 8]];
            let fine = both.into_iter().find(|c| readable(*c, &backs, TEXT) == *c);
            fine.unwrap_or_else(|| readable(both[0], &backs, TEXT))
        };
        UiColors {
            dark,
            surface,
            raised_surface,
            border: readable(surface.mix(text, 0.2), &backs, GRAPHICS),
            text,
            muted_text,
            accent,
            accent_text: text_on(accent, &[surface, text]),
            selection,
            error: signal(1),
            warning: signal(3),
            success: signal(2),
        }
    }
}

/// The colour that a palette is known for: the first of these that has a hue, or the text's in a palette of greys.
/// It needn't be readable, because `derive` sees to that.
fn accent(p: &TerminalPalette) -> Color {
    let [blue, bright_blue, magenta, cyan] = [4, 12, 5, 6].map(|ix| p.ansi[ix]);
    let wanted = [blue, bright_blue, magenta, cyan];
    wanted.into_iter().find(|c| c.is_colourful()).unwrap_or(p.foreground)
}

/// `color`, moved towards white or black until its contrast to every one of `backs` is `enough`.
///
/// The first of `backs` decides between white and black. If that isn't enough for the others, it is what is
/// returned.
pub fn readable(color: Color, backs: &[Color], enough: f32) -> Color {
    let Some(first) = backs.first() else { return color };
    let strong = if first.is_dark() { Color::WHITE } else { Color::BLACK };
    steps(color, strong).find(|c| backs.iter().all(|b| c.contrast(*b) >= enough)).unwrap_or(strong)
}

/// The first of `wanted` that can be read on `back`, or else white or black.
pub fn text_on(back: Color, wanted: &[Color]) -> Color {
    let strong = if back.is_dark() { Color::WHITE } else { Color::BLACK };
    wanted.iter().copied().find(|c| c.contrast(back) >= TEXT).unwrap_or(strong)
}

/// From one colour to another, both included.
fn steps(from: Color, to: Color) -> impl Iterator<Item = Color> {
    (0..=20).map(move |step| from.mix(to, step as f32 / 20.))
}

/// A selection that can be seen on `surface`, with as much of the accent as `text` can be read on. Text that has
/// just enough contrast leaves no room for one, and has to become stronger.
fn text_and_selection(text: Color, surface: Color, accent: Color) -> (Color, Color) {
    let (strong, weak) = if surface.is_dark() {
        (Color::WHITE, Color::BLACK)
    } else {
        (Color::BLACK, Color::WHITE)
    };
    let selection = |text: Color| {
        let tinted = (1..=8).rev().map(|part| surface.mix(accent, part as f32 / 20.));
        // on a surface of middle brightness there is only room on the other side
        let other_side = steps(surface.mix(accent, 0.3), weak);
        tinted.chain(other_side).find(|s| s.contrast(text) >= TEXT && s.contrast(surface) >= SELECTED)
    };
    steps(text, strong)
        .find_map(|t| selection(t).map(|s| (t, s)))
        .expect("white and black leave room on every surface")
}
