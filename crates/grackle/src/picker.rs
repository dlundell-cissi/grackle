//! The dialogs to choose a theme, on Alt+T, an icon theme, on Alt+I, and high contrast, on Alt+C. Each choice
//! is shown as soon as it is reached.

use crate::icons;
use crate::question;
use crate::settings::Settings;
use crate::state::Store;
use crate::theme::{self, SYSTEM};
use gpui_kit::component::WindowExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::radio::{Radio, RadioGroup};
use gpui_kit::{App, Context, FocusHandle, KeyDownEvent, ScrollStrategy, SharedString, UniformListScrollHandle, Window, div, prelude::*, px, uniform_list};

const ROW_H: f32 = 26.;
const ROWS: usize = 12;

/// What the dialog is about.
struct Choice {
    title: &'static str,
    /// What is saved, and what the list shows. System has a name added to it.
    items: Vec<(SharedString, SharedString)>,
    /// How many items at the top have a line below them.
    lines: usize,
    /// Round boxes instead of a list, for a few items.
    boxes: bool,
    system_name: fn(&App) -> String,
    current: SharedString,
    show: fn(&str, &mut App),
    keep: fn(String, &mut App),
}

pub fn themes(window: &mut Window, cx: &mut App) {
    let choice = Choice {
        title: "Theme",
        items: theme::names().into_iter().map(|n| (n.clone(), n)).collect(),
        lines: 0,
        boxes: false,
        system_name: |cx| theme::system_name(cx).into(),
        current: theme::current(cx),
        show: theme::choose,
        keep: |name, cx| cx.global_mut::<Store>().change(|s| s.theme = name),
    };
    open(choice, window, cx);
}

pub fn icons(window: &mut Window, cx: &mut App) {
    // the disk is only read when the dialog really opens
    if window.has_active_dialog(cx) {
        return;
    }
    let own = [icons::BUILT_IN, SYSTEM].map(|n| (n.into(), n.into()));
    let choice = Choice {
        title: "Icons",
        items: own.into_iter().chain(icons::installed().into_iter().map(|i| (i.id, i.name))).collect(),
        lines: 2,
        boxes: false,
        system_name: icons::system_name,
        current: icons::current(cx),
        show: icons::choose,
        keep: |id, cx| cx.global_mut::<Store>().change(|s| s.icon_theme = id),
    };
    open(choice, window, cx);
}

/// None for System.
fn is_on(name: &str) -> Option<bool> {
    (name != SYSTEM).then_some(name == "On")
}

pub fn high_contrast(window: &mut Window, cx: &mut App) {
    const ITEMS: [&str; 3] = [SYSTEM, "On", "Off"];
    let choice = Choice {
        title: "High Contrast",
        items: ITEMS.map(|n| (n.into(), n.into())).to_vec(),
        lines: 0,
        boxes: true,
        system_name: |cx| if theme::system_high_contrast(cx) { "On" } else { "Off" }.into(),
        current: theme::high_contrast(cx).map_or(SYSTEM, |on| if on { "On" } else { "Off" }).into(),
        show: |name, cx| theme::choose_high_contrast(is_on(name), cx),
        keep: |name, cx| cx.global_mut::<Settings>().set_high_contrast(is_on(&name)),
    };
    open(choice, window, cx);
}

struct Picker {
    choice: Choice,
    at: usize,
    /// What to go back to, until one is kept.
    before: Option<SharedString>,
    focus: FocusHandle,
    scroll: UniformListScrollHandle,
}

/// Enter keeps the one that is shown, and Escape goes back to the one from before.
fn open(choice: Choice, window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let title = choice.title;
    let picker = cx.new(|cx| {
        // also when the window closes with the dialog open
        cx.on_release(|this: &mut Picker, cx| this.go_back(cx)).detach();
        let before = choice.current.clone();
        let at = choice.items.iter().position(|(id, _)| *id == before).unwrap_or(0);
        let scroll = UniformListScrollHandle::new();
        scroll.scroll_to_item(at, ScrollStrategy::Center);
        Picker {
            choice,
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
            question::tell_problem(window, cx);
        });
        dialog
            .title(title)
            .w(px(theme::sizes(cx).wide(340.)))
            // the results behind it show what a theme looks like, so they aren't dimmed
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
    fn go_back(&mut self, cx: &mut App) {
        if let Some(before) = self.before.take() {
            (self.choice.show)(&before, cx);
        }
    }

    fn keep(&mut self, cx: &mut App) {
        if self.before.take().is_some() {
            (self.choice.keep)(self.choice.items[self.at].0.to_string(), cx);
        }
    }

    fn show(&mut self, ix: usize, cx: &mut Context<Self>) {
        // while the dialog fades out, it is too late
        if self.before.is_some() && ix != self.at {
            self.at = ix;
            self.scroll.scroll_to_item(ix, ScrollStrategy::Nearest);
            (self.choice.show)(&self.choice.items[ix].0, cx);
            cx.notify();
        }
    }

    fn key(&mut self, e: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let last = self.choice.items.len() - 1;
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

    fn label(&self, ix: usize, cx: &App) -> SharedString {
        match &self.choice.items[ix] {
            // it can change while the dialog is open
            (id, name) if id == SYSTEM => format!("{name} ({})", (self.choice.system_name)(cx)).into(),
            (_, name) => name.clone(),
        }
    }

    fn render_boxes(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let choose = cx.listener(|this, ix: &usize, _, cx| this.show(*ix, cx));
        let boxes = (0..self.choice.items.len()).map(|ix| Radio::new(ix).label(self.label(ix, cx)));
        RadioGroup::vertical("choices").children(boxes).selected_index(Some(self.at)).on_change(choose)
    }
}

impl Render for Picker {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let keys = div().track_focus(&self.focus).on_key_down(cx.listener(Self::key));
        if self.choice.boxes {
            return keys.child(self.render_boxes(cx));
        }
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
                .when(ix < this.choice.lines, |d| d.border_b_1().border_color(c.border))
                .when(chosen, |d| d.bg(c.row_focused))
                .when(!chosen, |d| d.hover(|s| s.bg(c.row_hover)))
                .on_click(cx.listener(move |this, _, _, cx| this.show(ix, cx)))
                .child(this.label(ix, cx))
        };
        let c = theme::colors(cx);
        let list = uniform_list(
            "choices",
            self.choice.items.len(),
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| range.map(|ix| row(this, ix, cx)).collect::<Vec<_>>()),
        );
        keys.h(px(theme::sizes(cx).high(ROW_H) * ROWS as f32 + 2.))
            .border_1()
            .border_color(c.border)
            .bg(c.base)
            .child(list.track_scroll(&self.scroll).size_full())
    }
}
