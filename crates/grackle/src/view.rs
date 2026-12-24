//! The window: search entry, result columns, status bar.

use crate::activation::{Display, Presses};
use crate::client::{Cancel, Conn, Error};
use crate::clipboard;
use crate::columns::{Column, Columns, Dates};
use crate::content::{self, Filter};
use crate::files;
use crate::frame;
use crate::input::{Changed, Edit, SearchInput};
use crate::menu::{self, Command, Done, Menu, Run, close_popup};
use crate::place;
use crate::settings::Settings;
use crate::state::Store;
use crate::text;
use crate::theme;
use ashpd::WindowIdentifier;
use gpui::{
    AnyElement, App, AsyncApp, Bounds, Context, DispatchPhase, ElementId, Entity, EntityId, FocusHandle, Focusable, FontWeight, HighlightStyle, KeyBinding,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, ScrollEvent, ScrollHandle, SharedString, StyledText, Subscription, Task,
    WeakEntity, Window, WindowBounds, WindowHandle, actions, canvas, div, point, popup::PopupNotSupportedError, prelude::*, px, svg,
};
use grackle_index::proto::{Hit, Request, Response};
use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SEARCH_H: f32 = 38.;
const HEADER_H: f32 = 30.;
const STATUS_H: f32 = 28.;
const ROW_H: f32 = 25.;
const SCROLLBAR_W: f32 = 14.;
/// Around the search entry.
const SEARCH_PADDING: f32 = 4.;
/// A row in the list of recent searches.
const RECENT_H: f32 = 27.;
const MIN_THUMB_H: f64 = 28.;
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
        Older,
        Newer,
        Search,
        ToggleRecent,
        Up,
        Down,
        PageUp,
        PageDown,
        First,
        Last,
        Open,
        OpenMenu,
        Escape,
        Quit,
        ClearHistory
    ]
);

pub fn bind_keys(cx: &mut App) {
    // what the focused one of the two does with a key, and what works in both
    let (entry, list, c) = (Some("SearchInput"), Some("Results"), Some("Grackle"));
    cx.bind_keys([
        KeyBinding::new("up", Older, entry),
        KeyBinding::new("down", Newer, entry),
        KeyBinding::new("enter", Search, entry),
        KeyBinding::new("alt-down", ToggleRecent, entry),
        KeyBinding::new("alt-up", ToggleRecent, entry),
        KeyBinding::new("menu", OpenMenu, entry),
        KeyBinding::new("shift-f10", OpenMenu, entry),
        KeyBinding::new("up", Up, list),
        KeyBinding::new("down", Down, list),
        KeyBinding::new("pageup", PageUp, list),
        KeyBinding::new("pagedown", PageDown, list),
        KeyBinding::new("home", First, list),
        KeyBinding::new("end", Last, list),
        KeyBinding::new("ctrl-home", First, list),
        KeyBinding::new("ctrl-end", Last, list),
        KeyBinding::new("enter", Open, list),
        KeyBinding::new("menu", OpenMenu, list),
        KeyBinding::new("shift-f10", OpenMenu, list),
        KeyBinding::new("tab", SwitchFocus, c),
        KeyBinding::new("shift-tab", SwitchFocus, c),
        KeyBinding::new("escape", Escape, c),
        KeyBinding::new("ctrl-q", Quit, c),
        KeyBinding::new("ctrl-w", Quit, c),
        KeyBinding::new("ctrl-shift-delete", ClearHistory, c),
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

/// Stepping through the history. It has its own copy, because the history may change meanwhile.
struct Recall {
    list: Vec<String>,
    /// The one in the entry.
    at: usize,
    /// What was in the entry before.
    draft: SharedString,
}

/// The open list of recent searches. The entry keeps the keyboard, so that one can type on. That is
/// also why the list is drawn in the window: a popup would take the keyboard.
struct Recent {
    /// A copy, as in `Recall`.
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

/// The answer on screen. Dropping it closes its connection and any page fetch.
struct Results {
    req: Request,
    terms: Vec<Vec<char>>,
    total: usize,
    bytes: u64,
    pages: HashMap<usize, Vec<Hit>>,
    /// The daemon keeps this search's result on this connection, for paging. None for a search in
    /// files, of which all pages are here.
    conn: Option<Arc<Mutex<Conn>>>,
    fetch: Option<Task<()>>,
    at: Instant,
}

impl Results {
    fn hit(&self, ix: usize) -> Option<&Hit> {
        self.pages.get(&(ix / PAGE))?.get(ix % PAGE)
    }

    /// Files in which the text was found, to go below the others.
    fn append(&mut self, hits: Vec<Hit>) {
        for hit in hits {
            self.bytes += hit.size;
            self.pages.entry(self.total / PAGE).or_default().push(hit);
            self.total += 1;
        }
    }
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
    /// The row it was opened on: by the time a command is picked, other files may have taken that row.
    File { path: String, marked: Option<Arc<Marked>> },
}

enum MenuPlace {
    /// Asking the desktop for a popup.
    Opening,
    Popup(WindowHandle<Menu>),
    InWindow,
}

/// Files selected together, in the order of the results. They are kept by path, because most of
/// their rows may never have been loaded.
struct Marked {
    paths: Vec<String>,
    set: HashSet<String>,
}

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

fn too_many(total: usize) -> String {
    format!("{} files are too many to select. Narrow the search first", text::thousands(total as u64))
}

pub struct SearchView {
    input: Entity<SearchInput>,
    /// Of the results. The search entry has its own.
    list: FocusHandle,
    /// This window's own. The state can change when another window has saved.
    columns: Columns,
    dates: FileDates,
    /// One that the daemon can sort by.
    sort: Column,
    desc: bool,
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
    /// First visible row, with fraction. Pixels won't do: GPUI's are f32, which can't address
    /// single pixels in a list of a million rows.
    top: f64,
    selected: Option<usize>,
    /// Selected as well, together with that row.
    marked: Option<Arc<Marked>>,
    /// The search for files to mark, while it runs.
    marking: Option<Task<()>>,
    /// A key that was pressed meanwhile. It is meant for all of those files.
    queued: Option<Command>,
    /// While the scrollbar is dragged: where on the thumb it was grabbed.
    drag: Option<f64>,
    menu: Option<OpenedMenu>,
    /// Why the last command from the menu failed.
    notice: Option<String>,
    recall: Option<Recall>,
    recent: Option<Recent>,
    /// The history was cleared with the search that is still in the entry, which must not bring that back.
    cleared: bool,
    /// The window as it was last drawn, unless it was maximized.
    bounds: Option<Bounds<Pixels>>,
    /// The window was made to fit its screen.
    fitted: bool,
    _subscriptions: [Subscription; 5],
}

impl SearchView {
    pub fn new(query: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| SearchInput::new(query, cx));
        let changed = cx.subscribe_in(&input, window, |this: &mut Self, input, _: &Changed, window, cx| {
            let query = input.read(cx).text();
            this.set_title(&query, window);
            this.failures = 0;
            this.notice = None;
            this.cleared = false;
            this.recent = None;
            if this.recall.as_ref().is_some_and(|r| r.list[r.at] != query.as_ref()) {
                this.recall = None; // it was edited
            }
            // the rows on screen are about to go, so Enter must not open one of them
            this.set_selected(None);
            this.start_search(typing_delay(&query), false, cx);
        });
        let left = cx.on_blur(&input.focus_handle(cx), window, |this, window, cx| {
            // GPUI tells this while it draws, and would ignore that the window has to be drawn again
            cx.defer_in(window, |this, _, cx| this.close_recent(cx));
            // its own menu takes the keyboard, but that doesn't end the search
            if !this.menu.as_ref().is_some_and(|m| matches!(m.target, Target::Entry | Target::Columns { .. })) {
                this.record(cx);
            }
        });
        let mut this = SearchView {
            input,
            list: cx.focus_handle(),
            columns: cx.global::<Store>().state().columns,
            dates: FileDates::default(),
            sort: Column::Name,
            desc: false,
            results: None,
            error: None,
            failures: 0,
            search: Task::ready(()),
            phase: Phase::Idle,
            cancel: Cancel::default(),
            slow: None,
            searching: false,
            top: 0.,
            selected: None,
            marked: None,
            marking: None,
            queued: None,
            drag: None,
            menu: None,
            notice: None,
            recall: None,
            recent: None,
            cleared: false,
            bounds: None,
            fitted: false,
            _subscriptions: [
                changed,
                left,
                // every way to close the window ends here
                cx.on_release(|this, cx| {
                    this.cancel.cancel();
                    this.save(cx);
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
        let query = this.input.read(cx).text();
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

        let page = if keep { self.top as usize / PAGE } else { 0 };
        let req = Request {
            q: self.input.read(cx).text().to_string(),
            sort: self.sort.sort().unwrap_or_default(),
            desc: self.desc,
            offset: page * PAGE,
            limit: Some(PAGE),
            ..Default::default()
        };
        let content = content::split(&req.q);
        self.phase = if delay.is_zero() { Phase::Running } else { Phase::Waiting { keep } };
        self.search = cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
                this.update(cx, |this, _| this.phase = Phase::Running).ok();
            }
            let answer = match content {
                Ok(None) => {
                    let req = req.clone();
                    cx.background_executor().spawn(async move { Conn::search(&req, &cancel) }).await
                }
                Ok(Some((names, filter))) => return Self::search_files(this, req, names, filter, cancel, keep, cx).await,
                Err(e) => Err(Error::Query(e)),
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
        }));
    }

    /// Read the files that the rest of the query finds, and show results as they come.
    async fn search_files(this: WeakEntity<Self>, req: Request, names: String, filter: Filter, cancel: Cancel, keep: bool, cx: &mut AsyncApp) {
        let names = Request { q: names, ..req.clone() };
        let mut search = content::Search::new(names, filter, cancel);
        let mut found = Vec::new();
        let mut shown = false;
        loop {
            let next = cx.background_executor().spawn(async move { (search.next(), search) });
            let step;
            (step, search) = next.await;
            let done = match step {
                Ok(step) => {
                    found.extend(step.hits);
                    step.done
                }
                Err(e) => {
                    this.update(cx, |this, cx| this.finish_search(req, Err(e), keep, cx)).ok();
                    return;
                }
            };
            // a rerun takes the place of the old results at once, so that the rows stay where they are
            if done || !keep && !found.is_empty() {
                let hits = std::mem::take(&mut found);
                let first = !std::mem::replace(&mut shown, true);
                let updated = this.update(cx, |this, cx| {
                    if first {
                        this.show(req.clone(), None, Response::default(), keep);
                    }
                    if let Some(r) = &mut this.results {
                        r.append(hits);
                    }
                    if done {
                        this.end_search();
                    }
                    cx.notify();
                });
                if updated.is_err() {
                    return;
                }
            }
            if done {
                return;
            }
        }
    }

    fn end_search(&mut self) {
        self.slow = None;
        self.searching = false;
        self.phase = Phase::Idle;
        self.selected = self.selected.filter(|s| *s < self.total());
    }

    fn show(&mut self, req: Request, conn: Option<Conn>, resp: Response, keep: bool) {
        self.error = None;
        self.failures = 0;
        if !keep {
            self.top = 0.;
            self.set_selected(None);
        }
        self.dates.search += 1;
        self.results = Some(Results {
            terms: text::highlight_terms(&req.q),
            total: resp.total,
            bytes: resp.bytes,
            pages: HashMap::from([(req.offset / PAGE, resp.hits)]),
            req,
            conn: conn.map(|c| Arc::new(Mutex::new(c))),
            fetch: None,
            at: Instant::now(),
        });
    }

    fn finish_search(&mut self, req: Request, answer: Result<(Conn, Response), Error>, keep: bool, cx: &mut Context<Self>) {
        match answer {
            Ok((conn, resp)) => {
                self.show(req, Some(conn), resp, keep);
                self.end_search();
            }
            Err(Error::Replaced) => return self.start_search(Duration::ZERO, keep, cx),
            Err(e) => {
                self.end_search();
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
                    Error::Query(_) | Error::Replaced => {}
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
        let Some(conn) = r.conn.clone() else { return };
        r.fetch = Some(cx.spawn(async move |this, cx| {
            let answer = cx.background_executor().spawn(async move { conn.lock().unwrap().ask(&req) }).await;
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

    fn total(&self) -> usize {
        self.results.as_ref().map_or(0, |r| r.total)
    }

    fn scroll_to(&mut self, top: f64, window: &Window, cx: &mut Context<Self>) {
        self.top = top.clamp(0., max_top(self.total(), list_height(window)));
        cx.notify();
    }

    fn set_selected(&mut self, ix: Option<usize>) {
        self.selected = ix;
        self.marked = None;
        self.marking = None;
        self.queued = None;
    }

    fn select(&mut self, ix: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(last) = self.total().checked_sub(1) else { return };
        let ix = ix.min(last);
        self.set_selected(Some(ix));
        let visible = list_height(window) / ROW_H as f64;
        let top = self.top.min(ix as f64).max((ix + 1) as f64 - visible);
        self.scroll_to(top, window, cx);
    }

    fn step(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let ix = self.selected.map_or(0, |s| s.saturating_add_signed(by));
        self.select(ix, window, cx);
    }

    /// Enter in the search entry searches at once: it cuts a wait short, or repeats a finished search
    /// to pick up changes on disk.
    fn search_now(&mut self, cx: &mut Context<Self>) {
        self.close_recent(cx);
        self.record(cx);
        self.recall = None; // the recalled search is the current one now
        match self.phase {
            Phase::Waiting { keep } => self.start_search(Duration::ZERO, keep, cx),
            Phase::Idle => self.start_search(Duration::ZERO, true, cx),
            // restarting would only throw away the work done so far
            Phase::Running => {}
        }
    }

    fn selected_hit(&self) -> Option<&Hit> {
        self.results.as_ref()?.hit(self.selected?)
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.selected_hit() {
            cx.open_with_system(Path::new(&h.path));
            self.record(cx);
        }
    }

    /// Tab goes from the search entry to the results or back. There is nothing else to go to, so
    /// Shift+Tab does the same.
    fn switch_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.list.is_focused(window) {
            self.input.update(cx, |i, cx| i.select_all(window, cx));
            self.focus_handle(cx).focus(window, cx);
        } else {
            self.list.focus(window, cx);
            if self.selected.is_none() {
                self.select(self.top.ceil() as usize, window, cx);
            }
        }
    }

    fn older(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recent.is_some() {
            return self.step_recent(false, cx);
        }
        if !cx.global::<Settings>().keep_history {
            return;
        }
        match &mut self.recall {
            Some(r) if r.at + 1 < r.list.len() => r.at += 1,
            Some(_) => return,
            None => {
                let draft = self.input.read(cx).text();
                let list = cx.global::<Store>().history().to_vec();
                // recalling what is there already would look as if the key did nothing
                let at = usize::from(list.first().is_some_and(|q| q == draft.trim()));
                if at >= list.len() {
                    return;
                }
                self.recall = Some(Recall { list, at, draft });
            }
        }
        self.show_recalled(window, cx);
    }

    fn newer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recent.is_some() {
            return self.step_recent(true, cx);
        }
        let Some(r) = &mut self.recall else { return };
        let first = usize::from(r.list[0] == r.draft.trim());
        if r.at > first {
            r.at -= 1;
            self.show_recalled(window, cx);
        } else if let Some(r) = self.recall.take() {
            self.input.update(cx, |i, cx| i.set_text(&r.draft, window, cx));
        }
    }

    fn show_recalled(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(r) = &self.recall {
            self.input.update(cx, |i, cx| i.set_text(&r.list[r.at], window, cx));
        }
    }

    /// Open or close the list of recent searches.
    fn toggle_recent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.recent.is_some() {
            return self.close_recent(cx);
        }
        let list = cx.global::<Store>().history().to_vec();
        if cx.global::<Settings>().keep_history && !list.is_empty() {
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
        cx.defer_in(window, |this, _, cx| this.search_now(cx));
        cx.notify();
    }

    /// Enter in the search entry.
    fn enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.recent.as_ref().and_then(|r| r.active) {
            Some(ix) => self.pick_recent(ix, window, cx),
            None => self.search_now(cx),
        }
    }

    /// What is in the entry was a search, not only the start of one: remember it.
    fn record(&self, cx: &mut App) {
        if cx.global::<Settings>().keep_history && !self.cleared {
            let query = self.input.read(cx).text();
            cx.global_mut::<Store>().record(&query);
        }
    }

    fn clear_history(&mut self, cx: &mut Context<Self>) {
        cx.global_mut::<Store>().clear_history();
        self.recall = None;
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
        });
    }

    /// Open the context menu of the selected row.
    fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.selected_hit().map(|h| h.path.clone()) else { return };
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

    fn show_menu(&mut self, menu: Entity<Menu>, target: Target, presses: Task<Option<Presses>>, window: &mut Window, cx: &mut Context<Self>) {
        let done = cx.subscribe_in(&menu, window, |this, _, Done(command), window, cx| {
            let Some(mut opened) = this.menu.take() else { return };
            // before the menu closes: only a click lets another program come to the front, and the
            // desktop forgets the click with the popup
            match (command, &opened.target) {
                (Some(Command::Edit(edit)), Target::Entry) => this.input.update(cx, |i, cx| i.run(*edit, window, cx)),
                (Some(Command::ShowColumn(column, show)), Target::Columns { .. }) => this.show_column(*column, *show, cx),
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

    fn finish_open_menu(&mut self, menu: EntityId, popup: gpui::Result<WindowHandle<Menu>>, window: &mut Window, cx: &mut Context<Self>) {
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
        } else if let Some(at) = self.input.read(cx).below_cursor() {
            self.open_entry_menu(at, window, cx);
        }
    }

    /// At the selected row instead of the mouse.
    fn open_menu_at_row(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.selected else { return };
        let marked = self.marked.take();
        self.select(ix, window, cx); // scrolls it into view
        self.marked = marked;
        let y = frame::insets(window).0 + SEARCH_H + HEADER_H + ((ix as f64 - self.top) as f32 + 1.) * ROW_H;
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
            Target::Entry | Target::Columns { from_results: false } => self.focus_handle(cx).focus(window, cx),
            Target::File { .. } | Target::Columns { from_results: true } => self.list.focus(window, cx),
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
            return;
        }
        let Some(path) = self.selected_hit().map(|h| h.path.clone()) else { return };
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
        let path = PathBuf::from(&target);
        if command.opens() {
            self.record(cx);
        }
        // only the program chooser needs it, to stay on top of this window
        let handles = (command == Command::OpenWith).then(|| raw_handles(window)).flatten();
        match command {
            Command::SelectAll => return self.select_all(window, cx),
            Command::SelectType => return self.select_type(&target, window, cx),
            // This ends in ShowItems of org.freedesktop.FileManager1, by way of the desktop portal. A
            // direct call can't bring a file manager that is already open to the front: that takes an
            // activation token, which only GPUI can get.
            Command::OpenFolder => cx.reveal_path(&path),
            _ => {}
        }
        let background = cx.background_executor().clone();
        cx.spawn(async move |this, cx| {
            let all = move || marked.map_or(vec![target], |m| m.paths.clone());
            let checked = background.spawn({
                let path = path.clone();
                async move { files::check(&path) }
            });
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
                (_, Err(e)) => Err(e),
                (Command::Open, _) => {
                    cx.update(|cx| cx.open_with_system(&path));
                    Ok(())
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
                    let paths: Vec<_> = all().into_iter().map(PathBuf::from).collect();
                    background
                        .spawn(async move { files::run_script(&script, &path, &paths, token.as_deref()) })
                        .await
                }
                (Command::OpenTerminal, _) => background.spawn(async move { files::open_terminal(&path) }).await,
                (Command::Properties, _) => files::show_properties(&path).await,
                (Command::Copy | Command::Cut, _) => {
                    let paths: Vec<_> = all().into_iter().map(PathBuf::from).collect();
                    let cut = command == Command::Cut;
                    background.spawn(async move { clipboard::set(&clipboard::files(&paths, cut)?) }).await
                }
                (Command::Trash, _) => {
                    let paths: Vec<_> = all().into_iter().map(PathBuf::from).collect();
                    let done = background.spawn(async move { files::trash(&paths) }).await;
                    this.update(cx, |this, cx| this.after_trash(cx)).ok();
                    done
                }
                (Command::OpenFolder | Command::SelectAll | Command::SelectType | Command::Edit(_) | Command::ShowColumn(..), _) => Ok(()),
            };
            this.update(cx, |this, cx| {
                this.notice = done.err();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// Files are in the trash: search again, so that their rows go.
    fn after_trash(&mut self, cx: &mut Context<Self>) {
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
        if self.selected.is_none() {
            self.select(self.top.ceil() as usize, window, cx);
        }
        if self.results.as_ref().is_some_and(|r| r.conn.is_none()) {
            return self.mark_here(|_| true, cx);
        }
        self.mark(q, |_| true, window, cx);
    }

    /// Select every result with the same extension as `path`, or every folder if it is one.
    fn select_type(&mut self, path: &str, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(r), Some(hit)) = (&self.results, self.selected_hit()) else { return };
        let kind = text::kind(path, hit.dir);
        if r.conn.is_none() {
            return self.mark_here(|h| text::kind(&h.path, h.dir) == kind, cx);
        }
        let q = text::of_kind(&r.req.q, &kind);
        // the daemon's filter can be wider, see `of_kind`
        self.mark(q, move |h| text::kind(&h.path, h.dir) == kind, window, cx);
    }

    /// Select among the results of a search in files. If that is still under way, those it finds later
    /// aren't selected.
    fn mark_here(&mut self, wanted: impl Fn(&Hit) -> bool, cx: &mut Context<Self>) {
        let Some(r) = &self.results else { return };
        let paths: Vec<_> = (0..r.total).filter_map(|ix| r.hit(ix)).filter(|h| wanted(h)).map(|h| h.path.clone()).collect();
        if paths.len() > MAX_MARKED {
            self.notice = Some(too_many(paths.len()));
        } else {
            self.marking = None;
            self.queued = None;
            let set = paths.iter().cloned().collect();
            self.marked = Some(Arc::new(Marked { paths, set }));
        }
        cx.notify();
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
                let resp = match Conn::search(&req, &Cancel::default()) {
                    Ok((_, resp)) => resp,
                    Err(Error::Query(e)) => return Err(e),
                    Err(_) => return Err("The search service didn't answer".to_string()),
                };
                if resp.total > MAX_MARKED {
                    return Err(too_many(resp.total));
                }
                let paths: Vec<_> = resp.hits.into_iter().filter(|h| wanted(h)).map(|h| h.path).collect();
                Ok(Marked {
                    set: paths.iter().cloned().collect(),
                    paths,
                })
            });
            let found = found.await;
            this.update_in(cx, |this, window, cx| {
                this.marking = None;
                let queued = this.queued.take();
                match found {
                    Ok(marked) => {
                        this.marked = Some(Arc::new(marked));
                        if let Some(command) = queued {
                            this.run_on_selected(command, window, cx);
                        }
                    }
                    Err(e) => this.notice = Some(e),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn on_wheel(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let rows = f32::from(e.delta.pixel_delta(px(ROW_H)).y) / ROW_H;
        self.scroll_to(self.top - rows as f64, window, cx);
    }

    fn on_scrollbar_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let thumb = Thumb::new(self.top, self.total(), list_height(window));
        let y = list_y(e.position.y, window);
        let on_thumb = (thumb.y..thumb.y + thumb.h).contains(&y);
        self.drag = Some(if on_thumb { y - thumb.y } else { thumb.h / 2. });
        self.drag_to(y, window, cx);
    }

    /// Follows the drag wherever the pointer goes. An element's own `on_mouse_move` is only called
    /// while the pointer is over the element, so it would stop at the edge of the window.
    fn drag_listener(cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                let moved = view.clone();
                window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Capture {
                        moved.update(cx, |this, cx| this.on_drag_move(e, window, cx));
                    }
                });
                window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                    if phase == DispatchPhase::Capture && e.button == MouseButton::Left {
                        view.update(cx, |this, cx| this.end_drag(cx));
                    }
                });
            },
        )
        .absolute()
        .size_0()
    }

    fn on_drag_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !e.dragging() {
            self.end_drag(cx);
        }
        self.drag_to(list_y(e.position.y, window), window, cx);
    }

    fn end_drag(&mut self, cx: &mut Context<Self>) {
        if self.drag.take().is_some() {
            cx.notify(); // the thumb gets its normal colour back
        }
    }

    fn drag_to(&mut self, y: f64, window: &Window, cx: &mut Context<Self>) {
        let Some(grab) = self.drag else { return };
        let height = list_height(window);
        let thumb = Thumb::new(self.top, self.total(), height);
        if height > thumb.h {
            self.scroll_to((y - grab) / (height - thumb.h) * max_top(self.total(), height), window, cx);
        }
    }

    fn render_search(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let empty = self.input.read(cx).text().is_empty();
        let c = theme::colors(cx);
        let any_recent = !cx.global::<Store>().history().is_empty();
        div().h(px(SEARCH_H)).flex_none().p(px(SEARCH_PADDING)).child(
            div()
                .size_full()
                .flex()
                .items_center()
                .bg(c.base)
                .border_1()
                .border_color(if self.focus_handle(cx).is_focused(window) { c.focused } else { c.border })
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
                    d.child(
                        div()
                            .id("clear")
                            .w(px(28.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .hover(|s| s.bg(c.hover))
                            .on_click(cx.listener(|this, _, w, cx| this.clear(w, cx)))
                            .child(svg().path("clear.svg").size(px(16.)).text_color(c.text)),
                    )
                })
                .when(cx.global::<Settings>().keep_history, |d| {
                    d.child(
                        div()
                            .id("recent")
                            .w(px(24.))
                            .h_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(self.recent.is_some(), |d| d.bg(c.hover))
                            .when(any_recent, |d| d.hover(|s| s.bg(c.hover)))
                            .on_click(cx.listener(|this, _, w, cx| this.toggle_recent(w, cx)))
                            .child(svg().path("down.svg").size(px(16.)).text_color(if any_recent { c.text } else { c.dim_text })),
                    )
                }),
        )
    }

    /// The list of recent searches, below the entry and as wide.
    fn render_recent(&self, window: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let recent = self.recent.as_ref()?;
        let c = theme::colors(cx);
        let area = frame::area(window);
        // over the lower edge of the entry, so that there is one line between them
        let top = px(frame::insets(window).0 + SEARCH_H - SEARCH_PADDING - 1.);
        let rows = recent.list.iter().enumerate().map(|(ix, query)| {
            div()
                .id(ix)
                .flex_none()
                .h(px(RECENT_H))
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
            .w(area.size.width)
            // the whole list, unless the window is very low
            .max_h((area.bottom() - top).max(px(RECENT_H)))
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

    fn render_header(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let c = theme::colors(cx);
        div()
            .h(px(HEADER_H))
            .flex_none()
            .flex()
            .border_b_1()
            .border_color(c.border)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, e: &MouseDownEvent, w, cx| this.open_column_menu(e.position, w, cx)),
            )
            .children(self.columns.iter().map(|column| {
                let sorted = self.sort == column;
                let arrow = if self.desc { "▾" } else { "▴" };
                column
                    .sized(div())
                    .id(column.title())
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(column == Column::Size, |d| d.justify_end())
                    .border_r_1()
                    .border_color(c.border)
                    .when(sorted, |d| d.bg(c.header_sorted))
                    .hover(|s| s.bg(c.hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.sort_by(column, cx)))
                    .child(column.title())
                    .when(sorted, |d| d.child(div().text_color(c.dim_text).child(arrow)))
            }))
            .child(div().flex_none().w(px(SCROLLBAR_W)))
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let found = self.results.as_ref().and_then(|r| Some((r, r.hit(ix)?)));
        // named after the file, so that a tooltip goes when another file takes the row
        let id = found.map_or(ix.into(), |(_, hit)| ElementId::from(hit.path.clone()));
        let row = div()
            .id(id)
            .absolute()
            .left_0()
            .right_0()
            .top(px(((ix as f64 - self.top) * ROW_H as f64) as f32))
            .h(px(ROW_H))
            .flex()
            .items_center();
        let Some((r, hit)) = found else {
            return row.into_any_element(); // its page is on the way
        };
        let c = theme::colors(cx);
        let (name, dir) = text::split_path(&hit.path);
        let name = text::printable(name);
        let marked = self.marked.as_ref().is_some_and(|m| m.set.contains(&hit.path));
        let selected = marked || self.selected == Some(ix);
        let bold = HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            color: Some(if selected { c.match_selected } else { c.match_text }.into()),
            ..Default::default()
        };
        let marks: Vec<_> = text::highlights(&name, &r.terms).into_iter().map(|m| (m, bold)).collect();
        let (icon, tint) = if hit.dir { ("folder.svg", c.folder) } else { ("file.svg", c.file) };

        let path = SharedString::from(text::printable(&hit.path));
        let dates = self.dates.known.get(&hit.path).map(|(_, dates)| *dates).unwrap_or_default();

        row.when(selected, |d| d.bg(c.row_selected))
            // the menu and a tooltip would lie over each other
            .when(self.menu.is_none() && self.recent.is_none(), |d| {
                d.tooltip(move |_, cx| cx.new(|_| PathTooltip(path.clone())).into())
            })
            .when(!selected, |d| d.hover(|s| s.bg(c.row_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.set_selected(Some(ix));
                    cx.notify();
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    // a right click on one of several selected files is for all of them
                    if marked {
                        this.selected = Some(ix);
                    } else {
                        this.set_selected(Some(ix));
                    }
                    this.open_menu(e.position, window, cx);
                }),
            )
            .on_click(cx.listener(|this, e: &gpui::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    this.open(cx);
                }
            }))
            .child(
                Column::Name
                    .sized(div())
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(svg().path(icon).size(px(16.)).flex_none().text_color(tint))
                    .child(div().flex_1().min_w_0().truncate().child(StyledText::new(name).with_highlights(marks))),
            )
            .children(self.columns.iter().filter(|c| *c != Column::Name).map(|column| {
                let cell = match column {
                    Column::Name => String::new(), // above
                    Column::Path => text::printable(dir),
                    Column::Extension => match text::kind(&hit.path, hit.dir) {
                        text::Kind::File(ext) => text::printable(&ext),
                        text::Kind::Folder => String::new(),
                    },
                    Column::Type => text::type_name(&text::kind(&hit.path, hit.dir)),
                    // the daemon only knows the size of a folder's own inode, which says nothing about its contents
                    Column::Size if hit.dir => String::new(),
                    Column::Size => text::size_kb(hit.size),
                    Column::Modified => text::date(hit.mtime),
                    Column::Created => text::date(dates.created),
                    Column::Accessed => text::date(dates.accessed),
                };
                column.sized(div()).truncate().when(column == Column::Size, |d| d.text_right()).child(cell)
            }))
            .into_any_element()
    }

    fn render_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (total, height) = (self.total(), list_height(window));
        // the window or the result may have shrunk
        self.top = self.top.clamp(0., max_top(total, height));
        let first = self.top as usize;
        let last = ((self.top + height / ROW_H as f64).ceil() as usize).min(total);
        self.fetch_visible(first, last, cx);
        self.fetch_dates(first, last, cx);
        let rows: Vec<_> = (first..last).map(|ix| self.render_row(ix, cx)).collect();
        let thumb = Thumb::new(self.top, total, height);
        let c = theme::colors(cx);

        div()
            .key_context("Results")
            .track_focus(&self.list) // also focuses it on a click
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .bg(c.base)
            .on_scroll(cx.listener(Self::on_wheel))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    // the sorted column is tinted all the way down, also below the last row
                    .child(
                        div().absolute().size_full().flex().children(
                            self.columns
                                .iter()
                                .map(|column| column.sized(div()).h_full().when(self.sort == column, |d| d.bg(c.sorted_column))),
                        ),
                    )
                    .children(rows),
            )
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(SCROLLBAR_W))
                    .h_full()
                    .bg(c.sorted_column)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::on_scrollbar_down))
                    .child(Self::drag_listener(cx))
                    .when(thumb.h < height, |d| {
                        d.child(
                            div()
                                .absolute()
                                .top(px(thumb.y as f32))
                                .left(px(4.))
                                .w(px(SCROLLBAR_W - 8.))
                                .h(px(thumb.h as f32))
                                .rounded(px(3.))
                                .bg(if self.drag.is_some() { c.thumb_dragged } else { c.thumb }),
                        )
                    }),
            )
            // over the rows, so that they stay where they are
            .when(self.list.is_focused(window), |d| {
                d.child(div().absolute().inset_0().border_1().border_color(c.focused))
            })
    }

    fn render_status(&self, cx: &App) -> impl IntoElement + use<> {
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
            Error::Replaced => String::new(),
        });
        let error = error.or_else(|| self.notice.as_deref().map(text::printable));
        let bytes = self.results.as_ref().filter(|r| r.bytes > 0).map(|r| text::size_short(r.bytes));
        div()
            .h(px(STATUS_H))
            .flex_none()
            .flex()
            .items_center()
            .gap_4()
            .px(px(8.))
            .border_t_1()
            .border_color(c.border)
            .children(count)
            .children(self.marked.as_ref().map(|m| format!("{} selected", text::thousands(m.paths.len() as u64))))
            .children(error.map(|e| div().flex_1().min_w_0().truncate().text_color(c.error_text).child(e)))
            .when(self.cleared, |d| d.child(div().text_color(c.dim_text).child("Search history cleared")))
            .when(self.searching, |d| d.child(div().text_color(c.dim_text).child("Searching…")))
            .child(div().ml_auto().flex_none().children(bytes))
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.clear(window, cx));
        self.focus_handle(cx).focus(window, cx);
    }
}

/// The complete path of the file under the mouse.
struct PathTooltip(SharedString);

impl Render for PathTooltip {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let c = theme::colors(cx);
        // GPUI puts the corner at the mouse, and keeps all of this inside the window. The padding
        // makes room for the pointer, and for the shadow of Grackle's own frame.
        theme::text(div(), cx).max_w(window.viewport_size().width).p(px(TOOLTIP_GAP)).child(
            div()
                .px(px(8.))
                .py(px(4.))
                .bg(c.window)
                .border_1()
                .border_color(c.border)
                .rounded(px(5.))
                .shadow_md()
                .child(self.0.clone()),
        )
    }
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

/// The parts around the list have fixed heights, so its height follows from the window's.
fn list_height(window: &Window) -> f64 {
    let (above, below) = frame::insets(window);
    (f32::from(window.viewport_size().height) - above - below - SEARCH_H - HEADER_H - STATUS_H).max(0.) as f64
}

fn list_y(window_y: gpui::Pixels, window: &Window) -> f64 {
    (f32::from(window_y) - frame::insets(window).0 - SEARCH_H - HEADER_H) as f64
}

fn max_top(total: usize, height: f64) -> f64 {
    (total as f64 - height / ROW_H as f64).max(0.)
}

struct Thumb {
    y: f64,
    h: f64,
}

impl Thumb {
    fn new(top: f64, total: usize, height: f64) -> Thumb {
        let max = max_top(total, height);
        if max == 0. {
            return Thumb { y: 0., h: height };
        }
        let h = (height * height / (total as f64 * ROW_H as f64)).max(MIN_THUMB_H).min(height);
        Thumb {
            y: top / max * (height - h),
            h,
        }
    }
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
        let page = (list_height(window) / ROW_H as f64).max(1.) as isize;
        let title = title(&self.input.read(cx).text()).into();
        let content = div()
            .key_context("Grackle")
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &SwitchFocus, w, cx| this.switch_focus(w, cx)))
            .on_action(cx.listener(|this, _: &Older, w, cx| this.older(w, cx)))
            .on_action(cx.listener(|this, _: &Newer, w, cx| this.newer(w, cx)))
            .on_action(cx.listener(|this, _: &Search, w, cx| this.enter(w, cx)))
            .on_action(cx.listener(|this, _: &ToggleRecent, w, cx| this.toggle_recent(w, cx)))
            .on_action(cx.listener(|this, _: &Up, w, cx| this.step(-1, w, cx)))
            .on_action(cx.listener(|this, _: &Down, w, cx| this.step(1, w, cx)))
            .on_action(cx.listener(move |this, _: &PageUp, w, cx| this.step(-page, w, cx)))
            .on_action(cx.listener(move |this, _: &PageDown, w, cx| this.step(page, w, cx)))
            .on_action(cx.listener(|this, _: &First, w, cx| this.select(0, w, cx)))
            .on_action(cx.listener(|this, _: &Last, w, cx| this.select(usize::MAX, w, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.open(cx)))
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
            .on_action(|_: &Quit, _, cx| cx.quit())
            .on_action(cx.listener(|this, _: &ClearHistory, _, cx| this.clear_history(cx)))
            .child(self.render_search(window, cx))
            .child(self.render_header(cx))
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
            .children(menu)
            .children(self.render_recent(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::tests::TempFile;
    use gpui::{TestAppContext, VisualTestContext, point, size};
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
        let text = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("grackle-test-{}.txt", std::process::id()));
        std::fs::write(&text, "abcd second").unwrap();
        let text = text.to_str().unwrap().to_string();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut w = stream.unwrap();
                let text = text.clone();
                std::thread::spawn(move || {
                    for line in BufReader::new(w.try_clone().unwrap()).lines().map_while(Result::ok) {
                        let req: Request = serde_json::from_str(&line).unwrap();
                        let mut resp = Response::default();
                        if req.q == "size:>lots" {
                            resp.error = Some("bad size: >lots".into());
                        } else if req.limit == Some(content::NAMES) {
                            // for a search in files: every other one is there, and has the text
                            resp.total = 1200;
                            resp.hits = (0..1200)
                                .map(|i| Hit {
                                    path: if i % 2 == 0 { text.clone() } else { "/d/gone".into() },
                                    size: 10,
                                    mtime: 1,
                                    dir: false,
                                })
                                .collect();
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
            theme::apply(&theme::System::default(), cx);
            cx.set_global(Settings::default());
            cx.set_global(store);
            crate::input::bind_keys(cx);
            crate::menu::bind_keys(cx);
            bind_keys(cx);
        });
    }

    #[gpui::test]
    fn history(cx: &mut TestAppContext) {
        let file = TempFile::new("view");
        let mut store = file.store();
        store.record("older");
        store.record("old");
        set_up(store, cx);
        let (view, cx) = cx.add_window_view(|window, cx| SearchView::new(String::new(), window, cx));
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();

        let saved = || file.store().history().to_vec();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.input.read(cx).text().to_string());
        let row = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.selected);
        let keys = |keys: &str, cx: &mut VisualTestContext| {
            cx.simulate_keystrokes(keys);
            cx.run_until_parked();
        };

        cx.update(|window, _| window.activate_window());

        // typing and emptying the entry save nothing
        let before = std::fs::read(&file.0).unwrap();
        cx.simulate_input("rep");
        cx.run_until_parked();
        keys("ctrl-a backspace", cx);
        cx.simulate_input("report");
        cx.run_until_parked();
        assert_eq!(std::fs::read(&file.0).unwrap(), before);

        // Enter searches again; Up then recalls, skipping what is there already
        keys("enter", cx);
        assert_eq!(saved(), ["report", "old", "older"]);
        keys("up", cx);
        assert_eq!(text(cx), "old");
        keys("up up up", cx);
        assert_eq!(text(cx), "older");
        view.read_with(cx, |v, _| assert_eq!(v.results.as_ref().unwrap().req.q, "older", "it searches"));
        keys("down", cx);
        assert_eq!(text(cx), "old");
        keys("down", cx);
        assert_eq!(text(cx), "report", "back at what was typed");
        keys("down", cx);
        assert_eq!((row(cx), text(cx).as_str()), (None, "report"), "Down stays in the entry");

        // what was typed comes back also if it was never a search
        keys("ctrl-a", cx);
        cx.simulate_input("dra");
        keys("up up down down", cx);
        assert_eq!(text(cx), "dra");
        assert_eq!(saved(), ["report", "old", "older"], "recalling alone saves nothing");

        // Enter takes the recalled search, and so does an edit
        keys("up up enter down", cx);
        assert_eq!(text(cx), "old");
        assert_eq!(saved(), ["old", "report", "older"]);
        keys("up", cx);
        cx.simulate_input("s");
        keys("down", cx);
        assert_eq!(text(cx), "reports");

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
        keys("ctrl-shift-delete enter", cx);
        assert_eq!(saved(), [""; 0]);
        keys("up", cx);
        assert_eq!(text(cx), "other");

        // switched off, nothing is saved or recalled
        cx.update(|_, cx| {
            cx.global_mut::<Store>().record("kept");
            cx.global_mut::<Settings>().keep_history = false;
        });
        keys("ctrl-a", cx);
        cx.simulate_input("private");
        keys("enter up", cx);
        assert_eq!((text(cx).as_str(), saved()), ("private", vec!["kept".to_string()]));

        // closing saves the search and the size
        cx.update(|_, cx| cx.global_mut::<Settings>().keep_history = true);
        keys("ctrl-a", cx);
        cx.simulate_input(" last ");
        keys("escape", cx);
        drop(view); // Grackle itself has no other hold on it
        cx.cx.update(|cx| assert_eq!(cx.windows(), []));
        assert_eq!(saved(), ["last", "kept"]);
        assert_eq!((file.store().state().width, file.store().state().height), (900., 600.));
    }

    #[gpui::test]
    fn recent_searches(cx: &mut TestAppContext) {
        let file = TempFile::new("recent");
        let mut store = file.store();
        for query in ["third", "content:second", "first"] {
            store.record(query);
        }
        set_up(store, cx);
        let (view, cx) = cx.add_window_view(|window, cx| SearchView::new(String::new(), window, cx));
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();

        let saved = || file.store().history().to_vec();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.input.read(cx).text().to_string());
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
        let button = (884., 19.);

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
        view.read_with(cx, |v, _| assert_eq!(v.selected, None));

        // Enter without a row searches for what is in the entry
        keys("alt-down enter", cx);
        assert_eq!((open(cx), text(cx).as_str()), (None, "firsts"));

        // in a low window the list scrolls
        cx.simulate_resize(size(px(900.), px(100.)));
        keys("alt-down up", cx);
        click(200., 100. - 4. - 1. - 13., cx);
        assert_eq!(text(cx), "third");

        // there is nothing to open without a history
        keys("alt-down ctrl-shift-delete", cx);
        assert_eq!(open(cx), None);
        keys("alt-down", cx);
        assert_eq!(open(cx), None);
        cx.update(|_, cx| {
            cx.global_mut::<Store>().record("kept");
            cx.global_mut::<Settings>().keep_history = false;
        });
        keys("alt-down", cx);
        assert_eq!(open(cx), None);
    }

    #[gpui::test]
    fn search_scroll_and_errors(cx: &mut TestAppContext) {
        set_up(Store::open(None), cx);
        let (view, cx) = cx.add_window_view(|window, cx| SearchView::new(String::new(), window, cx));
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.run_until_parked();

        let selected = |view: &Entity<SearchView>, cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| v.results.as_ref().and_then(|r| r.hit(v.selected?)).map(|h| h.path.clone()))
        };

        // every keystroke searches
        cx.simulate_input("år");
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        assert_eq!(selected(&view, cx), None, "the arrows stay in the entry");
        cx.simulate_keystrokes("tab");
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
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(), "år"));

        // a click focuses what is clicked
        cx.simulate_click(point(px(200.), px(68. + 30.)), Default::default());
        assert_eq!((focus(cx), selected(&view, cx).unwrap().as_str()), ((false, true), "/d/år-1"));
        cx.simulate_click(point(px(200.), px(19.)), Default::default());
        assert_eq!(focus(cx), (true, false));
        cx.simulate_keystrokes("tab");

        // the far end of a huge list: its page is fetched, and the last row is in view
        cx.simulate_keystrokes("ctrl-end");
        cx.run_until_parked();
        assert_eq!(selected(&view, cx).unwrap(), format!("/d/år-{}", TOTAL - 1));
        view.read_with(cx, |v, _| assert!((v.top + (600. - 96.) / 25. - TOTAL as f64).abs() < 1e-6));

        // dragging the scrollbar to the middle shows the middle
        cx.simulate_mouse_down(point(px(893.), px(560.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_move(point(px(893.), px(68. + 252.)), MouseButton::Left, Default::default());
        cx.simulate_mouse_up(point(px(893.), px(320.)), MouseButton::Left, Default::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert!((v.top / TOTAL as f64 - 0.5).abs() < 0.05, "{}", v.top);
            assert!(v.results.as_ref().unwrap().hit(v.top as usize + 5).is_some());
        });

        // the drag goes on outside the window, on every side, until the button is released there
        let top = |cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.top / max_top(TOTAL, 600. - 96.));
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
        view.read_with(cx, |v, _| assert_eq!(v.drag, None));
        cx.simulate_mouse_move(point(px(893.), px(320.)), None, Default::default());
        assert_eq!(top(cx), 1.);
        cx.run_until_parked();

        // a new query starts from the top; a broken one keeps the old results
        cx.simulate_keystrokes("tab end backspace");
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((v.top, v.results.as_ref().unwrap().req.q.as_str()), (0., "å")));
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
        view.read_with(cx, |v, _| assert_eq!((v.phase, v.selected), (Phase::Waiting { keep: false }, None)));
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "content:abc");
        cx.simulate_input("d");
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "content:abc");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "content:abcd");
        view.read_with(cx, |v, _| {
            let r = v.results.as_ref().unwrap();
            assert_eq!((r.total, r.bytes, v.phase, v.searching), (600, 6000, Phase::Idle, false));
            assert!((0..600).all(|ix| r.hit(ix).is_some()), "all pages are here");
        });

        // names can't be alternatives to texts, and that is said without losing the results
        cx.simulate_input("|x");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();
        assert_eq!(shown(&view, cx), "content:abcd");
        view.read_with(cx, |v, _| assert!(matches!(&v.error, Some(Error::Query(e)) if e.contains("content:"))));
        cx.simulate_keystrokes("backspace backspace");
        cx.executor().advance_clock(Duration::from_millis(400));
        cx.run_until_parked();

        // Enter repeats the search in the entry, also with a row selected, and not in the results
        let ran_at = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.results.as_ref().unwrap().at);
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("tab tab enter");
        cx.run_until_parked();
        assert_ne!(ran_at(&view, cx), before);
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("tab enter");
        cx.run_until_parked();
        assert_eq!(ran_at(&view, cx), before);
        view.read_with(cx, |v, _| assert_eq!((v.phase, v.selected), (Phase::Idle, Some(0))));

        // the clear button empties the entry and lists everything again
        cx.simulate_click(point(px(858.), px(19.)), Default::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((v.error.clone(), v.results.as_ref().unwrap().req.q.as_str()), (None, "")));

        // a right click opens the menu on that row, in a popup with the keyboard
        let menu = |view: &Entity<SearchView>, cx: &mut VisualTestContext| {
            view.read_with(cx, |v, _| {
                v.menu.as_ref().map(|m| match &m.target {
                    Target::File { path, .. } => path.clone(),
                    Target::Entry => "entry".into(),
                    Target::Columns { .. } => "columns".into(),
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
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(), v.notice.as_ref()), ("b".into(), None)));
        cx.simulate_keystrokes("tab tab end delete ctrl-x alt-enter");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(), v.notice.as_ref()), ("b".into(), None)));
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
            v.selected = Some(2);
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
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(), v.notice.as_ref()), ("".into(), None)));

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
        cx.simulate_window_decorations_change(cx.window_handle(), gpui::Decorations::Client { tiling: Default::default() });
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.simulate_click(point(px(200.), px(16. + 46. + 68. + 30.)), Default::default());
        assert_eq!(selected(&view, cx).unwrap(), "/d/-1");
        cx.simulate_keystrokes("ctrl-end");
        view.read_with(cx, |v, _| assert!((v.top + (600. - 96. - 46. - 32.) / 25. - TOTAL as f64).abs() < 1e-6));

        // Escape clears the entry or closes the window, as set
        cx.simulate_keystrokes("tab");
        cx.simulate_input("x");
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = false);
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(), ""));
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = true);
        cx.simulate_keystrokes("escape");
        cx.cx.update(|cx| assert_eq!(cx.windows(), []));
    }

    #[gpui::test]
    fn entry_menu(cx: &mut TestAppContext) {
        let file = TempFile::new("entry-menu");
        set_up(file.store(), cx);
        let (view, cx) = cx.add_window_view(|window, cx| SearchView::new("report".into(), window, cx));
        cx.simulate_resize(size(px(900.), px(600.)));
        view.update_in(cx, |v, window, cx| v.focus_handle(cx).focus(window, cx));
        cx.update(|window, _| window.activate_window());
        cx.run_until_parked();
        let text = |cx: &mut VisualTestContext| view.read_with(cx, |v, cx| v.input.read(cx).text().to_string());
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

    #[gpui::test]
    fn columns(cx: &mut TestAppContext) {
        let file = TempFile::new("columns");
        set_up(file.store(), cx);
        let (view, cx) = cx.add_window_view(|window, cx| SearchView::new("few".into(), window, cx));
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
    }

    #[test]
    fn thumb() {
        assert_eq!(Thumb::new(0., 3, 500.).h, 500., "no scrollbar when everything fits");
        let end = Thumb::new(max_top(2_400_256, 500.), 2_400_256, 500.);
        assert!((end.y + end.h - 500.).abs() < 1e-6 && end.h == MIN_THUMB_H);
    }
}
