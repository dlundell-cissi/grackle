//! What Grackle asks before it does something that can't be taken back, and what it has to tell.

use crate::settings::{Problem, Settings};
use crate::text;
use gpui_kit::component::WindowExt;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::component::link::Link;
use gpui_kit::{App, SharedString, Window, div, img, prelude::*, px};

pub struct Question {
    text: SharedString,
    detail: &'static str,
    yes: &'static str,
}

impl Question {
    pub fn delete(paths: &[String], folders: bool) -> Self {
        let text = match paths {
            [path] => format!("Delete \"{}\" permanently?", text::printable(text::split_path(path).0)),
            _ => format!("Delete {} items permanently?", text::thousands(paths.len() as u64)),
        };
        let detail = if folders {
            "Folders are deleted with everything in them, but links without what they lead to. This can't be undone."
        } else {
            "This can't be undone."
        };
        Question {
            text: text.into(),
            detail,
            yes: "Delete",
        }
    }

    pub fn open(count: usize) -> Self {
        Question {
            text: format!("Open {} items?", text::thousands(count as u64)).into(),
            detail: "Each of them can open a window.",
            yes: "Open",
        }
    }

    /// Enter is a yes and Escape a no. What had the focus gets it back.
    pub fn ask(self, window: &mut Window, cx: &mut App, yes: impl Fn(&mut Window, &mut App) + Clone + 'static) {
        // the dialog's own buttons would start with Cancel
        let on_yes = cx.focus_handle();
        let button = on_yes.clone();
        window.open_alert_dialog(cx, move |dialog, _, _| {
            let yes = yes.clone();
            let cancel = Button::new("no").label("Cancel").on_click(|_, window, cx| window.close_dialog(cx));
            let confirm = Button::new("yes")
                .primary()
                .label(self.yes)
                .track_focus(&button)
                // an Enter that is still held down from before must neither press it nor close the dialog
                .capture_key_down(|e, _, cx| {
                    if e.is_held {
                        cx.stop_propagation();
                    }
                })
                .on_click(move |_, window, cx| {
                    window.close_dialog(cx);
                    yes(window, cx);
                });
            dialog
                .centered()
                .title(self.text.clone())
                .description(self.detail)
                .footer(DialogFooter::new().child(cancel).child(confirm))
        });
        on_yes.focus(window, cx);
    }
}

/// What Grackle is, for the menu.
pub fn about(window: &mut Window, cx: &mut App) {
    const PAGE: &str = env!("CARGO_PKG_REPOSITORY");
    window.open_alert_dialog(cx, |dialog, _, _| {
        let text = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(concat!("Version ", env!("CARGO_PKG_VERSION")))
            .child("A slim, Everything-style file search for Linux. Its search service is derived from Kestrel, by Alex Stoll.")
            .child(concat!("Licence: ", env!("CARGO_PKG_LICENSE")))
            .child(Link::new("page").href(PAGE).child(PAGE));
        dialog
            .centered()
            .icon(img("icon.svg").size(px(48.)))
            .title("Grackle")
            .description(text)
            .on_ok(|_, window, cx| {
                // as in `tell_problem`
                window.close_dialog(cx);
                false
            })
    });
}

/// Tell about a problem with the settings file, if there is one.
pub fn tell_problem(window: &mut Window, cx: &mut App) {
    let Some(Problem { title, detail }) = cx.global_mut::<Settings>().take_problem() else {
        return;
    };
    let detail = SharedString::from(text::printable(&detail));
    window.open_alert_dialog(cx, move |dialog, _, _| {
        dialog.centered().title(title).description(detail.clone()).on_ok(|_, window, cx| {
            // the dialog would only give the focus back after a while
            window.close_dialog(cx);
            false
        })
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_is_deleted() {
        let text = |paths: &[&str]| Question::delete(&paths.iter().map(|p| p.to_string()).collect::<Vec<_>>(), false).text;
        assert_eq!(text(&["/d/a.b"]), "Delete \"a.b\" permanently?");
        assert_eq!(text(&["/d/a", "/d/b", "/d/c"]), "Delete 3 items permanently?");
        assert!(Question::delete(&["/d/a".into()], true).detail.starts_with("Folders"));
        assert_eq!(Question::open(11).text, "Open 11 items?");
    }
}
