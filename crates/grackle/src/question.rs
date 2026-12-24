//! A question over the window, for what can't be taken back.

use crate::text;
use crate::theme;
use gpui::{App, Context, EventEmitter, FocusHandle, Focusable, KeyBinding, SharedString, Window, actions, div, prelude::*, px};

actions!(question, [Pick, Cancel, Switch]);

pub fn bind_keys(cx: &mut App) {
    let c = Some("Question");
    cx.bind_keys([
        KeyBinding::new("enter", Pick, c),
        KeyBinding::new("space", Pick, c),
        KeyBinding::new("escape", Cancel, c),
        KeyBinding::new("tab", Switch, c),
        KeyBinding::new("shift-tab", Switch, c),
        KeyBinding::new("left", Switch, c),
        KeyBinding::new("right", Switch, c),
    ]);
}

/// Whether to do it.
pub struct Answer(pub bool);

pub struct Question {
    focus: FocusHandle,
    text: SharedString,
    detail: SharedString,
    yes: SharedString,
    /// The button that Enter presses.
    on_yes: bool,
}

impl EventEmitter<Answer> for Question {}

impl Question {
    pub fn delete(paths: &[String], folders: bool, cx: &mut Context<Self>) -> Self {
        let text = match paths {
            [path] => format!("Delete \"{}\" permanently?", text::printable(text::split_path(path).0)),
            _ => format!("Delete {} items permanently?", text::thousands(paths.len() as u64)),
        };
        let detail = if folders {
            "Folders are deleted with everything in them. This can't be undone."
        } else {
            "This can't be undone."
        };
        Question::new(text, detail, "Delete", cx)
    }

    pub fn open(count: usize, cx: &mut Context<Self>) -> Self {
        let text = format!("Open {} items?", text::thousands(count as u64));
        Question::new(text, "Each of them can open a window.", "Open", cx)
    }

    fn new(text: String, detail: &'static str, yes: &'static str, cx: &mut Context<Self>) -> Self {
        Question {
            focus: cx.focus_handle(),
            text: text.into(),
            detail: detail.into(),
            yes: yes.into(),
            on_yes: true,
        }
    }

    #[cfg(test)]
    pub fn text(&self) -> &str {
        &self.text
    }

    fn button(&self, yes: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme::colors(cx);
        let label = if yes { self.yes.clone() } else { "Cancel".into() };
        div()
            .id(if yes { "yes" } else { "no" })
            .px(px(16.))
            .py(px(4.))
            .border_1()
            .border_color(if self.on_yes == yes { c.text } else { c.border })
            .rounded(px(5.))
            .when(self.on_yes == yes, |d| d.bg(c.row_selected))
            .hover(|s| s.bg(c.hover))
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(Answer(yes))))
            .child(label)
    }
}

impl Focusable for Question {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Question {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        // covers all but the title bar, so that nothing else can be clicked
        div()
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .key_context("Question")
            .on_action(cx.listener(|this, _: &Pick, _, cx| cx.emit(Answer(this.on_yes))))
            .on_action(cx.listener(|_, _: &Cancel, _, cx| cx.emit(Answer(false))))
            .on_action(cx.listener(|this, _: &Switch, _, cx| {
                this.on_yes = !this.on_yes;
                cx.notify();
            }))
            .flex()
            .items_center()
            .justify_center()
            .p(px(16.))
            .child(
                div()
                    .max_w(px(440.))
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .p(px(16.))
                    .bg(c.window)
                    .text_color(c.text)
                    .border_1()
                    .border_color(c.border)
                    .rounded(px(8.))
                    .shadow_lg()
                    .child(div().text_color(c.strong_text).child(self.text.clone()))
                    .child(div().text_color(c.dim_text).child(self.detail.clone()))
                    .child(
                        div()
                            .flex()
                            .justify_end()
                            .gap(px(8.))
                            .pt(px(8.))
                            .child(self.button(false, cx))
                            .child(self.button(true, cx)),
                    ),
            )
    }
}
