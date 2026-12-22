//! The window: search entry, result columns, status bar.

use crate::client::{Cancel, Conn, Error};
use crate::frame;
use crate::input::{Changed, SearchInput};
use crate::settings::Settings;
use crate::text;
use crate::theme::{self, Theme};
use gpui::{
    AnyElement, App, Context, Div, Entity, FocusHandle, Focusable, FontWeight, HighlightStyle, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent,
    ScrollEvent, StyledText, Subscription, Task, Window, actions, div, prelude::*, px, svg,
};
use kestrel_index::Sort;
use kestrel_index::proto::{Hit, Request, Response};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const SEARCH_H: f32 = 38.;
const HEADER_H: f32 = 30.;
const STATUS_H: f32 = 28.;
const ROW_H: f32 = 25.;
const SCROLLBAR_W: f32 = 14.;
const MIN_THUMB_H: f64 = 28.;

const PAGE: usize = 500;
/// Pages kept in memory while scrolling through a huge result.
const MAX_PAGES: usize = 100;

actions!(grackle, [Up, Down, PageUp, PageDown, First, Last, Open, Escape, Quit]);

pub fn bind_keys(cx: &mut App) {
    let c = Some("Grackle");
    cx.bind_keys([
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new("pageup", PageUp, c),
        KeyBinding::new("pagedown", PageDown, c),
        KeyBinding::new("ctrl-home", First, c),
        KeyBinding::new("ctrl-end", Last, c),
        KeyBinding::new("enter", Open, c),
        KeyBinding::new("escape", Escape, c),
        KeyBinding::new("ctrl-q", Quit, c),
        KeyBinding::new("ctrl-w", Quit, c),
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

pub struct SearchView {
    input: Entity<SearchInput>,
    sort: Sort,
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
    /// While the scrollbar is dragged: where on the thumb it was grabbed.
    drag: Option<f64>,
    _subscriptions: [Subscription; 2],
}

impl SearchView {
    pub fn new(query: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| SearchInput::new(query, cx));
        let changed = cx.subscribe_in(&input, window, |this: &mut Self, input, _: &Changed, window, cx| {
            let query = input.read(cx).text();
            this.set_title(&query, window);
            this.failures = 0;
            // the rows on screen are about to go, so Enter must not open one of them
            this.selected = None;
            this.start_search(typing_delay(&query), false, cx);
        });
        let mut this = SearchView {
            input,
            sort: Sort::Name,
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
            drag: None,
            _subscriptions: [changed, window.observe_button_layout_changed(|window, _| window.refresh())],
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
            sort: self.sort,
            desc: self.desc,
            offset: page * PAGE,
            limit: Some(PAGE),
            ..Default::default()
        };
        self.phase = if delay.is_zero() { Phase::Running } else { Phase::Waiting { keep } };
        self.search = cx.spawn(async move |this, cx| {
            if !delay.is_zero() {
                cx.background_executor().timer(delay).await;
                this.update(cx, |this, _| this.phase = Phase::Running).ok();
            }
            let answer = {
                let req = req.clone();
                cx.background_executor().spawn(async move { Conn::search(&req, &cancel) }).await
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

    fn finish_search(&mut self, req: Request, answer: Result<(Conn, Response), Error>, keep: bool, cx: &mut Context<Self>) {
        self.slow = None;
        self.searching = false;
        self.phase = Phase::Idle;
        match answer {
            Ok((conn, resp)) => {
                self.error = None;
                self.failures = 0;
                if !keep {
                    self.top = 0.;
                    self.selected = None;
                }
                self.selected = self.selected.filter(|s| *s < resp.total);
                self.results = Some(Results {
                    terms: text::highlight_terms(&req.q),
                    total: resp.total,
                    bytes: resp.bytes,
                    pages: HashMap::from([(req.offset / PAGE, resp.hits)]),
                    req,
                    conn: Arc::new(Mutex::new(conn)),
                    fetch: None,
                    at: Instant::now(),
                });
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
                    Error::Query(_) => {}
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

    fn sort_by(&mut self, sort: Sort, cx: &mut Context<Self>) {
        // biggest and newest first is what one looks for in those columns
        self.desc = if self.sort == sort {
            !self.desc
        } else {
            matches!(sort, Sort::Size | Sort::Mtime)
        };
        self.sort = sort;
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

    fn select(&mut self, ix: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(last) = self.total().checked_sub(1) else { return };
        let ix = ix.min(last);
        self.selected = Some(ix);
        let visible = list_height(window) / ROW_H as f64;
        let top = self.top.min(ix as f64).max((ix + 1) as f64 - visible);
        self.scroll_to(top, window, cx);
    }

    fn step(&mut self, by: isize, window: &Window, cx: &mut Context<Self>) {
        let ix = self.selected.map_or(0, |s| s.saturating_add_signed(by));
        self.select(ix, window, cx);
    }

    /// Enter opens the selected row. With none selected it searches at once: it cuts a wait short,
    /// or repeats a finished search to pick up changes on disk.
    fn enter(&mut self, cx: &mut Context<Self>) {
        match self.phase {
            _ if self.selected.is_some() => self.open(cx),
            Phase::Waiting { keep } => self.start_search(Duration::ZERO, keep, cx),
            Phase::Idle => self.start_search(Duration::ZERO, true, cx),
            // restarting would only throw away the work done so far
            Phase::Running => {}
        }
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        let hit = self.results.as_ref().and_then(|r| r.hit(self.selected?));
        if let Some(h) = hit {
            cx.open_with_system(Path::new(&h.path));
        }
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

    fn on_mouse_move(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !e.dragging() {
            self.drag = None;
        }
        self.drag_to(list_y(e.position.y, window), window, cx);
    }

    fn drag_to(&mut self, y: f64, window: &Window, cx: &mut Context<Self>) {
        let Some(grab) = self.drag else { return };
        let height = list_height(window);
        let thumb = Thumb::new(self.top, self.total(), height);
        if height > thumb.h {
            self.scroll_to((y - grab) / (height - thumb.h) * max_top(self.total(), height), window, cx);
        }
    }

    fn render_search(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let empty = self.input.read(cx).text().is_empty();
        let c = theme::colors(cx);
        div().h(px(SEARCH_H)).flex_none().p(px(4.)).child(
            div()
                .size_full()
                .flex()
                .items_center()
                .bg(c.base)
                .border_1()
                .border_color(c.entry_border)
                .child(div().flex_1().h_full().min_w_0().px(px(6.)).child(self.input.clone()))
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
                }),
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
            .children(COLUMNS.map(|(title, sort)| {
                let sorted = self.sort == sort;
                let arrow = if self.desc { "▾" } else { "▴" };
                column(sort)
                    .id(title)
                    .h_full()
                    .flex()
                    .items_center()
                    .gap_1()
                    .when(sort == Sort::Size, |d| d.justify_end())
                    .border_r_1()
                    .border_color(c.border)
                    .when(sorted, |d| d.bg(c.header_sorted))
                    .hover(|s| s.bg(c.hover))
                    .on_click(cx.listener(move |this, _, _, cx| this.sort_by(sort, cx)))
                    .child(title)
                    .when(sorted, |d| d.child(div().text_color(c.dim_text).child(arrow)))
            }))
            .child(div().flex_none().w(px(SCROLLBAR_W)))
    }

    fn render_row(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let row = div()
            .id(ix)
            .absolute()
            .left_0()
            .right_0()
            .top(px(((ix as f64 - self.top) * ROW_H as f64) as f32))
            .h(px(ROW_H))
            .flex()
            .items_center();
        let Some((r, hit)) = self.results.as_ref().and_then(|r| Some((r, r.hit(ix)?))) else {
            return row.into_any_element(); // its page is on the way
        };
        let c = theme::colors(cx);
        let (name, dir) = text::split_path(&hit.path);
        let name = text::printable(name);
        let selected = self.selected == Some(ix);
        let bold = HighlightStyle {
            font_weight: Some(FontWeight::BOLD),
            color: Some(if selected { c.match_selected } else { c.match_text }.into()),
            ..Default::default()
        };
        let marks: Vec<_> = text::highlights(&name, &r.terms).into_iter().map(|m| (m, bold)).collect();
        let (icon, tint) = if hit.dir { ("folder.svg", c.folder) } else { ("file.svg", c.file) };

        row.when(selected, |d| d.bg(c.row_selected))
            .when(!selected, |d| d.hover(|s| s.bg(c.row_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.selected = Some(ix);
                    cx.notify();
                }),
            )
            .on_click(cx.listener(|this, e: &gpui::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    this.open(cx);
                }
            }))
            .child(
                column(Sort::Name)
                    .flex()
                    .items_center()
                    .gap(px(5.))
                    .child(svg().path(icon).size(px(16.)).flex_none().text_color(tint))
                    .child(div().flex_1().min_w_0().truncate().child(StyledText::new(name).with_highlights(marks))),
            )
            .child(column(Sort::Path).truncate().child(text::printable(dir)))
            // the daemon only knows the size of a folder's own inode, which says nothing about its contents
            .child(
                column(Sort::Size)
                    .text_right()
                    .whitespace_nowrap()
                    .child(if hit.dir { String::new() } else { text::size_kb(hit.size) }),
            )
            .child(column(Sort::Mtime).whitespace_nowrap().child(text::date(hit.mtime)))
            .into_any_element()
    }

    fn render_list(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (total, height) = (self.total(), list_height(window));
        // the window or the result may have shrunk
        self.top = self.top.clamp(0., max_top(total, height));
        let first = self.top as usize;
        let last = ((self.top + height / ROW_H as f64).ceil() as usize).min(total);
        self.fetch_visible(first, last, cx);
        let rows: Vec<_> = (first..last).map(|ix| self.render_row(ix, cx)).collect();
        let thumb = Thumb::new(self.top, total, height);
        let c = theme::colors(cx);

        div()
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
                        div()
                            .absolute()
                            .size_full()
                            .flex()
                            .children(COLUMNS.map(|(_, sort)| column(sort).h_full().when(self.sort == sort, |d| d.bg(c.sorted_column)))),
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
        });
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
            .children(error.map(|e| div().flex_1().min_w_0().truncate().text_color(c.error_text).child(e)))
            .when(self.searching, |d| d.child(div().text_color(c.dim_text).child("Searching…")))
            .child(div().ml_auto().flex_none().children(bytes))
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |i, cx| i.clear(window, cx));
        self.focus_handle(cx).focus(window, cx);
    }
}

fn title(query: &str) -> String {
    if query.is_empty() {
        "Grackle".to_string()
    } else {
        format!("{query} - Grackle")
    }
}

const COLUMNS: [(&str, Sort); 4] = [("Name", Sort::Name), ("Path", Sort::Path), ("Size", Sort::Size), ("Date Modified", Sort::Mtime)];

/// The box of one column, the same in the header, the rows and the background.
fn column(sort: Sort) -> Div {
    let d = div().px(px(8.)).overflow_hidden();
    match sort {
        Sort::Size => d.flex_none().w(px(120.)),
        Sort::Mtime => d.flex_none().w(px(150.)),
        _ => d.flex_1().min_w_0(),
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
        let Theme { colors, font } = cx.global();
        let (c, font) = (*colors, font.clone());
        let page = (list_height(window) / ROW_H as f64).max(1.) as isize;
        let title = title(&self.input.read(cx).text()).into();
        let content = div()
            .key_context("Grackle")
            .flex()
            .flex_col()
            .on_action(cx.listener(|this, _: &Up, w, cx| this.step(-1, w, cx)))
            .on_action(cx.listener(|this, _: &Down, w, cx| this.step(1, w, cx)))
            .on_action(cx.listener(move |this, _: &PageUp, w, cx| this.step(-page, w, cx)))
            .on_action(cx.listener(move |this, _: &PageDown, w, cx| this.step(page, w, cx)))
            .on_action(cx.listener(|this, _: &First, w, cx| this.select(0, w, cx)))
            .on_action(cx.listener(|this, _: &Last, w, cx| this.select(usize::MAX, w, cx)))
            .on_action(cx.listener(|this, _: &Open, _, cx| this.enter(cx)))
            .on_action(cx.listener(|this, _: &Escape, w, cx| {
                if cx.global::<Settings>().esc_closes {
                    w.remove_window();
                } else {
                    this.clear(w, cx);
                }
            }))
            .on_action(|_: &Quit, _, cx| cx.quit())
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .child(self.render_search(cx))
            .child(self.render_header(cx))
            .child(self.render_list(window, cx))
            .child(self.render_status(cx));
        div()
            .size_full()
            .text_color(c.text)
            .font_family(font)
            .text_size(px(14.))
            .line_height(px(20.))
            .child(frame::frame(content, title, window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext, point, size};
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::UnixListener;

    /// Answers like the daemon: `total` files called `<query>-<index>`, a query error for "size:>lots".
    fn fake_daemon(total: usize) {
        let path = std::env::temp_dir().join(format!("grackle-test-{}.sock", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let listener = UnixListener::bind(&path).unwrap();
        // the only test that reads the environment
        unsafe { std::env::set_var("KESTREL_SOCK", &path) };
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut w = stream.unwrap();
                std::thread::spawn(move || {
                    for line in BufReader::new(w.try_clone().unwrap()).lines().map_while(Result::ok) {
                        let req: Request = serde_json::from_str(&line).unwrap();
                        let mut resp = Response::default();
                        if req.q == "size:>lots" {
                            resp.error = Some("bad size: >lots".into());
                        } else {
                            resp.total = total;
                            let end = total.min(req.offset + req.limit.unwrap());
                            resp.hits = (req.offset..end)
                                .map(|i| Hit {
                                    path: format!("/d/{}-{i}", req.q),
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

    #[gpui::test]
    fn search_scroll_and_errors(cx: &mut TestAppContext) {
        const TOTAL: usize = 2_400_256;
        fake_daemon(TOTAL);
        cx.update(|cx| {
            theme::apply(&theme::System::default(), cx);
            cx.set_global(Settings::default());
            crate::input::bind_keys(cx);
            bind_keys(cx);
        });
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
        cx.simulate_keystrokes("down down");
        assert_eq!(selected(&view, cx).unwrap(), "/d/år-1");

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

        // a new query starts from the top; a broken one keeps the old results
        cx.simulate_keystrokes("backspace");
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
        cx.simulate_keystrokes("down ctrl-a");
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

        // Enter repeats the search when no row is selected, and doesn't when one is
        let ran_at = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.results.as_ref().unwrap().at);
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("enter");
        cx.run_until_parked();
        assert_ne!(ran_at(&view, cx), before);
        let before = ran_at(&view, cx);
        cx.simulate_keystrokes("down enter");
        cx.run_until_parked();
        assert_eq!(ran_at(&view, cx), before);
        view.read_with(cx, |v, _| assert_eq!((v.phase, v.selected), (Phase::Idle, Some(0))));

        // the clear button empties the entry and lists everything again
        cx.simulate_click(point(px(882.), px(19.)), Default::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!((v.error.clone(), v.results.as_ref().unwrap().req.q.as_str()), (None, "")));

        // with Grackle's own frame, the mouse still hits the row it points at and the last row fits
        cx.simulate_window_decorations_change(cx.window_handle(), gpui::Decorations::Client { tiling: Default::default() });
        cx.update(|window, _| window.refresh());
        cx.run_until_parked();
        cx.simulate_click(point(px(200.), px(16. + 46. + 68. + 30.)), Default::default());
        assert_eq!(selected(&view, cx).unwrap(), "/d/-1");
        cx.simulate_keystrokes("ctrl-end");
        view.read_with(cx, |v, _| assert!((v.top + (600. - 96. - 46. - 32.) / 25. - TOTAL as f64).abs() < 1e-6));

        // Escape clears the entry or closes the window, as set
        cx.simulate_input("x");
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = false);
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(), ""));
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = true);
        cx.simulate_keystrokes("escape");
        cx.cx.update(|cx| assert!(cx.windows().is_empty()));
    }

    #[test]
    fn thumb() {
        assert_eq!(Thumb::new(0., 3, 500.).h, 500., "no scrollbar when everything fits");
        let end = Thumb::new(max_top(2_400_256, 500.), 2_400_256, 500.);
        assert!((end.y + end.h - 500.).abs() < 1e-6 && end.h == MIN_THUMB_H);
    }
}
