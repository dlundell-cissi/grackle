//! The window: search entry, result columns, status bar.

use crate::activation::{Display, Presses};
use crate::button::{Look, icon_button};
use crate::client::{Cancel, Conn, Error, Progress};
use crate::clipboard;
use crate::columns::{Column, Columns, Dates, Widths};
use crate::files;
use crate::frame;
use crate::icons;
use crate::input::{Edit, SearchInput};
use crate::menu::{self, Command, Done, Menu, Run, close_popup};
use crate::place;
use crate::preferences;
use crate::question::{self, Question};
use crate::settings::{Match, Settings, Switch};
use crate::state::Store;
use crate::table::{ListScroll, Rows};
use crate::text;
use crate::theme;
use crate::undo::{self, Change, Direction, History, Steps};
use ashpd::WindowIdentifier;
use gpui_kit::component::input::InputEvent;
use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::table::{DataTable, TableState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{FocusableExt, Selectable, Sizable, Size, WindowExt};
use gpui_kit::{
    Action, AnyView, AnyWindowHandle, App, Bounds, ClickEvent, Context, DispatchPhase, Div, ElementId, Entity, EntityId, FocusHandle, Focusable, FontWeight,
    HighlightStyle, HitboxBehavior, Hsla, KeyBinding, Modifiers, MouseButton, MouseDownEvent, MouseMoveEvent, Pixels, Point, ScrollEvent, ScrollHandle,
    SharedString, Stateful, StyledText, Subscription, Task, UnderlineStyle, Window, WindowBounds, WindowHandle, actions, canvas, div, point,
    popup::PopupNotSupportedError, prelude::*, px, relative, size,
};
use grackle_index::proto::{Hit, Request, Response};
use grackle_index::query::Matching;
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::cell::Cell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SEARCH_H: f32 = 38.;
const HEADER_H: f32 = 30.;
const STATUS_H: f32 = 28.;
/// Of the results, before `row_h` rounds it.
const ROW_H: f32 = 25.;
const SCROLLBAR_W: f32 = 14.;
/// Around the search entry.
const SEARCH_PADDING: f32 = 4.;
/// Of the entry, inside its border.
const ENTRY_H: f32 = SEARCH_H - 2. * SEARCH_PADDING - 2.;
/// A row in the list of recent searches.
const RECENT_H: f32 = 27.;
/// The button for the menu, beside the entry.
const MENU_W: f32 = 32.;
const MIN_THUMB_H: f32 = 28.;
/// Between the scroll bar's thumb and its edges.
const THUMB_GAP: f32 = 4.;
/// Between the mouse and the tooltip.
const TOOLTIP_GAP: f32 = 16.;

const PAGE: usize = 500;
/// Pages kept in memory while scrolling through a huge result.
const MAX_PAGES: usize = 100;
/// Files whose dates are kept in memory.
const MAX_DATES: usize = 10_000;

actions!(
    grackle,
    [
        SwitchFocus,
        FocusEntry,
        Search,
        ToggleRecent,
        SuggestRecent,
        ToggleRow,
        NextSelected,
        PreviousSelected,
        Open,
        OpenMenu,
        Refresh,
        Fullscreen,
        NewWindow,
        Escape,
        CloseWindow,
        Quit,
        ShowPreferences,
        ToggleHidden,
        ToggleCorrections,
        ToggleCase,
        ToggleRegex,
        ToggleDiacritics,
        TogglePath,
        ToggleWholeWords,
        FinishRename,
        CancelRename,
        Undo,
        Redo
    ]
);

pub fn bind_keys(cx: &mut App) {
    // what the focused one of the two does with a key, and what works in both. "Input" is the text
    // field itself and "DataTable" the table: named here, so that these keys win over their own
    let (entry, list, c) = (Some("SearchInput > Input"), Some("Results > DataTable"), Some("Grackle"));
    // alone, and with Shift, Ctrl and both
    let ways = [How::Select, How::Extend, How::Move, How::Add];
    let moves = [
        (To::Up, ["up", "shift-up", "ctrl-up", "ctrl-shift-up"]),
        (To::Down, ["down", "shift-down", "ctrl-down", "ctrl-shift-down"]),
        (To::PageUp, ["pageup", "shift-pageup", "ctrl-pageup", "ctrl-shift-pageup"]),
        (To::PageDown, ["pagedown", "shift-pagedown", "ctrl-pagedown", "ctrl-shift-pagedown"]),
        (To::First, ["home", "shift-home", "ctrl-home", "ctrl-shift-home"]),
        (To::Last, ["end", "shift-end", "ctrl-end", "ctrl-shift-end"]),
    ];
    for (to, keys) in moves {
        for (key, how) in keys.into_iter().zip(ways) {
            cx.bind_keys([KeyBinding::new(key, Go(to, how), list)]);
            // in the entry, Home and End are for the text
            if !matches!(to, To::First | To::Last) {
                cx.bind_keys([KeyBinding::new(key, Go(to, how), entry)]);
            }
        }
    }
    cx.bind_keys([
        KeyBinding::new("enter", Search, entry),
        KeyBinding::new("alt-down", ToggleRecent, entry),
        KeyBinding::new("alt-up", ToggleRecent, entry),
        KeyBinding::new("ctrl-space", SuggestRecent, entry),
        KeyBinding::new("menu", OpenMenu, entry),
        KeyBinding::new("shift-f10", OpenMenu, entry),
        KeyBinding::new("space", ToggleRow, list),
        KeyBinding::new("ctrl-space", ToggleRow, list),
        KeyBinding::new("enter", Open, list),
        KeyBinding::new("enter", FinishRename, Some("Renaming > Input")),
        KeyBinding::new("escape", CancelRename, Some("Renaming > Input")),
        KeyBinding::new("ctrl-z", Undo, list),
        KeyBinding::new("ctrl-y", Redo, list),
        KeyBinding::new("menu", OpenMenu, list),
        KeyBinding::new("shift-f10", OpenMenu, list),
        KeyBinding::new("f4", NextSelected, c),
        KeyBinding::new("shift-f4", PreviousSelected, c),
        KeyBinding::new("tab", SwitchFocus, c),
        KeyBinding::new("shift-tab", SwitchFocus, c),
        KeyBinding::new("f6", SwitchFocus, c),
        KeyBinding::new("shift-f6", SwitchFocus, c),
        KeyBinding::new("ctrl-e", FocusEntry, c),
        KeyBinding::new("ctrl-l", FocusEntry, c),
        KeyBinding::new("ctrl-f", FocusEntry, c),
        KeyBinding::new("f5", Refresh, c),
        KeyBinding::new("ctrl-r", Refresh, c),
        KeyBinding::new("f11", Fullscreen, c),
        KeyBinding::new("ctrl-,", ShowPreferences, c),
        KeyBinding::new("ctrl-h", ToggleHidden, c),
        KeyBinding::new("alt-u", ToggleCorrections, c),
        KeyBinding::new("alt-c", ToggleCase, c),
        KeyBinding::new("alt-r", ToggleRegex, c),
        KeyBinding::new("alt-d", ToggleDiacritics, c),
        KeyBinding::new("alt-p", TogglePath, c),
        KeyBinding::new("alt-w", ToggleWholeWords, c),
        KeyBinding::new("ctrl-n", NewWindow, c),
        KeyBinding::new("escape", Escape, c),
        // the text field has these too
        KeyBinding::new("tab", SwitchFocus, Some("Grackle > Input")),
        KeyBinding::new("shift-tab", SwitchFocus, Some("Grackle > Input")),
        KeyBinding::new("ctrl-f", FocusEntry, Some("Grackle > Input")),
        KeyBinding::new("ctrl-h", ToggleHidden, Some("Grackle > Input")),
        KeyBinding::new("ctrl-w", CloseWindow, c),
        KeyBinding::new("ctrl-q", Quit, c),
        KeyBinding::new("ctrl-shift-q", Quit, c),
    ]);
}

/// How long to wait after a keystroke before searching. Another keystroke starts the wait over,
/// and typing always abandons the search that is still running.
fn typing_delay(query: &str) -> Duration {
    // `content:` reads files from disk; avoid starting a new scan per keystroke.
    // Name searches run against the in-memory index and need no delay.
    if query.contains("content:") {
        Duration::from_millis(400)
    } else {
        Duration::ZERO
    }
}

/// The open list of recent searches. The entry keeps the keyboard, so that one can type on. That is
/// also why the list is drawn in the window: a popup would take the keyboard.
struct Recent {
    /// A copy, because the history may change meanwhile.
    list: Vec<String>,
    active: Option<usize>,
    scroll: ScrollHandle,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Idle,
    /// Waiting out the typing delay, or the time until a retry. `keep` as in `start_search`.
    Waiting {
        keep: bool,
    },
    /// The daemon has the query.
    Running,
}

/// The preferences that a search depends on.
#[derive(Clone, Copy, PartialEq)]
struct Asked {
    folders_first: bool,
    natural_sort: bool,
    hidden: bool,
}

impl Asked {
    fn of(settings: &Settings) -> Asked {
        Asked {
            folders_first: settings.folders_first,
            natural_sort: settings.natural_sort,
            hidden: settings.show_hidden_files,
        }
    }
}

/// The answer on screen. Dropping it closes its connection and any page fetch.
struct Results {
    req: Request,
    terms: text::Terms,
    total: usize,
    bytes: u64,
    pages: HashMap<usize, Vec<Hit>>,
    /// The daemon keeps this search's result on this connection, for paging.
    conn: Arc<Mutex<Conn>>,
    fetch: Option<Task<()>>,
    at: Instant,
}

impl Results {
    fn hit(&self, ix: usize) -> Option<&Hit> {
        self.pages.get(&(ix / PAGE))?.get(ix % PAGE)
    }
}

/// The name of a file is being changed, in its row.
struct Renaming {
    path: String,
    input: Entity<SearchInput>,
    before: SharedString,
    /// The new name is on its way to the disk.
    busy: bool,
    _blur: Subscription,
}

struct OpenedMenu {
    menu: Entity<Menu>,
    target: Target,
    place: MenuPlace,
    /// Hears the click on an item, for the program it starts.
    presses: Task<Option<Presses>>,
    _subscriptions: [Subscription; 2],
}

/// What the context menu is for.
enum Target {
    /// The text in the search entry.
    Entry,
    /// The columns. The focus goes back to the results or to the entry.
    Columns { from_results: bool },
    /// Grackle itself, from the button. The focus goes back likewise.
    Window { from_results: bool },
    /// The row it was opened on: by the time a command is picked, other files may have taken that row.
    File { path: String, marked: Option<Arc<Marked>> },
}

enum MenuPlace {
    /// Asking the desktop for a popup.
    Opening,
    Popup(WindowHandle<Menu>),
    InWindow,
}

/// Files selected together. They are kept by path, because most of their rows may never have been
/// loaded. Those that were selected in one go are in the order of the results.
#[derive(Clone, Default)]
struct Marked {
    paths: Vec<String>,
    sizes: HashMap<String, Option<u64>>,
    /// Of all files in it. None if there are only folders.
    bytes: Option<u64>,
}

impl Marked {
    fn add<'a>(&mut self, hits: impl IntoIterator<Item = &'a Hit>) {
        for hit in hits {
            let size = file_size(hit);
            if self.sizes.insert(hit.path.clone(), size).is_none() {
                self.paths.push(hit.path.clone());
                self.bytes = add_sizes(self.bytes, size);
            }
        }
    }

    fn toggle(&mut self, hit: &Hit) {
        if self.sizes.remove(&hit.path).is_some() {
            self.paths.retain(|p| *p != hit.path);
            self.bytes = self.sizes.values().copied().fold(None, add_sizes);
        } else {
            self.add([hit]);
        }
    }

    fn has(&self, path: &str) -> bool {
        self.sizes.contains_key(path)
    }
}

/// The daemon only knows the size of a folder's own inode, which says nothing about its contents.
fn file_size(hit: &Hit) -> Option<u64> {
    (!hit.dir).then_some(hit.size)
}

fn add_sizes(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    a.map_or(b, |a| Some(a + b.unwrap_or(0)))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum To {
    Up,
    Down,
    PageUp,
    PageDown,
    First,
    Last,
}

/// What moving through the results does to the selection.
#[derive(Clone, Copy, Debug, PartialEq)]
enum How {
    /// Selects that row only.
    Select,
    /// Shift: selects from the anchor to that row.
    Extend,
    /// Ctrl: only moves the cursor.
    Move,
    /// Ctrl+Shift: selects from the anchor to that row, besides what is selected already.
    Add,
}

#[derive(Clone, Copy, Debug, PartialEq, Action)]
#[action(namespace = grackle, no_json)]
struct Go(To, How);

/// The dates that the daemon doesn't send, for the rows that were on screen.
#[derive(Default)]
struct FileDates {
    /// With the search they were read for. Older ones are read again, and shown until then.
    known: HashMap<String, (usize, Dates)>,
    search: usize,
    /// One at a time, also across searches: where a network share doesn't answer, this can hang, and
    /// must not take more than one of the threads that the searches need as well.
    reading: Option<Task<()>>,
}

/// The most files to select at once.
const MAX_MARKED: usize = 50_000;

/// Opening more than this at once asks first.
const MANY_TO_OPEN: usize = 10;

fn too_many(total: usize) -> String {
    format!("{} files are too many to select. Narrow the search first", text::thousands(total as u64))
}

pub struct SearchView {
    input: Entity<SearchInput>,
    /// What is in it, as of the last edit.
    typed: SharedString,
    /// Shows the results.
    table: Entity<TableState<Rows>>,
    /// The table's focus. The search entry has its own.
    list: FocusHandle,
    /// This window's own. The state can change when another window has saved.
    columns: Columns,
    widths: Widths,
    dates: FileDates,
    /// One that the daemon can sort by.
    sort: Column,
    desc: bool,
    /// This window's own too.
    matching: Matching,
    /// By the last search, whether its answer is here or not.
    asked: Asked,
    results: Option<Results>,
    error: Option<Error>,
    /// Failed attempts to reach the daemon in a row.
    failures: usize,
    /// The search under way: replacing the task drops its answer, the `Cancel` stops the daemon.
    search: Task<()>,
    phase: Phase,
    cancel: Cancel,
    slow: Option<Task<()>>,
    searching: bool,
    /// Of the search under way.
    progress: Progress,
    /// First visible row, with fraction. Pixels won't do: GPUI's are f32, which can't address
    /// single pixels in a list of a million rows. The scroll bar changes it too.
    top: Rc<Cell<f64>>,
    /// The row that the keys start from. Selected too, unless `marked` says otherwise.
    cursor: Option<usize>,
    /// Exactly the files that are selected. None = only the one at the cursor.
    marked: Option<Arc<Marked>>,
    /// Where Shift starts to select from.
    anchor: Option<usize>,
    /// Looks for the next selected row, outside the pages that are here.
    finding: Option<Task<()>>,
    /// Go from the entry to the first result when the answer is here.
    go_on: bool,
    window: AnyWindowHandle,
    /// The search for files to mark, while it runs.
    marking: Option<Task<()>>,
    /// The mouse was pressed while a name was being changed.
    leaves_name: bool,
    /// A key that was pressed meanwhile. It is meant for all of those files.
    queued: Option<Command>,
    /// Undo or redo, if that was pressed after the queued one.
    queued_undo: Option<Direction>,
    menu: Option<OpenedMenu>,
    /// Why the last command from the menu failed.
    notice: Option<String>,
    /// What Ctrl+Z or Ctrl+Y just did.
    undone: Option<String>,
    renaming: Option<Renaming>,
    recent: Option<Recent>,
    /// The history was cleared with the search that is still in the entry, which must not bring that back.
    cleared: bool,
    /// The window as it was last drawn, unless it was maximized.
    bounds: Option<Bounds<Pixels>>,
    /// The window was made to fit its screen.
    fitted: bool,
    _subscriptions: [Subscription; 6],
}

impl SearchView {
    pub fn new(query: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| SearchInput::new(query, window, cx));
        let changed = cx.subscribe_in(&input.read(cx).state.clone(), window, |this: &mut Self, _, event: &InputEvent, window, cx| {
            if !matches!(event, InputEvent::Change) {
                return;
            }
            let query = this.input.read(cx).text(cx);
            // Delete at the end of the text is a change to gpui-kit too
            if std::mem::replace(&mut this.typed, query.clone()) == query {
                return;
            }
            this.set_title(&query, window);
            this.failures = 0;
            this.notice = None;
            this.undone = None;
            this.cleared = false;
            this.recent = None;
            this.go_on = false;
            // the rows on screen are about to go, so Enter must not open one of them
            this.set_selected(None);
            this.start_search(typing_delay(&query), false, cx);
        });
        let left = cx.on_blur(&input.focus_handle(cx), window, |this, window, cx| {
            // GPUI tells this while it draws, and would ignore that the window has to be drawn again
            cx.defer_in(window, |this, _, cx| this.close_recent(cx));
            this.go_on = false;
            // its own menu takes the keyboard, but that doesn't end the search
            if !this
                .menu
                .as_ref()
                .is_some_and(|m| matches!(m.target, Target::Entry | Target::Columns { .. } | Target::Window { .. }))
            {
                this.record(cx);
            }
        });
        let rows = Rows {
            view: cx.weak_entity(),
            columns: Vec::new(),
            widths: Vec::new(),
            room: 0.,
            first: 0,
            count: 0,
        };
        let table = cx.new(|cx| {
            let table = TableState::new(rows, window, cx);
            table.row_selectable(false).col_selectable(false).col_movable(false)
        });
        let mut this = SearchView {
            typed: input.read(cx).text(cx),
            input,
            list: table.focus_handle(cx),
            table,
            columns: cx.global::<Store>().state().columns,
            widths: cx.global::<Store>().state().widths,
            dates: FileDates::default(),
            sort: Column::Name,
            desc: false,
            matching: cx.global::<Settings>().matching(),
            asked: Asked::of(cx.global()),
            results: None,
            error: None,
            failures: 0,
            search: Task::ready(()),
            phase: Phase::Idle,
            cancel: Cancel::default(),
            slow: None,
            searching: false,
            progress: Progress::default(),
            top: Rc::default(),
            cursor: None,
            marked: None,
            anchor: None,
            finding: None,
            go_on: false,
            window: Window::window_handle(window),
            marking: None,
            leaves_name: false,
            queued: None,
            queued_undo: None,
            menu: None,
            notice: None,
            undone: None,
            renaming: None,
            recent: None,
            cleared: false,
            bounds: None,
            fitted: false,
            _subscriptions: [
                changed,
                left,
                // every way to close the window ends here
                cx.on_release(|this, cx| this.save(cx)),
                // from the Preferences dialog or another window
                cx.observe_global::<Settings>(|this, cx| {
                    if this.asked != Asked::of(cx.global()) {
                        this.search_afresh(cx);
                    }
                }),
                window.observe_button_layout_changed(|window, _| window.refresh()),
                cx.observe_window_activation(window, |this, window, cx| {
                    // by now the desktop has told on which screen it is, and the scale there
                    if window.is_window_active() && !std::mem::replace(&mut this.fitted, true) && !place::on_x11(cx) {
                        let size = place::shrink_to_screen(window, cx);
                        if let (Some(size), Some(bounds)) = (size, &mut this.bounds) {
                            bounds.size = size;
                        }
                    }
                    // a popup takes the focus from this window
                    if !window.is_window_active() && this.menu.as_ref().is_some_and(|m| matches!(m.place, MenuPlace::InWindow)) {
                        this.close_menu(window, cx);
                    }
                }),
            ],
        };
        let query = this.input.read(cx).text(cx);
        this.set_title(&query, window);
        this.start_search(Duration::ZERO, false, cx);
        this
    }

    fn set_title(&self, query: &str, window: &mut Window) {
        window.set_window_title(&title(query));
    }

    /// Search for what is in the entry now, abandoning any search under way. The old results stay
    /// on screen until the answer is here. `keep` holds the scroll position, for a rerun.
    fn start_search(&mut self, delay: Duration, keep: bool, cx: &mut Context<Self>) {
        self.cancel.cancel();
        let cancel = Cancel::default();
        self.cancel = cancel.clone();
        let progress = Progress::default();
        self.progress = progress.clone();

        let settings = cx.global::<Settings>();
        let page = if keep { self.top.get() as usize / PAGE } else { 0 };
        let req = Request {
            q: self.input.read(cx).text(cx).to_string(),
            sort: self.sort.sort().unwrap_or_default(),
            desc: self.desc,
            folders_first: settings.folders_first,
            natural: settings.natural_sort,
            match_case: self.matching.case,
            match_regex: self.matching.regex,
            match_diacritics: self.matching.diacritics,
            match_path: self.matching.path,
            match_whole_words: self.matching.whole_words,
            skip_hidden: !settings.show_hidden_files,
            offset: page * PAGE,
            limit: Some(PAGE),
            ..Default::default()
        };
        self.asked = Asked::of(settings);
        self.phase = if delay.is_zero() { Phase::Running } else { Phase::Waiting { keep } };
        self.search = cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
                this.update(cx, |this, _| this.phase = Phase::Running).ok();
            }
            let answer = {
                let req = req.clone();
                cx.background_executor().spawn(async move { Conn::search(&req, &cancel, &progress) }).await
            };
            this.update(cx, |this, cx| this.finish_search(req, answer, keep, cx)).ok();
        });

        // most answers take a few milliseconds; mentioning those would only flicker
        self.slow = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay + Duration::from_millis(250)).await;
            this.update(cx, |this, cx| {
                this.searching = true;
                cx.notify();
            })
            .ok();
            // until the answer drops this task
            let mut shown = None;
            loop {
                cx.background_executor().timer(Duration::from_millis(100)).await;
                let redraw = this.update(cx, |this, cx| {
                    let now = this.progress.get();
                    if std::mem::replace(&mut shown, now) != now {
                        cx.notify();
                    }
                });
                if redraw.is_err() {
                    return;
                }
            }
        }));
    }

    fn finish_search(&mut self, req: Request, answer: Result<(Conn, Response), Error>, keep: bool, cx: &mut Context<Self>) {
        self.slow = None;
        self.searching = false;
        self.phase = Phase::Idle;
        match answer {
            Ok((conn, resp)) => {
                self.error = None;
                self.failures = 0;
                if !keep {
                    self.top.set(0.);
                    self.set_selected(None);
                }
                self.cursor = self.cursor.filter(|s| *s < resp.total);
                self.dates.search += 1;
                if self.renaming.is_some() {
                    // its row may have gone
                    let (this, window) = (cx.weak_entity(), self.window);
                    cx.defer(move |cx| {
                        let cancel = |window: &mut Window, cx: &mut App| this.update(cx, |this, cx| this.cancel_rename(window, cx));
                        window.update(cx, |_, window, cx| cancel(window, cx).ok()).ok();
                    });
                }
                self.results = Some(Results {
                    terms: text::highlight_terms(&req.q, req.matching()),
                    total: resp.total,
                    bytes: resp.bytes,
                    pages: HashMap::from([(req.offset / PAGE, resp.hits)]),
                    req,
                    conn: Arc::new(Mutex::new(conn)),
                    fetch: None,
                    at: Instant::now(),
                });
                if std::mem::take(&mut self.go_on) {
                    let (this, window) = (cx.weak_entity(), self.window);
                    cx.defer(move |cx| {
                        let go = |window: &mut Window, cx: &mut App| {
                            this.update(cx, |this, cx| {
                                // unless the user went elsewhere
                                if this.focus_handle(cx).is_focused(window) {
                                    this.go_to_first(window, cx);
                                }
                            })
                        };
                        window.update(cx, |_, window, cx| go(window, cx).ok()).ok();
                    });
                }
            }
            Err(e) => {
                match e {
                    Error::Down => {
                        let wait = [1, 2, 5, 10][self.failures.min(3)];
                        self.failures += 1;
                        self.start_search(Duration::from_secs(wait), keep, cx);
                        self.slow = None;
                    }
                    Error::Indexing => {
                        self.start_search(Duration::from_millis(1500), keep, cx);
                        self.slow = None;
                    }
                    Error::Query(_) => self.go_on = false,
                }
                self.error = Some(e);
            }
        }
        cx.notify();
    }

    /// Get the first page the visible rows need and don't have. One at a time: when the scrollbar
    /// is dragged across a million rows, only the places where it lingers are worth loading.
    fn fetch_visible(&mut self, first: usize, last: usize, cx: &mut Context<Self>) {
        let Some(r) = &mut self.results else { return };
        if r.fetch.is_some() || r.total == 0 {
            return;
        }
        let Some(page) = (first / PAGE..=last.min(r.total - 1) / PAGE).find(|p| !r.pages.contains_key(p)) else {
            return;
        };
        let req = Request {
            offset: page * PAGE,
            more: true,
            ..r.req.clone()
        };
        let conn = r.conn.clone();
        r.fetch = Some(cx.spawn(async move |this, cx| {
            let answer = cx
                .background_executor()
                .spawn(async move { conn.lock().unwrap().ask(&req, &Progress::default()) })
                .await;
            this.update(cx, |this, cx| this.finish_fetch(page, answer, cx)).ok();
        }));
    }

    fn finish_fetch(&mut self, page: usize, answer: Result<Response, Error>, cx: &mut Context<Self>) {
        let Some(r) = &mut self.results else { return };
        match answer {
            Ok(resp) if resp.total == r.total => {
                r.fetch = None;
                // files deleted since the search leave gaps, so search again; but not in a loop
                let stale = resp.hits.len() < PAGE.min(r.total - page * PAGE) && r.at.elapsed() > Duration::from_secs(2);
                if r.pages.len() >= MAX_PAGES {
                    r.pages.clear();
                }
                r.pages.insert(page, resp.hits);
                if stale {
                    self.start_search(Duration::ZERO, true, cx);
                }
            }
            // the index was replaced or the daemon restarted. `fetch` stays set: these results get no more pages
            _ => self.start_search(Duration::ZERO, true, cx),
        }
        cx.notify();
    }

    /// Read the dates of the visible rows, if a column shows them.
    fn fetch_dates(&mut self, first: usize, last: usize, cx: &mut Context<Self>) {
        let wanted = [Column::Created, Column::Accessed].iter().any(|c| self.columns.has(*c));
        let Some(r) = self.results.as_ref().filter(|_| wanted && self.dates.reading.is_none()) else {
            return;
        };
        let search = self.dates.search;
        let paths: Vec<_> = (first..last)
            .filter_map(|ix| r.hit(ix))
            .filter(|h| self.dates.known.get(&h.path).is_none_or(|(s, _)| *s != search))
            .map(|h| h.path.clone())
            .collect();
        if paths.is_empty() {
            return;
        }
        let read = cx.background_executor().spawn(async move {
            let read = |path: String| {
                let dates = Dates::read(Path::new(&path));
                (path, (search, dates))
            };
            paths.into_iter().map(read).collect::<Vec<_>>()
        });
        self.dates.reading = Some(cx.spawn(async move |this, cx| {
            let read = read.await;
            this.update(cx, |this, cx| {
                this.dates.reading = None;
                if this.dates.known.len() > MAX_DATES {
                    this.dates.known.clear();
                }
                this.dates.known.extend(read);
                // also gets those of rows that came into view meanwhile
                cx.notify();
            })
            .ok();
        }));
    }

    fn show_column(&mut self, column: Column, show: bool, cx: &mut Context<Self>) {
        self.columns.set(column, show);
        cx.global_mut::<Store>().change(|s| s.columns.set(column, show));
        if !self.columns.has(self.sort) {
            // nothing would tell how the results are sorted
            self.sort_by(Column::Name, cx);
        }
        cx.notify();
    }

    fn sort_by(&mut self, column: Column, cx: &mut Context<Self>) {
        if column.sort().is_none() {
            self.notice = Some(format!("The search service can't sort by {}", column.title()));
            return cx.notify();
        }
        self.notice = None;
        self.desc = if self.sort == column { !self.desc } else { column.descends() };
        self.sort = column;
        self.start_search(Duration::ZERO, false, cx);
        cx.notify();
    }

    /// Search again with another way to match, and remember it.
    fn set_matching(&mut self, matching: Matching, window: &mut Window, cx: &mut Context<Self>) {
        self.matching = matching;
        cx.global_mut::<Settings>().set_matching(matching);
        window.defer(cx, question::tell_problem);
        self.search_afresh(cx);
    }

    /// Ctrl+H, for all windows.
    fn toggle_hidden(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = cx.global_mut::<Settings>();
        settings.switch(Switch::HiddenFiles, !settings.show_hidden_files);
        window.defer(cx, question::tell_problem);
    }

    /// Search for the same in another way.
    fn search_afresh(&mut self, cx: &mut Context<Self>) {
        self.failures = 0;
        self.notice = None;
        self.undone = None;
        self.go_on = false;
        // the rows on screen are about to go, as while typing
        self.set_selected(None);
        self.start_search(Duration::ZERO, false, cx);
        cx.notify();
    }

    /// For the keys, the menu and the status bar.
    fn toggle(&mut self, how: Match, window: &mut Window, cx: &mut Context<Self>) {
        self.set_matching(how.switched(self.matching), window, cx);
    }

    fn total(&self) -> usize {
        self.results.as_ref().map_or(0, |r| r.total)
    }

    fn scroll(&self, window: &Window, cx: &App) -> ListScroll {
        ListScroll {
            top: self.top.clone(),
            total: self.total(),
            height: self.list_height(window, cx),
            row: row_h(window, cx).into(),
        }
    }

    fn scroll_to(&mut self, top: f64, window: &Window, cx: &mut Context<Self>) {
        self.top.set(top.clamp(0., self.scroll(window, cx).max()));
        cx.notify();
    }

    fn set_selected(&mut self, ix: Option<usize>) {
        self.cursor = ix;
        self.anchor = ix;
        self.marked = None;
        self.marking = None;
        self.finding = None;
        self.queued = None;
    }

    fn select(&mut self, ix: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(last) = self.total().checked_sub(1) else { return };
        let ix = ix.min(last);
        self.set_selected(Some(ix));
        self.scroll_to_row(ix, window, cx);
    }

    fn scroll_to_row(&mut self, ix: usize, window: &Window, cx: &mut Context<Self>) {
        let visible = self.list_height(window, cx) / row_h(window, cx) as f64;
        let top = self.top.get().min(ix as f64).max((ix + 1) as f64 - visible);
        self.scroll_to(top, window, cx);
    }

    /// Whether the results are those of the search in the entry, matched as it is set now.
    fn is_current(&self, cx: &App) -> bool {
        self.results
            .as_ref()
            .is_some_and(|r| r.req.matching() == self.matching && r.req.q == self.input.read(cx).text(cx).as_ref())
    }

    /// The arrows and their like. In the entry they are for the results too, and go there.
    fn go(&mut self, Go(to, how): Go, window: &mut Window, cx: &mut Context<Self>) {
        if !self.list.is_focused(window) {
            if self.recent.is_some() {
                if how == How::Select && matches!(to, To::Up | To::Down) {
                    return self.step_recent(to == To::Down, cx);
                }
                self.close_recent(cx);
            }
            if !self.is_current(cx) {
                // the rows on screen are about to go
                self.go_on = self.phase != Phase::Idle;
                return;
            }
            if self.total() == 0 {
                return;
            }
            self.list.focus(window, cx);
        }
        let Some(last) = self.total().checked_sub(1) else { return };
        let page = (self.list_height(window, cx) / row_h(window, cx) as f64).max(1.) as isize;
        let by = |n| self.cursor.map_or(0, |c| c.saturating_add_signed(n)).min(last);
        let ix = match to {
            To::Up => by(-1),
            To::Down => by(1),
            To::PageUp => by(-page),
            To::PageDown => by(page),
            To::First => 0,
            To::Last => last,
        };
        self.go_to_row(ix, how, window, cx);
    }

    fn go_to_row(&mut self, ix: usize, how: How, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = None;
        match how {
            How::Select => return self.select(ix, window, cx),
            How::Move => {
                if self.marked.is_none() {
                    // from now on, the selection isn't where the cursor is
                    let Some(marks) = self.marks() else { return };
                    self.marked = Some(Arc::new(marks));
                }
            }
            How::Extend | How::Add => {
                let last = self.total().saturating_sub(1);
                let anchor = self.anchor.or(self.cursor).unwrap_or(ix).min(last);
                let base = if how == How::Add { self.marks() } else { Some(Marked::default()) };
                let Some(base) = base else { return };
                if !self.mark_rows(anchor.min(ix)..anchor.max(ix) + 1, base, window, cx) {
                    return;
                }
                self.anchor = Some(anchor);
            }
        }
        self.cursor = Some(ix);
        self.scroll_to_row(ix, window, cx);
    }

    /// Shift and Ctrl do the same with the mouse as with the keys, but a Ctrl+click also selects the
    /// row, or takes it out of the selection.
    fn click_row(&mut self, ix: usize, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        match (modifiers.shift, modifiers.control) {
            (false, false) => {
                self.set_selected(Some(ix)); // without scrolling, for a double click
                cx.notify();
            }
            (true, false) => self.go_to_row(ix, How::Extend, window, cx),
            (true, true) => self.go_to_row(ix, How::Add, window, cx),
            (false, true) => {
                self.go_to_row(ix, How::Move, window, cx);
                if self.cursor == Some(ix) {
                    self.toggle_row(cx);
                }
            }
        }
    }

    /// A copy of what is selected. None if that is a row whose file isn't known yet.
    fn marks(&self) -> Option<Marked> {
        if let Some(marked) = &self.marked {
            return Some(Marked::clone(marked));
        }
        let mut marks = Marked::default();
        if self.cursor.is_some() {
            marks.add([self.cursor_hit()?]);
        }
        Some(marks)
    }

    /// Select the row at the cursor, or take it out of the selection.
    fn toggle_row(&mut self, cx: &mut Context<Self>) {
        // what will be selected isn't known while files are looked up
        if self.marking.is_some() {
            return;
        }
        let (Some(hit), Some(mut marks)) = (self.cursor_hit(), self.marks()) else {
            return;
        };
        marks.toggle(hit);
        self.anchor = self.cursor;
        self.marked = Some(Arc::new(marks));
        cx.notify();
    }

    /// Move the cursor to the next or previous selected row.
    fn find_marked(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(marked), Some(r)) = (self.marked.clone(), &self.results) else {
            return;
        };
        let cursor = self.cursor.unwrap_or(0);
        let mut rest = if forward { cursor + 1..r.total } else { 0..cursor };
        self.list.focus(window, cx);
        // first in the pages that are here
        loop {
            let Some(ix) = (if forward { rest.clone().next() } else { rest.clone().next_back() }) else {
                return;
            };
            match r.hit(ix) {
                Some(hit) if marked.has(&hit.path) => {
                    self.finding = None;
                    self.cursor = Some(ix);
                    return self.scroll_to_row(ix, window, cx);
                }
                Some(_) if forward => rest.start += 1,
                Some(_) => rest.end -= 1,
                None => break,
            }
        }
        let (conn, req, total) = (r.conn.clone(), r.req.clone(), r.total);
        self.finding = Some(cx.spawn_in(window, async move |this, cx| {
            while !rest.is_empty() {
                let rows = if forward {
                    rest.start..rest.end.min(rest.start + MAX_MARKED)
                } else {
                    rest.end.saturating_sub(MAX_MARKED).max(rest.start)..rest.end
                };
                let (conn, req, marked, asked) = (conn.clone(), req.clone(), marked.clone(), rows.clone());
                let found = cx.background_executor().spawn(async move {
                    let hits = hits_at(&conn, &req, asked.clone(), total)?;
                    if hits.len() < asked.len() {
                        return Err(CHANGED.to_string()); // the rows can't be told any more
                    }
                    let mut rows = asked.zip(&hits).filter(|(_, h)| marked.has(&h.path)).map(|(ix, _)| ix);
                    Ok(if forward { rows.next() } else { rows.next_back() })
                });
                match found.await {
                    Ok(None) if forward => rest.start = rows.end,
                    Ok(None) => rest.end = rows.start,
                    found => {
                        this.update_in(cx, |this, window, cx| match found {
                            Ok(ix) => {
                                this.cursor = ix;
                                this.scroll_to_row(ix.unwrap_or(0), window, cx);
                            }
                            Err(e) => {
                                this.notice = Some(e);
                                cx.notify();
                            }
                        })
                        .ok();
                        return;
                    }
                }
            }
        }));
    }

    /// To the first result, now or when it is there.
    fn go_to_first(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_current(cx) {
            self.go_on = self.phase != Phase::Idle;
        } else if self.total() > 0 {
            self.list.focus(window, cx);
            self.select(0, window, cx);
        }
    }

    /// Search again, to pick up changes on disk, or cut a wait short.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        match self.phase {
            Phase::Waiting { keep } => self.start_search(Duration::ZERO, keep, cx),
            Phase::Idle => self.start_search(Duration::ZERO, true, cx),
            // restarting would only throw away the work done so far
            Phase::Running => {}
        }
    }

    fn cursor_hit(&self) -> Option<&Hit> {
        self.results.as_ref()?.hit(self.cursor?)
    }

    /// The selected file that a command for one file is for: the one at the cursor, if it is selected.
    fn target(&self) -> Option<String> {
        let path = self.cursor_hit().map(|h| &h.path);
        match &self.marked {
            Some(m) => path.filter(|p| m.has(p)).or(m.paths.first()),
            None => path,
        }
        .cloned()
    }

    /// Tab goes from the search entry to the results or back. There is nothing else to go to, so
    /// Shift+Tab does the same.
    fn switch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.is_focused(window) {
            self.focus_entry(window, cx);
        } else {
            self.list.focus(window, cx);
            if self.cursor.is_none() {
                self.select(self.top.get().ceil() as usize, window, cx);
            }
        }
    }

    fn focus_entry(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.go_on = false;
        self.input.update(cx, |i, cx| i.select_all(cx));
        self.focus_handle(cx).focus(window, cx);
    }

    /// Open or close the list of recent searches.
    fn toggle_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recent.is_some() {
            return self.close_recent(cx);
        }
        let list = cx.global::<Store>().history().to_vec();
        self.open_recent(list, window, cx);
    }

    /// Open the list with the recent searches that have in them what was typed.
    fn suggest_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.input.read(cx).text(cx).trim().to_lowercase();
        let mut list = cx.global::<Store>().history().to_vec();
        list.retain(|q| {
            let q = q.to_lowercase();
            q != typed && q.contains(&typed)
        });
        self.close_recent(cx);
        self.open_recent(list, window, cx);
    }

    fn open_recent(&mut self, list: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if cx.global::<Settings>().search_history_enabled && !list.is_empty() {
            self.focus_handle(cx).focus(window, cx);
            self.recent = Some(Recent {
                list,
                active: None,
                scroll: ScrollHandle::new(),
            });
            cx.notify();
        }
    }

    fn close_recent(&mut self, cx: &mut Context<Self>) {
        if self.recent.take().is_some() {
            cx.notify();
        }
    }

    /// Up and Down in the open list go round at the ends, as in the menus.
    fn step_recent(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(recent) = &mut self.recent else { return };
        let n = recent.list.len();
        let ix = match recent.active {
            Some(ix) if forward => (ix + 1) % n,
            Some(ix) => (ix + n - 1) % n,
            None if forward => 0,
            None => n - 1,
        };
        recent.active = Some(ix);
        recent.scroll.scroll_to_item(ix);
        cx.notify();
    }

    /// Search for a recent search again, as if it was typed and Enter was pressed.
    fn pick_recent(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(recent) = self.recent.take() else { return };
        self.input.update(cx, |i, cx| i.set_text(&recent.list[ix], window, cx));
        // after the entry has told of the change, which starts a search that may wait
        cx.defer_in(window, |this, _, cx| {
            this.record(cx);
            this.refresh(cx);
        });
        cx.notify();
    }

    /// Enter in the search entry goes to the results. A search that still waits starts at once.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.recent.as_ref().and_then(|r| r.active) {
            Some(ix) => self.pick_recent(ix, window, cx),
            None => {
                self.close_recent(cx);
                self.record(cx);
                if matches!(self.phase, Phase::Waiting { .. }) {
                    self.refresh(cx);
                }
                self.go_to_first(window, cx);
            }
        }
    }

    /// What is in the entry was a search, not only the start of one: remember it.
    fn record(&self, cx: &mut App) {
        if cx.global::<Settings>().search_history_enabled && !self.cleared {
            let query = self.input.read(cx).text(cx);
            cx.global_mut::<Store>().record(&query);
        }
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        cx.global_mut::<Store>().clear_history();
        self.recent = None;
        self.cleared = true;
        cx.notify();
    }

    /// For the next start.
    fn save(&self, cx: &mut App) {
        self.record(cx);
        let Some(b) = self.bounds else { return };
        let position = place::on_x11(cx).then(|| (b.origin.x.into(), b.origin.y.into()));
        cx.global_mut::<Store>().change(|s| {
            (s.width, s.height) = (b.size.width.into(), b.size.height.into());
            s.position = position;
            s.widths = self.widths;
        });
    }

    /// Open the context menu of the selected row.
    fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.target() else { return };
        self.notice = None;
        let marked = self.marked.clone();
        let menu = cx.new(|cx| Menu::new(at, PathBuf::from(&path), marked.as_ref().map_or(1, |m| m.paths.len()), cx));
        let display = window.display_handle().ok().and_then(|d| Display::new(d.as_raw()));
        let presses = cx.background_executor().spawn(async move { Presses::listen(display?) });
        self.show_menu(menu, Target::File { path, marked }, presses, window, cx);
    }

    /// Open the context menu of the search entry.
    fn open_entry_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_recent(cx);
        self.focus_handle(cx).focus(window, cx);
        let input = self.input.clone();
        let menu = cx.new(|cx| {
            let can = Edit::ALL.map(|edit| (edit, input.read(cx).can(edit, cx)));
            Menu::for_text(at, |edit| can.contains(&(edit, true)), cx)
        });
        // what it would cut or copy stays marked
        let focus = menu.focus_handle(cx);
        self.input.read(cx).state.clone().update(cx, |s, cx| s.set_selection_focus(Some(focus), cx));
        self.show_menu(menu, Target::Entry, Task::ready(None), window, cx);
    }

    /// Open the menu of the column headers.
    fn open_column_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        self.close_recent(cx);
        let target = Target::Columns {
            from_results: self.list.is_focused(window),
        };
        let menu = cx.new(|cx| Menu::for_columns(at, &self.columns, cx));
        self.show_menu(menu, target, Task::ready(None), window, cx);
    }

    /// Open the menu of the button beside the search entry, below it.
    fn open_window_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_recent(cx);
        let target = Target::Window {
            from_results: self.list.is_focused(window),
        };
        let bottom = frame::insets(window).0 + theme::sizes(cx).high(SEARCH_H) - SEARCH_PADDING;
        let at = point(frame::area(window).right(), px(bottom));
        // without the history, none is saved
        let any_history = !cx.global::<Store>().history().is_empty();
        let menu = cx.new(|cx| Menu::for_window(at, self.matching, any_history, cx));
        self.show_menu(menu, target, Task::ready(None), window, cx);
    }

    fn show_menu(&mut self, menu: Entity<Menu>, target: Target, presses: Task<Option<Presses>>, window: &mut Window, cx: &mut Context<Self>) {
        let done = cx.subscribe_in(&menu, window, |this, _, Done(command), window, cx| {
            // several boxes can be ticked in one go
            if let Some(Command::Match(how, _)) = command {
                return this.toggle_in_menu(*how, window, cx);
            }
            let Some(mut opened) = this.menu.take() else { return };
            // before the menu closes: only a click lets another program come to the front, and the
            // desktop forgets the click with the popup
            match (command, &opened.target) {
                (Some(Command::Edit(edit)), Target::Entry) => this.input.update(cx, |i, cx| i.run(*edit, window, cx)),
                (Some(Command::ShowColumn(column, show)), Target::Columns { .. }) => this.show_column(*column, *show, cx),
                (Some(command), Target::Window { .. }) => {
                    let command = command.clone();
                    // the focus first, for a dialog to give it back
                    this.menu_closed(opened, window, cx);
                    return this.run_on_window(command, window, cx);
                }
                (Some(command), Target::File { path, marked }) => {
                    let presses = std::mem::replace(&mut opened.presses, Task::ready(None));
                    this.run(command.clone(), path.clone(), marked.clone(), presses, window, cx);
                }
                _ => {}
            }
            if command.as_ref().is_some_and(Command::activates)
                && let MenuPlace::Popup(popup) = opened.place
            {
                // GNOME checks the click when the other program is ready to come to the front, so
                // the popup has to be there until then, but not to be seen
                opened.menu.update(cx, |menu, cx| menu.hide(cx));
                opened.place = MenuPlace::InWindow;
                cx.spawn(async move |_, cx| {
                    cx.background_executor().timer(Duration::from_secs(1)).await;
                    cx.update(|cx| close_popup(popup, cx));
                })
                .detach();
            }
            this.menu_closed(opened, window, cx);
        });
        // the desktop closes the popup when another program is clicked
        let this = cx.weak_entity();
        let closed = cx.on_window_closed(move |cx, id| {
            this.update(cx, |this, cx| {
                if this
                    .menu
                    .as_ref()
                    .is_some_and(|m| matches!(&m.place, MenuPlace::Popup(w) if w.window_id() == id))
                {
                    this.menu = None;
                    cx.notify();
                }
            })
            .ok();
        });
        let popup = menu::open_popup(menu.clone(), Window::window_handle(window), cx);
        let id = menu.entity_id();
        cx.spawn_in(window, async move |this, cx| {
            let popup = popup.await;
            this.update_in(cx, |this, window, cx| this.finish_open_menu(id, popup, window, cx)).ok();
        })
        .detach();
        self.menu = Some(OpenedMenu {
            menu,
            target,
            place: MenuPlace::Opening,
            presses,
            _subscriptions: [done, closed],
        });
        cx.notify();
    }

    /// The menu stays open, and shows the change.
    fn toggle_in_menu(&mut self, how: Match, window: &mut Window, cx: &mut Context<Self>) {
        self.toggle(how, window, cx);
        let any_history = !cx.global::<Store>().history().is_empty();
        if let Some(opened) = &self.menu {
            opened.menu.update(cx, |menu, cx| menu.set_matching(self.matching, any_history, cx));
        }
    }

    fn run_on_window(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        match command {
            Command::NewWindow => crate::open_another_window(cx),
            Command::Refresh => self.refresh(cx),
            Command::ClearHistory => self.clear_history(cx),
            Command::Preferences => preferences::open(window, cx),
            Command::About => question::about(window, cx),
            _ => {}
        }
    }

    fn finish_open_menu(&mut self, menu: EntityId, popup: gpui_kit::Result<WindowHandle<Menu>>, window: &mut Window, cx: &mut Context<Self>) {
        let opened = self
            .menu
            .as_mut()
            .filter(|m| m.menu.entity_id() == menu && matches!(m.place, MenuPlace::Opening));
        let Some(opened) = opened else {
            // it was closed before it opened
            if let Ok(popup) = popup {
                close_popup(popup, cx);
            }
            return;
        };
        opened.place = match popup {
            Ok(popup) => MenuPlace::Popup(popup),
            Err(e) => {
                if !e.is::<PopupNotSupportedError>() {
                    eprintln!("grackle: can't open a popup, showing the menu in the window: {e:#}");
                }
                opened.menu.update(cx, |menu, cx| menu.move_into_window(cx));
                opened.menu.focus_handle(cx).focus(window, cx);
                MenuPlace::InWindow
            }
        };
        cx.notify();
    }

    /// For the keyboard: the menu of what has the focus, at the cursor or the selected row.
    fn open_menu_with_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.is_focused(window) {
            self.open_menu_at_row(window, cx);
        } else if let Some(at) = self.input.read(cx).below_cursor(cx) {
            self.open_entry_menu(at, window, cx);
        }
    }

    /// At the selected row instead of the mouse.
    fn open_menu_at_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.cursor else { return };
        self.scroll_to_row(ix, window, cx);
        let sizes = theme::sizes(cx);
        let list = frame::insets(window).0 + sizes.high(SEARCH_H) + sizes.high(HEADER_H);
        let y = list + ((ix + 1) as f64 - self.top.get()) as f32 * row_h(window, cx);
        self.open_menu(point(frame::area(window).left() + px(24.), px(y)), window, cx);
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(opened) = self.menu.take() {
            self.menu_closed(opened, window, cx);
        }
    }

    fn menu_closed(&mut self, opened: OpenedMenu, window: &mut Window, cx: &mut Context<Self>) {
        if let MenuPlace::Popup(popup) = opened.place {
            close_popup(popup, cx);
        }
        match opened.target {
            // its command may have opened something that has the keyboard now
            _ if window.has_active_dialog(cx) => {}
            Target::File { .. } if self.renaming.is_some() => {}
            Target::Entry | Target::Columns { from_results: false } | Target::Window { from_results: false } => self.focus_handle(cx).focus(window, cx),
            Target::File { .. } | Target::Columns { from_results: true } | Target::Window { from_results: true } => self.list.focus(window, cx),
        }
        cx.notify();
    }

    /// For the keys that do the same as the menu.
    fn run_on_selected(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        if command == Command::SelectAll {
            return self.select_all(window, cx); // needs no selected row
        }
        if self.marking.is_some() {
            self.queued = Some(command);
            self.queued_undo = None;
            return;
        }
        let path = match command {
            Command::Rename => self.cursor_hit().map(|h| h.path.clone()),
            _ => self.target(),
        };
        let Some(path) = path else {
            if command == Command::Paste {
                self.notice = Some(NO_FOLDER.into());
                cx.notify();
            }
            return;
        };
        self.notice = None;
        let trash = command == Command::Trash;
        self.run(command, path, self.marked.clone(), Task::ready(None), window, cx);
        if trash {
            // a key that is held down must not do it twice
            self.set_selected(None);
        }
        cx.notify();
    }

    /// `presses` heard what asked for the command.
    fn run(
        &mut self,
        command: Command,
        target: String,
        marked: Option<Arc<Marked>>,
        presses: Task<Option<Presses>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let count = marked.as_ref().map_or(1, |m| m.paths.len());
        if command == Command::Delete || command == Command::Open && count > MANY_TO_OPEN {
            return self.ask(command, target, marked, window, cx);
        }
        self.run_now(command, target, marked, presses, window, cx);
    }

    /// Run the command only if the user says yes.
    fn ask(&mut self, command: Command, target: String, marked: Option<Arc<Marked>>, window: &mut Window, cx: &mut Context<Self>) {
        let is_folder = |path: &str| match &marked {
            Some(m) => m.sizes.get(path) == Some(&None),
            None => self.cursor_hit().is_some_and(|h| h.path == path && h.dir),
        };
        let paths = marked.as_ref().map_or_else(|| vec![target], |m| m.paths.clone());
        let folders = paths.iter().any(|p| is_folder(p));
        let question = match command {
            Command::Delete => Question::delete(&paths, folders),
            _ => Question::open(paths.len()),
        };
        // the dialog gives the focus back to what has it now, and a menu would be gone by then
        self.list.focus(window, cx);
        let view = cx.weak_entity();
        // only the paths matter to a command
        let marked = Arc::new(Marked { paths, ..Default::default() });
        question.ask(window, cx, move |window, cx| {
            let (command, marked) = (command.clone(), marked.clone());
            let target = marked.paths[0].clone();
            let _ = view.update(cx, |this, cx| this.run_now(command, target, Some(marked), Task::ready(None), window, cx));
        });
    }

    fn start_rename(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        let Some((ix, hit)) = self.cursor.zip(self.cursor_hit()).filter(|(_, h)| h.path == path) else {
            return;
        };
        let (name, dir) = (text::split_path(&path).0.to_string(), hit.dir);
        self.scroll_to_row(ix, window, cx);
        let input = cx.new(|cx| SearchInput::for_name(&name, dir, window, cx));
        let focus = input.focus_handle(cx);
        focus.focus(window, cx);
        let blur = cx.on_blur(&focus, window, |_, window, cx| {
            // another window may come to the front, to look something up
            if window.is_window_active() {
                cx.defer_in(window, |this, _, cx| {
                    this.renaming = None;
                    cx.notify();
                });
            }
        });
        self.renaming = Some(Renaming {
            path,
            before: input.read(cx).text(cx),
            busy: false,
            input,
            _blur: blur,
        });
        cx.notify();
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() {
            self.list.focus(window, cx);
            cx.notify();
        }
    }

    fn finish_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(renaming) = self.renaming.as_mut().filter(|r| !r.busy) else { return };
        let name = renaming.input.read(cx).text(cx);
        if name == renaming.before {
            return self.cancel_rename(window, cx);
        }
        renaming.busy = true;
        let path = renaming.path.clone();
        cx.global_mut::<History>().start();
        let done = cx.background_executor().spawn({
            let path = PathBuf::from(&path);
            async move { files::rename(&path, &name) }
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = done.await;
            let back = done.as_ref().ok().map(|new| Change {
                what: format!("renaming \"{}\"", text::split_path(&path).0),
                steps: Steps::Move(vec![(new.clone(), PathBuf::from(&path))]),
            });
            cx.update(|_, cx| cx.global_mut::<History>().finish(back)).ok();
            this.update_in(cx, |this, window, cx| {
                match done {
                    Ok(new) => {
                        this.notice = None;
                        if this.renaming.as_ref().is_some_and(|r| r.path == path) {
                            this.cancel_rename(window, cx);
                        }
                        this.renamed(&path, &new.to_string_lossy());
                    }
                    // the entry stays, to try another name
                    Err(e) => {
                        this.notice = Some(e);
                        if let Some(renaming) = &mut this.renaming {
                            renaming.busy = false;
                        }
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Show the new name in the rows that are here, also of what is in a renamed folder. They stay
    /// where they are until the next search, so that the file doesn't go out of sight.
    fn renamed(&mut self, old: &str, new: &str) {
        let change = |path: &mut String| {
            if let Some(rest) = path.strip_prefix(old).filter(|r| r.is_empty() || r.starts_with('/')) {
                *path = format!("{new}{rest}");
            }
        };
        if let Some(r) = &mut self.results {
            r.pages.values_mut().flatten().for_each(|h| change(&mut h.path));
        }
        if let Some(marked) = &mut self.marked {
            let marked = Arc::make_mut(marked);
            marked.paths.iter_mut().for_each(change);
            let sizes = std::mem::take(&mut marked.sizes);
            marked.sizes = sizes
                .into_iter()
                .map(|(mut path, size)| {
                    change(&mut path);
                    (path, size)
                })
                .collect();
        }
    }

    fn run_now(
        &mut self,
        command: Command,
        target: String,
        marked: Option<Arc<Marked>>,
        presses: Task<Option<Presses>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let path = PathBuf::from(&target);
        if command.opens() {
            self.record(cx);
        }
        // only the program chooser needs it, to stay on top of this window
        let handles = (command == Command::OpenWith).then(|| raw_handles(window)).flatten();
        match command {
            Command::SelectAll => return self.select_all(window, cx),
            Command::SelectType => return self.select_type(&target, window, cx),
            Command::Rename => return self.start_rename(target, window, cx),
            Command::Paste => self.notice = Some("Pasting…".into()),
            // This ends in ShowItems of org.freedesktop.FileManager1, by way of the desktop portal. A
            // direct call can't bring a file manager that is already open to the front: that takes an
            // activation token, which only GPUI can get.
            Command::OpenFolder => cx.reveal_path(&path),
            _ => {}
        }
        let changes = matches!(command, Command::Trash | Command::Paste | Command::Delete);
        if changes {
            cx.global_mut::<History>().start();
        }
        self.undone = None;
        let background = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            // takes back what the command did
            let mut back = None;
            let all = || marked.as_ref().map_or_else(|| vec![target.clone()], |m| m.paths.clone());
            let checked = background.spawn({
                let path = path.clone();
                async move { files::check(&path) }
            });
            let all_paths = || all().into_iter().map(PathBuf::from).collect::<Vec<_>>();
            let token = async {
                let presses = presses.await?;
                background.spawn(async move { presses.token() }).await
            };
            let done = match (&command, checked.await) {
                (Command::CopyName | Command::CopyPath, _) => {
                    let lines = all()
                        .iter()
                        .map(|p| if command == Command::CopyName { text::split_path(p).0 } else { p }.to_string())
                        .collect::<Vec<_>>();
                    background.spawn(async move { clipboard::set(&clipboard::text(&lines.join("\n"))) }).await
                }
                (Command::Delete, _) => {
                    let paths = all_paths();
                    let done = background.spawn(async move { files::delete(&paths) }).await;
                    this.update(cx, |this, cx| this.after_change(cx)).ok();
                    done
                }
                (Command::Open, _) => {
                    let paths = all_paths();
                    let checked = background.spawn(async move { paths.into_iter().map(|p| files::check(&p).map(|()| p)).collect::<Vec<_>>() });
                    let mut done = Ok(());
                    for path in checked.await {
                        match path {
                            Ok(path) => cx.update(|cx| cx.open_with_system(&path)),
                            Err(e) => done = Err(e),
                        }
                    }
                    done
                }
                (_, Err(e)) => Err(e),
                (Command::Paste, _) => {
                    let (done, pasted) = background
                        .spawn(async move {
                            if !path.is_dir() {
                                return (Err(NO_FOLDER.to_string()), None);
                            }
                            match clipboard::copied_files() {
                                Ok((paths, cut)) => {
                                    let (pasted, done) = files::paste(&paths, cut, &path);
                                    (done, Some((pasted, cut)))
                                }
                                Err(e) => (Err(e), None),
                            }
                        })
                        .await;
                    if let Some((pasted, cut)) = pasted {
                        let names: Vec<_> = pasted.iter().map(|(_, to)| to.clone()).collect();
                        back = Some(Change {
                            what: format!("pasting {}", some_files(&names)),
                            steps: if cut {
                                Steps::Move(pasted.into_iter().map(|(from, to)| (to, from)).collect())
                            } else {
                                Steps::Trash(names)
                            },
                        });
                        this.update(cx, |this, cx| this.after_change(cx)).ok();
                    }
                    done
                }
                (Command::OpenWith, _) => {
                    let parent = match &handles {
                        Some((window, display)) => WindowIdentifier::from_raw_handle(window, Some(display)).await,
                        None => None,
                    };
                    files::open_with(&path, parent).await
                }
                (Command::OpenIn(program), _) => {
                    let (program, token) = (program.clone(), token.await);
                    background.spawn(async move { files::open_in(&program, &path, token.as_deref()).await }).await
                }
                (Command::Script(script), _) => {
                    let (script, token) = (script.clone(), token.await);
                    let paths = all_paths();
                    background
                        .spawn(async move { files::run_script(&script, &path, &paths, token.as_deref()) })
                        .await
                }
                (Command::OpenTerminal, _) => background.spawn(async move { files::open_terminal(&path) }).await,
                (Command::Properties, _) => files::show_properties(&all_paths()).await,
                (Command::Copy | Command::Cut, _) => {
                    let paths = all_paths();
                    let cut = command == Command::Cut;
                    background.spawn(async move { clipboard::set(&clipboard::files(&paths, cut)?) }).await
                }
                (Command::Trash, _) => {
                    let paths = all_paths();
                    let (trashed, done) = background.spawn(async move { undo::trash(&paths) }).await;
                    back = Some(Change {
                        what: format!("moving {} to the trash", some_files(&all_paths())),
                        steps: Steps::Restore(trashed),
                    });
                    this.update(cx, |this, cx| this.after_change(cx)).ok();
                    done
                }
                // done above, or not for files
                _ => Ok(()),
            };
            if changes {
                cx.update(|cx| cx.global_mut::<History>().finish(back));
            }
            this.update(cx, |this, cx| {
                this.notice = done.err();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Undo or redo the last change to files, from whichever window it was.
    fn undo(&mut self, direction: Direction, cx: &mut Context<Self>) {
        match self.queued {
            // it is meant for that change, which hasn't started
            Some(Command::Trash | Command::Paste) => {
                self.queued_undo = Some(direction);
                return;
            }
            // they will ask something first
            Some(Command::Rename | Command::Delete) => return,
            _ => {}
        }
        let Some(ready) = cx.global_mut::<History>().begin() else { return };
        cx.spawn(async move |this, cx| {
            if ready.await.is_err() {
                return cx.update(|cx| cx.global_mut::<History>().cancel());
            }
            let Some(change) = cx.update(|cx| cx.global_mut::<History>().take(direction)) else {
                this.update(cx, |this, cx| {
                    this.notice = None;
                    this.undone = Some(if direction == Direction::Undo { "Nothing to undo" } else { "Nothing to redo" }.into());
                    cx.notify();
                })
                .ok();
                return;
            };
            let Change { what, steps } = change;
            let taken = cx.background_executor().spawn(async move { undo::take(&steps) }).await;
            cx.update(|cx| cx.global_mut::<History>().done(direction, &what, &taken));
            this.update(cx, |this, cx| {
                this.undone = Some(match direction {
                    Direction::Undo => format!("Undone: {what}"),
                    Direction::Redo => format!("Redone: {what}"),
                });
                let failed = if direction == Direction::Undo { "Can't undo" } else { "Can't redo" };
                this.notice = taken.error.map(|e| format!("{failed} {what}. {e}"));
                match &taken.back {
                    // another name in the same folder: the row stays, as when it was renamed
                    Steps::Move(files) if files.iter().all(|(new, old)| new.parent() == old.parent()) => {
                        for (new, old) in files {
                            this.renamed(&old.to_string_lossy(), &new.to_string_lossy());
                        }
                    }
                    _ => this.after_change(cx),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Files went or came: search again, so that their rows do too.
    fn after_change(&mut self, cx: &mut Context<Self>) {
        self.set_selected(None);
        // the daemon hears about it from the kernel, which takes a moment
        self.start_search(Duration::from_millis(300), true, cx);
    }

    fn select_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.results.as_ref().filter(|r| r.total > 0) else { return };
        let (q, total) = (r.req.q.clone(), r.total);
        self.notice = None;
        if total > MAX_MARKED {
            self.notice = Some(too_many(total));
            return cx.notify();
        }
        // the keys and the menu need a row to start from
        if self.cursor.is_none() {
            self.select(self.top.get().ceil() as usize, window, cx);
        }
        self.mark(q, |_| true, window, cx);
    }

    /// Select every result with the same extension as `path`, or every folder if it is one.
    fn select_type(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.results else { return };
        let Some(hit) = r.pages.values().flatten().find(|h| h.path == path) else {
            return;
        };
        let kind = text::kind(path, hit.dir);
        let q = text::of_kind(&r.req.q, &kind);
        // the daemon's filter can be wider, see `of_kind`
        self.mark(q, move |h| text::kind(&h.path, h.dir) == kind, window, cx);
    }

    /// Select the results of `q` that `wanted` accepts. The daemon looks them up, because only the
    /// pages that were on screen are here.
    fn mark(&mut self, q: String, wanted: impl Fn(&Hit) -> bool + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = &self.results else { return };
        let req = Request {
            q,
            offset: 0,
            limit: Some(MAX_MARKED),
            ..r.req.clone()
        };
        self.queued = None;
        self.marking = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async move {
                let resp = match Conn::search(&req, &Cancel::default(), &Progress::default()) {
                    Ok((_, resp)) => resp,
                    Err(Error::Query(e)) => return Err(e),
                    Err(_) => return Err("The search service didn't answer".to_string()),
                };
                if resp.total > MAX_MARKED {
                    return Err(too_many(resp.total));
                }
                let mut marked = Marked::default();
                marked.add(resp.hits.iter().filter(|h| wanted(h)));
                Ok(marked)
            });
            let found = found.await;
            this.update_in(cx, |this, window, cx| this.finish_marking(found, window, cx)).ok();
        }));
    }

    fn finish_marking(&mut self, found: Result<Marked, String>, window: &mut Window, cx: &mut Context<Self>) {
        self.marking = None;
        let queued = self.queued.take();
        match found {
            Ok(marked) => {
                self.marked = Some(Arc::new(marked));
                if let Some(command) = queued {
                    self.run_on_selected(command, window, cx);
                    if let Some(direction) = self.queued_undo.take() {
                        self.undo(direction, cx);
                    }
                }
            }
            Err(e) => self.notice = Some(e),
        }
        cx.notify();
    }

    /// Select these rows as well as `base`. False if they are too many.
    fn mark_rows(&mut self, rows: Range<usize>, mut base: Marked, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(r) = &self.results else { return false };
        let count = base.paths.len() + rows.len();
        if count > MAX_MARKED {
            self.notice = Some(too_many(count));
            cx.notify();
            return false;
        }
        self.notice = None;
        self.queued = None;
        let here: Option<Vec<_>> = rows.clone().map(|ix| r.hit(ix)).collect();
        if let Some(hits) = here {
            base.add(hits);
            self.marking = None;
            self.marked = Some(Arc::new(base));
            return true;
        }
        let (conn, req, total) = (r.conn.clone(), r.req.clone(), r.total);
        self.marking = Some(cx.spawn_in(window, async move |this, cx| {
            let found = cx.background_executor().spawn(async move {
                base.add(&hits_at(&conn, &req, rows, total)?);
                Ok(base)
            });
            let found = found.await;
            this.update_in(cx, |this, window, cx| this.finish_marking(found, window, cx)).ok();
        }));
        true
    }

    /// Gets the wheel before the table does, which would scroll by itself.
    fn wheel_listener(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                    let row = row_h(window, cx);
                    let delta = e.delta.pixel_delta(px(row));
                    // sideways is for the table
                    if phase == DispatchPhase::Capture && hitbox.should_handle_scroll(window) && delta.y.abs() >= delta.x.abs() {
                        cx.stop_propagation();
                        view.update(cx, |this, cx| {
                            this.cancel_rename(window, cx);
                            this.scroll_to(this.top.get() - f32::from(delta.y / row) as f64, window, cx);
                        });
                    }
                });
            },
        )
        .absolute()
        .inset_0()
    }

    /// The width that the columns can have together.
    fn room(window: &Window) -> f32 {
        frame::width(window) - SCROLLBAR_W
    }

    /// Whether the columns are too wide for the window.
    fn too_wide(&self, window: &Window, cx: &App) -> bool {
        let columns: Vec<_> = self.columns.iter().collect();
        // half a pixel is only rounding
        self.widths.fit(&columns, Self::room(window), theme::sizes(cx)).iter().sum::<f32>() > Self::room(window) + 0.5
    }

    /// The parts around the list have known heights, so its height follows from the window's.
    fn list_height(&self, window: &Window, cx: &App) -> f64 {
        let (above, below) = frame::insets(window);
        let sizes = theme::sizes(cx);
        let bars = sizes.high(SEARCH_H) + sizes.high(HEADER_H) + sizes.high(STATUS_H);
        let bar = if self.too_wide(window, cx) { SCROLLBAR_W } else { 0. };
        (f32::from(window.viewport_size().height) - above - below - bars - bar).max(0.) as f64
    }

    /// Give a column the width that fits again.
    pub fn reset_width(&mut self, column: Column, cx: &mut Context<Self>) {
        self.widths.set(column, None);
        cx.notify();
    }

    /// Give the table the rows in view and the widths of the columns.
    fn update_table(&mut self, rows: Range<usize>, window: &Window, cx: &mut Context<Self>) {
        let table = self.table.clone();
        table.update(cx, |table, cx| {
            let columns: Vec<_> = self.columns.iter().collect();
            if table.delegate().columns == columns {
                let given = &table.delegate().widths;
                let resized = (0..columns.len()).find(|ix| table.col_width(*ix).is_some_and(|w| w != px(given[*ix])));
                if let Some(ix) = resized {
                    // Its edge follows the mouse, so what is to the left has to stay as it is.
                    for (column, width) in columns.iter().zip(given).take(ix) {
                        self.widths.set(*column, Some(*width));
                    }
                    self.widths.set(columns[ix], table.col_width(ix).map(f32::from));
                }
            }
            let room = Self::room(window);
            let widths = self.widths.fit(&columns, room, theme::sizes(cx));
            let delegate = table.delegate_mut();
            if std::mem::replace(&mut delegate.room, room) != room {
                // the table only draws the titles that were in view the last time, so draw once more
                let table = cx.entity();
                cx.defer(move |cx| table.update(cx, |_, cx| cx.notify()));
            }
            (delegate.first, delegate.count) = (rows.start, rows.len());
            if (&delegate.columns, &delegate.widths) != (&columns, &widths) {
                (delegate.columns, delegate.widths) = (columns, widths);
                table.refresh(cx);
            }
            // the rows above are not in the table, so it only scrolls by a part of a row
            let part = px(-(self.top.get().fract() * row_h(window, cx) as f64) as f32);
            table.vertical_scroll_handle.0.borrow().base_handle.set_offset(point(px(0.), part));
        });
    }

    fn render_search(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let empty = self.input.read(cx).text(cx).is_empty();
        let c = theme::colors(cx);
        let any_recent = !cx.global::<Store>().history().is_empty();
        let sizes = theme::sizes(cx);
        let look = Look {
            size: size(px(MENU_W), px(sizes.high(SEARCH_H) - 2. * SEARCH_PADDING)),
            icon: 16.,
            color: c.text,
            hover: c.hover,
        };
        let open = matches!(&self.menu, Some(m) if matches!(m.target, Target::Window { .. }));
        let menu = icon_button("menu", "menu.svg", "Menu", look, cx)
            .selected(open)
            .aria_expanded(open)
            // a popup needs the press, and the click comes only after it
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, w, cx| this.open_window_menu(w, cx)));
        let row = div()
            .h(px(sizes.high(SEARCH_H)))
            .flex_none()
            .p(px(SEARCH_PADDING))
            .flex()
            .gap(px(SEARCH_PADDING));
        row.child(
            div()
                .flex_1()
                .min_w_0()
                .h_full()
                .flex()
                .items_center()
                .bg(c.base)
                .border_1()
                .border_color(c.border)
                .child(
                    div()
                        .flex_1()
                        .h_full()
                        .min_w_0()
                        .px(px(6.))
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|this, e: &MouseDownEvent, w, cx| this.open_entry_menu(e.position, w, cx)),
                        )
                        .child(self.input.clone()),
                )
                .when(!empty, |d| {
                    let look = Look {
                        size: size(px(28.), px(sizes.high(ENTRY_H))),
                        icon: 16.,
                        color: c.text,
                        hover: c.hover,
                    };
                    let button = icon_button("clear", "clear.svg", "Clear the search", look, cx);
                    d.child(button.on_click(cx.listener(|this, _, w, cx| this.clear(w, cx))))
                })
                .when(cx.global::<Settings>().search_history_enabled, |d| {
                    let look = Look {
                        size: size(px(24.), px(sizes.high(ENTRY_H))),
                        icon: 16.,
                        color: if any_recent { c.text } else { c.dim_text },
                        hover: if any_recent { c.hover } else { c.base },
                    };
                    let button = icon_button("recent", "down.svg", "Recent searches", look, cx)
                        .selected(self.recent.is_some())
                        .aria_expanded(self.recent.is_some());
                    d.child(button.on_click(cx.listener(|this, _, w, cx| this.toggle_recent(w, cx))))
                }),
        )
        .child(menu)
    }

    /// The list of recent searches, below the entry and as wide.
    fn render_recent(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let recent = self.recent.as_ref()?;
        let c = theme::colors(cx);
        let area = frame::area(window);
        let sizes = theme::sizes(cx);
        // over the lower edge of the entry, so that there is one line between them
        let top = px(frame::insets(window).0 + sizes.high(SEARCH_H) - SEARCH_PADDING - 1.);
        let rows = recent.list.iter().enumerate().map(|(ix, query)| {
            div()
                .id(ix)
                .flex_none()
                .h(px(sizes.high(RECENT_H)))
                .px(px(6.))
                .flex()
                .items_center()
                .when(recent.active == Some(ix), |d| d.bg(c.row_selected))
                .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                    if let Some(recent) = this.recent.as_mut().filter(|r| r.active != Some(ix)) {
                        recent.active = Some(ix);
                        cx.notify();
                    }
                }))
                .on_click(cx.listener(move |this, _, w, cx| this.pick_recent(ix, w, cx)))
                .child(div().flex_1().min_w_0().truncate().child(text::printable(query)))
        });
        let list = div()
            .id("recent searches")
            .absolute()
            .left(area.left())
            .top(top)
            .w(area.size.width - px(MENU_W + SEARCH_PADDING))
            // the whole list, unless the window is very low
            .max_h((area.bottom() - top).max(px(sizes.high(RECENT_H))))
            .flex()
            .flex_col()
            .overflow_y_scroll()
            .track_scroll(&recent.scroll)
            .bg(c.window)
            .border_1()
            .border_color(c.border)
            .shadow_md()
            .occlude()
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .children(rows);
        // covers the window, so that a press outside the list closes it and does nothing else
        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .on_any_mouse_down(cx.listener(|this, _, _, cx| this.close_recent(cx)))
                .child(list),
        )
    }

    /// What is behind the titles of the columns.
    pub fn render_header(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id("header")
            // the keyboard stays where it is
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, w, cx| {
                    cx.stop_propagation();
                    this.open_column_menu(e.position, w, cx);
                }),
            )
    }

    pub fn render_title(&self, column: Column, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        let sorted = self.sort == column;
        let arrow = if self.desc { "▾" } else { "▴" };
        div()
            .id(column.title())
            .absolute()
            .inset_0()
            .px(px(8.))
            .flex()
            .items_center()
            .gap_1()
            .when(column == Column::Size, |d| d.justify_end())
            .when(sorted, |d| d.bg(c.header_sorted))
            .hover(|s| s.bg(c.hover))
            .on_click(cx.listener(move |this, _, _, cx| this.sort_by(column, cx)))
            .child(column.title())
            .when(sorted, |d| d.child(div().text_color(c.dim_text).child(arrow)))
    }

    fn is_selected(&self, ix: usize, hit: &Hit) -> bool {
        match &self.marked {
            Some(m) => m.has(&hit.path),
            None => self.cursor == Some(ix),
        }
    }

    /// A row without its cells.
    pub fn render_row(&self, ix: usize, window: &Window, cx: &mut Context<Self>) -> Stateful<Div> {
        let hit = self.results.as_ref().and_then(|r| r.hit(ix));
        // named after the file, so that a tooltip goes when another file takes the row
        let id = hit.map_or(ix.into(), |hit| ElementId::from(hit.path.clone()));
        let row = div().id(id).border_b_0();
        let Some(hit) = hit else {
            return row; // its page is on the way
        };
        let c = theme::colors(cx);
        let marked = self.marked.as_ref().is_some_and(|m| m.has(&hit.path));
        let at_cursor = self.cursor == Some(ix);
        let path = SharedString::from(text::printable(&hit.path));
        let back = div().absolute().inset_0();
        let back = if self.is_selected(ix, hit) {
            // a menu over the results leaves them as they are
            back.bg(match (at_cursor, self.focus_handle(cx).is_focused(window)) {
                (true, false) => c.row_focused,
                (false, false) => c.row_selected,
                (true, true) => c.row_focused_dim,
                (false, true) => c.row_selected_dim,
            })
        } else {
            back.group_hover("row", |s| s.bg(c.row_hover))
        };

        row.group("row")
            // the focus is one thing and the selection another, so it shows on a selected row too
            .child(back.when(at_cursor, |d| d.border_1().border_dashed().border_color(c.text)))
            // the menu and a tooltip would lie over each other
            .when(self.menu.is_none() && self.recent.is_none(), |d| {
                d.tooltip(move |window, cx| path_tooltip(path.clone(), window, cx))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.leaves_name = this.renaming.is_some();
                    this.click_row(ix, e.modifiers, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    // the table has a menu and a frame of its own for this
                    cx.stop_propagation();
                    this.table.update(cx, |table, cx| table.set_right_clicked_row(None, cx));
                    // a right click on one of several selected files is for all of them
                    if marked {
                        this.cursor = Some(ix);
                    } else {
                        this.set_selected(Some(ix));
                    }
                    this.open_menu(e.position, window, cx);
                }),
            )
            .on_click(cx.listener(|this, e: &gpui_kit::ClickEvent, window, cx| {
                let single = theme::system(cx).single_click;
                // the click that ends a change of a name does only that
                let opens = if single {
                    e.click_count() == 1 && !this.leaves_name
                } else {
                    e.click_count() == 2
                };
                if opens && !e.modifiers().modified() {
                    this.run_on_selected(Command::Open, window, cx);
                }
            }))
    }

    pub fn render_cell(&self, ix: usize, column: Column, scale: f32, cx: &App) -> Option<Div> {
        let r = self.results.as_ref()?;
        let hit = r.hit(ix)?;
        let cell = div().size_full().px(px(8.)).flex().items_center();
        let part = || div().flex_1().min_w_0();
        let (name, dir) = text::split_path(&hit.path);
        let dates = self.dates.known.get(&hit.path).map(|(_, dates)| *dates).unwrap_or_default();
        let date = |seconds| {
            let twelve = cx.global::<Settings>().twelve_hours.unwrap_or(theme::system(cx).twelve_hours);
            text::date(seconds, twelve)
        };
        let content = match column {
            Column::Name => {
                let c = theme::colors(cx);
                let icon = icons::icon(&hit.path, hit.dir, theme::sizes(cx).wide(16.), scale, cx);
                let name = match self.renaming.as_ref().filter(|r| r.path == hit.path) {
                    Some(renaming) => part()
                        .h(px(theme::sizes(cx).high(ROW_H) - 4.))
                        .px(px(3.))
                        .bg(c.base)
                        .border_1()
                        .border_color(c.text)
                        // a click in it isn't one on the row
                        .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
                        .child(renaming.input.clone()),
                    None => {
                        let color = if self.is_selected(ix, hit) { c.match_selected } else { c.match_text };
                        let bold = HighlightStyle {
                            font_weight: Some(FontWeight::BOLD),
                            color: Some(color.into()),
                            // the colour is close to that of the other letters then, and not every font gets bold
                            underline: c.high_contrast.then(|| UnderlineStyle {
                                thickness: px(1.),
                                ..Default::default()
                            }),
                            ..Default::default()
                        };
                        let name = text::printable(name);
                        let marks: Vec<_> = text::highlights(&name, &r.terms).into_iter().map(|m| (m, bold)).collect();
                        part().truncate().child(StyledText::new(name).with_highlights(marks))
                    }
                };
                return Some(cell.gap(px(5.)).children(icon).child(name));
            }
            Column::Path => text::printable(dir),
            Column::Extension => match text::kind(&hit.path, hit.dir) {
                text::Kind::File(ext) => text::printable(&ext),
                text::Kind::Folder => String::new(),
            },
            Column::Type => text::type_name(&text::kind(&hit.path, hit.dir)),
            Column::Size => file_size(hit).map(text::size_kb).unwrap_or_default(),
            Column::Modified => date(hit.mtime),
            Column::Created => date(dates.created),
            Column::Accessed => date(dates.accessed),
        };
        Some(cell.child(part().truncate().when(column == Column::Size, |d| d.text_right()).child(content)))
    }

    fn render_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        // the window or the result may have shrunk
        let scroll = self.scroll(window, cx);
        let top = self.top.get().clamp(0., scroll.max());
        self.top.set(top);
        let first = top as usize;
        let last = ((top + scroll.height / scroll.row).ceil() as usize).min(scroll.total);
        self.fetch_visible(first, last, cx);
        self.fetch_dates(first, last, cx);
        self.update_table(first..last, window, cx);

        let c = theme::colors(cx);
        let table = self.table.read(cx);
        let sideways = table.horizontal_scroll_handle.clone();
        // the sorted column is tinted all the way down, also below the last row
        let widths = &table.delegate().widths;
        let sorted = self.columns.iter().position(|column| column == self.sort);
        let tint = sorted.map(|ix| {
            let left = sideways.offset().x + px(widths[..ix].iter().sum());
            div().absolute().top_0().bottom_0().left(left).w(px(widths[ix])).bg(c.sorted_column)
        });
        let bar = |bar: Scrollbar| {
            bar.viewport_from_layout().mode(ScrollbarMode::Always).styles(|styles| {
                styles
                    .track(|t| t.width(px(SCROLLBAR_W)).bg(c.sorted_column.into()))
                    .track_hover(|t| t.bg(c.sorted_column.into()))
                    .track_active(|t| t.bg(c.sorted_column.into()))
                    .thumb(|t| {
                        t.width(px(SCROLLBAR_W - 2. * THUMB_GAP))
                            .inset(px(THUMB_GAP))
                            .min_length(px(MIN_THUMB_H + 2. * THUMB_GAP))
                            .radius(px(3.))
                            .bg(Hsla::from(c.thumb))
                    })
                    .thumb_hover(|t| t.bg(Hsla::from(c.thumb)))
                    .thumb_active(|t| t.bg(Hsla::from(c.thumb_dragged)))
            })
        };

        div()
            // the keys for the results would take letters from a name
            .key_context(if self.renaming.is_some() { "Renaming" } else { "Results" })
            .flex_1()
            .min_h_0()
            .flex()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .overflow_hidden()
                            .bg(c.base)
                            .children(tint)
                            // before the table, so that it hears the wheel first
                            .child(Self::wheel_listener(cx))
                            .child(
                                DataTable::new(&self.table)
                                    .with_size(Size::Size(px(row_h(window, cx))))
                                    .header_row_height(px(theme::sizes(cx).high(HEADER_H)))
                                    .bordered(false)
                                    .scrollbar_visible(false, false)
                                    .scroll_bounce(false)
                                    .focus_ring(false)
                                    .accessibility_label("Results"),
                            ),
                    )
                    .when(self.too_wide(window, cx), |d| {
                        let bar = bar(Scrollbar::horizontal(&sideways).id("sideways"));
                        d.child(div().relative().flex_none().h(px(SCROLLBAR_W)).bg(c.sorted_column).child(bar))
                    }),
            )
            .child(
                div()
                    .flex_none()
                    .w(px(SCROLLBAR_W))
                    .flex()
                    .flex_col()
                    .child(div().flex_none().h(px(theme::sizes(cx).high(HEADER_H))).border_b_1().border_color(c.border))
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .bg(c.sorted_column)
                            .capture_any_mouse_down(cx.listener(|this, _, window, cx| {
                                this.cancel_rename(window, cx);
                                this.list.focus(window, cx);
                            }))
                            .child(bar(Scrollbar::vertical(&scroll).id("scrollbar"))),
                    )
                    .when(self.too_wide(window, cx), |d| d.child(div().flex_none().h(px(SCROLLBAR_W)).bg(c.sorted_column))),
            )
    }

    /// Only for several: that a row is selected can be seen.
    fn selected_label(&self) -> Option<String> {
        let count = self.marked.as_ref()?.paths.len();
        (count > 1).then(|| format!("{} items selected", text::thousands(count as u64)))
    }

    /// The size of what is selected, or else of all results.
    fn bytes(&self) -> Option<u64> {
        match (&self.marked, self.cursor) {
            (Some(m), _) if !m.paths.is_empty() => m.bytes,
            (None, Some(_)) => file_size(self.cursor_hit()?),
            _ => Some(self.results.as_ref()?.bytes).filter(|b| *b > 0),
        }
    }

    fn render_status(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme::colors(cx);
        let count = self
            .results
            .as_ref()
            .map(|r| format!("{} {}", text::thousands(r.total as u64), if r.total == 1 { "item" } else { "items" }));
        let error = self.error.as_ref().map(|e| match e {
            Error::Down => "The search service isn't running. Trying again…".to_string(),
            Error::Indexing => "The search service is still building its index…".to_string(),
            // regex errors span lines; the last one says what is wrong
            Error::Query(e) => text::printable(e.lines().last().unwrap_or_default().trim()),
        });
        let error = error.or_else(|| self.notice.as_deref().map(text::printable));
        // at the right, with a line before each
        let part = |id: &'static str| div().id(id).h_full().px(px(8.)).flex().items_center().border_l_1().border_color(c.border);
        // a double click turns it off, as in Everything
        let on = |how| {
            let text = match how {
                Match::Case => "CASE",
                Match::Diacritics => "DIACRITICS",
                Match::Path => "PATH",
                Match::WholeWords => "WHOLE WORDS",
                Match::Regex => "REGEX",
            };
            part(text).child(text).on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                if e.click_count() == 2 {
                    this.toggle(how, window, cx);
                }
            }))
        };
        let parts = div()
            .ml_auto()
            .h_full()
            .flex_none()
            .flex()
            .children(self.bytes().map(|b| part("size").child(text::size_short(b))))
            .children(Match::ALL.into_iter().filter(|m| m.is_on(self.matching)).map(on))
            .children(self.progress.get().filter(|_| self.searching).map(|done| {
                let bar = div().w(px(120.)).h(px(14.)).border_1().border_color(c.border).bg(c.base);
                part("progress").child(bar.child(div().h_full().w(relative(done)).bg(c.progress)))
            }));
        div()
            .h(px(theme::sizes(cx).high(STATUS_H)))
            .flex_none()
            .flex()
            .items_center()
            .gap_4()
            .pl(px(8.))
            .border_t_1()
            .border_color(c.border)
            .children(count)
            .children(self.selected_label())
            .children(error.map(|e| div().flex_1().min_w_0().truncate().text_color(c.error_text).child(e)))
            .children(
                self.undone
                    .as_deref()
                    .filter(|_| self.notice.is_none())
                    .map(|u| div().flex_1().min_w_0().truncate().text_color(c.dim_text).child(text::printable(u))),
            )
            .when(self.cleared, |d| d.child(div().text_color(c.dim_text).child("Search history cleared")))
            .when(self.searching, |d| d.child(div().text_color(c.dim_text).child("Searching…")))
            .child(parts)
    }

    /// In every window, because the theme is the same in all of them.
    fn toggle_corrections(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let correct = !theme::chosen(cx).correct;
        theme::change(|c| c.correct = correct, cx);
        cx.global_mut::<Settings>().set_correct_colors(correct);
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.clear(window, cx));
        self.focus_handle(cx).focus(window, cx);
    }
}

/// The name of a file, or how many they are.
fn some_files(paths: &[PathBuf]) -> String {
    match paths {
        [path] => format!("\"{}\"", path.file_name().unwrap_or_default().to_string_lossy()),
        _ => format!("{} items", text::thousands(paths.len() as u64)),
    }
}

const NO_FOLDER: &str = "Select a folder to paste into";

const CHANGED: &str = "The results have changed. Search again with F5";

/// The files in these rows of the results on screen. The daemon keeps those on this connection, so
/// the rows are the same, which they may not be in a new search.
fn hits_at(conn: &Mutex<Conn>, req: &Request, rows: Range<usize>, total: usize) -> Result<Vec<Hit>, String> {
    let req = Request {
        offset: rows.start,
        limit: Some(rows.len()),
        more: true,
        ..req.clone()
    };
    match conn.lock().unwrap().ask(&req, &Progress::default()) {
        Ok(resp) if resp.total == total => Ok(resp.hits),
        Ok(_) => Err(CHANGED.into()),
        Err(_) => Err("The search service didn't answer".into()),
    }
}

/// The complete path of the file under the mouse.
fn path_tooltip(path: SharedString, window: &mut Window, cx: &mut App) -> AnyView {
    // GPUI puts the corner at the mouse, and keeps all of this inside the window. The margin makes
    // room for the pointer, and for the shadow of Grackle's own frame.
    let width = window.viewport_size().width - px(2. * TOOLTIP_GAP);
    let sizes = theme::sizes(cx);
    Tooltip::new(path)
        .m(px(TOOLTIP_GAP))
        .max_w(width)
        .text_size(px(sizes.text))
        .line_height(px(sizes.line()))
        .build(window, cx)
}

/// What a dialog of another program needs to stay on top of `window`.
fn raw_handles(window: &Window) -> Option<(RawWindowHandle, RawDisplayHandle)> {
    let display = window.display_handle().ok()?.as_raw();
    Some((HasWindowHandle::window_handle(window).ok()?.as_raw(), display))
}

fn title(query: &str) -> String {
    if query.is_empty() {
        "Grackle".to_string()
    } else {
        format!("{query} - Grackle")
    }
}

/// The height of a row, in whole pixels of the screen. Otherwise, at a scale such as 125%, there would be
/// an unpainted line between some rows.
fn row_h(window: &Window, cx: &App) -> f32 {
    window.pixel_snap(px(theme::sizes(cx).high(ROW_H))).into()
}

impl Focusable for SearchView {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.focus_handle(cx)
    }
}

impl Render for SearchView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let WindowBounds::Windowed(bounds) = window.window_bounds() {
            self.bounds = Some(bounds);
        }
        let title = title(&self.input.read(cx).text(cx)).into();
        let content = div()
            .key_context("Grackle")
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &SwitchFocus, w, cx| this.switch_focus(w, cx)))
            .on_action(cx.listener(|this, _: &FocusEntry, w, cx| this.focus_entry(w, cx)))
            .on_action(cx.listener(|this, _: &Search, w, cx| this.enter(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleRecent, w, cx| this.toggle_recent(w, cx)))
            .on_action(cx.listener(|this, _: &SuggestRecent, w, cx| this.suggest_recent(w, cx)))
            .on_action(cx.listener(|this, go: &Go, w, cx| this.go(*go, w, cx)))
            .on_action(cx.listener(|this, _: &ToggleRow, _, cx| this.toggle_row(cx)))
            .on_action(cx.listener(|this, _: &NextSelected, w, cx| this.find_marked(true, w, cx)))
            .on_action(cx.listener(|this, _: &PreviousSelected, w, cx| this.find_marked(false, w, cx)))
            .on_action(cx.listener(|this, _: &Refresh, _, cx| this.refresh(cx)))
            .on_action(|_: &Fullscreen, w, _| w.toggle_fullscreen())
            .on_action(|_: &ShowPreferences, window, cx| preferences::open(window, cx))
            .on_action(cx.listener(|this, _: &ToggleHidden, w, cx| this.toggle_hidden(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleCorrections, w, cx| this.toggle_corrections(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleCase, w, cx| this.toggle(Match::Case, w, cx)))
            .on_action(cx.listener(|this, _: &ToggleRegex, w, cx| this.toggle(Match::Regex, w, cx)))
            .on_action(cx.listener(|this, _: &ToggleDiacritics, w, cx| this.toggle(Match::Diacritics, w, cx)))
            .on_action(cx.listener(|this, _: &TogglePath, w, cx| this.toggle(Match::Path, w, cx)))
            .on_action(cx.listener(|this, _: &ToggleWholeWords, w, cx| this.toggle(Match::WholeWords, w, cx)))
            .on_action(|_: &NewWindow, _, cx| crate::open_another_window(cx))
            .on_action(|_: &CloseWindow, w, _| w.remove_window())
            .on_action(cx.listener(|this, _: &Open, w, cx| this.run_on_selected(Command::Open, w, cx)))
            .on_action(cx.listener(|this, Run(command), w, cx| this.run_on_selected(command.clone(), w, cx)))
            .on_action(cx.listener(|this, _: &OpenMenu, w, cx| this.open_menu_with_key(w, cx)))
            .on_action(cx.listener(|this, _: &Escape, w, cx| {
                if this.recent.is_some() {
                    this.close_recent(cx);
                } else if cx.global::<Settings>().esc_closes {
                    w.remove_window();
                } else {
                    this.clear(w, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Undo, _, cx| this.undo(Direction::Undo, cx)))
            .on_action(cx.listener(|this, _: &Redo, _, cx| this.undo(Direction::Redo, cx)))
            .on_action(cx.listener(|this, _: &FinishRename, w, cx| this.finish_rename(w, cx)))
            .on_action(cx.listener(|this, _: &CancelRename, w, cx| this.cancel_rename(w, cx)))
            .on_action(|_: &Quit, _, cx| cx.quit())
            .child(self.render_search(cx))
            .child(self.render_list(window, cx))
            .child(self.render_status(cx));
        // under a popup, this window still gets its own clicks: they only close the menu
        let menu = self.menu.as_ref().map(|opened| match opened.place {
            MenuPlace::InWindow => opened.menu.clone().into_any_element(),
            _ => div()
                .absolute()
                .inset_0()
                .occlude()
                .on_any_mouse_down(cx.listener(|this, _, w, cx| this.close_menu(w, cx)))
                .into_any_element(),
        });
        theme::text(div(), cx)
            .size_full()
            .relative()
            .child(frame::frame(content, title, window, cx))
            .children(menu.map(|m| frame::over(m, window)))
            .children(self.render_recent(window, cx).map(|r| frame::over(r, window)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::TempFile;
    use gpui_kit::base::Root;
    use gpui_kit::{TestAppContext, VisualTestContext, point, size};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;
    use std::sync::Once;

    const TOTAL: usize = 2_400_256;

    fn fake_daemon() {
        static STARTED: Once = Once::new();
        STARTED.call_once(|| start_fake_daemon(TOTAL));
    }

    /// Answers like the daemon: `total` files called `<query>-<index>`, a query error for "size:>lots".
    fn start_fake_daemon(total: usize) {
        let path = std::env::temp_dir().join(format!("grackle-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        // only the tests that call this read the environment
        unsafe {
            std::env::set_var("GRACKLE_SOCK", &path);
            // no scripts of the user's in the menu
            std::env::set_var("XDG_DATA_HOME", "/nonexistent");
        }
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut w = stream.unwrap();
                std::thread::spawn(move || {
                    for line in BufReader::new(w.try_clone().unwrap()).lines().map_while(Result::ok) {
                        let req: Request = serde_json::from_str(&line).unwrap();
                        let mut resp = Response {
                            match_case: req.match_case,
                            match_regex: req.match_regex,
                            match_diacritics: req.match_diacritics,
                            match_path: req.match_path,
                            match_whole_words: req.match_whole_words,
                            skip_hidden: req.skip_hidden,
                            ..Default::default()
                        };
                        if req.q == "size:>lots" {
                            resp.error = Some("bad size: >lots".into());
                        } else {
                            // a search for "few" has three
                            let (total, name) = if req.q.contains("few") { (3, "few") } else { (total, &*req.q) };
                            resp.total = total;
                            let end = total.min(req.offset + req.limit.unwrap());
                            resp.hits = (req.offset..end)
                                .map(|i| Hit {
                                    path: format!("/d/{name}-{i}"),
                                    size: 1,
                                    mtime: 1,
                                    dir: false,
                                })
                                .collect();
                        }
                        let _ = writeln!(w, "{}", serde_json::to_string(&resp).unwrap());
                    }
                });
            }
        });
    }

    fn set_up(store: Store, cx: &mut TestAppContext) {
        fake_daemon();
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
            assert!(!Settings::default().search_history_enabled);
            cx.set_global(Settings::default());
            cx.global_mut::<Settings>().search_history_enabled = true; // for the tests of it
            cx.set_global(History::default());
            cx.set_global(store);
            crate::input::bind_keys(cx);
            crate::menu::bind_keys(cx);
            bind_keys(cx);
        });
    }

    /// A window as main.rs opens it.
    fn open_view(query: String, cx: &mut TestAppContext) -> (Entity<SearchView>, &mut VisualTestContext) {
        let mut view = None;
        let (_, cx) = cx.add_window_view(|window, cx| {
            let opened = cx.new(|cx| SearchView::new(query, window, cx));
            view = Some(opened.clone());
            Root::new(opened, window, cx)
        });
        (view.unwrap(), cx)
    }

    #[gpui_kit::test]
    fn history(cx: &mut TestAppContext) {
        let file = TempFile::new("view");
        let mut store = file.store();
        store.record("older");
        store.record("old");
        set_up(store, cx);
        let (view, cx) = open_view(String::new(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();

        let saved = || file.store().history().to_vec();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.input.read(cx).text(cx).to_string());
        let row = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.cursor);
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
        };

        cx.update(|window, _| window.activate_window());

        // typing and emptying the entry save nothing
        let searches = file.0.with_file_name("history");
        let before = std::fs::read(&searches).unwrap();
        cx.simulate_input("rep");
        cx.run_until_parked();
        keys("ctrl-a backspace", cx);
        cx.simulate_input("report");
        cx.run_until_parked();
        assert_eq!(std::fs::read(&searches).unwrap(), before);

        // Enter saves, and goes to the first result; so do the arrows
        keys("enter", cx);
        assert_eq!((saved(), row(cx)), (vec!["report".into(), "old".into(), "older".into()], Some(0)));
        keys("tab", cx);
        cx.simulate_input("reports");
        keys("down", cx);
        assert_eq!((saved()[0].as_str(), row(cx), text(cx).as_str()), ("reports", Some(0), "reports"));
        keys("tab", cx);

        // the entry loses the focus, to the results or to another window
        keys("tab", cx);
        assert_eq!(saved()[0], "reports");
        keys("tab", cx);
        cx.simulate_input("other");
        cx.run_until_parked();
        assert_eq!((text(cx).as_str(), saved()[0].as_str()), ("other", "reports"));
        cx.deactivate_window();
        assert_eq!(saved()[0], "other");

        // clearing empties the file, and what is in the entry doesn't come back
        view.update(cx, |v, cx| v.clear_history(cx));
        keys("enter", cx);
        assert_eq!(saved(), [""; 0]);

        // switched off, nothing is saved
        cx.update(|_, cx| {
            cx.global_mut::<Store>().record("kept");
            cx.global_mut::<Settings>().search_history_enabled = false;
        });
        keys("ctrl-l", cx);
        cx.simulate_input("private");
        keys("enter", cx);
        assert_eq!((text(cx).as_str(), saved()), ("private", vec!["kept".to_string()]));

        // closing saves the search and the size
        cx.update(|_, cx| cx.global_mut::<Settings>().search_history_enabled = true);
        keys("tab", cx);
        cx.simulate_input(" last ");
        keys("escape", cx);
        drop(view); // Grackle itself has no other hold on it
        cx.cx.update(|cx| assert_eq!(cx.windows(), []));
        assert_eq!(saved(), ["last", "kept"]);
        assert_eq!((file.store().state().width, file.store().state().height), (900., 600.));
    }

    #[gpui_kit::test]
    fn recent_searches(cx: &mut TestAppContext) {
        let file = TempFile::new("recent");
        let mut store = file.store();
        for query in ["third", "content:second", "first"] {
            store.record(query);
        }
        set_up(store, cx);
        let (view, cx) = open_view(String::new(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();

        let saved = || file.store().history().to_vec();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.input.read(cx).text(cx).to_string());
        // whether the list is open, and its active row
        let open = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.recent.as_ref().map(|r| r.active));
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
        };
        let click = |x, y, cx: &mut VisualTestContext| {
            cx.simulate_click(point(px(x), px(y)), Default::default());
            cx.run_until_parked();
        };
        let button = (848., 19.);

        // the button opens and closes the list, and gives the entry the focus
        keys("tab", cx);
        click(button.0, button.1, cx);
        assert_eq!(open(cx), Some(None));
        view.update_in(cx, |v, window, cx| assert!(v.focus_handle(cx).is_focused(window)));
        click(button.0, button.1, cx);
        assert_eq!(open(cx), None);

        // a click on a row searches for it at once, also for contents, and puts it first
        click(button.0, button.1, cx);
        click(200., 33. + 1. + 27. * 1.5, cx);
        assert_eq!((open(cx), text(cx).as_str()), (None, "content:second"));
        view.read_with(cx, |v, _| assert_eq!(v.results.as_ref().unwrap().req.q, "content:second"));
        assert_eq!(saved(), ["content:second", "first", "third"]);

        // so does Enter on a row; the arrows go round and leave the entry alone
        keys("alt-down up", cx);
        assert_eq!((open(cx), text(cx).as_str()), (Some(Some(2)), "content:second"));
        keys("down down", cx);
        assert_eq!(open(cx), Some(Some(1)));
        keys("enter", cx);
        assert_eq!((open(cx), text(cx).as_str()), (None, "first"));
        assert_eq!(saved(), ["first", "content:second", "third"]);

        // Escape, typing, Tab and a press elsewhere close only the list
        keys("alt-down down escape", cx);
        assert_eq!((open(cx), text(cx).as_str(), cx.windows().len()), (None, "first", 1));
        keys("alt-down", cx);
        cx.simulate_input("s");
        cx.run_until_parked();
        assert_eq!((open(cx), text(cx).as_str()), (None, "firsts"));
        keys("alt-down tab", cx);
        assert_eq!(open(cx), None);
        view.update_in(cx, |v, window, _| {
            assert!(v.list.is_focused(window));
            v.set_selected(None);
        });
        click(button.0, button.1, cx);
        click(200., 400., cx);
        assert_eq!(open(cx), None);
        view.read_with(cx, |v, _| assert_eq!(v.cursor, None));

        // Enter without a row is for what is in the entry
        keys("ctrl-l alt-down enter", cx);
        assert_eq!((open(cx), text(cx).as_str()), (None, "firsts"));
        view.update_in(cx, |v, window, _| assert!(v.list.is_focused(window)));

        // Ctrl+Space lists only those with the typed text in them
        keys("ctrl-l", cx);
        cx.simulate_input("SECOND");
        keys("ctrl-space down", cx);
        view.read_with(cx, |v, _| assert_eq!(v.recent.as_ref().unwrap().list, ["content:second"]));
        keys("enter", cx);
        assert_eq!((open(cx), text(cx).as_str()), (None, "content:second"));
        keys("ctrl-space", cx);
        assert_eq!(open(cx), None, "nothing to suggest");

        // in a low window the list scrolls
        cx.simulate_resize(size(px(900.), px(100.)));
        keys("ctrl-l alt-down up", cx);
        click(200., 100. - 4. - 1. - 13., cx);
        assert_eq!(text(cx), "third");

        // there is nothing to open without a history
        keys("alt-down", cx);
        view.update(cx, |v, cx| v.clear_history(cx));
        cx.run_until_parked();
        assert_eq!(open(cx), None);
        keys("alt-down", cx);
        assert_eq!(open(cx), None);
        cx.update(|_, cx| {
            cx.global_mut::<Store>().record("kept");
            cx.global_mut::<Settings>().search_history_enabled = false;
        });
        keys("alt-down", cx);
        assert_eq!(open(cx), None);
    }

    #[gpui_kit::test]
    fn search_scroll_and_errors(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view(String::new(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();

        let selected = |view: &Entity<SearchView>, cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| v.results.as_ref().and_then(|r| r.hit(v.cursor?)).map(|h| h.path.clone()))
        };

        // every keystroke searches
        cx.simulate_input("år");
        cx.run_until_parked();
        assert_eq!(selected(&view, cx), None);
        cx.simulate_keystrokes("down");
        assert_eq!(selected(&view, cx).unwrap(), "/d/år-0");
        cx.simulate_keystrokes("up down");
        assert_eq!(selected(&view, cx).unwrap(), "/d/år-1");

        // Tab goes back and forth, and keeps the selected row. Typing is only for the entry, and
        // replaces the search after Tab
        let focus = |cx: &mut VisualTestContext| view.update_in(cx, |v, window, cx| (v.focus_handle(cx).is_focused(window), v.list.is_focused(window)));
        assert_eq!(focus(cx), (false, true));
        cx.simulate_input("x");
        cx.simulate_keystrokes("tab");
        assert_eq!((focus(cx), selected(&view, cx).unwrap().as_str()), ((true, false), "/d/år-1"));
        cx.simulate_keystrokes("shift-tab");
        assert_eq!((focus(cx), selected(&view, cx).unwrap().as_str()), ((false, true), "/d/år-1"));
        cx.simulate_keystrokes("tab");
        cx.simulate_input("år");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), "år"));

        // a click focuses what is clicked
        cx.simulate_click(point(px(200.), px(68. + 30.)), Default::default());
        assert_eq!((focus(cx), selected(&view, cx).unwrap().as_str()), ((false, true), "/d/år-1"));
        cx.simulate_click(point(px(200.), px(19.)), Default::default());
        assert_eq!(focus(cx), (true, false));
        // and selects the text of the entry, but only the click that focuses it
        cx.simulate_input("å");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), "å"));
        cx.simulate_click(point(px(200.), px(19.)), Default::default());
        cx.simulate_input("r");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), "år"));
        cx.simulate_keystrokes("tab");

        // the far end of a huge list: its page is fetched, and the last row is in view
        cx.simulate_keystrokes("ctrl-end");
        cx.run_until_parked();
        assert_eq!(selected(&view, cx).unwrap(), format!("/d/år-{}", TOTAL - 1));
        view.read_with(cx, |v, _| assert!((v.top.get() + (600. - 96.) / 25. - TOTAL as f64).abs() < 1e-6));

        // the wheel scrolls by exactly what it says, also down here
        let end = view.read_with(cx, |v, _| v.top.get());
        for pixels in [25., 1.] {
            cx.simulate_event(ScrollEvent {
                position: point(px(200.), px(300.)),
                delta: gpui_kit::ScrollDelta::Pixels(point(px(0.), px(pixels))),
                ..Default::default()
            });
        }
        view.read_with(cx, |v, _| assert!((end - v.top.get() - 26. / 25.).abs() < 1e-6));

        // dragging the scrollbar to the middle shows the middle
        cx.simulate_mouse_down(point(px(893.), px(560.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(px(893.), px(68. + 252.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_up(point(px(893.), px(320.)), MouseButton::Left, Default::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!((v.top.get() / TOTAL as f64 - 0.5).abs() < 0.05, "{}", v.top.get());
            assert!(v.results.as_ref().unwrap().hit(v.top.get() as usize + 5).is_some());
        });

        // the drag goes on outside the window, on every side, until the button is released there
        let top = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.top.get() / (TOTAL as f64 - (600. - 96.) / 25.));
        cx.simulate_mouse_down(point(px(893.), px(320.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(px(2000.), px(68. + 126.)), MouseButton::Left, Default::default());
        assert!((top(cx) - 0.25).abs() < 0.05, "{}", top(cx));
        cx.simulate_mouse_move(point(px(-300.), px(68. + 378.)), MouseButton::Left, Default::default());
        assert!((top(cx) - 0.75).abs() < 0.05, "{}", top(cx));
        cx.simulate_mouse_move(point(px(893.), px(-200.)), MouseButton::Left, Default::default());
        assert_eq!(top(cx), 0.);
        cx.simulate_mouse_move(point(px(893.), px(900.)), MouseButton::Left, Default::default());
        assert_eq!(top(cx), 1.);
        cx.simulate_mouse_up(point(px(893.), px(900.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(px(893.), px(320.)), None, Default::default());
        assert_eq!(top(cx), 1.);
        cx.run_until_parked();

        // a new query starts from the top; a broken one keeps the old results
        cx.simulate_keystrokes("tab end backspace");
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((v.top.get(), v.results.as_ref().unwrap().req.q.as_str()), (0., "å")));
        cx.simulate_keystrokes("ctrl-a");
        cx.simulate_input("size:>lot");
        cx.run_until_parked();
        cx.simulate_input("s");
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.error, Some(Error::Query("bad size: >lots".into())));
            assert_eq!(v.results.as_ref().unwrap().req.q, "size:>lot");
        });

        // a content search waits for a pause in the typing, unless Enter is pressed
        let shown = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.results.as_ref().unwrap().req.q.clone());
        cx.simulate_keystrokes("tab tab");
        cx.simulate_input("content:abc");
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "size:>lot");
        view.read_with(cx, |v, _| assert_eq!((v.phase, v.cursor), (Phase::Waiting { keep: false }, None)));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(
            (shown(&view, cx).as_str(), selected(&view, cx).unwrap().as_str()),
            ("content:abc", "/d/content:abc-0")
        );
        assert_eq!(focus(cx), (false, true));
        cx.simulate_keystrokes("tab end");
        cx.simulate_input("d");
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "content:abc");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "content:abcd");

        // F5 and Ctrl+R repeat the search and leave the row; Enter goes to the results, and there it doesn't search
        let ran_at = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.results.as_ref().unwrap().at);
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("down down f5");
        cx.run_until_parked();
        assert_ne!(ran_at(&view, cx), before);
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("ctrl-r");
        cx.run_until_parked();
        assert_ne!(ran_at(&view, cx), before);
        view.read_with(cx, |v, _| assert_eq!(v.cursor, Some(1)));
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("tab enter enter");
        cx.run_until_parked();
        assert_eq!(ran_at(&view, cx), before);
        view.read_with(cx, |v, _| assert_eq!((v.phase, v.cursor), (Phase::Idle, Some(0))));

        // typing on while an Enter waits for its answer
        cx.simulate_keystrokes("tab");
        cx.simulate_input("content:x");
        view.update_in(cx, |v, window, cx| {
            v.enter(window, cx);
            assert!(v.go_on);
            v.input.update(cx, |i, cx| i.set_text("content:xy", window, cx));
        });
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!((shown(&view, cx).as_str(), focus(cx)), ("content:xy", (true, false)));

        // the clear button empties the entry and lists everything again
        cx.simulate_click(point(px(822.), px(19.)), Default::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((v.error.clone(), v.results.as_ref().unwrap().req.q.as_str()), (None, "")));

        // a right click opens the menu on that row, in a popup with the keyboard
        let menu = |view: &Entity<SearchView>, cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| {
                v.menu.as_ref().map(|m| match &m.target {
                    Target::File { path, .. } => path.clone(),
                    Target::Entry => "entry".into(),
                    Target::Columns { .. } => "columns".into(),
                    Target::Window { .. } => "window".into(),
                })
            })
        };
        let right_click = |cx: &mut VisualTestContext, y| {
            cx.simulate_mouse_down(point(px(200.), px(y)), MouseButton::Right, Default::default());
            cx.simulate_mouse_up(point(px(200.), px(y)), MouseButton::Right, Default::default());
            cx.run_until_parked();
        };
        let popup = |view: &Entity<SearchView>, cx: &mut VisualTestContext| {
            let place = view.read_with(cx, |v, _| match v.menu.as_ref()?.place {
                MenuPlace::Popup(w) => Some(w),
                _ => None,
            });
            VisualTestContext::from_window(place.expect("no popup").into(), cx)
        };
        right_click(cx, 68. + 60.);
        assert_eq!((menu(&view, cx).unwrap(), selected(&view, cx).unwrap()), ("/d/-2".into(), "/d/-2".into()));
        popup(&view, cx).simulate_keystrokes("down down down down down enter"); // Copy
        cx.run_until_parked();
        assert_eq!((menu(&view, cx), cx.windows().len()), (None, 1));
        view.read_with(cx, |v, _| assert_eq!(v.notice.as_deref(), Some("The file is no longer there")));

        // the keys of a menu item work without the menu, but only in the results
        view.update(cx, |v, _| v.notice = None);
        cx.simulate_keystrokes("ctrl-c");
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.notice.as_deref(), Some("The file is no longer there")));
        cx.simulate_keystrokes("delete");
        assert_eq!(selected(&view, cx), None);
        cx.run_until_parked();
        cx.simulate_keystrokes("tab");
        cx.simulate_input("ab");
        cx.run_until_parked();
        cx.simulate_keystrokes("tab tab home delete");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(cx), v.notice.as_ref()), ("b".into(), None)));
        cx.simulate_keystrokes("tab tab end delete ctrl-x alt-enter");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(cx), v.notice.as_ref()), ("b".into(), None)));
        assert!(selected(&view, cx).is_some());
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();

        // a submenu opens and closes with the arrows, in a popup of its own
        right_click(cx, 68. + 60.);
        popup(&view, cx).simulate_keystrokes("down down right");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 3);
        popup(&view, cx).simulate_keystrokes("left");
        cx.run_until_parked();
        assert_eq!((menu(&view, cx).unwrap(), cx.windows().len()), ("/d/-2".into(), 2));
        popup(&view, cx).simulate_keystrokes("enter escape");
        cx.run_until_parked();
        assert_eq!((menu(&view, cx), cx.windows().len()), (None, 1));

        // Escape or a click in the window closes only the menu
        right_click(cx, 68. + 60.);
        popup(&view, cx).simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!((menu(&view, cx), cx.windows().len()), (None, 1));
        cx.simulate_keystrokes("shift-f10");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        cx.simulate_click(point(px(800.), px(80.)), Default::default());
        cx.run_until_parked();
        assert_eq!((menu(&view, cx), selected(&view, cx).unwrap(), cx.windows().len()), (None, "/d/-2".into(), 1));

        // the desktop can close the popup too
        right_click(cx, 68. + 60.);
        popup(&view, cx).update(|window, _| window.remove_window());
        cx.run_until_parked();
        assert_eq!(menu(&view, cx), None);

        // without popups the menu is in the window
        right_click(cx, 68. + 60.);
        popup(&view, cx).update(|window, _| window.remove_window());
        view.update_in(cx, |v, window, cx| {
            v.cursor = Some(2);
            v.open_menu(point(px(200.), px(100.)), window, cx);
            let id = v.menu.as_ref().unwrap().menu.entity_id();
            v.finish_open_menu(id, Err(PopupNotSupportedError.into()), window, cx);
        });
        cx.run_until_parked();
        assert!(menu(&view, cx).is_some());
        cx.simulate_keystrokes("up escape");
        assert_eq!((menu(&view, cx), cx.windows().len()), (None, 1));
        assert_eq!(focus(cx), (false, true), "the menu gives the focus back");
        cx.simulate_keystrokes("tab");
        cx.simulate_input("z");
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(cx), v.notice.as_ref()), ("".into(), None)));

        // all of one type are selected, too many are not, and the next click selects one again
        let marked = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.marked.as_ref().map(|m| m.paths.len()));
        cx.simulate_click(point(px(200.), px(68. + 60.)), Default::default());
        view.update_in(cx, |v, window, cx| v.select_type("/d/-2", window, cx));
        cx.run_until_parked();
        assert_eq!(marked(&view, cx), None);
        view.read_with(cx, |v, _| assert!(v.notice.as_ref().unwrap().contains("too many")));
        cx.simulate_keystrokes("tab");
        cx.simulate_input("few");
        cx.run_until_parked();
        cx.simulate_keystrokes("tab");
        view.update_in(cx, |v, window, cx| v.select_type("/d/few-0", window, cx));
        cx.run_until_parked();
        assert_eq!(marked(&view, cx), Some(3));

        // Ctrl+A selects all results, or none if they are too many; in the entry it selects the text
        cx.simulate_keystrokes("home");
        assert_eq!(marked(&view, cx), None);
        cx.simulate_keystrokes("ctrl-a");
        cx.run_until_parked();
        assert_eq!((marked(&view, cx), selected(&view, cx).unwrap()), (Some(3), "/d/few-0".into()));
        // a command that comes before the answer waits for it
        view.update_in(cx, |v, window, cx| {
            v.set_selected(None);
            v.notice = None;
            v.run_on_selected(Command::SelectAll, window, cx);
            v.run_on_selected(Command::Copy, window, cx);
            assert_eq!((&v.queued, v.marked.is_none()), (&Some(Command::Copy), true));
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!((v.queued.as_ref(), v.notice.as_deref()), (None, Some("The file is no longer there")))
        });
        assert_eq!((marked(&view, cx), selected(&view, cx).unwrap()), (Some(3), "/d/few-0".into()));
        cx.simulate_keystrokes("home tab ctrl-a");
        cx.run_until_parked();
        assert_eq!(marked(&view, cx), None);
        cx.simulate_keystrokes("tab");
        view.update(cx, |v, _| (v.notice, v.results.as_mut().unwrap().total) = (None, MAX_MARKED + 1));
        cx.simulate_keystrokes("ctrl-a");
        cx.run_until_parked();
        assert_eq!(marked(&view, cx), None);
        view.read_with(cx, |v, _| assert!(v.notice.as_ref().unwrap().contains("too many")));
        view.update(cx, |v, _| (v.notice, v.results.as_mut().unwrap().total) = (None, 3));
        cx.simulate_keystrokes("ctrl-a");
        cx.run_until_parked();
        right_click(cx, 68. + 30.);
        assert_eq!((marked(&view, cx), selected(&view, cx).unwrap()), (Some(3), "/d/few-1".into()));
        popup(&view, cx).simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.simulate_click(point(px(200.), px(68. + 60.)), Default::default());
        assert_eq!(marked(&view, cx), None);
        cx.simulate_keystrokes("tab backspace");
        cx.run_until_parked();

        // with Grackle's own frame, the mouse still hits the row it points at and the last row fits
        cx.simulate_window_decorations_change(cx.window_handle(), gpui_kit::Decorations::Client { tiling: Default::default() });
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.simulate_click(point(px(200.), px(21. + 46. + 68. + 30.)), Default::default());
        assert_eq!(selected(&view, cx).unwrap(), "/d/-1");
        cx.simulate_keystrokes("ctrl-end");
        view.read_with(cx, |v, _| assert!((v.top.get() + (600. - 96. - 46. - 42.) / 25. - TOTAL as f64).abs() < 1e-6));

        // Escape clears the entry or closes the window, as set
        cx.simulate_keystrokes("tab");
        cx.simulate_input("x");
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = false);
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), ""));
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = true);
        cx.simulate_keystrokes("escape");
        cx.cx.update(|cx| assert_eq!(cx.windows(), []));
    }

    #[test]
    fn selected_size() {
        let hit = |path: &str, size, dir| Hit {
            path: path.into(),
            size,
            mtime: 0,
            dir,
        };
        let (a, b, empty, folder) = (hit("/a", 5, false), hit("/b", 7, false), hit("/e", 0, false), hit("/f", 4096, true));
        let mut m = Marked::default();
        m.add([&folder]);
        assert_eq!(m.bytes, None);
        m.add([&empty]);
        assert_eq!(m.bytes, Some(0));
        m.add([&a, &b, &a]);
        assert_eq!((m.bytes, m.paths.len()), (Some(12), 4));
        m.toggle(&a);
        assert_eq!(m.bytes, Some(7));
        m.toggle(&b);
        m.toggle(&empty);
        assert_eq!((m.bytes, m.paths.len()), (None, 1));
    }

    /// The selection as the results show it: rows, of those on screen, and the cursor.
    #[gpui_kit::test]
    fn selecting(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view("a".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        let state = |cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| {
                let row = |p: &String| p.rsplit('-').next().unwrap().parse::<usize>().unwrap();
                let rows = match &v.marked {
                    Some(m) => m.paths.iter().map(row).collect::<Vec<_>>(),
                    None => v.cursor.into_iter().collect(),
                };
                (rows, v.cursor.unwrap())
            })
        };
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            state(cx)
        };

        // Shift selects from where it began, in both directions, also from the entry
        assert_eq!(keys("shift-down", cx), (vec![0], 0));
        assert_eq!(keys("down down shift-down shift-down", cx), (vec![2, 3, 4], 4));
        assert_eq!(keys("shift-up shift-up shift-up", cx), (vec![1, 2], 1));
        assert_eq!(keys("shift-home", cx), (vec![0, 1, 2], 0));

        // Ctrl only moves, Ctrl+Space and Space select there, or no longer
        assert_eq!(keys("ctrl-down ctrl-down ctrl-down ctrl-down", cx), (vec![0, 1, 2], 4));
        assert_eq!(keys("ctrl-space", cx), (vec![0, 1, 2, 4], 4));
        assert_eq!(keys("space", cx), (vec![0, 1, 2], 4));
        assert_eq!(keys("space", cx), (vec![0, 1, 2, 4], 4));
        assert_eq!(keys("ctrl-up ctrl-up ctrl-up ctrl-space", cx), (vec![0, 2, 4], 1));

        // F4 goes through the selected ones, and stops at the last
        assert_eq!(keys("f4", cx), (vec![0, 2, 4], 2));
        assert_eq!(keys("f4 shift-f4 shift-f4", cx), (vec![0, 2, 4], 0));

        // Ctrl+Shift keeps what was selected
        assert_eq!(
            keys("ctrl-down ctrl-down ctrl-down ctrl-down ctrl-down ctrl-down space", cx),
            (vec![0, 2, 4, 6], 6)
        );
        assert_eq!(keys("ctrl-shift-down", cx), (vec![0, 2, 4, 6, 7], 7));

        // nothing selected: a command has nothing to do
        assert_eq!(keys("up ctrl-space", cx), (vec![], 6));
        view.update_in(cx, |v, window, cx| {
            assert_eq!(v.target(), None);
            v.run_on_selected(Command::Copy, window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.notice, None));

        // a command for one file takes one that is selected, not the one at the cursor
        keys("up ctrl-down", cx);
        view.read_with(cx, |v, _| assert_eq!((v.target().unwrap().as_str(), v.cursor), ("/d/a-5", Some(6))));

        // rows that were never loaded: a command waits until they are known
        view.update_in(cx, |v, window, cx| {
            v.select(10, window, cx);
            v.results.as_mut().unwrap().fetch = Some(Task::ready(())); // no more pages
            assert!(v.mark_rows(10..30_000, Marked::default(), window, cx));
            assert!(v.marking.is_some());
            v.run_on_selected(Command::Copy, window, cx);
            assert_eq!(v.queued, Some(Command::Copy));
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            let paths = &v.marked.as_ref().unwrap().paths;
            assert_eq!((paths.len(), paths[0].as_str(), paths[29_989].as_str()), (29_990, "/d/a-10", "/d/a-29999"));
            assert_eq!((v.queued.as_ref(), v.notice.as_deref()), (None, Some("The file is no longer there")));
        });
        // F4 finds them too
        view.update_in(cx, |v, window, cx| {
            let mut marks = Marked::default();
            let hit = |path: &str| Hit {
                path: path.into(),
                size: 0,
                mtime: 0,
                dir: false,
            };
            marks.add(&[hit("/d/a-3"), hit("/d/a-120000")]);
            (v.marked, v.cursor) = (Some(Arc::new(marks)), Some(3));
            v.find_marked(true, window, cx);
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.cursor, Some(120_000)));
        view.update_in(cx, |v, window, cx| v.find_marked(false, window, cx));
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.cursor, Some(3)));

        // the mouse does the same with Shift and Ctrl, and a click alone selects one row again
        let click = |row: usize, modifiers: Modifiers, cx: &mut VisualTestContext| {
            cx.simulate_click(point(px(200.), px(68. + 25. * row as f32 + 12.)), modifiers);
            cx.run_until_parked();
            (state(cx), view.read_with(cx, |v, _| v.selected_label()))
        };
        let (none, ctrl, shift) = (Modifiers::default(), Modifiers::control(), Modifiers::shift());
        let both = Modifiers { shift: true, ..ctrl };
        let label = |s: &str| Some(s.to_string());
        keys("home", cx);
        assert_eq!(click(2, none, cx), ((vec![2], 2), None));
        assert_eq!(click(4, shift, cx), ((vec![2, 3, 4], 4), label("3 items selected")));
        assert_eq!(click(6, ctrl, cx), ((vec![2, 3, 4, 6], 6), label("4 items selected")));
        assert_eq!(click(8, both, cx), ((vec![2, 3, 4, 6, 7, 8], 8), label("6 items selected")));
        assert_eq!(click(3, ctrl, cx), ((vec![2, 4, 6, 7, 8], 3), label("5 items selected")));
        assert_eq!(click(5, none, cx), ((vec![5], 5), None));
        assert_eq!(click(5, ctrl, cx), ((vec![], 5), None));
        assert_eq!(click(5, ctrl, cx), ((vec![5], 5), None));
        keys("home down down down", cx);

        // too many: nothing changes
        assert_eq!(keys("down shift-down shift-end", cx), (vec![4, 5], 5));
        view.read_with(cx, |v, _| assert!(v.notice.as_ref().unwrap().contains("too many")));
    }

    /// The files of the fake daemon don't exist, so nothing happens to any file here.
    #[gpui_kit::test]
    fn changing_files(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view("a.b".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        let asked = |cx: &mut VisualTestContext| cx.update(|window, cx| window.has_active_dialog(cx));
        let notice = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.notice.clone().unwrap_or_default());
        let in_list = |cx: &mut VisualTestContext| view.update_in(cx, |v, window, _| v.list.is_focused(window));
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
        };

        // a button is clicked when the key comes up
        let enter = |is_held, cx: &mut VisualTestContext| {
            let keystroke = gpui_kit::Keystroke::parse("enter").unwrap();
            cx.simulate_event(gpui_kit::KeyDownEvent {
                keystroke: keystroke.clone(),
                is_held,
                prefer_character_input: false,
            });
            cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
            cx.run_until_parked();
        };
        let press_enter = |cx: &mut VisualTestContext| enter(false, cx);

        // Shift+Delete always asks, and says how many
        keys("down shift-delete", cx);
        assert!(asked(cx));
        keys("escape", cx);
        assert_eq!((asked(cx), in_list(cx), notice(cx).as_str()), (false, true, ""));
        keys("shift-down shift-down shift-delete", cx);
        assert!(asked(cx));
        keys("tab", cx);
        press_enter(cx);
        assert_eq!((asked(cx), notice(cx).as_str()), (false, ""), "that was Cancel");
        keys("shift-delete", cx);
        press_enter(cx);
        assert!(!asked(cx));
        assert!(notice(cx).starts_with("Not everything was deleted"));

        // opening many asks too
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        keys("home", cx);
        for _ in 0..MANY_TO_OPEN {
            keys("shift-down", cx);
        }
        // holding and letting go of the Enter that asked is not an answer
        press_enter(cx);
        assert!(asked(cx));
        enter(true, cx);
        assert!(asked(cx));
        keys("escape", cx);

        // F2 is for the row with the focus, and selects the name without the extension
        let name = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.renaming.as_ref().map(|r| r.input.read(cx).text(cx).to_string()));
        keys("home ctrl-down f2", cx);
        assert_eq!(name(cx).unwrap(), "a.b-1");
        // the keys of the results are for the text now
        cx.simulate_input("x y");
        keys("delete space", cx);
        assert!(!asked(cx));
        cx.simulate_input("z");
        assert!(name(cx).unwrap().starts_with("x y"));
        keys("enter", cx);
        assert_eq!((name(cx).is_some(), notice(cx).as_str()), (true, "The file is no longer there"));
        keys("escape", cx);
        assert_eq!((name(cx), in_list(cx)), (None, true));
        // going elsewhere ends it
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        keys("f2 tab", cx);
        assert_eq!((name(cx), in_list(cx)), (None, true));
        keys("f2 ctrl-f", cx);
        assert_eq!((name(cx), in_list(cx)), (None, false));

        // the rows get the new name, and so does what is in a folder
        keys("tab home shift-down", cx);
        view.update(cx, |v, _| {
            v.results.as_mut().unwrap().pages.get_mut(&0).unwrap()[1].path = "/d/a.b-0/in".into();
            v.set_selected(Some(0));
            v.marked = Some(Arc::new(v.marks().unwrap()));
            v.renamed("/d/a.b-0", "/d/new");
            let r = v.results.as_ref().unwrap();
            assert_eq!([0, 1, 2].map(|ix| r.hit(ix).unwrap().path.as_str()), ["/d/new", "/d/new/in", "/d/a.b-2"]);
            assert_eq!(v.target().unwrap(), "/d/new");
        });
    }

    #[gpui_kit::test]
    fn asks_for_folders_first_and_natural_sort(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view("few".into(), cx);
        let asked = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            view.read_with(cx, |v, _| {
                let req = &v.results.as_ref().unwrap().req;
                (req.folders_first, req.natural, req.desc)
            })
        };
        assert_eq!(asked(cx), (true, true, false));
        view.update(cx, |v, cx| v.sort_by(Column::Size, cx));
        assert_eq!(asked(cx), (true, true, true));
        // a change searches again
        cx.update(|_, cx| cx.global_mut::<Settings>().switch(Switch::FoldersFirst, false));
        assert_eq!(asked(cx), (false, true, true));
        cx.update(|_, cx| cx.global_mut::<Settings>().switch(Switch::NaturalSort, false));
        assert_eq!(asked(cx), (false, false, true));
    }

    #[gpui_kit::test]
    fn matching_case_and_regex(cx: &mut TestAppContext) {
        let file = TempFile::new("matching");
        let config = file.0.with_file_name("config.toml");
        set_up(file.store(), cx);
        cx.update(|cx| cx.set_global(Settings::open(Some(config.clone()))));
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        // what was asked for and what is saved
        let asked = |view: &Entity<SearchView>, cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let asked = view.read_with(cx, |v, _| v.results.as_ref().unwrap().req.matching());
            let saved = Settings::open(Some(config.clone()));
            assert_eq!((asked.case, asked.regex), (saved.match_case, saved.match_regex));
            (asked.case, asked.regex)
        };
        assert_eq!(asked(&view, cx), (false, false));
        // in the entry and in the results
        cx.simulate_keystrokes("alt-c");
        assert_eq!(asked(&view, cx), (true, false));
        cx.simulate_keystrokes("down down");
        view.read_with(cx, |v, _| assert_eq!(v.cursor, Some(1)));
        view.update_in(cx, |v, window, cx| {
            v.toggle(Match::Regex, window, cx);
            // the old rows are no longer for the keys
            assert!(v.cursor.is_none() && v.results.is_some() && !v.is_current(cx));
        });
        assert_eq!(asked(&view, cx), (true, true));
        view.read_with(cx, |v, cx| assert!(v.is_current(cx)));
        cx.simulate_keystrokes("alt-r");
        assert_eq!(asked(&view, cx), (true, false));
        cx.simulate_keystrokes("alt-r");

        // a new window begins with them, and then has its own
        let (other, cx) = open_view("few".into(), cx);
        assert_eq!(asked(&other, cx), (true, true));
        cx.simulate_resize(size(px(900.), px(600.)));
        // one click on REGEX, at the right end, does nothing, and two turn it off
        for (click_count, regex) in [(1, true), (2, false)] {
            let position = point(px(880.), px(586.));
            cx.simulate_event(MouseDownEvent {
                position,
                click_count,
                ..Default::default()
            });
            cx.simulate_event(gpui_kit::MouseUpEvent {
                position,
                click_count,
                ..Default::default()
            });
            assert_eq!(asked(&other, cx), (true, regex));
        }
        view.read_with(cx, |v, _| assert!(v.matching.case && v.matching.regex));

        let diacritics = |cx: &mut VisualTestContext| {
            cx.run_until_parked();
            let asked = other.read_with(cx, |v, _| v.results.as_ref().unwrap().req.match_diacritics);
            assert_eq!(asked, Settings::open(Some(config.clone())).match_diacritics);
            asked
        };
        assert!(!diacritics(cx));
        other.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.simulate_keystrokes("alt-d");
        assert!(diacritics(cx));
        // the entry has the letters of the key no more than before
        other.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), "few"));
        cx.simulate_keystrokes("alt-d");
        assert!(!diacritics(cx));
    }

    #[gpui_kit::test]
    fn single_and_double_click(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view("few".into(), cx);
        cx.update(|window, _| window.activate_window()); // or the entry for a name stays
        cx.run_until_parked();
        let desktop = |single_click, cx: &mut VisualTestContext| {
            let system = theme::System {
                single_click,
                ..Default::default()
            };
            cx.update(|_, cx| theme::apply(&system, cx));
            cx.run_until_parked();
        };
        // whether a file is opened by the click with this number in a row of them
        let opens = |click_count, modifiers, cx: &mut VisualTestContext| {
            let (position, button) = (point(px(200.), px(68. + 12.)), MouseButton::Left);
            cx.simulate_event(MouseDownEvent {
                position,
                button,
                click_count,
                modifiers,
                ..Default::default()
            });
            // as if files were still being looked up: then the command waits, and nothing is really opened
            view.update(cx, |v, _| v.marking = Some(Task::ready(())));
            cx.simulate_event(gpui_kit::MouseUpEvent {
                position,
                button,
                click_count,
                modifiers,
            });
            view.update(cx, |v, _| {
                v.marking = None;
                v.queued.take() == Some(Command::Open)
            })
        };
        let none = Modifiers::default();
        assert_eq!([1, 2, 3].map(|n| opens(n, none, cx)), [false, true, false]);
        desktop(true, cx);
        // the second click of a double click doesn't open it again
        assert_eq!([1, 2, 3].map(|n| opens(n, none, cx)), [true, false, false]);
        for modifiers in [Modifiers::control(), Modifiers::shift()] {
            assert!(!opens(1, modifiers, cx));
        }
        // a click that ends a change of a name only does that
        assert!(opens(1, none, cx));
        view.update_in(cx, |v, window, cx| {
            v.set_selected(Some(1));
            let path = v.cursor_hit().unwrap().path.clone();
            v.start_rename(path, window, cx);
        });
        cx.run_until_parked();
        assert!(!opens(1, none, cx));
        cx.run_until_parked();
        assert!(opens(1, none, cx));
        // it changes with the desktop
        desktop(false, cx);
        assert_eq!([1, 2].map(|n| opens(n, none, cx)), [false, true]);
    }

    #[gpui_kit::test]
    fn hidden_files(cx: &mut TestAppContext) {
        let file = TempFile::new("hidden");
        let config = file.0.with_file_name("config.toml");
        set_up(file.store(), cx);
        cx.update(|cx| cx.set_global(Settings::open(Some(config.clone()))));
        let (other, _) = open_view("few".into(), cx);
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        // in the entry and in the results, and for the other window too
        for (keys, shown) in [("", true), ("ctrl-h", false), ("down ctrl-h", true)] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            for view in [&view, &other] {
                view.read_with(cx, |v, _| assert_eq!(v.results.as_ref().unwrap().req.skip_hidden, !shown));
            }
            assert_eq!(Settings::open(Some(config.clone())).show_hidden_files, shown);
        }
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), "few"));
    }

    #[gpui_kit::test]
    fn preferences(cx: &mut TestAppContext) {
        let file = TempFile::new("preferences");
        let config = file.0.with_file_name("config.toml");
        set_up(file.store(), cx);
        cx.update(|cx| {
            let mut settings = Settings::open(Some(config.clone()));
            settings.switch(Switch::History, true);
            cx.set_global(settings);
            cx.global_mut::<Store>().record("old");
        });
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(700.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            cx.update(|window, cx| window.has_active_dialog(cx))
        };
        // a switch waits until the key goes up, which `simulate_keystrokes` leaves out
        let switch_next = |cx: &mut VisualTestContext| {
            assert!(keys("tab space", cx));
            let keystroke = gpui_kit::Keystroke::parse("space").unwrap();
            cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
            cx.run_until_parked();
        };
        let saved = || std::fs::read_to_string(&config).unwrap();
        assert!(keys("ctrl-,", cx));
        // the lists: font, size, icons, theme, style and time
        assert!(keys("tab tab enter up enter", cx));
        assert_eq!(saved(), "search_history_enabled = true\nicon_theme = \"None\"\n");
        assert!(cx.update(|_, cx| icons::icon("/d/a", false, 16., 1., cx).is_none()));
        assert!(keys("tab tab enter down down enter", cx));
        assert!(cx.update(|_, cx| theme::is_dark(cx)) && saved().ends_with("style = \"Dark\"\n"));
        assert!(keys("enter up enter", cx));
        assert!(!cx.update(|_, cx| theme::is_dark(cx)) && saved().ends_with("style = \"Light\"\n"));
        // Escape closes only the open list
        assert!(keys("tab enter escape", cx));
        assert!(keys("enter down down enter", cx));
        assert!(saved().ends_with("time_format = \"12h\"\n"));
        // the switches: folders, numbers, hidden files, Escape and history
        for (n, key) in ["folders_first", "natural_sort", "show_hidden_files", "esc_closes"].into_iter().enumerate() {
            switch_next(cx);
            assert!(saved().ends_with(&format!("{key} = false\n")), "{}", saved());
            let req = view.read_with(cx, |v, _| v.results.as_ref().unwrap().req.clone());
            assert_eq!([req.folders_first, req.natural, !req.skip_hidden], [false, n < 1, n < 2]);
        }
        // the entry lost the focus to the dialog, which saves the search in it
        assert_eq!(file.store().history(), ["few", "old"]);
        switch_next(cx);
        assert_eq!((file.store().history(), saved().contains("search_history_enabled")), (&[][..], false));

        // the focus goes back, and Escape clears the search now
        assert!(!keys("escape", cx));
        view.update_in(cx, |v, window, cx| assert!(v.focus_handle(cx).is_focused(window)));
        assert!(!keys("escape", cx));
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), ""));

        // a theme has one style, so Tab skips the list of them; the one for System is still saved
        assert!(keys("ctrl-, tab tab tab enter down enter", cx));
        assert_eq!(cx.update(|_, cx| theme::chosen(cx).name.clone()), theme::groups().concat()[1]);
        // Up and Down show themes and icons at once, also after a search, and Escape goes back
        let shown = |cx: &mut VisualTestContext| cx.update(|_, cx| (theme::chosen(cx).name.clone(), icons::current(cx)));
        let (themes, before, file) = (theme::groups().concat(), shown(cx), saved());
        assert!(keys("enter down", cx));
        assert_eq!((shown(cx).0, saved()), (themes[2].clone(), file.clone()));
        assert!(keys("up up", cx) && shown(cx).0 == themes[0]);
        assert!(keys("escape", cx) && shown(cx) == before);
        assert!(keys("enter d r a c u l a down up", cx) && shown(cx).0 == "Dracula");
        assert!(keys("escape", cx) && shown(cx) == before);
        assert!(keys("shift-tab enter down", cx) && shown(cx).1 != before.1);
        assert!(keys("escape tab", cx) && shown(cx) == before && saved() == file);
        // searching goes through all groups: here the last one, when the first two have nothing that fits
        assert!(keys("enter d r a c u l a enter", cx));
        assert_eq!(cx.update(|_, cx| theme::chosen(cx).name.clone()), "Dracula");
        let before = saved();
        assert!(keys("tab enter up enter", cx));
        assert_eq!(saved(), before.replace("12h", "24h"));
        // a window that closes with the list open keeps nothing
        assert!(keys("shift-tab enter down", cx) && shown(cx).0 != "Dracula");
        cx.update(|window, _| window.remove_window());
        cx.run_until_parked();
        cx.cx.update(|cx| assert_eq!(theme::chosen(cx).name, "Dracula"));
    }

    #[gpui_kit::test]
    fn switching_corrections(cx: &mut TestAppContext) {
        let file = TempFile::new("corrections");
        let config = file.0.with_file_name("config.toml");
        set_up(file.store(), cx);
        cx.update(|cx| cx.set_global(Settings::open(Some(config.clone()))));
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        // in the entry and in the results; what is shown is also saved
        for (keys, on) in [("alt-u", true), ("alt-u", false), ("down down alt-u", true)] {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
            let saved = Settings::open(Some(config.clone())).correct_colors;
            assert_eq!((cx.update(|_, cx| theme::chosen(cx).correct), saved), (on, on), "{keys}");
            assert_eq!(std::fs::read_to_string(&config).unwrap().contains("correct_colors = true"), on);
        }
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(cx), v.cursor), ("few".into(), Some(1))));
        // another theme, and the desktop, leave it as it is
        cx.update(|_, cx| theme::change(|c| c.name = "Dracula".into(), cx));
        cx.update(|_, cx| theme::apply(&theme::System::default(), cx));
        assert!(cx.update(|_, cx| theme::chosen(cx).correct));
    }

    #[gpui_kit::test]
    fn choosing_a_font(cx: &mut TestAppContext) {
        let file = TempFile::new("font");
        let config = file.0.with_file_name("config.toml");
        set_up(file.store(), cx);
        cx.update(|cx| cx.set_global(Settings::open(Some(config.clone()))));
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
        };
        let now = |cx: &mut VisualTestContext| {
            let shown = cx.update(|window, cx| (window.has_active_dialog(cx), theme::chosen(cx).font.size));
            (shown.0, shown.1, Settings::open(Some(config.clone())).font.size)
        };
        let row = |cx: &mut VisualTestContext| cx.update(|window, cx| row_h(window, cx));
        assert_eq!(row(cx), 25.);
        // the fonts are first, then the sizes. A size is shown when Enter chooses it. Up from the first is the last
        keys("ctrl-, tab enter up", cx);
        assert_eq!((now(cx), row(cx)), ((true, None, None), 25.));
        keys("enter", cx);
        assert_eq!(now(cx), (true, Some(24.), Some(24.)));
        assert!(row(cx) > 40.);
        keys("enter 1 2 enter", cx);
        assert_eq!(now(cx), (true, Some(12.), Some(12.)));
        keys("escape", cx);
        // what is chosen in the file is in the lists too: a font that isn't installed, and an unusual size
        let own = theme::Font {
            family: Some("Own".into()),
            size: Some(12.5),
        };
        cx.update(|_, cx| {
            theme::change(|c| c.font = own.clone(), cx);
            cx.global_mut::<Settings>().set_font(own.clone());
        });
        let fonts = |cx: &mut VisualTestContext| (cx.update(|_, cx| theme::chosen(cx).font.clone()), Settings::open(Some(config.clone())).font);
        keys("ctrl-, enter up", cx);
        assert_eq!(fonts(cx), (theme::Font { family: None, ..own.clone() }, own.clone()));
        keys("escape", cx);
        assert_eq!(fonts(cx), (own.clone(), own));
        // one leaves the other as it is
        keys("enter up enter", cx);
        assert_eq!(now(cx), (true, Some(12.5), Some(12.5)));
        assert_eq!(fonts(cx).1.family, None);
        keys("tab enter up enter escape", cx);
        assert_eq!(now(cx), (false, Some(12.), Some(12.)));
        // a file that broke meanwhile is told about, in a dialog over this one
        for close in ["enter", "escape"] {
            std::fs::write(&config, "[").unwrap();
            keys("ctrl-, tab enter down enter", cx);
            keys(close, cx);
            // OK is a button, which Enter only presses when it is let go
            let keystroke = gpui_kit::Keystroke::parse(close).unwrap();
            cx.simulate_event(gpui_kit::KeyUpEvent { keystroke });
            cx.run_until_parked();
            assert!(now(cx).0);
            keys("escape", cx);
            assert!(!now(cx).0, "after {close}");
            view.update_in(cx, |v, window, cx| assert!(v.focus_handle(cx).is_focused(window)));
        }
        // back to the desktop's
        keys("ctrl-, tab enter s y s t e m enter escape", cx);
        assert_eq!(now(cx), (false, None, None));
    }

    #[gpui_kit::test]
    fn undoing(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let status = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.notice.clone().or(v.undone.clone()).unwrap_or_default());
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
        };
        keys("tab ctrl-z", cx);
        assert_eq!(status(cx), "Nothing to undo");
        keys("ctrl-y", cx);
        assert_eq!(status(cx), "Nothing to redo");

        // the rows of the fake daemon get real files
        let d = crate::files::tests::TempDir::new("undo-view");
        let file = d.write("old.txt").to_string_lossy().into_owned();
        view.update(cx, |v, _| v.results.as_mut().unwrap().pages.get_mut(&0).unwrap()[0].path = file);
        let row = |cx: &mut VisualTestContext| {
            let path = view.read_with(cx, |v, _| v.results.as_ref().unwrap().hit(0).unwrap().path.clone());
            text::split_path(&path).0.to_string()
        };
        keys("home f2 ctrl-a", cx);
        cx.simulate_input("new");
        // here they are for the text
        keys("ctrl-z ctrl-y enter", cx);
        assert_eq!((d.names(""), row(cx)), (vec!["new".to_string()], "new".into()));
        for _ in 0..2 {
            keys("ctrl-z", cx);
            assert_eq!((d.names(""), row(cx)), (vec!["old.txt".to_string()], "old.txt".into()));
            assert_eq!(status(cx), "Undone: renaming \"old.txt\"");
            keys("ctrl-y", cx);
            assert_eq!((d.names(""), row(cx)), (vec!["new".to_string()], "new".into()));
            assert_eq!(status(cx), "Redone: renaming \"old.txt\"");
        }
        // it waits for a change that waits itself, and undoes no older one if that fails
        view.update_in(cx, |v, window, cx| {
            v.select_all(window, cx);
            v.run_on_selected(Command::Trash, window, cx);
            v.undo(Direction::Undo, cx);
            assert_eq!((&v.queued, v.queued_undo), (&Some(Command::Trash), Some(Direction::Undo)));
        });
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((&v.queued, v.queued_undo), (&None, None)));
        assert_eq!(status(cx), "The file is no longer there");
        assert_eq!(d.names(""), ["new"]);
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        view.update(cx, |v, _| {
            v.results.as_mut().unwrap().pages.get_mut(&0).unwrap()[0].path = d.0.join("new").to_string_lossy().into_owned()
        });
        // something else has the name now; when it is gone, the same key works
        d.write("old.txt");
        keys("ctrl-z", cx);
        assert_eq!(status(cx), "Can't undo renaming \"old.txt\". new: there is already one with this name");
        assert_eq!((d.names("").len(), d.read("old.txt").as_str()), (2, "old.txt"));
        std::fs::rename(d.0.join("old.txt"), d.0.join("other")).unwrap();
        keys("ctrl-z", cx);
        assert_eq!((d.names(""), row(cx)), (vec!["old.txt".to_string(), "other".into()], "old.txt".into()));
    }

    #[gpui_kit::test]
    fn window_keys(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = open_view("report".into(), cx);
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();
        let in_entry = |cx: &mut VisualTestContext| view.update_in(cx, |v, window, cx| v.focus_handle(cx).is_focused(window));

        // these go to the entry and select its text
        for key in ["ctrl-e", "ctrl-l", "ctrl-f"] {
            cx.simulate_keystrokes("f6");
            assert!(!in_entry(cx));
            cx.simulate_keystrokes(key);
            assert!(in_entry(cx), "{key}");
            cx.simulate_input("x");
            cx.run_until_parked();
            view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(cx), "x", "{key}"));
        }

        cx.simulate_keystrokes("f11");
        assert!(cx.update(|window, _| window.is_fullscreen()));
        cx.simulate_keystrokes("f11");
        assert!(!cx.update(|window, _| window.is_fullscreen()));

        // another window, with an empty search; closing this one leaves it
        cx.simulate_keystrokes("ctrl-n");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 2);
        cx.simulate_keystrokes("ctrl-w");
        assert_eq!(cx.cx.update(|cx| cx.windows().len()), 1);
    }

    #[gpui_kit::test]
    fn entry_menu(cx: &mut TestAppContext) {
        let file = TempFile::new("entry-menu");
        set_up(file.store(), cx);
        let (view, cx) = open_view("report".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.input.read(cx).text(cx).to_string());
        let clipboard = |cx: &mut VisualTestContext| cx.read_from_clipboard().and_then(|i| i.text());
        // opens the menu on the entry and presses keys in it
        let pick = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_mouse_down(point(px(200.), px(19.)), MouseButton::Right, Default::default());
            cx.simulate_mouse_up(point(px(200.), px(19.)), MouseButton::Right, Default::default());
            cx.run_until_parked();
            let popup = view.read_with(cx, |v, _| match v.menu.as_ref().unwrap().place {
                MenuPlace::Popup(w) => w,
                _ => panic!("no popup"),
            });
            VisualTestContext::from_window(popup.into(), cx).simulate_keystrokes(keys);
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), 1);
        };

        // nothing is selected and there is nothing to paste, so the first item to reach is Select All
        pick("down enter", cx);
        pick("down down enter", cx); // Copy
        assert_eq!((text(cx).as_str(), clipboard(cx).as_deref()), ("report", Some("report")));
        pick("down enter", cx); // Cut
        assert_eq!(text(cx), "");
        pick("down enter", cx); // Paste
        assert_eq!(text(cx), "report");
        view.read_with(cx, |v, _| assert_eq!(v.results.as_ref().unwrap().req.q, "report", "it searches"));
        assert_eq!(file.store().history(), [""; 0], "the menu doesn't end the search");

        // the entry keeps the focus, also when the menu is opened from the results
        cx.simulate_keystrokes("tab");
        pick("escape", cx);
        cx.simulate_keystrokes("ctrl-a");
        pick("up up enter", cx); // Delete
        assert_eq!(text(cx), "");
        cx.simulate_keystrokes("ctrl-v shift-f10");
        cx.run_until_parked();
        assert_eq!((text(cx).as_str(), cx.windows().len()), ("report", 2), "a key opens it too");
        view.read_with(cx, |v, _| assert!(matches!(v.menu.as_ref().unwrap().target, Target::Entry)));
    }

    #[gpui_kit::test]
    fn window_menu(cx: &mut TestAppContext) {
        let file = TempFile::new("window-menu");
        let config = file.0.with_file_name("config.toml");
        let mut store = file.store();
        store.record("old");
        set_up(store, cx);
        cx.update(|cx| cx.set_global(Settings::open(Some(config.clone()))));
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let in_menu = |keys: &str, cx: &mut VisualTestContext| {
            let popup = view.read_with(cx, |v, _| match v.menu.as_ref().unwrap().place {
                MenuPlace::Popup(w) => w,
                _ => panic!("no popup"),
            });
            VisualTestContext::from_window(popup.into(), cx).simulate_keystrokes(keys);
            cx.run_until_parked();
        };
        // opens the menu with the button and presses keys in it
        let pick = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_click(point(px(880.), px(19.)), Default::default());
            cx.run_until_parked();
            in_menu(keys, cx);
        };
        let matching = |cx: &mut VisualTestContext| {
            let asked = view.read_with(cx, |v, _| v.results.as_ref().unwrap().req.matching());
            assert_eq!(asked, Settings::open(Some(config.clone())).matching(), "it is saved");
            Match::ALL.map(|m| m.is_on(asked))
        };

        // each of the five, from the fourth item on
        for n in 0..5 {
            let mut only = [false; 5];
            only[n] = true;
            pick(&("down ".repeat(n + 4) + "enter"), cx);
            assert_eq!(matching(cx), only);
            // the menu is still there, on the same item
            in_menu("enter", cx);
            assert_eq!(matching(cx), [false; 5]);
            in_menu("escape", cx);
            assert_eq!(cx.windows().len(), 1);
        }
        // the keys switch the same
        for (n, key) in ["alt-c", "alt-d", "alt-p", "alt-w", "alt-r"].into_iter().enumerate() {
            let mut only = [false; 5];
            only[n] = true;
            for wanted in [only, [false; 5]] {
                cx.simulate_keystrokes(key);
                cx.run_until_parked();
                assert_eq!(matching(cx), wanted, "{key}");
            }
        }
        cx.simulate_keystrokes("alt-c");
        cx.run_until_parked();
        assert!(matching(cx)[0]);
        pick("down down down down enter down enter", cx);
        assert_eq!(matching(cx), [false, true, false, false, false], "two in one go");
        in_menu("enter escape", cx);
        assert_eq!(matching(cx), [false; 5]);

        // the focus goes back to where it was
        view.update_in(cx, |v, window, cx| assert!(v.focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("tab");
        pick("escape", cx);
        view.update_in(cx, |v, window, _| assert!(v.list.is_focused(window)));

        // Refresh searches again
        let ran_at = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.results.as_ref().unwrap().at);
        let before = ran_at(cx);
        pick("down down enter", cx);
        assert_ne!(ran_at(cx), before);
        assert_eq!(cx.windows().len(), 1);

        // when it is cleared, that item is skipped
        pick("down down down enter", cx);
        assert_eq!(file.store().history(), [""; 0]);
        pick("down down down enter escape", cx);
        assert!(matching(cx)[0]);

        pick("up up enter", cx);
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "Preferences");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert!(!cx.update(|window, cx| window.has_active_dialog(cx)));
        pick("up enter", cx);
        assert!(cx.update(|window, cx| window.has_active_dialog(cx)), "About");
        cx.simulate_keystrokes("escape");
        cx.run_until_parked();
        assert_eq!(cx.windows().len(), 1);
        pick("down enter", cx);
        assert_eq!(cx.windows().len(), 2);
    }

    #[gpui_kit::test]
    fn titles_after_resizing(cx: &mut TestAppContext) {
        let file = TempFile::new("titles");
        set_up(file.store(), cx);
        let (view, cx) = open_view("few".into(), cx);
        for width in [700., 1400.] {
            cx.simulate_resize(size(px(width), px(600.)));
            cx.run_until_parked();
        }
        cx.simulate_click(point(px(1330.), px(50.)), Default::default());
        cx.run_until_parked();
        assert_eq!(view.read_with(cx, |v, _| v.sort), Column::Modified, "the last title is there");
    }

    #[gpui_kit::test]
    fn columns(cx: &mut TestAppContext) {
        let file = TempFile::new("columns");
        set_up(file.store(), cx);
        let (view, cx) = open_view("few".into(), cx);
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let shown = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.columns.iter().skip(1).collect::<Vec<_>>());
        let request = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.results.as_ref().map(|r| (r.req.sort, r.req.desc)).unwrap());
        // opens the menu on a header and presses keys in it
        let pick = |x: f32, keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_mouse_down(point(px(x), px(50.)), MouseButton::Right, Default::default());
            cx.simulate_mouse_up(point(px(x), px(50.)), MouseButton::Right, Default::default());
            cx.run_until_parked();
            let popup = view.read_with(cx, |v, _| match v.menu.as_ref().unwrap().place {
                MenuPlace::Popup(w) => w,
                _ => panic!("no popup"),
            });
            VisualTestContext::from_window(popup.into(), cx).simulate_keystrokes(keys);
            cx.run_until_parked();
            assert_eq!(cx.windows().len(), 1);
        };
        let click = |x: f32, cx: &mut VisualTestContext| {
            cx.simulate_click(point(px(x), px(50.)), Default::default());
            cx.run_until_parked();
        };

        // Name is skipped, so the first is Path. Each change is saved, but the search is not
        pick(100., "down enter", cx);
        assert_eq!(shown(cx), [Column::Size, Column::Modified]);
        pick(100., "up enter", cx);
        pick(100., "escape", cx);
        assert_eq!(shown(cx), [Column::Size, Column::Modified, Column::Accessed]);
        assert_eq!(file.store().state().columns, view.read_with(cx, |v, _| v.columns));
        assert_eq!(file.store().history(), [""; 0]);
        assert_eq!(request(cx).0, grackle_index::Sort::Name, "a right click doesn't sort");
        view.read_with(cx, |v, _| assert_eq!(v.dates.known.len(), 3, "the visible rows were read"));

        // the focus goes back to where it was
        view.update_in(cx, |v, window, cx| assert!(v.focus_handle(cx).is_focused(window)));
        cx.simulate_keystrokes("tab");
        pick(100., "escape", cx);
        view.update_in(cx, |v, window, _| assert!(v.list.is_focused(window)));

        // the daemon can't sort by the last one, 150 wide beside the scrollbar
        click(800., cx);
        assert_eq!(request(cx), (grackle_index::Sort::Name, false));
        view.read_with(cx, |v, _| {
            assert_eq!(v.notice.as_deref(), Some("The search service can't sort by Date Accessed"))
        });
        click(660., cx);
        assert_eq!(request(cx), (grackle_index::Sort::Mtime, true));
        view.read_with(cx, |v, _| assert_eq!(v.notice, None));

        // hiding the sorted column sorts by name again
        pick(100., "up up up enter", cx);
        assert_eq!(shown(cx), [Column::Size, Column::Accessed]);
        assert_eq!(request(cx), (grackle_index::Sort::Name, false));

        // Name has 616 of the 886 pixels. Dragging the edge of Size moves that edge, so Name stays
        let widths = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.table.read(cx).delegate().widths.clone());
        let drag = |from: f32, to: f32, cx: &mut VisualTestContext| {
            cx.simulate_mouse_down(point(px(from), px(50.)), MouseButton::Left, Default::default());
            for x in [from + (to - from) / 2., to] {
                cx.simulate_mouse_move(point(px(x), px(50.)), MouseButton::Left, Default::default());
            }
            cx.simulate_mouse_up(point(px(to), px(50.)), MouseButton::Left, Default::default());
            cx.run_until_parked();
        };
        assert_eq!(widths(cx), [616., 120., 150.]);
        drag(735., 755., cx);
        assert_eq!(widths(cx), [616., 140., 130.], "the last one shrinks");
        drag(755., 835., cx);
        assert_eq!(widths(cx), [616., 220., 60.]);
        assert_eq!(request(cx).0, grackle_index::Sort::Name, "a drag doesn't sort");
        // too wide now, so there is a bar below the rows
        view.update_in(cx, |v, window, cx| assert_eq!(v.list_height(window, cx), 600. - 96. - 14.));
        drag(615., 415., cx);
        assert_eq!(widths(cx), [416., 220., 150.]);
        view.update_in(cx, |v, window, cx| assert_eq!(v.list_height(window, cx), 600. - 96.));
        // a double click on the edge gives the width that fits
        for count in [1, 2] {
            let (position, button) = (point(px(415.), px(50.)), MouseButton::Left);
            cx.simulate_event(MouseDownEvent {
                position,
                button,
                click_count: count,
                ..Default::default()
            });
            cx.simulate_event(gpui_kit::MouseUpEvent {
                position,
                button,
                click_count: count,
                ..Default::default()
            });
            cx.run_until_parked();
        }
        assert_eq!(widths(cx), [516., 220., 150.]);
        view.update(cx, |v, cx| v.save(cx));
        let saved = file.store().state().widths;
        assert_eq!((saved.get(Column::Name), saved.get(Column::Size)), (None, Some(220.)));
    }
}
