//! The dialog to choose a theme, on Alt+T. A theme is shown as soon as it is reached.

use crate::state::Store;
use crate::theme;
use gpui_kit::component::WindowExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::{App, Context, FocusHandle, KeyDownEvent, ScrollStrategy, SharedString, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list};

const ROW_H: f32 = 26.;
const ROWS: usize = 12;

struct Picker {
    names: Vec<SharedString>,
    at: usize,
    /// What to go back to, until one is kept.
    before: Option<SharedString>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

/// Enter keeps the theme and Escape goes back to the one from before.
pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let picker = cx.new(|cx| {
        // also when the window closes with the dialog open
        cx.on_release(|this: &mut Picker, cx| this.go_back(cx)).detach();
        let (names, before) = (theme::names(), theme::current(cx));
        let at = names.iter().position(|n| *n == before).unwrap_or(0);
        let scroll = UniformListScrollHandle::new();
        scroll.scroll_to_item(at, ScrollStrategy::Center);
        Picker {
            names,
            at,
            before: Some(before),
            focus: cx.focus_handle(),
            scroll,
        }
    });
    let focus = picker.read(cx).focus.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let [on_ok, on_cancel, on_yes, on_no] = [(); 4].map(|_| picker.clone());
        let cancel = Button::new("no").label("Cancel").on_click(move |_, window, cx| {
            on_no.update(cx, |p, cx| p.go_back(cx));
            window.close_dialog(cx);
        });
        let ok = Button::new("yes").primary().label("OK").on_click(move |_, window, cx| {
            on_yes.update(cx, |p, cx| p.keep(cx));
            window.close_dialog(cx);
        });
        dialog
            .title("Theme")
            .w(px(theme::sizes(cx).wide(340.)))
            // the results behind it show what a theme looks like, so they aren't dimmed
            .overlay(false)
            .on_ok(move |_, window, cx| {
                on_ok.update(cx, |p, cx| p.keep(cx));
                // the dialog would only give the focus back after a while, and keys pressed until then would be lost
                window.close_dialog(cx);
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
    fn go_back(&mut self, cx: &mut App) {
        if let Some(before) = self.before.take() {
            theme::choose(&before, cx);
        }
    }

    fn keep(&mut self, cx: &mut App) {
        if self.before.take().is_some() {
            let name = self.names[self.at].to_string();
            cx.global_mut::<Store>().change(|s| s.theme = name);
        }
    }

    fn show(&mut self, ix: usize, cx: &mut Context<Self>) {
        // while the dialog fades out, it is too late
        if self.before.is_some() && ix != self.at {
            self.at = ix;
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
            theme::choose(&self.names[ix], cx);
        }
    }

    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = self.names.len() - 1;
        let ix = match e.keystroke.key.as_str() {
            _ if e.keystroke.modifiers.modified() => return,
            "up" => self.at.saturating_sub(1),
            "down" => self.at + 1,
            "pageup" => self.at.saturating_sub(ROWS - 1),
            "pagedown" => self.at + ROWS - 1,
            "home" => 0,
            "end" => last,
            _ => return,
        };
        cx.stop_propagation();
        self.show(ix.min(last), cx);
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let row = |this: &Self, ix: usize, cx: &mut Context<Self>| {
            let c = theme::colors(cx);
            let chosen = ix == this.at;
            div()
                .id(ix)
                .h(px(theme::sizes(cx).high(ROW_H)))
                .w_full()
                .px(px(8.))
                .flex()
                .items_center()
                .text_color(c.text)
                .when(chosen, |d| d.bg(c.row_focused))
                .when(!chosen, |d| d.hover(|s| s.bg(c.row_hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.show(ix, cx)))
                .child(match this.names[ix].as_ref() {
                    // it can change while the dialog is open
                    theme::SYSTEM => format!("{} ({})", theme::SYSTEM, theme::system_name(cx)).into(),
                    _ => this.names[ix].clone(),
                })
        };
        let c = theme::colors(cx);
        let list = uniform_list(
            "themes",
            self.names.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| range.map(|ix| row(this, ix, cx)).collect::<Vec<_>>()),
        );
        div()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::key))
            .h(px(theme::sizes(cx).high(ROW_H) * ROWS as f32 + 2.))
            .border_1()
            .border_color(c.border)
            .bg(c.base)
            .child(list.track_scroll(&self.scroll).size_full())
    }
}
