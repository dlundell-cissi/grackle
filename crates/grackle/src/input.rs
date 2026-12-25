//! The search entry, and the one for a new name: gpui-kit's text field, with what is special about
//! searching, and with the primary selection of Linux desktops.

use crate::theme;
use gpui_kit::component::input::{Input, InputState, SelectAll};
use gpui_kit::{
    App, ClipboardItem, Context, CursorStyle, Entity, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point,
    SharedString, Subscription, Window, actions, div, prelude::*, px, svg,
};
use std::ops::Range;

actions!(search_input, [PasteWords, LiteralSpace]);

/// The other keys for editing are gpui-kit's.
pub fn bind_keys(cx: &mut App) {
    let c = Some("SearchInput");
    cx.bind_keys([
        KeyBinding::new("ctrl-shift-v", PasteWords, c),
        KeyBinding::new("ctrl-alt-space", LiteralSpace, c),
    ]);
}

/// What the context menu can do with the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edit {
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

impl Edit {
    pub const ALL: [Edit; 5] = [Edit::Cut, Edit::Copy, Edit::Paste, Edit::Delete, Edit::SelectAll];

    /// The key that does the same, for the menu to show. gpui-kit binds it.
    pub fn keys(self) -> Option<&'static str> {
        match self {
            Edit::Cut => Some("ctrl-x"),
            Edit::Copy => Some("ctrl-c"),
            Edit::Paste => Some("ctrl-v"),
            Edit::SelectAll => Some("ctrl-a"),
            Edit::Delete => None,
        }
    }
}

pub struct SearchInput {
    /// For the name of a file: without the magnifier and what is only for searching.
    for_name: bool,
    /// Tells of every edit.
    pub state: Entity<InputState>,
    /// The selection that other programs know of, or needn't hear of.
    seen: Range<usize>,
    /// The left mouse button went down in the field and is still down.
    pressed: bool,
    /// That gave it the focus.
    refocused: bool,
    _selection: Subscription,
}

impl SearchInput {
    pub fn new(text: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let text = one_line(&text);
        let state = cx.new(|cx| InputState::new(window, cx).context_menu(false).default_value(text));
        SearchInput {
            for_name: false,
            seen: state.read(cx).selected_range(),
            pressed: false,
            refocused: false,
            _selection: cx.observe(&state, |this, _, cx| {
                // while the mouse selects, its button coming up is the end
                if !this.pressed {
                    this.offer_selection(cx);
                }
                cx.notify();
            }),
            state,
        }
    }

    /// With the name selected, but not the extension.
    pub fn for_name(name: &str, dir: bool, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut input = SearchInput::new(name.into(), window, cx);
        input.for_name = true;
        let name = input.text(cx);
        let end = name.rfind('.').filter(|dot| *dot > 0 && !dir);
        input.select(0..end.unwrap_or(name.len()), cx);
        input
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.state.read(cx).value()
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.text(cx).is_empty() {
            self.set_text("", window, cx);
        }
    }

    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.replace_all(one_line(text), window, cx));
    }

    /// Without telling other programs: this is also for Tab, which shouldn't replace what the user
    /// selected elsewhere.
    fn select(&mut self, range: Range<usize>, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.set_selected_range(range, cx));
        self.seen = self.state.read(cx).selected_range();
    }

    pub fn select_all(&mut self, cx: &mut Context<Self>) {
        self.select(0..self.text(cx).len(), cx);
    }

    /// If the user selected other text: a middle click pastes it, here or in another program.
    fn offer_selection(&mut self, cx: &mut App) {
        let state = self.state.read(cx);
        let range = state.selected_range();
        if range != self.seen {
            if !range.is_empty() {
                cx.write_to_primary(ClipboardItem::new_string(state.selected_value().to_string()));
            }
            self.seen = range;
        }
    }

    /// Whether `edit` would do anything now.
    pub fn can(&self, edit: Edit, cx: &App) -> bool {
        match edit {
            Edit::Cut | Edit::Copy | Edit::Delete => !self.state.read(cx).selected_range().is_empty(),
            Edit::Paste => cx.read_from_clipboard().and_then(|i| i.text()).is_some_and(|t| !t.is_empty()),
            Edit::SelectAll => true,
        }
    }

    pub fn run(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can(edit, cx) {
            return;
        }
        if matches!(edit, Edit::Cut | Edit::Copy) {
            cx.write_to_clipboard(ClipboardItem::new_string(self.state.read(cx).selected_value().to_string()));
        }
        match edit {
            Edit::Copy => {}
            Edit::Cut | Edit::Delete => self.insert("", window, cx),
            Edit::Paste => self.paste(one_line, window, cx),
            Edit::SelectAll => {
                self.seen = 0..0;
                self.state.update(cx, |s, cx| s.select_all(window, cx));
            }
        }
    }

    /// The lower end of the cursor in the window, for a menu that is opened with the keyboard.
    pub fn below_cursor(&self, cx: &App) -> Option<Point<Pixels>> {
        let state = self.state.read(cx);
        let cursor = state.cursor();
        Some(state.range_to_bounds(&(cursor..cursor))?.bottom_left())
    }

    /// In place of what is selected.
    fn insert(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.state.update(cx, |s, cx| s.replace(text.to_string(), window, cx));
    }

    fn paste(&mut self, how: fn(&str) -> String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
            self.insert(&how(&text), window, cx);
        }
    }

    /// A space to search for. One that is only typed separates two words.
    fn literal_space(&mut self, _: &LiteralSpace, window: &mut Window, cx: &mut Context<Self>) {
        let start = self.state.read(cx).selected_range().start;
        let quoted = self.text(cx)[..start].matches('"').count() % 2 == 1;
        self.insert(if quoted { " " } else { "\" \"" }, window, cx);
    }

    /// Before the field gets the focus and moves its cursor.
    fn before_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.button == MouseButton::Left {
            self.pressed = true;
            self.refocused = !self.focus_handle(cx).is_focused(window);
        }
    }

    fn on_mouse_up(&mut self, _: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.pressed) {
            return;
        }
        // not if a part was selected by dragging
        if self.refocused && self.state.read(cx).selected_range().is_empty() {
            self.select_all(cx);
        } else {
            self.offer_selection(cx);
        }
    }

    /// Puts what was last selected, in any program, where the mouse is.
    fn on_middle_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let (at, _) = self.state.read(cx).index_for_mouse_position(e.position);
        self.select(at..at, cx);
        if let Some(text) = cx.read_from_primary().and_then(|i| i.text()).filter(|t| !t.is_empty()) {
            self.insert(&one_line(&text), window, cx);
        }
    }
}

/// The field, and the daemon's line protocol, hold one line.
fn one_line(s: &str) -> String {
    s.trim_end_matches(['\r', '\n']).replace(|c: char| c.is_control(), " ")
}

/// Without punctuation, so that a file name becomes words to search for.
fn words(s: &str) -> String {
    let spaced = s.replace(|c: char| c.is_ascii_punctuation(), " ");
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Render for SearchInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        let hint = !self.for_name && self.text(cx).is_empty() && !self.focus_handle(cx).is_focused(window);
        let this = cx.weak_entity();
        let input = Input::new(&self.state)
            .appearance(false)
            .aria_label(if self.for_name { "Name" } else { "Search" })
            // gpui-kit would leave out a line break, and join two words
            .on_paste(move |_, window, cx| this.update(cx, |this, cx| this.paste(one_line, window, cx)).is_ok())
            .p_0()
            .gap(px(6.))
            .text_size(px(theme::sizes(cx).text))
            .text_color(c.strong_text);
        div()
            .when(!self.for_name, |d| d.key_context("SearchInput"))
            .cursor(CursorStyle::IBeam)
            .relative()
            .size_full()
            .flex()
            .items_center()
            .overflow_hidden()
            .on_action(cx.listener(|this, _: &PasteWords, w, cx| this.paste(words, w, cx)))
            .on_action(cx.listener(Self::literal_space))
            // also if all is selected already, but wasn't offered
            .capture_action(cx.listener(|this, _: &SelectAll, _, _| this.seen = 0..0))
            .capture_any_mouse_down(cx.listener(Self::before_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_middle_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .child(Styled::h_full(input).when(!self.for_name, |i| {
                i.prefix(svg().path("search.svg").flex_none().size(px(theme::sizes(cx).wide(16.))).text_color(c.text))
            }))
            .when(hint, |d| {
                d.child(
                    div()
                        .debug_selector(|| "hint".into())
                        .absolute()
                        .inset_0()
                        // beside the magnifier
                        .left(px(theme::sizes(cx).wide(16.) + 6.))
                        .flex()
                        .items_center()
                        .whitespace_nowrap()
                        .text_color(c.dim_text)
                        .child("Search..."),
                )
            })
    }
}

impl Focusable for SearchInput {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.state.focus_handle(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::{TestAppContext, VisualTestContext, point, size};

    /// Where a character begins in the window.
    fn at(input: &Entity<SearchInput>, ix: usize, cx: &mut VisualTestContext) -> Point<Pixels> {
        let bounds = input.read_with(cx, |i, cx| i.state.read(cx).range_to_bounds(&(ix..ix))).unwrap();
        point(bounds.left(), px(15.))
    }

    /// The selection follows the mouse outside the entry, until the button is released there.
    #[gpui_kit::test]
    fn selecting_outside(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
        });
        let (input, cx) = cx.add_window_view(|window, cx| SearchInput::new("report 2026".into(), window, cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        cx.run_until_parked();
        let selected = |cx: &mut VisualTestContext| input.read_with(cx, |i, cx| i.state.read(cx).selected_range());
        let x = at(&input, 6, cx).x;
        let left = MouseButton::Left;

        cx.simulate_mouse_down(point(x, px(15.)), left, Default::default());
        assert_eq!(selected(cx), 6..6);
        cx.simulate_mouse_move(point(px(900.), px(300.)), left, Default::default());
        assert_eq!(selected(cx), 6..11);
        cx.simulate_mouse_move(point(px(-200.), px(-100.)), left, Default::default());
        assert_eq!(selected(cx), 0..6);
        cx.simulate_mouse_up(point(px(-200.), px(-100.)), left, Default::default());
        cx.simulate_mouse_move(point(x, px(15.)), None, Default::default());
        cx.simulate_mouse_move(point(px(300.), px(15.)), left, Default::default());
        assert_eq!(selected(cx), 0..6, "a drag that began elsewhere selects nothing");
    }

    /// What is selected by hand can be pasted with a middle click, here and in other programs.
    #[gpui_kit::test]
    fn primary_selection(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
            bind_keys(cx);
        });
        let (input, cx) = cx.add_window_view(|window, cx| SearchInput::new("report 2026".into(), window, cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        cx.run_until_parked();
        let x = |ix, cx: &mut VisualTestContext| at(&input, ix, cx);
        let primary = |cx: &mut VisualTestContext| cx.update(|_, cx| cx.read_from_primary().and_then(|i| i.text()));
        let text = |cx: &mut VisualTestContext| input.read_with(cx, |i, cx| i.text(cx).to_string());
        let middle_click = |at, cx: &mut VisualTestContext| {
            cx.simulate_mouse_down(at, MouseButton::Middle, Default::default());
            cx.simulate_mouse_up(at, MouseButton::Middle, Default::default());
            cx.run_until_parked();
        };

        // a drag offers its text once it ends, and a click offers nothing
        let (from, to) = (x(0, cx), x(6, cx));
        cx.simulate_mouse_down(from, MouseButton::Left, Default::default());
        cx.simulate_mouse_move(to, MouseButton::Left, Default::default());
        assert_eq!(primary(cx), None);
        cx.simulate_mouse_up(to, MouseButton::Left, Default::default());
        assert_eq!(primary(cx).unwrap(), "report");
        cx.simulate_click(to, Default::default());
        assert_eq!(primary(cx).unwrap(), "report");

        // so do the keys, but not the selecting that Tab does
        cx.simulate_keystrokes("end shift-left shift-left");
        assert_eq!(primary(cx).unwrap(), "26");
        input.update_in(cx, |i, _, cx| i.select_all(cx));
        assert_eq!(primary(cx).unwrap(), "26");
        cx.simulate_keystrokes("ctrl-a");
        assert_eq!(primary(cx).unwrap(), "report 2026");

        // a middle click pastes at the mouse, and leaves the selected text and the clipboard alone
        cx.update(|_, cx| cx.write_to_primary(ClipboardItem::new_string("old\n".into())));
        let start = x(0, cx);
        middle_click(start, cx);
        assert_eq!(text(cx), "oldreport 2026");
        cx.simulate_input("er ");
        assert_eq!(text(cx), "older report 2026", "the cursor is after what was pasted");
        assert_eq!(primary(cx).unwrap(), "old\n");
        assert!(cx.read_from_clipboard().is_none());
    }

    #[gpui_kit::test]
    fn words_and_spaces(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
            bind_keys(cx);
        });
        let (input, cx) = cx.add_window_view(|window, cx| SearchInput::new("big report 2026".into(), window, cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        input.update_in(cx, |i, window, cx| i.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        let selected = |cx: &mut VisualTestContext| input.read_with(cx, |i, cx| i.state.read(cx).selected_value().to_string());
        let position = at(&input, 6, cx);
        for (click_count, text) in [(2, "report"), (3, "big report 2026")] {
            cx.simulate_event(MouseDownEvent {
                position,
                click_count,
                button: MouseButton::Left,
                ..Default::default()
            });
            assert_eq!(selected(cx), text);
        }

        let text = |cx: &mut VisualTestContext| input.read_with(cx, |i, cx| i.text(cx).to_string());
        cx.write_to_clipboard(ClipboardItem::new_string("år_2026 (final).tar.gz\n".into()));
        cx.simulate_keystrokes("ctrl-shift-v");
        assert_eq!(text(cx), "år 2026 final tar gz");

        // quotes make the space part of the word, unless it is between quotes already
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("my");
        cx.simulate_keystrokes("ctrl-alt-space");
        cx.simulate_input("file \"a");
        cx.simulate_keystrokes("ctrl-alt-space");
        assert_eq!(text(cx), "my\" \"file \"a ");

        // a line break between two words is a space, and what was pasted can be taken back
        cx.write_to_clipboard(ClipboardItem::new_string("two\nwords\n".into()));
        cx.simulate_keystrokes("ctrl-a ctrl-v");
        assert_eq!(text(cx), "two words");
        cx.simulate_keystrokes("ctrl-z");
        assert_eq!(text(cx), "my\" \"file \"a ");
    }

    /// The hint is there only while the entry is empty and doesn't have the focus.
    #[gpui_kit::test]
    fn hint(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
        });
        let (input, cx) = cx.add_window_view(|window, cx| SearchInput::new("".into(), window, cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        cx.run_until_parked();
        assert!(cx.debug_bounds("hint").is_some());

        // a click on the magnifier focuses the entry too
        cx.simulate_click(point(px(8.), px(15.)), Default::default());
        cx.run_until_parked();
        assert!(cx.debug_bounds("hint").is_none(), "empty, but focused");

        input.update_in(cx, |i, window, cx| i.set_text("report", window, cx));
        cx.update(|window, cx| window.blur(cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("hint").is_none(), "unfocused, but not empty");

        input.update_in(cx, |i, window, cx| i.clear(window, cx));
        cx.run_until_parked();
        assert!(cx.debug_bounds("hint").is_some());
    }
}
