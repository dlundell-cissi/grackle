//! The dialog to choose a font and its size, on Alt+F. Both are shown as soon as they are reached.

use crate::question;
use crate::settings::Settings;
use crate::theme::{self, Font};
use gpui_kit::component::WindowExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::{App, Context, FocusHandle, KeyDownEvent, ScrollStrategy, SharedString, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list};
use std::time::{Duration, Instant};

const ROW_H: f32 = 26.;
const ROWS: usize = 10;
/// In points.
const SIZES: [f32; 14] = [6., 7., 8., 9., 10., 11., 12., 13., 14., 15., 16., 18., 20., 24.];
/// Letters that are typed faster than this belong to the same name.
const TYPING: Duration = Duration::from_millis(1000);

/// One of the two lists. Its first row is the desktop's, which has no value.
struct List<T> {
    values: Vec<T>,
    at: usize,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

impl<T: Clone> List<T> {
    /// `at` counts the desktop's row.
    fn new(values: Vec<T>, at: usize, cx: &App) -> Self {
        let scroll = UniformListScrollHandle::new();
        scroll.scroll_to_item(at, ScrollStrategy::Center);
        List {
            values,
            at,
            // Tab goes from one list to the other, and to the buttons
            focus: cx.focus_handle().tab_stop(true),
            scroll,
        }
    }

    fn value(&self) -> Option<T> {
        Some(self.values[self.at.checked_sub(1)?].clone())
    }

    fn go(&mut self, ix: usize) {
        self.at = ix.min(self.values.len());
        self.scroll.scroll_to_item(self.at, ScrollStrategy::Nearest);
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Which {
    Family,
    Size,
}

struct Picker {
    families: List<String>,
    sizes: List<f32>,
    /// What to go back to, until one is kept.
    before: Option<Font>,
    /// What was typed in one of the lists, and when the last of it.
    typed: (Which, String, Instant),
    /// The height of a row when the lists were drawn last.
    height: f32,
}

/// Enter keeps the font and Escape goes back to the one from before.
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let picker = cx.new(|cx| {
        // also when the window closes with the dialog open
        cx.on_release(|this: &mut Picker, cx| this.go_back(cx)).detach();
        Picker::new(theme::font(cx), cx.text_system().all_font_names(), cx)
    });
    let focus = picker.read(cx).families.focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let [on_ok, on_cancel, on_yes, on_no] = [(); 4].map(|_| picker.clone());
        let cancel = Button::new("no").label("Cancel").on_click(move |_, window, cx| {
            on_no.update(cx, |p, cx| p.go_back(cx));
            window.close_dialog(cx);
        });
        let ok = Button::new("yes").primary().label("OK").on_click(move |_, window, cx| {
            on_yes.update(cx, |p, cx| p.keep(cx));
            window.close_dialog(cx);
            question::tell_problem(window, cx);
        });
        dialog
            .title("Font")
            .w(px(theme::sizes(cx).wide(440.)))
            // the results behind it show what a font looks like, so they aren't dimmed
            .overlay(false)
            .on_ok(move |_, window, cx| {
                on_ok.update(cx, |p, cx| p.keep(cx));
                // the dialog would only give the focus back after a while, and keys pressed until then would be lost
                window.close_dialog(cx);
                question::tell_problem(window, cx);
                false
            })
            .on_cancel(move |_, _, cx| {
                on_cancel.update(cx, |p, cx| p.go_back(cx));
                true
            })
            .child(picker.clone())
            .footer(DialogFooter::new().child(cancel).child(ok))
    });
    focus.focus(window, cx);
}

impl Picker {
    fn new(now: Font, installed: Vec<String>, cx: &App) -> Picker {
        // names with a dot are for the system's own use
        let mut families: Vec<_> = installed.into_iter().filter(|f| !f.starts_with('.')).collect();
        let mut sizes = SIZES.to_vec();
        // what was chosen is in the list even if it isn't installed or was written in the file, so that OK keeps it
        if let Some(family) = &now.family
            && !families.iter().any(|f| f.eq_ignore_ascii_case(family))
        {
            families.push(family.clone());
        }
        if let Some(size) = now.size.filter(|s| !sizes.contains(s)) {
            sizes.push(size);
        }
        families.sort_by_key(|f| f.to_lowercase());
        sizes.sort_by(f32::total_cmp);
        let family = now.family.as_ref().and_then(|now| families.iter().position(|f| f.eq_ignore_ascii_case(now)));
        let size = now.size.and_then(|now| sizes.iter().position(|s| *s == now));
        let row = |ix: Option<usize>| ix.map_or(0, |ix| ix + 1);
        Picker {
            families: List::new(families, row(family), cx),
            sizes: List::new(sizes, row(size), cx),
            before: Some(now),
            typed: (Which::Family, String::new(), Instant::now()),
            height: 0.,
        }
    }

    fn go_back(&mut self, cx: &mut App) {
        if let Some(before) = self.before.take() {
            theme::choose_font(before, cx);
        }
    }

    fn chosen(&self) -> Font {
        Font {
            family: self.families.value(),
            size: self.sizes.value(),
        }
    }

    fn keep(&mut self, cx: &mut App) {
        if self.before.take().is_some() {
            let font = self.chosen();
            cx.global_mut::<Settings>().set_font(font);
        }
    }

    fn show(&mut self, which: Which, ix: usize, cx: &mut Context<Self>) {
        // while the dialog fades out, it is too late
        if self.before.is_none() {
            return;
        }
        match which {
            Which::Family => self.families.go(ix),
            Which::Size => self.sizes.go(ix),
        }
        let font = self.chosen();
        if font != theme::font(cx) {
            theme::choose_font(font, cx);
        }
        cx.notify();
    }

    fn key(&mut self, which: Which, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (at, last) = match which {
            Which::Family => (self.families.at, self.families.values.len()),
            Which::Size => (self.sizes.at, self.sizes.values.len()),
        };
        let modifiers = e.keystroke.modifiers;
        let plain = !modifiers.modified();
        let ix = match e.keystroke.key.as_str() {
            "up" if plain => at.saturating_sub(1),
            "down" if plain => at + 1,
            "pageup" if plain => at.saturating_sub(ROWS - 1),
            "pagedown" if plain => at + ROWS - 1,
            "home" if plain => 0,
            "end" if plain => last,
            "left" if plain => return self.families.focus.focus(window, cx),
            "right" if plain => return self.sizes.focus.focus(window, cx),
            _ => {
                let typed = e.keystroke.key_char.as_deref().filter(|t| !t.chars().any(char::is_control));
                let (Some(typed), false) = (typed, modifiers.control || modifiers.alt || modifiers.platform) else {
                    return;
                };
                cx.stop_propagation();
                if let Some(ix) = self.find(which, typed) {
                    self.show(which, ix, cx);
                }
                return;
            }
        };
        cx.stop_propagation();
        self.show(which, ix, cx);
    }

    /// The first row that begins with what was typed.
    fn find(&mut self, which: Which, typed: &str) -> Option<usize> {
        let (list, start, last) = &mut self.typed;
        if *list != which || last.elapsed() > TYPING {
            start.clear();
        }
        *start += &typed.to_lowercase();
        (*list, *last) = (which, Instant::now());
        let start = start.as_str();
        let ix = match which {
            Which::Family => self.families.values.iter().position(|f| f.to_lowercase().starts_with(start)),
            Which::Size => self.sizes.values.iter().position(|s| s.to_string().starts_with(start)),
        };
        Some(ix? + 1)
    }

    fn label(&self, which: Which, ix: usize, cx: &App) -> SharedString {
        // read again each time, because the desktop's may change while the dialog is open
        match (which, ix.checked_sub(1)) {
            (Which::Family, None) => format!("System ({})", theme::system_font(cx).0).into(),
            (Which::Size, None) => format!("System ({})", (theme::system_font(cx).1 * 10.).round() / 10.).into(),
            (Which::Family, Some(ix)) => self.families.values[ix].clone().into(),
            (Which::Size, Some(ix)) => self.sizes.values[ix].to_string().into(),
        }
    }

    fn render_list(&self, which: Which, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (id, count, at, focus, scroll) = match which {
            Which::Family => (
                "fonts",
                self.families.values.len(),
                self.families.at,
                &self.families.focus,
                &self.families.scroll,
            ),
            Which::Size => ("sizes", self.sizes.values.len(), self.sizes.at, &self.sizes.focus, &self.sizes.scroll),
        };
        let (c, height) = (theme::colors(cx), theme::sizes(cx).high(ROW_H));
        let focused = focus.is_focused(window);
        let row = move |this: &Self, ix: usize, cx: &mut Context<Self>| {
            let chosen = ix == at;
            div()
                .id(ix)
                .h(px(height))
                .w_full()
                .px(px(8.))
                .flex()
                .items_center()
                .text_color(c.text)
                .when(chosen, |d| d.bg(if focused { c.row_focused } else { c.row_focused_dim }))
                .when(!chosen, |d| d.hover(|s| s.bg(c.row_hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.show(which, ix, cx)))
                .child(div().flex_1().min_w_0().truncate().child(this.label(which, ix, cx)))
        };
        let list = uniform_list(
            id,
            count + 1,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| range.map(|ix| row(this, ix, cx)).collect::<Vec<_>>()),
        );
        div()
            .track_focus(focus)
            .on_key_down(cx.listener(move |this, e, window, cx| this.key(which, e, window, cx)))
            .h(px(height * ROWS as f32 + 2.))
            .border_1()
            .border_color(if focused { c.progress } else { c.border })
            .bg(c.base)
            .child(list.track_scroll(scroll).size_full())
    }
}

impl Render for Picker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let sizes = theme::sizes(cx);
        let height = sizes.high(ROW_H);
        if std::mem::replace(&mut self.height, height) != height {
            // the lists scroll by pixels, so with other rows the chosen one would be elsewhere
            self.families.scroll.scroll_to_item(self.families.at, ScrollStrategy::Center);
            self.sizes.scroll.scroll_to_item(self.sizes.at, ScrollStrategy::Center);
        }
        div()
            .flex()
            .gap(px(8.))
            .child(div().flex_1().min_w_0().child(self.render_list(Which::Family, window, cx)))
            .child(div().flex_none().w(px(sizes.wide(120.))).child(self.render_list(Which::Size, window, cx)))
    }
}
