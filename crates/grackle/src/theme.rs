//! Colours and font. They follow the desktop's settings through xdg-desktop-portal: KDE tells its colour
//! scheme, and for GNOME they are those of its own programs. Or the colours come from one of showcase's themes.

use crate::icons;
use ashpd::desktop::settings::{Contrast, Settings};
use ashpd::zbus;
use futures::channel::{mpsc, oneshot};
use futures::{StreamExt, future, pin_mut, stream};
use gpui_kit::component as kit;
use gpui_kit::{App, Div, Global, Hsla, Rgba, SharedString, Styled, Task, px, rgb};
use showcase::portal::Appearance;
use std::rc::Rc;
use std::time::Duration;

/// Looks like the desktop, or has gpui-kit's own colours where there is none that Grackle knows.
pub const SYSTEM: &str = "System";

/// The names of all themes, in the parts that lists show: System, gpui-kit's own and the rest. One with a light and a
/// dark style is there once.
pub fn groups() -> [Vec<SharedString>; 3] {
    let of = |gpui_kit| {
        let mut names: Vec<_> = showcase::THEMES.iter().filter(|t| t.gpui_kit == gpui_kit).map(|t| t.family).collect();
        names.dedup();
        names.into_iter().map(SharedString::from).collect()
    };
    [vec![SYSTEM.into()], of(true), of(false)]
}

/// Whether the theme can be both light and dark.
pub fn has_styles(name: &str) -> bool {
    name == SYSTEM || showcase::Theme::styles(name).count() > 1
}

const GNOME: (&str, &str) = ("org.gnome.desktop.interface", "font-name");
const KDE: (&str, &str) = ("org.kde.kdeglobals.General", "font");

const GNOME_ICONS: (&str, &str) = ("org.gnome.desktop.interface", "icon-theme");
const KDE_ICONS: (&str, &str) = ("org.kde.kdeglobals.Icons", "Theme");
const KDE_CLICK: (&str, &str) = ("org.kde.kdeglobals.KDE", "SingleClick");
/// How strong the lines around things are, from 0 to 1.
const KDE_FRAMES: (&str, &str) = ("org.kde.kdeglobals.KDE", "frameContrast");

/// GNOME's "Large Text" and its finer steps.
const GNOME_SCALE: (&str, &str) = ("org.gnome.desktop.interface", "text-scaling-factor");

/// "12h" or "24h".
const GNOME_CLOCK: (&str, &str) = ("org.gnome.desktop.interface", "clock-format");

/// Everything that KDE's portal tells is in namespaces that begin with this.
const KDE_ALL: &str = "org.kde.kdeglobals.";

/// What the desktop asks for. The default is what to use without a portal.
#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub dark: bool,
    pub desktop: Desktop,
    /// As the desktop writes it, with size and style: "Inter 11", or "Inter,11,-1,5,…" on KDE.
    pub font: Option<String>,
    /// Makes all text larger, whatever its size in points.
    pub text_scale: f32,
    /// The folder name of the icon theme.
    pub icons: Option<String>,
    /// A single click opens a file. Only KDE has a choice.
    pub single_click: bool,
    pub high_contrast: bool,
    /// Times are written with AM and PM.
    pub twelve_hours: bool,
}

impl Default for System {
    fn default() -> Self {
        System {
            dark: true,
            desktop: Desktop::Unknown,
            font: None,
            text_scale: 1.,
            icons: None,
            single_click: false,
            high_contrast: false,
            twelve_hours: false,
        }
    }
}

/// Whose colours the System theme has.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Desktop {
    Kde(Scheme),
    /// With its accent colour. Also for others that have GNOME's settings, because GTK programs look
    /// the same there.
    Gnome(Rgba),
    Unknown,
}

/// The colours of a KDE colour scheme that Grackle uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scheme {
    window: Rgba,
    /// Behind lists and text fields.
    view: Rgba,
    text: Rgba,
    dim_text: Rgba,
    error_text: Rgba,
    selection: Rgba,
    /// How much of the text's colour is in the lines around things.
    frames: f32,
}

impl Scheme {
    /// `color` looks up a colour by group and name. KDE leaves them out as long as nobody chose a scheme,
    /// and then they are Breeze's.
    fn new(dark: bool, accent: Option<Rgba>, color: impl Fn(&str, &str) -> Option<Rgba>) -> Scheme {
        let get = |group, name, light, darker| color(group, name).unwrap_or(rgb(if dark { darker } else { light }));
        Scheme {
            window: get("Window", "BackgroundNormal", 0xeff0f1, 0x202326),
            view: get("View", "BackgroundNormal", 0xffffff, 0x141618),
            text: get("View", "ForegroundNormal", 0x232629, 0xfcfcfc),
            dim_text: get("View", "ForegroundInactive", 0x707d8a, 0xa1a9b1),
            error_text: get("View", "ForegroundNegative", 0xda4453, 0xda4453),
            selection: color("Selection", "BackgroundNormal").or(accent).unwrap_or(rgb(0x3daee9)),
            frames: 0.2,
        }
    }

    fn is_dark(&self) -> bool {
        luminance(self.view) < luminance(self.text)
    }

    /// This one if it is as dark as that, or else Breeze's with the same accent.
    fn with_style(self, dark: bool) -> Scheme {
        if self.is_dark() == dark {
            return self;
        }
        Scheme {
            frames: self.frames,
            ..Scheme::new(dark, Some(self.selection), |_, _| None)
        }
    }
}

/// "35,38,41", as KDE writes it. Some have a fourth number, for the opacity.
fn kde_color(text: &str) -> Option<Rgba> {
    let mut parts = text.split(',').map(|n| n.trim().parse::<u8>().ok());
    let [r, g, b] = [parts.next()??, parts.next()??, parts.next()??].map(|n| n as f32 / 255.);
    Some(Rgba { r, g, b, a: 1. })
}

#[derive(Clone, Copy, Debug)]
pub struct Colors {
    pub high_contrast: bool,
    /// The icons of files are moved until they can be seen on every row. The desktop's own colours do without.
    clear_icons: bool,
    pub window: Rgba,
    /// Behind the results and the search entry.
    pub base: Rgba,
    pub text: Rgba,
    pub dim_text: Rgba,
    /// What stands in the empty search entry, which mustn't look like a search.
    pub hint_text: Rgba,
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

/// The main colours, which the others are made from.
struct Palette {
    dark: bool,
    window: Rgba,
    base: Rgba,
    text: Rgba,
    dim_text: Rgba,
    error_text: Rgba,
    border: Rgba,
    accent: Rgba,
    /// Behind selected rows and text. None is made from the accent.
    selection: Option<Rgba>,
    /// The letters that match the search.
    highlight: Rgba,
    folder: Rgba,
}

impl Palette {
    fn of_kde(scheme: &Scheme) -> Palette {
        let dark = scheme.is_dark();
        Palette {
            dark,
            window: scheme.window,
            base: scheme.view,
            text: scheme.text,
            dim_text: scheme.dim_text,
            error_text: scheme.error_text,
            // as Breeze draws its frames
            border: mix(scheme.window, scheme.text, scheme.frames),
            accent: scheme.selection,
            selection: None,
            highlight: scheme.selection,
            folder: folder(dark),
        }
    }

    /// The colours of libadwaita 1.10, which GNOME's programs have.
    fn of_gnome(dark: bool, accent: Rgba) -> Palette {
        let [window, base] = if dark { [0x222226, 0x1d1d20] } else { [0xfafafb, 0xffffff] }.map(rgb);
        let text = if dark { rgb(0xffffff) } else { mix(window, rgb(0x000006), 0.8) };
        Palette {
            dark,
            window,
            base,
            text,
            dim_text: mix(window, text, 0.55),
            error_text: if dark { rgb(0xff938c) } else { rgb(0xc30000) },
            border: mix(window, text, 0.15),
            accent,
            selection: None,
            highlight: accent,
            folder: folder(dark),
        }
    }

    /// From a theme of showcase that gpui-kit has. `config` is its file: gpui-kit's own themes leave out some of these
    /// colours, and what gpui-kit then takes is right for its own components but not for Grackle's rows.
    fn of_theme(theme: &kit::Theme, config: &kit::ThemeConfig) -> Palette {
        let (given, base) = (&config.colors, exact(theme.background));
        let over = |color: Hsla| if color.a < 1. { mix(base, exact(color), color.a) } else { exact(color) };
        // a few that call themselves dark are bright enough for black text
        let (dark, text) = (showcase::gpui::color(theme.background).is_dark(), over(theme.foreground));
        let accent = if given.list_highlight_foreground.is_some() {
            over(theme.primary)
        } else {
            Some(over(theme.primary)).filter(has_hue).unwrap_or(over(theme.blue))
        };
        Palette {
            dark,
            window: over(theme.title_bar),
            base,
            text,
            dim_text: over(theme.muted_foreground),
            error_text: over(if given.danger.is_some() { theme.danger } else { theme.red }),
            border: over(theme.border),
            accent,
            selection: Some(if given.selection.is_some() {
                over(theme.selection)
            } else {
                selected_rows(dark, base, text, accent)[0]
            }),
            highlight: if given.list_highlight_foreground.is_some() {
                over(theme.list_highlight_foreground)
            } else {
                accent
            },
            folder: over(if given.warning.is_some() { theme.warning } else { theme.yellow }),
        }
    }

    /// From gpui-kit's own theme.
    fn of_kit(theme: &kit::Theme) -> Palette {
        let dark = theme.is_dark();
        let over = |color: Hsla, back: Rgba| {
            let color = Rgba::from(color);
            mix(back, color, color.a)
        };
        let base = over(theme.background, if dark { rgb(0x000000) } else { rgb(0xffffff) });
        let window = over(theme.title_bar, base);
        // the main colour of some is black or white, which says nothing on a row or in a word
        let accent = Some(over(theme.primary, base)).filter(has_hue).unwrap_or(over(theme.blue, base));
        Palette {
            dark,
            window,
            base,
            text: over(theme.foreground, base),
            dim_text: over(theme.muted_foreground, base),
            error_text: over(theme.red, base),
            border: over(theme.border, window),
            accent,
            selection: None,
            highlight: accent,
            folder: over(theme.yellow, base),
        }
    }
}

fn has_hue(c: &Rgba) -> bool {
    c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b) > 0.15
}

/// The colour as it is in the theme's file, without the rounding of `Hsla`.
fn exact(color: Hsla) -> Rgba {
    showcase::gpui::rgba(showcase::gpui::color(color))
}

fn folder(dark: bool) -> Rgba {
    if dark { rgb(0xffca4b) } else { rgb(0xe0a100) }
}

impl Colors {
    /// Themes and colour schemes set few colours that Grackle can use, and some are hard to read, so
    /// most of these are made from the main ones.
    ///
    /// Without `correct`, a theme's own colours stay as they are, however hard they are to see. The desktop's are
    /// always corrected, because nobody chose them for Grackle.
    fn new(p: Palette, high_contrast: bool, correct: bool) -> Colors {
        if high_contrast {
            return Colors::strong(p);
        }
        let correct = correct || p.selection.is_none();
        let Palette {
            dark, window, base, accent, ..
        } = p;
        let readable = |color, backs: &[Rgba]| if correct { readable(color, strong_text(dark), backs, 4.5) } else { color };
        let text = readable(p.text, &[base, window]);
        let dim_text = readable(p.dim_text, &[base, window]);
        let row_hover = mix(base, text, 0.1);
        let sorted_column = mix(base, text, 0.05);
        let selection = p.selection.map(|s| if correct { visible_selection(s, base, text) } else { s });
        let [row_focused, row_selected, row_focused_dim, row_selected_dim] = match selection {
            Some(selection) => PARTS.map(|part| mix(base, selection, part)),
            None => selected_rows(dark, base, text, accent),
        };
        Colors {
            high_contrast,
            clear_icons: correct && p.selection.is_some(),
            window,
            base,
            text,
            dim_text,
            hint_text: if correct { hint_text(dim_text, text, base, 4.5) } else { dim_text },
            error_text: readable(p.error_text, &[window]),
            match_text: readable(p.highlight, &[base, row_hover, sorted_column]),
            match_selected: readable(p.highlight, &[row_selected, row_focused, row_selected_dim, row_focused_dim]),
            border: p.border,
            progress: accent,
            hover: mix(window, text, 0.16),
            header_sorted: mix(window, text, 0.1),
            sorted_column,
            row_hover,
            row_selected,
            row_focused,
            row_selected_dim,
            row_focused_dim,
            text_selected: selection.unwrap_or_else(|| {
                mix(
                    base,
                    accent,
                    most_of(accent, base, text, enough_on_accent(text, base)).min(if dark { 0.45 } else { 0.4 }),
                )
            }),
            thumb: mix(base, text, 0.45),
            thumb_dragged: mix(base, text, 0.65),
            folder: p.folder,
            file: mix(base, text, 0.7),
        }
    }

    /// The same colours with high contrast. Text gets the ratio of 7 that WCAG asks for in its strictest
    /// level, and what isn't text gets 3. Lines and dimmed text are at least as strong as libadwaita's.
    fn strong(p: Palette) -> Colors {
        let text = strong_text(p.dark);
        // selected rows and others need room between them and the text
        let [window, base] = [p.window, p.base].map(|back| readable(back, strong_text(!p.dark), &[text], 13.));
        let [accent, highlight] = [p.accent, p.highlight].map(|c| readable(c, text, &[base, window], 3.));
        let most = most_of(accent, base, text, 7.);
        let dim_text = readable(mix(window, text, 0.9), text, &[base, window], 7.);
        let [row_focused, row_selected, row_focused_dim, row_selected_dim] = [1., 0.92, 0.85, 0.78].map(|part| mix(base, accent, most * part));
        let (row_hover, sorted_column) = (mix(base, text, 0.18), mix(base, text, 0.08));
        let rows = [row_focused, row_selected, row_focused_dim, row_selected_dim];
        Colors {
            high_contrast: true,
            clear_icons: true,
            window,
            base,
            text,
            dim_text,
            hint_text: hint_text(dim_text, text, base, 7.),
            error_text: readable(p.error_text, text, &[window], 7.),
            match_text: readable(highlight, text, &[base, row_hover, sorted_column], 7.),
            match_selected: readable(highlight, text, &rows, 7.),
            border: readable(mix(window, text, 0.5), text, &[base, window], 3.),
            progress: accent,
            hover: mix(window, text, 0.25),
            header_sorted: mix(window, text, 0.18),
            sorted_column,
            row_hover,
            row_selected,
            row_focused,
            row_selected_dim,
            row_focused_dim,
            text_selected: row_focused,
            thumb: mix(base, text, 0.7),
            thumb_dragged: text,
            folder: p.folder,
            file: text,
        }
    }

    /// On `progress`, the accent colour. White is what the desktops use, where it can be seen.
    pub fn tick(&self) -> Rgba {
        let [white, black] = [0xffffff, 0x000000].map(rgb);
        if contrast(self.progress, white) >= 3. { white } else { black }
    }

    /// A line between the parts of a list. `border` is too weak for that in some themes and on GNOME.
    pub fn separator(&self) -> Rgba {
        if self.high_contrast { self.border } else { mix(self.window, self.text, 0.25) }
    }

    /// For the icon of a file. With high contrast or a theme it can be told from every row it may be on.
    pub fn of_icon(&self, color: Rgba) -> Rgba {
        if !self.clear_icons {
            return color;
        }
        readable(color, self.text, &[self.base, self.row_hover, self.row_selected, self.row_focused], 3.)
    }
}

fn strong_text(dark: bool) -> Rgba {
    if dark { rgb(0xffffff) } else { rgb(0x000000) }
}

/// How much of `accent` can be over `base` for `text` to keep the contrast `enough` on it.
fn most_of(accent: Rgba, base: Rgba, text: Rgba, enough: f32) -> f32 {
    let parts = (0..=60).rev().map(|t| t as f32 / 100.);
    parts.into_iter().find(|t| contrast(text, mix(base, accent, *t)) >= enough).unwrap_or(0.)
}

/// The contrast that `text` keeps on a selection. Where it has little already, it has to lose some.
fn enough_on_accent(text: Rgba, base: Rgba) -> f32 {
    (contrast(text, base) * 0.7).min(4.5)
}

/// How much more contrast a text has than the hint in its place.
const HINT: f32 = 1.5;

/// `dim`, or a weaker mix where that is nearly as strong as `text`. The mix has the contrast `enough` if the text
/// leaves room for it, and otherwise at least 3, because the text has 4.5.
fn hint_text(dim: Rgba, text: Rgba, base: Rgba, enough: f32) -> Rgba {
    let most = contrast(text, base) / HINT;
    if contrast(dim, base) <= most {
        return dim;
    }
    let mut mixes = (0..=100).map(|part| mix(base, text, part as f32 / 100.));
    mixes.find(|c| contrast(*c, base) >= most.min(enough)).unwrap_or(text)
}

/// How strong the selection is behind the focused and the other selected rows, and behind both while the
/// keyboard is in the entry.
const PARTS: [f32; 4] = [1., 0.86, 0.6, 0.48];

/// A theme's selection, moved towards the text's colour where one couldn't tell a selected row from the others.
fn visible_selection(selection: Rgba, base: Rgba, text: Rgba) -> Rgba {
    let visible = |c: &Rgba| {
        let [_, selected, _, selected_dim] = PARTS.map(|part| contrast(mix(base, *c, part), base));
        selected >= 1.15 && selected_dim >= 1.05
    };
    (0..=50).map(|part| mix(selection, text, part as f32 / 100.)).find(visible).unwrap_or(selection)
}

/// The colours for `PARTS`.
fn selected_rows(dark: bool, base: Rgba, text: Rgba, accent: Rgba) -> [Rgba; 4] {
    // Text is drawn on these. An accent can be any colour, so only part of it is used: as much
    // as keeps the text readable.
    let most = most_of(accent, base, text, enough_on_accent(text, base)).min(if dark { 0.6 } else { 0.5 });
    PARTS.map(|part| mix(base, accent, most * part))
}

/// `color` moved towards `strong`, black or white, until its contrast to every one of `backs` is `enough`. The letters that
/// match the search are bold too, but GPUI can't get a bold face out of a variable font, so the colour
/// has to be enough on its own.
fn readable(color: Rgba, strong: Rgba, backs: &[Rgba], enough: f32) -> Rgba {
    (0..10)
        .map(|step| mix(color, strong, step as f32 / 10.))
        .find(|c| backs.iter().all(|b| contrast(*c, *b) >= enough))
        .unwrap_or(strong)
}

fn luminance(c: Rgba) -> f32 {
    let l = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
    0.2126 * l(c.r) + 0.7152 * l(c.g) + 0.0722 * l(c.b)
}

/// WCAG contrast ratio, 1 to 21. Text needs 4.5.
fn contrast(a: Rgba, b: Rgba) -> f32 {
    let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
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

/// The font that the user chose. What is None is as in the desktop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Font {
    pub family: Option<String>,
    /// In points.
    pub size: Option<f32>,
}

/// In points, where the desktop doesn't say. It makes the text 14 pixels high.
const DEFAULT_SIZE: f32 = 10.5;
/// In pixels. With larger letters the title bar and the smallest window get too small.
const TEXT_RANGE: std::ops::RangeInclusive<f32> = 8. ..=32.;

/// How large things are with the font in use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    /// The size of the font in pixels.
    pub text: f32,
}

impl Sizes {
    fn new(points: f32, scale: f32) -> Sizes {
        let text = points * scale * 96. / 72.;
        Sizes {
            text: text.clamp(*TEXT_RANGE.start(), *TEXT_RANGE.end()),
        }
    }

    pub fn line(self) -> f32 {
        (self.text * 10. / 7.).round()
    }

    /// The height of something with one line of text, from its height with a font of 14 pixels.
    pub fn high(self, height: f32) -> f32 {
        height + self.line() - 20.
    }

    /// The width of something with text, from its width with a font of 14 pixels.
    pub fn wide(self, width: f32) -> f32 {
        (width * self.text / 14.).round()
    }
}

pub struct Theme {
    pub colors: Colors,
    pub font: SharedString,
    pub sizes: Sizes,
    /// Whether it has light text on a dark background.
    pub dark: bool,
    chosen: Chosen,
    system: System,
}

/// What the user chose.
#[derive(Clone)]
pub struct Chosen {
    /// One of `names`. One that isn't there any more is `SYSTEM`.
    pub name: SharedString,
    /// Whether System and other themes with two styles are dark. None is as in the desktop.
    pub dark: Option<bool>,
    pub font: Font,
    /// Whether a theme's colours are changed where they are hard to see.
    pub correct: bool,
}

impl Default for Chosen {
    fn default() -> Self {
        Chosen {
            name: SYSTEM.into(),
            dark: None,
            font: Font::default(),
            correct: false,
        }
    }
}

impl Global for Theme {}

pub fn colors(cx: &App) -> Colors {
    cx.global::<Theme>().colors
}

/// The text style of a window's outermost element.
pub fn text(d: Div, cx: &App) -> Div {
    let Theme { colors, font, sizes, .. } = cx.global();
    d.text_color(colors.text)
        .font_family(font.clone())
        .text_size(px(sizes.text))
        .line_height(px(sizes.line()))
}

pub fn sizes(cx: &App) -> Sizes {
    cx.global::<Theme>().sizes
}

/// What the user chose; also a font that isn't installed.
pub fn chosen(cx: &App) -> &Chosen {
    &cx.global::<Theme>().chosen
}

/// Restyle the open windows with another choice.
pub fn change(change: impl FnOnce(&mut Chosen), cx: &mut App) {
    let t: &Theme = cx.global();
    let (mut chosen, system) = (t.chosen.clone(), t.system.clone());
    change(&mut chosen);
    restyle(chosen, system, cx);
}

/// What the desktop asks for.
pub fn system(cx: &App) -> &System {
    &cx.global::<Theme>().system
}

/// Whether the theme in use is dark.
pub fn is_dark(cx: &App) -> bool {
    cx.global::<Theme>().dark
}

/// Restyle the open windows as the desktop asks, and keep what the user chose.
pub fn apply(system: &System, cx: &mut App) {
    let chosen = cx.try_global::<Theme>().map(|t| t.chosen.clone()).unwrap_or_default();
    restyle(chosen, system.clone(), cx);
}

fn restyle(mut chosen: Chosen, system: System, cx: &mut App) {
    let installed = cx.text_system().all_font_names();
    let dark = chosen.dark.unwrap_or(system.dark);
    // the one with that style, or else the only one
    let own = showcase::Theme::styles(&chosen.name).max_by_key(|t| t.dark == dark);
    if own.is_none() {
        chosen.name = SYSTEM.into();
    }
    let config = own.map(|theme| Rc::new(theme.config())).unwrap_or_else(|| {
        let registry = kit::ThemeRegistry::global(cx);
        let default = if dark {
            registry.default_dark_theme()
        } else {
            registry.default_light_theme()
        };
        default.clone()
    });
    // on its own: when it changes between light and dark, gpui-kit undoes other changes made with it
    kit::Theme::update(cx, |t| {
        t.apply_config(&config);
        t.shadow = config.shadow.unwrap_or(true);
    });
    let palette = match (own, system.desktop) {
        (Some(_), _) => Palette::of_theme(kit::Theme::global(cx), &config),
        (None, Desktop::Kde(scheme)) => Palette::of_kde(&chosen.dark.map_or(scheme, |dark| scheme.with_style(dark))),
        (None, Desktop::Gnome(accent)) => Palette::of_gnome(dark, accent),
        (None, Desktop::Unknown) => Palette::of_kit(kit::Theme::global(cx)),
    };
    let theme = Theme {
        dark: palette.dark,
        colors: Colors::new(palette, system.high_contrast, chosen.correct),
        font: chosen
            .font
            .family
            .as_deref()
            .and_then(|family| find_font(family, &installed))
            .map_or_else(|| ui_font(system.font.as_deref(), &installed), SharedString::from),
        sizes: Sizes::new(chosen.font.size.unwrap_or(system.points()), system.text_scale),
        chosen,
        system,
    };
    apply_to_kit(&theme, cx);
    let icons = theme.system.icons.clone();
    cx.set_global(theme);
    icons::restyle(icons, cx);
    cx.refresh_windows();
}

/// Give gpui-kit's components the same colours and font.
fn apply_to_kit(theme: &Theme, cx: &mut App) {
    let (c, font, text) = (theme.colors, theme.font.clone(), theme.sizes.text);
    kit::Theme::update(cx, |t| {
        t.font_family = font;
        // its "small" text is 14 pixels when this is 16, and its spacing follows
        t.font_size = px(text * 16. / 14.);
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
        t.caret = c.text.into();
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
        // the round boxes of a choice
        t.primary = c.match_text.into();
        t.primary_foreground = c.base.into();
        if c.high_contrast {
            // the edge of the other buttons, which is hard to see otherwise
            t.input = c.border.into();
        }
    });
}

fn find_font(name: &str, installed: &[String]) -> Option<String> {
    installed.iter().find(|i| i.eq_ignore_ascii_case(name)).cloned()
}

impl System {
    /// The size of the desktop's font.
    fn points(&self) -> f32 {
        self.font.as_deref().and_then(points).unwrap_or(DEFAULT_SIZE)
    }
}

/// The size in what a desktop writes for a font.
fn points(font: &str) -> Option<f32> {
    let size = |s: &str| s.trim().parse::<f32>().ok().filter(|n| n.is_finite() && *n > 0.);
    // KDE has the size in points, or -1 and then the one in pixels
    let mut fields = font.split(',').skip(1);
    if let Some(points) = fields.next().and_then(size) {
        return Some(points);
    }
    if let Some(pixels) = fields.next().and_then(size) {
        return Some(pixels * 72. / 96.);
    }
    let last = font.split_whitespace().last()?;
    match last.strip_suffix("px") {
        Some(pixels) => size(pixels).map(|n| n * 72. / 96.),
        None => size(last),
    }
}

/// The installed family that `desktop` names, or else one that comes with most desktops. GPUI's own
/// ".SystemUIFont" doesn't look at the desktop's setting, and may lack the bold face the highlighting needs.
fn ui_font(desktop: Option<&str>, installed: &[String]) -> SharedString {
    let find = |name: &str| find_font(name, installed);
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
/// settled, so that a window opened after it doesn't flash in the wrong colours. `chosen` is only to
/// begin with.
pub fn follow_system(chosen: Chosen, cx: &mut App) -> Task<()> {
    let unknown = System {
        twelve_hours: locale_has_twelve_hours(),
        ..System::default()
    };
    restyle(chosen, unknown.clone(), cx);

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
        let mut current = unknown;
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
    let changes = settings.receive_setting_changed().await?.filter(|change| {
        let key = (change.namespace(), change.key());
        // KDE names only one of the settings that changed
        future::ready(
            key.0.starts_with(KDE_ALL)
                || [GNOME, GNOME_SCALE, GNOME_ICONS, GNOME_CLOCK].contains(&key)
                || matches!(key, ("org.freedesktop.appearance", "color-scheme" | "accent-color" | "contrast")),
        )
    });
    let kde = kde_changes()
        .await
        .inspect_err(|e| eprintln!("grackle: can't follow all of KDE's settings: {e}"));
    let kde = stream::iter(kde.into_iter().flatten()).flatten_unordered(None);
    let changes = stream::select(changes.map(|_| ()), kde.map(|_| ()));
    pin_mut!(changes);
    let _ = tx.unbounded_send(read(&settings).await);
    while changes.next().await.is_some() {
        if tx.unbounded_send(read(&settings).await).is_err() {
            break;
        }
    }
    Ok(())
}

/// KDE's portal knows the icon theme and what a click does, but doesn't tell when they change. KDE's
/// programs learn it from these signals.
async fn kde_changes() -> zbus::Result<[zbus::MessageStream; 2]> {
    let bus = zbus::Connection::session().await?;
    let signal = async |interface, name| {
        let rule = zbus::MatchRule::builder().msg_type(zbus::message::Type::Signal);
        let rule = rule.interface(interface)?.member(name)?.build();
        zbus::MessageStream::for_match_rule(rule, &bus, None).await
    };
    Ok([
        signal("org.kde.KIconLoader", "iconChanged").await?,
        signal("org.kde.KGlobalSettings", "notifyChange").await?,
    ])
}

/// Desktops leave out settings they don't have, and those get the default.
async fn read(settings: &Settings) -> System {
    let default = System::default();
    let look = Appearance::of(settings).await;
    let mut dark = look.dark.unwrap_or(default.dark);
    let accent = look.accent.map(showcase::gpui::rgba);
    let gnome_font = settings.read::<String>(GNOME.0, GNOME.1).await.ok();
    // KDE's portal is the only one with KDE's settings; GNOME's can be there too, but stale
    let kde = settings.read_all(&[format!("{KDE_ALL}*")]).await.unwrap_or_default();
    let kde_value = |space: &str, key: &str| <&str>::try_from(kde.get(space)?.get(key)?).ok().map(String::from);
    // a new user of KDE has none of them yet
    let on_kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d == "KDE"));
    let desktop = if kde.is_empty() && !on_kde {
        gnome_font
            .as_ref()
            .map_or(Desktop::Unknown, |_| Desktop::Gnome(accent.unwrap_or(rgb(0x3584e4))))
    } else {
        let mut scheme = Scheme::new(dark, accent, |group, name| kde_color(&kde_value(&format!("{KDE_ALL}Colors:{group}"), name)?));
        let frames = kde_value(KDE_FRAMES.0, KDE_FRAMES.1).and_then(|v| v.parse().ok());
        scheme.frames = frames.filter(|f| (0. ..=1.).contains(f)).unwrap_or(scheme.frames);
        dark = scheme.is_dark();
        Desktop::Kde(scheme)
    };
    let (font, text_scale) = match desktop {
        Desktop::Kde(_) => (kde_value(KDE.0, KDE.1).or(gnome_font), None),
        _ => (gnome_font, settings.read::<f64>(GNOME_SCALE.0, GNOME_SCALE.1).await.ok()),
    };
    let icons = match desktop {
        // KDE leaves out its default
        Desktop::Kde(_) => Some(kde_value(KDE_ICONS.0, KDE_ICONS.1).unwrap_or("breeze".into())),
        _ => settings.read::<String>(GNOME_ICONS.0, GNOME_ICONS.1).await.ok(),
    };
    let clock = match desktop {
        // it can be there on KDE too, where nothing sets it
        Desktop::Gnome(_) => settings.read::<String>(GNOME_CLOCK.0, GNOME_CLOCK.1).await.ok(),
        _ => None,
    };
    System {
        dark,
        desktop,
        font,
        icons,
        twelve_hours: clock.map_or_else(locale_has_twelve_hours, |c| c == "12h"),
        single_click: kde_value(KDE_CLICK.0, KDE_CLICK.1).is_some_and(|v| v == "true"),
        high_contrast: matches!(settings.contrast().await, Ok(Contrast::High)),
        text_scale: text_scale.map(|s| s as f32).filter(|s| (0.5..=3.).contains(s)).unwrap_or(default.text_scale),
    }
}

/// What the language settings (LC_TIME) say about times. KDE has nothing else for it.
fn locale_has_twelve_hours() -> bool {
    // SAFETY: the name is a string that ends, and the text is copied before the locale it is in is freed
    let format = unsafe {
        let locale = libc::newlocale(libc::LC_TIME_MASK, c"".as_ptr(), std::ptr::null_mut());
        if locale.is_null() {
            return false; // not installed
        }
        let format = std::ffi::CStr::from_ptr(libc::nl_langinfo_l(libc::T_FMT, locale)).to_owned();
        libc::freelocale(locale);
        format
    };
    has_twelve_hours(&format.to_string_lossy())
}

/// For a format of strftime.
fn has_twelve_hours(format: &str) -> bool {
    ["%r", "%I", "%l", "%p", "%P"].iter().any(|part| format.contains(part))
}

#[cfg(test)]
mod tests {
    use super::*;
    // gpui-kit's test macro would change the path in a test
    use showcase::gpui::color as to_showcase;

    #[test]
    fn text_is_readable_on_any_accent() {
        for dark in [true, false] {
            for accent in [0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x00ffff, 0xff00ff, 0x3584e4] {
                let scheme = Scheme::new(dark, Some(rgb(accent)), |_, _| None);
                assert_eq!(scheme.is_dark(), dark);
                for c in [Palette::of_gnome(dark, rgb(accent)), Palette::of_kde(&scheme)].map(|p| Colors::new(p, false, true)) {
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
                        (c.text, c.text_selected),
                        (c.dim_text, c.window),
                        (c.error_text, c.window),
                    ] {
                        assert!(contrast(text, back) >= 4.5, "{text:?} on {back:?}, accent {accent:06x}, dark {dark}");
                    }
                }
            }
        }
    }

    #[gpui_kit::test]
    fn high_contrast_in_all_themes(cx: &mut gpui_kit::TestAppContext) {
        let check = |c: Colors, theme: &str| {
            let rows = [c.row_selected, c.row_focused, c.row_selected_dim, c.row_focused_dim];
            for (what, colors, backs, least) in [
                ("text", vec![c.text, c.dim_text, c.match_text], vec![c.base, c.window], 7.),
                ("text in a row", vec![c.text, c.match_text], vec![c.row_hover, c.sorted_column], 7.),
                ("text in a selected row", vec![c.text, c.match_selected], rows.to_vec(), 7.),
                ("text in the title", vec![c.text, c.error_text], vec![c.window], 7.),
                ("selected text", vec![c.text], vec![c.text_selected], 7.),
                ("hint", vec![c.hint_text], vec![c.base], 7.),
                ("text beside the hint", vec![c.text], vec![c.base], contrast(c.hint_text, c.base) * 1.45),
                ("line", vec![c.border, c.progress, c.thumb], vec![c.base, c.window], 3.),
                (
                    "icon",
                    [c.folder, c.file, rgb(0x5e5ce6), rgb(0x30d158)].map(|i| c.of_icon(i)).to_vec(),
                    vec![c.base, c.row_focused],
                    3.,
                ),
                ("selection", rows.to_vec(), vec![c.base], 1.5),
            ] {
                for (color, back) in colors.iter().flat_map(|c| backs.iter().map(move |b| (*c, *b))) {
                    let found = contrast(color, back);
                    assert!(found >= least, "{theme}: {what} has {found}");
                }
            }
        };
        for dark in [true, false] {
            for accent in [0x000000, 0xffffff, 0xff0000, 0x00ff00, 0x0000ff, 0xffff00, 0x3584e4] {
                let scheme = Scheme::new(dark, Some(rgb(accent)), |_, _| None);
                for p in [Palette::of_gnome(dark, rgb(accent)), Palette::of_kde(&scheme)] {
                    check(Colors::new(p, true, true), &format!("{accent:06x}, dark {dark}"));
                }
            }
        }
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply(&System::default(), cx);
            let normal = format!("{:?}", colors(cx));
            let high = System {
                high_contrast: true,
                ..System::default()
            };
            apply(&high, cx);
            for name in groups().concat() {
                change(|c| c.name = name.clone(), cx);
                assert!(colors(cx).high_contrast);
                check(colors(cx), &name);
            }
            change(|c| c.name = SYSTEM.into(), cx);
            apply(&System::default(), cx);
            assert_eq!(format!("{:?}", colors(cx)), normal);
        });
    }

    #[test]
    fn kde_colors() {
        assert_eq!(kde_color("35, 38,41"), Some(rgb(0x232629)));
        assert_eq!(kde_color("35,38,41,255"), Some(rgb(0x232629)));
        for bad in ["", "35,38", "35,38,256", "#232629"] {
            assert_eq!(kde_color(bad), None);
        }
        // a dark scheme is dark whatever else the desktop says
        let own = |group: &str, name: &str| match (group, name) {
            ("View", "BackgroundNormal") => Some(rgb(0x002b36)),
            ("View", "ForegroundNormal") => Some(rgb(0xeee8d5)),
            _ => None,
        };
        let scheme = Scheme::new(false, None, own);
        assert_eq!((scheme.view, scheme.is_dark()), (rgb(0x002b36), true));
    }

    #[gpui_kit::test]
    fn system_theme(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply(&System::default(), cx);
            for dark in [true, false] {
                let of = |desktop| System {
                    dark,
                    desktop,
                    ..System::default()
                };
                let look = |cx: &App| format!("{:?}", colors(cx));
                change(|c| c.name = "Dracula".into(), cx);
                let dracula = look(cx);
                change(|c| c.name = SYSTEM.into(), cx);
                // gpui-kit's where there is nothing to follow
                apply(&of(Desktop::Unknown), cx);
                assert_eq!((kit::Theme::global(cx).is_dark(), is_dark(cx)), (dark, dark));
                apply(&of(Desktop::Gnome(rgb(0xff0000))), cx);
                assert_eq!(colors(cx).progress, rgb(0xff0000));
                apply(&of(Desktop::Kde(Scheme::new(dark, None, |_, _| None))), cx);
                assert_eq!(colors(cx).progress, rgb(0x3daee9));
                // the user can have it the other way round, with the same accent
                for desktop in [
                    Desktop::Unknown,
                    Desktop::Gnome(rgb(0xff0000)),
                    Desktop::Kde(Scheme::new(dark, Some(rgb(0xff0000)), |_, _| None)),
                ] {
                    apply(&of(desktop), cx);
                    let desktops = look(cx);
                    change(|c| c.dark = Some(dark), cx);
                    assert_eq!(look(cx), desktops);
                    change(|c| c.dark = Some(!dark), cx);
                    assert_eq!((kit::Theme::global(cx).is_dark(), is_dark(cx)), (!dark, !dark));
                    assert_eq!(luminance(colors(cx).base) < luminance(colors(cx).text), !dark);
                    if desktop != Desktop::Unknown {
                        assert_eq!(colors(cx).progress, rgb(0xff0000));
                    }
                    change(|c| c.dark = None, cx);
                    assert_eq!(look(cx), desktops);
                }
                // the other themes stay as they are
                change(|c| c.name = "Dracula".into(), cx);
                assert_eq!(look(cx), dracula);
                change(|c| c.name = SYSTEM.into(), cx);
            }
        });
    }

    #[gpui_kit::test]
    fn themes(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let light = System {
                dark: false,
                ..System::default()
            };
            apply(&light, cx);
            let system = format!("{:?}", colors(cx));
            let all = groups().concat();
            assert!(all[0] == SYSTEM && all.iter().any(|n| n == "Dracula"));
            let [system_only, kits, rest] = groups();
            let is_in = |group: &[SharedString], name: &str| group.iter().any(|n| n == name);
            assert_eq!(system_only, [SYSTEM]);
            assert!(is_in(&kits, "gpui-kit") && is_in(&kits, "Catppuccin Mocha") && !is_in(&kits, "Dracula"));
            assert!(is_in(&rest, "Dracula") && is_in(&rest, "Monokai Cissi"));
            let unique: std::collections::HashSet<_> = all.iter().collect();
            assert_eq!(unique.len(), all.len());

            change(|c| c.correct = true, cx);
            for name in &all {
                change(|c| c.name = name.clone(), cx);
                assert_eq!(chosen(cx).name, *name);
                let c = colors(cx);
                // the components have the same, also after a change between light and dark
                assert_eq!(kit::Theme::global(cx).foreground, c.text.into(), "{name}");
                // showcase checks its themes, but in those that are made by hand the selection is as somebody wants it
                let theme = kit::Theme::global(cx);
                let on_selection = if *name == SYSTEM {
                    4.5
                } else if showcase::Theme::styles(name).any(|t| t.json.contains("\"selection.background\":")) {
                    let [back, text] = [theme.background, theme.foreground].map(exact);
                    let selection = mix(back, exact(theme.selection), theme.selection.a);
                    contrast(text, selection).min(4.5)
                } else {
                    // Grackle makes the selection, and weak text loses a little on it
                    enough_on_accent(c.text, c.base)
                };
                for (what, text, back, least) in [
                    ("text", c.text, c.base, 4.5),
                    ("text", c.text, c.window, 4.5),
                    ("dim text", c.dim_text, c.window, 4.5),
                    ("hint", c.hint_text, c.base, 3.),
                    ("text beside the hint", c.text, c.base, contrast(c.hint_text, c.base) * 1.45),
                    ("text selected in the entry", c.text, c.text_selected, on_selection),
                    ("error", c.error_text, c.window, 4.5),
                    ("match", c.match_text, c.base, 4.5),
                    ("selected match", c.match_selected, c.row_focused, on_selection),
                    ("selected text", c.text, c.row_focused, on_selection),
                    ("selected text", c.text, c.row_selected, on_selection),
                    ("hovered text", c.text, c.row_hover, 3.),
                    ("selection", c.row_selected, c.base, 1.15),
                    ("dim selection", c.row_selected_dim, c.base, 1.05),
                    ("folder", c.of_icon(c.folder), c.base, if name == SYSTEM { 1.5 } else { 3. }),
                    ("icon", c.of_icon(rgb(0x5e5ce6)), c.row_focused, if name == SYSTEM { 1. } else { 3. }),
                ] {
                    let found = contrast(text, back);
                    assert!(found >= least, "{name}: {what} has {found}");
                }
            }
            // without corrections, a theme's colours are the ones in its file
            change(|c| c.correct = false, cx);
            for theme in showcase::THEMES {
                change(|c| (c.name, c.dark) = (theme.family.into(), Some(theme.dark)), cx);
                // the colours of code, behind it, have some of the same keys
                let (c, json) = (colors(cx), theme.json.split("\"highlight\":").next().unwrap());
                let same = |key: &str, color: Rgba| {
                    let color = to_showcase(color.into());
                    // gpui-kit's own leave some out, and have a few gradients and transparent colours
                    let wanted = json.split_once(&format!("\"{key}\":\"")).and_then(|(_, rest)| rest.split('"').next());
                    if let Some(wanted) = wanted.and_then(showcase::Color::parse) {
                        assert_eq!(color, wanted, "{}: {key}", theme.name);
                    }
                };
                same("title_bar.background", c.window);
                same("background", c.base);
                same("foreground", c.text);
                same("muted.foreground", c.dim_text);
                same("muted.foreground", c.hint_text);
                same("danger.background", c.error_text);
                same("list.highlight.foreground", c.match_text);
                same("list.highlight.foreground", c.match_selected);
                same("selection.background", c.row_focused);
                same("selection.background", c.text_selected);
                same("warning.background", c.of_icon(c.folder));
            }
            // Ayu has both styles: the user's, or else the desktop's
            for (chosen, desktop, dark) in [(None, true, true), (None, false, false), (Some(true), false, true), (Some(false), true, false)] {
                change(|c| (c.name, c.dark) = ("Ayu".into(), chosen), cx);
                apply(
                    &System {
                        dark: desktop,
                        ..System::default()
                    },
                    cx,
                );
                assert_eq!((has_styles("Ayu"), is_dark(cx), kit::Theme::global(cx).is_dark()), (true, dark, dark));
            }
            change(|c| c.name = "Dracula".into(), cx);
            assert_eq!((has_styles("Dracula"), is_dark(cx)), (false, true));
            change(|c| c.dark = None, cx);
            apply(&light, cx);
            // the desktop's colours are the same either way
            change(|c| c.name = SYSTEM.into(), cx);
            assert_eq!(format!("{:?}", colors(cx)), system);
            change(|c| c.correct = true, cx);
            // System follows the desktop, and a theme doesn't
            change(|c| c.name = SYSTEM.into(), cx);
            assert!(!kit::Theme::global(cx).is_dark());
            apply(&System::default(), cx);
            assert!(kit::Theme::global(cx).is_dark());
            change(|c| c.name = "Catppuccin Latte".into(), cx);
            apply(&System::default(), cx);
            assert_eq!((chosen(cx).name.as_ref(), kit::Theme::global(cx).is_dark()), ("Catppuccin Latte", false));
            // nothing of it is left
            apply(&light, cx);
            change(|c| c.name = "No such theme".into(), cx);
            assert_eq!((chosen(cx).name.as_ref(), format!("{:?}", colors(cx))), (SYSTEM, system));
        });
    }

    #[test]
    fn hours_of_locales() {
        // en_US, sv_SE, hi_IN and en_GB
        for (format, twelve) in [("%r", true), ("%H:%M:%S", false), ("%I:%M:%S %p", true), ("%T", false)] {
            assert_eq!(has_twelve_hours(format), twelve, "{format}");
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
    fn font_sizes() {
        for (font, size) in [
            ("Inter  11", Some(11.)),
            ("Noto Sans Mono Bold 10.5", Some(10.5)),
            ("Inter 16px", Some(12.)),
            ("Inter,11,-1,5,400,0,0,0,0,0,0,0,0,0,0,1,,0,0", Some(11.)),
            ("Inter,-1,16,5,400,0,0,0,0,0", Some(12.)),
            ("Inter, Noto Sans 11", Some(11.)),
            ("Inter", None),
            ("Inter 0", None),
            ("", None),
        ] {
            assert_eq!(points(font), size, "{font}");
        }
        let default = Sizes::new(DEFAULT_SIZE, 1.);
        assert_eq!((default.text, default.line(), default.high(25.), default.wide(150.)), (14., 20., 25., 150.));
        assert_eq!(Sizes::new(12., 1.5).text, 24.);
        assert_eq!(Sizes::new(500., 1.).text, 32.);
        assert!(Sizes::new(18., 1.).high(25.) > Sizes::new(18., 1.).line());
    }

    #[gpui_kit::test]
    fn chosen_font(cx: &mut gpui_kit::TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            let desktop = |font: &str| System {
                font: Some(font.into()),
                ..System::default()
            };
            apply(&desktop("Inter 12"), cx);
            assert_eq!((sizes(cx).text, super::system(cx).points()), (16., 12.));
            // it changes with the desktop, until a size is chosen
            apply(&desktop("Inter 15"), cx);
            assert_eq!(sizes(cx).text, 20.);
            let own = Font {
                family: Some("Not Installed".into()),
                size: Some(9.),
            };
            change(|c| c.font = own.clone(), cx);
            apply(&desktop("Inter 18"), cx);
            change(|c| c.name = "Dracula".into(), cx);
            assert_eq!((sizes(cx).text, super::chosen(cx).font.clone()), (12., own));
            assert_eq!(kit::Theme::global(cx).font_size, px(12. * 16. / 14.));
            change(|c| c.font = Font::default(), cx);
            assert_eq!(sizes(cx).text, 24.);
        });
    }
}
