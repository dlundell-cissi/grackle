// Modified for Grackle, 2026
// Adapted from the `input` example of GPUI 0.3.0, https://github.com/zed-industries/gpui
// Copyright 2022 - 2025 Zed Industries, Inc.
// Licensed under the Apache License, Version 2.0; see LICENSE-APACHE. Unlike the rest of Grackle,
// the parts that come from the example are not available under the MIT licence.

//! A single-line text field, adapted from GPUI's `input` example. Emits `Changed` on every edit.

use crate::theme;
use gpui::{
    App, Bounds, ClipboardItem, Context, CursorStyle, DispatchPhase, ElementId, ElementInputHandler, Entity, EntityInputHandler, EventEmitter, FocusHandle,
    Focusable, GlobalElementId, KeyBinding, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, PaintQuad, Pixels, Point, ShapedLine,
    SharedString, Style, TextRun, UTF16Selection, UnderlineStyle, Window, actions, div, fill, point, prelude::*, px, relative, size, svg,
};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;

actions!(
    search_input,
    [
        Backspace,
        Delete,
        DeleteWordLeft,
        DeleteWordRight,
        Left,
        Right,
        WordLeft,
        WordRight,
        Home,
        End,
        SelectLeft,
        SelectRight,
        SelectWordLeft,
        SelectWordRight,
        SelectHome,
        SelectEnd,
        SelectAll,
        Paste,
        PasteWords,
        LiteralSpace,
        Cut,
        Copy,
    ]
);

pub fn bind_keys(cx: &mut App) {
    // of the search entry and of the one for a name
    let c = Some("TextInput");
    cx.bind_keys([
        KeyBinding::new("backspace", Backspace, c),
        KeyBinding::new("shift-backspace", Backspace, c),
        KeyBinding::new("delete", Delete, c),
        KeyBinding::new("ctrl-backspace", DeleteWordLeft, c),
        KeyBinding::new("ctrl-delete", DeleteWordRight, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("ctrl-left", WordLeft, c),
        KeyBinding::new("ctrl-right", WordRight, c),
        KeyBinding::new("home", Home, c),
        KeyBinding::new("end", End, c),
        KeyBinding::new("shift-left", SelectLeft, c),
        KeyBinding::new("shift-right", SelectRight, c),
        KeyBinding::new("ctrl-shift-left", SelectWordLeft, c),
        KeyBinding::new("ctrl-shift-right", SelectWordRight, c),
        KeyBinding::new("shift-home", SelectHome, c),
        KeyBinding::new("shift-end", SelectEnd, c),
        KeyBinding::new("ctrl-a", SelectAll, c),
        KeyBinding::new("ctrl-v", Paste, c),
        KeyBinding::new("ctrl-shift-v", PasteWords, Some("SearchInput")),
        KeyBinding::new("ctrl-alt-space", LiteralSpace, Some("SearchInput")),
        KeyBinding::new("ctrl-x", Cut, c),
        KeyBinding::new("ctrl-c", Copy, c),
    ]);
}

pub struct Changed;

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

    /// The key that does the same, for the menu to show. `bind_keys` binds it.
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
    focus: FocusHandle,
    content: SharedString,
    selected: Range<usize>,
    reversed: bool,
    /// Text an input method is still composing.
    marked: Option<Range<usize>>,
    /// The text as last painted, and where its first character was (left of the field when scrolled).
    painted: Option<(ShapedLine, Bounds<Pixels>)>,
    selecting: bool,
    /// The mouse button that is down gave it the focus.
    refocused: bool,
    /// When the last mouse button went down, anywhere in the window.
    had_focus: bool,
}

impl EventEmitter<Changed> for SearchInput {}

impl SearchInput {
    pub fn new(text: String, cx: &mut Context<Self>) -> Self {
        let text = one_line(&text);
        SearchInput {
            for_name: false,
            focus: cx.focus_handle(),
            selected: text.len()..text.len(),
            content: text.into(),
            reversed: false,
            marked: None,
            painted: None,
            selecting: false,
            refocused: false,
            had_focus: false,
        }
    }

    /// With the name selected, but not the extension.
    pub fn for_name(name: &str, dir: bool, cx: &mut Context<Self>) -> Self {
        let mut input = SearchInput::new(name.into(), cx);
        input.for_name = true;
        let end = input.content.rfind('.').filter(|dot| *dot > 0 && !dir);
        input.selected = 0..end.unwrap_or(input.content.len());
        input
    }

    pub fn text(&self) -> SharedString {
        self.content.clone()
    }

    pub fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.content.is_empty() {
            self.marked = None;
            self.edit(0..self.content.len(), "", window, cx);
        }
    }

    pub fn set_text(&mut self, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.edit(0..self.content.len(), &one_line(text), window, cx);
    }

    fn edit(&mut self, range: Range<usize>, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.content = format!("{}{new}{}", &self.content[..range.start], &self.content[range.end..]).into();
        let end = range.start + new.len();
        self.selected = end..end;
        self.reversed = false;
        window.notify_text_input_changed(&self.focus);
        cx.emit(Changed);
        cx.notify();
    }

    fn cursor(&self) -> usize {
        if self.reversed { self.selected.start } else { self.selected.end }
    }

    fn move_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.selected = offset..offset;
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn select_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        if self.reversed {
            self.selected.start = offset;
        } else {
            self.selected.end = offset;
        }
        if self.selected.end < self.selected.start {
            self.reversed = !self.reversed;
            self.selected = self.selected.end..self.selected.start;
        }
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    /// Without telling other programs: this is also for Tab, which shouldn't replace what the user
    /// selected elsewhere.
    pub fn select_all(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.move_to(0, window, cx);
        self.select_to(self.content.len(), window, cx);
    }

    /// The user selected text: a middle click pastes it, here or in another program.
    fn offer_selection(&self, cx: &mut App) {
        if !self.selected.is_empty() {
            cx.write_to_primary(ClipboardItem::new_string(self.content[self.selected.clone()].to_string()));
        }
    }

    /// Select with the keyboard.
    fn extend_to(&mut self, offset: usize, window: &Window, cx: &mut Context<Self>) {
        self.select_to(offset, window, cx);
        self.offer_selection(cx);
    }

    /// Whether `edit` would do anything now.
    pub fn can(&self, edit: Edit, cx: &App) -> bool {
        match edit {
            Edit::Cut | Edit::Copy | Edit::Delete => !self.selected.is_empty(),
            Edit::Paste => cx.read_from_clipboard().and_then(|i| i.text()).is_some_and(|t| !t.is_empty()),
            Edit::SelectAll => true,
        }
    }

    pub fn run(&mut self, edit: Edit, window: &mut Window, cx: &mut Context<Self>) {
        match edit {
            Edit::Cut => self.cut(&Cut, window, cx),
            Edit::Copy => self.copy(&Copy, window, cx),
            Edit::Paste => self.paste(&Paste, window, cx),
            Edit::Delete => self.delete_to(self.cursor(), window, cx),
            Edit::SelectAll => {
                self.select_all(window, cx);
                self.offer_selection(cx);
            }
        }
    }

    /// The lower end of the cursor in the window, for a menu that is opened with the keyboard.
    pub fn below_cursor(&self) -> Option<Point<Pixels>> {
        let (line, painted) = self.painted.as_ref()?;
        Some(point(painted.left() + line.x_for_index(self.cursor()), painted.bottom()))
    }

    fn delete_to(&mut self, offset: usize, window: &mut Window, cx: &mut Context<Self>) {
        let range = if self.selected.is_empty() {
            let c = self.cursor();
            c.min(offset)..c.max(offset)
        } else {
            self.selected.clone()
        };
        if range.is_empty() {
            return;
        }
        self.marked = None;
        self.edit(range, "", window, cx);
    }

    fn prev_char(&self) -> usize {
        self.content[..self.cursor()].grapheme_indices(true).next_back().map_or(0, |(i, _)| i)
    }

    fn next_char(&self) -> usize {
        let c = self.cursor();
        self.content[c..].graphemes(true).next().map_or(c, |g| c + g.len())
    }

    fn prev_word(&self) -> usize {
        self.content[..self.cursor()].unicode_word_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn next_word(&self) -> usize {
        let c = self.cursor();
        self.content[c..]
            .unicode_word_indices()
            .next()
            .map_or(self.content.len(), |(i, w)| c + i + w.len())
    }

    fn left(&mut self, _: &Left, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() { self.prev_char() } else { self.selected.start };
        self.move_to(to, window, cx);
    }

    fn right(&mut self, _: &Right, window: &mut Window, cx: &mut Context<Self>) {
        let to = if self.selected.is_empty() { self.next_char() } else { self.selected.end };
        self.move_to(to, window, cx);
    }

    fn copy(&mut self, _: &Copy, _: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        cx.write_to_clipboard(ClipboardItem::new_string(self.content[self.selected.clone()].to_string()));
    }

    fn cut(&mut self, _: &Cut, window: &mut Window, cx: &mut Context<Self>) {
        if self.selected.is_empty() {
            return;
        }
        self.copy(&Copy, window, cx);
        self.delete_to(self.cursor(), window, cx);
    }

    fn paste(&mut self, _: &Paste, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    /// Without punctuation, so that a file name becomes words to search for.
    fn paste_words(&mut self, _: &PasteWords, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = cx.read_from_clipboard().and_then(|i| i.text()) {
            self.replace_text_in_range(None, &words(&text), window, cx);
        }
    }

    /// A space to search for. One that is only typed separates two words.
    fn literal_space(&mut self, _: &LiteralSpace, window: &mut Window, cx: &mut Context<Self>) {
        let quoted = self.content[..self.selected.start].matches('"').count() % 2 == 1;
        self.replace_text_in_range(None, if quoted { " " } else { "\" \"" }, window, cx);
    }

    /// The word under the mouse, or the space or punctuation between two.
    fn word_at(&self, position: Point<Pixels>) -> Range<usize> {
        let under = self.painted.as_ref().and_then(|(line, bounds)| line.index_for_x(position.x - bounds.left()));
        let at = under.unwrap_or(self.content.len());
        let mut words = self.content.split_word_bound_indices().map(|(i, w)| i..i + w.len());
        words.rfind(|w| w.start <= at).unwrap_or(0..0)
    }

    fn index_at(&self, position: Point<Pixels>) -> usize {
        self.painted
            .as_ref()
            .map_or(0, |(line, bounds)| line.closest_index_for_x(position.x - bounds.left()).min(self.content.len()))
    }

    fn on_mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.selecting = true;
        self.refocused = !self.had_focus;
        let at = self.index_at(e.position);
        if e.click_count >= 2 {
            if e.click_count == 2 {
                let word = self.word_at(e.position);
                self.move_to(word.start, window, cx);
                self.select_to(word.end, window, cx);
            } else {
                self.select_all(window, cx);
            }
            self.end_selecting(cx);
        } else if e.modifiers.shift {
            self.select_to(at, window, cx);
        } else {
            self.move_to(at, window, cx);
        }
    }

    fn on_mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !e.dragging() {
            self.end_selecting(cx);
        }
        if self.selecting {
            self.select_to(self.index_at(e.position), window, cx);
        }
    }

    /// Other programs hear of the selection only now, not at every movement.
    fn end_selecting(&mut self, cx: &mut App) {
        if std::mem::take(&mut self.selecting) {
            self.offer_selection(cx);
        }
    }

    /// Puts what was last selected, in any program, where the mouse is.
    fn on_middle_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        self.move_to(self.index_at(e.position), window, cx);
        if let Some(text) = cx.read_from_primary().and_then(|i| i.text()).filter(|t| !t.is_empty()) {
            self.replace_text_in_range(None, &text, window, cx);
        }
    }

    // Input methods count in UTF-16 units.

    fn offset_from_utf16(&self, offset: usize) -> usize {
        let mut units = 0;
        self.content
            .char_indices()
            .find_map(|(i, c)| {
                let at = units;
                units += c.len_utf16();
                (at >= offset).then_some(i)
            })
            .unwrap_or(self.content.len())
    }

    fn offset_to_utf16(&self, offset: usize) -> usize {
        self.content[..offset].encode_utf16().count()
    }

    fn range_from_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_from_utf16(r.start)..self.offset_from_utf16(r.end)
    }

    fn range_to_utf16(&self, r: &Range<usize>) -> Range<usize> {
        self.offset_to_utf16(r.start)..self.offset_to_utf16(r.end)
    }

    fn target(&self, range_utf16: Option<Range<usize>>) -> Range<usize> {
        range_utf16
            .map(|r| self.range_from_utf16(&r))
            .or(self.marked.clone())
            .unwrap_or(self.selected.clone())
    }
}

/// The field, and the daemon's line protocol, hold one line.
fn one_line(s: &str) -> String {
    s.trim_end_matches(['\r', '\n']).replace(|c: char| c.is_control(), " ")
}

fn words(s: &str) -> String {
    let spaced = s.replace(|c: char| c.is_ascii_punctuation(), " ");
    spaced.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl EntityInputHandler for SearchInput {
    fn text_for_range(&mut self, r: Range<usize>, actual: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let range = self.range_from_utf16(&r);
        actual.replace(self.range_to_utf16(&range));
        Some(self.content[range].to_string())
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.range_to_utf16(&self.selected),
            reversed: self.reversed,
        })
    }

    fn set_selected_text_range(&mut self, r: Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        self.selected = self.range_from_utf16(&r);
        self.reversed = false;
        window.notify_text_selection_changed(&self.focus);
        cx.notify();
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.offset_to_utf16(self.content.len()))
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|r| self.range_to_utf16(r))
    }

    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.marked = None;
        window.notify_text_input_changed(&self.focus);
        cx.notify();
    }

    fn replace_text_in_range(&mut self, r: Option<Range<usize>>, new: &str, window: &mut Window, cx: &mut Context<Self>) {
        let range = self.target(r);
        self.marked = None;
        self.edit(range, &one_line(new), window, cx);
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        r: Option<Range<usize>>,
        new: &str,
        new_selected: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let range = self.target(r);
        let new = one_line(new);
        let start = range.start;
        self.marked = (!new.is_empty()).then(|| start..start + new.len());
        self.edit(range, &new, window, cx);
        if let Some(s) = new_selected {
            let base = self.offset_to_utf16(start);
            let len = new.encode_utf16().count();
            self.selected = self.range_from_utf16(&(base + s.start.min(len)..base + s.end.min(len)));
        }
    }

    fn bounds_for_range(&mut self, r: Range<usize>, element: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let (line, painted) = self.painted.as_ref()?;
        if line.text != self.content {
            return None;
        }
        let r = self.range_from_utf16(&r);
        Some(Bounds::from_corners(
            point(painted.left() + line.x_for_index(r.start), element.top()),
            point(painted.left() + line.x_for_index(r.end), element.bottom()),
        ))
    }

    fn selection_bounds_for_range(&mut self, r: Range<usize>, element: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) -> Vec<Bounds<Pixels>> {
        self.bounds_for_range(r, element, window, cx).into_iter().collect()
    }

    fn character_index_for_point(&mut self, p: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        Some(self.offset_to_utf16(self.index_at(p)))
    }
}

struct TextElement(Entity<SearchInput>);

struct Prepaint {
    line: ShapedLine,
    origin: Point<Pixels>,
    cursor: PaintQuad,
    selection: Option<PaintQuad>,
}

impl Element for TextElement {
    type RequestLayoutState = ();
    type PrepaintState = Option<Prepaint>;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&gpui::InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        style.size.height = window.line_height().into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Prepaint> {
        let input = self.0.read(cx);
        let style = window.text_style();
        let marked = input.marked.clone().unwrap_or(0..0);
        let underline = Some(UnderlineStyle {
            color: Some(style.color),
            thickness: px(1.),
            wavy: false,
        });
        let runs: Vec<TextRun> = [(marked.start, None), (marked.len(), underline), (input.content.len() - marked.end, None)]
            .into_iter()
            .filter(|(len, _)| *len > 0)
            .map(|(len, underline)| TextRun {
                len,
                font: style.font(),
                color: style.color,
                background_color: None,
                underline,
                strikethrough: None,
            })
            .collect();
        let line = window
            .text_system()
            .shape_line(input.content.clone(), style.font_size.to_pixels(window.rem_size()), &runs, None);

        // a query wider than the field scrolls just enough to keep the cursor in view
        let cursor_x = line.x_for_index(input.cursor());
        let scrolled = (cursor_x + px(2.) - bounds.size.width).max(px(0.));
        let origin = point(bounds.left() - scrolled, bounds.top());
        let cursor = fill(Bounds::new(point(origin.x + cursor_x, origin.y), size(px(1.), bounds.size.height)), style.color);
        let selection = (!input.selected.is_empty()).then(|| {
            let (a, b) = (line.x_for_index(input.selected.start), line.x_for_index(input.selected.end));
            fill(
                Bounds::from_corners(point(origin.x + a, bounds.top()), point(origin.x + b, bounds.bottom())),
                theme::colors(cx).text_selected,
            )
        });
        Some(Prepaint {
            line,
            origin,
            cursor,
            selection,
        })
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _: &mut (),
        prepaint: &mut Option<Prepaint>,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(Prepaint {
            line,
            origin,
            cursor,
            selection,
        }) = prepaint.take()
        else {
            return;
        };
        let focus = self.0.read(cx).focus.clone();
        window.handle_input(&focus, ElementInputHandler::new(bounds, self.0.clone()), cx);
        if let Some(s) = selection {
            window.paint_quad(s);
        }
        let _ = line.paint(origin, window.line_height(), gpui::TextAlign::Left, None, window, cx);
        if focus.is_focused(window) {
            window.paint_quad(cursor);
        }
        self.0.update(cx, |input, _| input.painted = Some((line, Bounds::new(origin, bounds.size))));

        // on the window, because an element's own `on_mouse_move` stops at the element's edge
        let input = self.0.clone();
        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture {
                input.update(cx, |input, cx| input.on_mouse_move(e, window, cx));
            }
        });
        let input = self.0.clone();
        window.on_mouse_event(move |e: &MouseUpEvent, phase, window, cx| {
            if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                input.update(cx, |input, cx| {
                    input.end_selecting(cx);
                    // not if a part was selected by dragging
                    if std::mem::take(&mut input.refocused) && input.selected.is_empty() {
                        input.select_all(window, cx);
                    }
                });
            }
        });
    }
}

impl Render for SearchInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        let hint = !self.for_name && self.content.is_empty() && !self.focus.is_focused(window);
        div()
            .key_context(if self.for_name { "TextInput" } else { "TextInput SearchInput" })
            .track_focus(&self.focus)
            .cursor(CursorStyle::IBeam)
            .size_full()
            .flex()
            .items_center()
            .gap(px(6.))
            .text_color(c.strong_text)
            .on_action(cx.listener(Self::left))
            .on_action(cx.listener(Self::right))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_action(cx.listener(Self::paste_words))
            .on_action(cx.listener(Self::literal_space))
            .on_action(cx.listener(|this, _: &Backspace, w, cx| this.delete_to(this.prev_char(), w, cx)))
            .on_action(cx.listener(|this, _: &Delete, w, cx| this.delete_to(this.next_char(), w, cx)))
            .on_action(cx.listener(|this, _: &DeleteWordLeft, w, cx| this.delete_to(this.prev_word(), w, cx)))
            .on_action(cx.listener(|this, _: &DeleteWordRight, w, cx| this.delete_to(this.next_word(), w, cx)))
            .on_action(cx.listener(|this, _: &WordLeft, w, cx| this.move_to(this.prev_word(), w, cx)))
            .on_action(cx.listener(|this, _: &WordRight, w, cx| this.move_to(this.next_word(), w, cx)))
            .on_action(cx.listener(|this, _: &Home, w, cx| this.move_to(0, w, cx)))
            .on_action(cx.listener(|this, _: &End, w, cx| this.move_to(this.content.len(), w, cx)))
            .on_action(cx.listener(|this, _: &SelectLeft, w, cx| this.extend_to(this.prev_char(), w, cx)))
            .on_action(cx.listener(|this, _: &SelectRight, w, cx| this.extend_to(this.next_char(), w, cx)))
            .on_action(cx.listener(|this, _: &SelectWordLeft, w, cx| this.extend_to(this.prev_word(), w, cx)))
            .on_action(cx.listener(|this, _: &SelectWordRight, w, cx| this.extend_to(this.next_word(), w, cx)))
            .on_action(cx.listener(|this, _: &SelectHome, w, cx| this.extend_to(0, w, cx)))
            .on_action(cx.listener(|this, _: &SelectEnd, w, cx| this.extend_to(this.content.len(), w, cx)))
            .on_action(cx.listener(|this, _: &SelectAll, w, cx| this.run(Edit::SelectAll, w, cx)))
            // before GPUI moves the focus here
            .capture_any_mouse_down(cx.listener(|this, _, window, _| this.had_focus = this.focus.is_focused(window)))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::on_middle_down))
            .when(!self.for_name, |d| {
                d.child(svg().path("search.svg").flex_none().size(px(16.)).text_color(c.text))
            })
            .child(
                // clips a long query, so that it doesn't scroll over the magnifier
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .items_center()
                    .overflow_hidden()
                    .child(TextElement(cx.entity()))
                    .when(hint, |d| {
                        d.child(
                            div()
                                .debug_selector(|| "hint".into())
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .whitespace_nowrap()
                                .text_color(c.dim_text)
                                .child("Search..."),
                        )
                    }),
            )
    }
}

impl Focusable for SearchInput {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::TestAppContext;

    /// The selection follows the mouse outside the entry, until the button is released there.
    #[gpui::test]
    fn selecting_outside(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
        });
        let (input, cx) = cx.add_window_view(|_, cx| SearchInput::new("report 2026".into(), cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        cx.run_until_parked();
        let selected = |cx: &mut gpui::VisualTestContext| input.read_with(cx, |i, _| i.selected.clone());
        let x = input.read_with(cx, |i, _| {
            let (line, painted) = i.painted.as_ref().unwrap();
            painted.left() + line.x_for_index(6)
        });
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
    #[gpui::test]
    fn primary_selection(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
            bind_keys(cx);
        });
        let (input, cx) = cx.add_window_view(|_, cx| SearchInput::new("report 2026".into(), cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        cx.run_until_parked();
        let x = |ix, cx: &mut gpui::VisualTestContext| {
            input.read_with(cx, |i, _| {
                let (line, painted) = i.painted.as_ref().unwrap();
                point(painted.left() + line.x_for_index(ix), px(15.))
            })
        };
        let primary = |cx: &mut gpui::VisualTestContext| cx.update(|_, cx| cx.read_from_primary().and_then(|i| i.text()));
        let text = |cx: &mut gpui::VisualTestContext| input.read_with(cx, |i, _| i.text().to_string());
        let middle_click = |at, cx: &mut gpui::VisualTestContext| {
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
        input.update_in(cx, |i, window, cx| i.select_all(window, cx));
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

    #[gpui::test]
    fn words_and_spaces(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
            bind_keys(cx);
        });
        let (input, cx) = cx.add_window_view(|_, cx| SearchInput::new("big report 2026".into(), cx));
        cx.simulate_resize(size(px(400.), px(30.)));
        input.update_in(cx, |i, window, cx| i.focus.focus(window, cx));
        cx.run_until_parked();
        let selected = |cx: &mut gpui::VisualTestContext| input.read_with(cx, |i, _| i.content[i.selected.clone()].to_string());
        let position = input.read_with(cx, |i, _| {
            let (line, painted) = i.painted.as_ref().unwrap();
            point(painted.left() + line.x_for_index(6), px(15.))
        });
        for (click_count, text) in [(2, "report"), (3, "big report 2026")] {
            cx.simulate_event(MouseDownEvent {
                position,
                click_count,
                button: MouseButton::Left,
                ..Default::default()
            });
            assert_eq!(selected(cx), text);
        }

        let text = |cx: &mut gpui::VisualTestContext| input.read_with(cx, |i, _| i.text().to_string());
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
    }

    /// The hint is there only while the entry is empty and doesn't have the focus.
    #[gpui::test]
    fn hint(cx: &mut TestAppContext) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
        });
        let (input, cx) = cx.add_window_view(|_, cx| SearchInput::new("".into(), cx));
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
