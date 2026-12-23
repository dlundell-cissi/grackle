//! The window: search entry, result columns, status bar.

use crate::activation::{Display, Presses};
use crate::client::{Cancel, Conn, Error};
use crate::clipboard;
use crate::files;
use crate::frame;
use crate::input::{Changed, SearchInput};
use crate::menu::{self, Command, Done, Menu, Run, close_popup};
use crate::settings::Settings;
use crate::text;
use crate::theme;
use ashpd::WindowIdentifier;
use gpui::{
    AnyElement, App, Context, Div, ElementId, Entity, EntityId, FocusHandle, Focusable, FontWeight, HighlightStyle, KeyBinding, MouseButton, MouseDownEvent,
    MouseMoveEvent, Pixels, Point, ScrollEvent, SharedString, StyledText, Subscription, Task, Window, WindowHandle, actions, div, point,
    popup::PopupNotSupportedError, prelude::*, px, svg,
};
use kestrel_index::Sort;
use kestrel_index::proto::{Hit, Request, Response};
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
const MIN_THUMB_H: f64 = 28.;
/// Between the mouse and the tooltip.
const TOOLTIP_GAP: f32 = 16.;

const PAGE: usize = 500;
/// Pages kept in memory while scrolling through a huge result.
const MAX_PAGES: usize = 100;

actions!(grackle, [Up, Down, PageUp, PageDown, First, Last, Open, OpenMenu, Escape, Quit]);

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
        KeyBinding::new("menu", OpenMenu, c),
        KeyBinding::new("shift-f10", OpenMenu, c),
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

/// The context menu, and the row it was opened on: by the time a command is picked, other files may
/// have taken that row.
struct OpenedMenu {
    menu: Entity<Menu>,
    path: String,
    marked: Option<Arc<Marked>>,
    place: MenuPlace,
    /// Hears the click on an item, for the program it starts.
    presses: Task<Option<Presses>>,
    _subscriptions: [Subscription; 2],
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

/// The most files to select at once.
const MAX_MARKED: usize = 50_000;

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
    /// Selected as well, together with that row.
    marked: Option<Arc<Marked>>,
    /// The search for files to mark.
    marking: Option<Task<()>>,
    /// While the scrollbar is dragged: where on the thumb it was grabbed.
    drag: Option<f64>,
    menu: Option<OpenedMenu>,
    /// Why the last command from the menu failed.
    notice: Option<String>,
    _subscriptions: [Subscription; 3],
}

impl SearchView {
    pub fn new(query: String, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| SearchInput::new(query, cx));
        let changed = cx.subscribe_in(&input, window, |this: &mut Self, input, _: &Changed, window, cx| {
            let query = input.read(cx).text();
            this.set_title(&query, window);
            this.failures = 0;
            this.notice = None;
            // the rows on screen are about to go, so Enter must not open one of them
            this.set_selected(None);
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
            marked: None,
            marking: None,
            drag: None,
            menu: None,
            notice: None,
            _subscriptions: [
                changed,
                window.observe_button_layout_changed(|window, _| window.refresh()),
                cx.observe_window_activation(window, |this, window, cx| {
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
                    self.set_selected(None);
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

    fn set_selected(&mut self, ix: Option<usize>) {
        self.selected = ix;
        self.marked = None;
        self.marking = None;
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

    fn selected_hit(&self) -> Option<&Hit> {
        self.results.as_ref()?.hit(self.selected?)
    }

    fn open(&mut self, cx: &mut Context<Self>) {
        if let Some(h) = self.selected_hit() {
            cx.open_with_system(Path::new(&h.path));
        }
    }

    /// Open the context menu of the selected row.
    fn open_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.selected_hit().map(|h| h.path.clone()) else { return };
        self.notice = None;
        let marked = self.marked.clone();
        let menu = cx.new(|cx| Menu::new(at, PathBuf::from(&path), marked.as_ref().map_or(1, |m| m.paths.len()), cx));
        let display = window.display_handle().ok().and_then(|d| Display::new(d.as_raw()));
        let presses = cx.background_executor().spawn(async move { Presses::listen(display?) });
        let done = cx.subscribe_in(&menu, window, |this, _, Done(command), window, cx| {
            let Some(mut opened) = this.menu.take() else { return };
            // before the menu closes: only a click lets another program come to the front, and the
            // desktop forgets the click with the popup
            if let Some(command) = command {
                let presses = std::mem::replace(&mut opened.presses, Task::ready(None));
                this.run(command.clone(), opened.path.clone(), opened.marked.clone(), presses, window, cx);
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
            path,
            marked,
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

    /// For the keyboard: at the selected row instead of the mouse.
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
        self.focus_handle(cx).focus(window, cx);
        cx.notify();
    }

    /// For the keys that do the same as the menu.
    fn run_on_selected(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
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
        // only the program chooser needs it, to stay on top of this window
        let handles = (command == Command::OpenWith).then(|| raw_handles(window)).flatten();
        match command {
            Command::SelectType => return self.select_type(&target, cx),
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
                (Command::OpenFolder | Command::SelectType, _) => Ok(()),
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

    /// Select every result with the same extension as `path`, or every folder if it is one. The
    /// daemon looks them up, because only the pages that were on screen are here.
    fn select_type(&mut self, path: &str, cx: &mut Context<Self>) {
        let (Some(r), Some(hit)) = (&self.results, self.selected_hit()) else { return };
        let kind = text::kind(path, hit.dir);
        let req = Request {
            q: text::of_kind(&r.req.q, &kind),
            offset: 0,
            limit: Some(MAX_MARKED),
            ..r.req.clone()
        };
        self.marking = Some(cx.spawn(async move |this, cx| {
            let found = cx.background_executor().spawn(async move {
                let resp = match Conn::search(&req, &Cancel::default()) {
                    Ok((_, resp)) => resp,
                    Err(Error::Query(e)) => return Err(e),
                    Err(_) => return Err("The search service didn't answer".to_string()),
                };
                if resp.total > MAX_MARKED {
                    let n = text::thousands(resp.total as u64);
                    return Err(format!("{n} files are too many to select. Narrow the search first"));
                }
                // the daemon's filter can be wider, see `of_kind`
                let paths: Vec<_> = resp.hits.into_iter().filter(|h| text::kind(&h.path, h.dir) == kind).map(|h| h.path).collect();
                Ok(Marked {
                    set: paths.iter().cloned().collect(),
                    paths,
                })
            });
            let found = found.await;
            this.update(cx, |this, cx| {
                match found {
                    Ok(marked) => this.marked = Some(Arc::new(marked)),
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

        row.when(selected, |d| d.bg(c.row_selected))
            // the menu and a tooltip would lie over each other
            .when(self.menu.is_none(), |d| d.tooltip(move |_, cx| cx.new(|_| PathTooltip(path.clone())).into()))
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
            .on_action(cx.listener(|this, Run(command), w, cx| this.run_on_selected(command.clone(), w, cx)))
            .on_action(cx.listener(|this, _: &OpenMenu, w, cx| this.open_menu_at_row(w, cx)))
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
        unsafe {
            std::env::set_var("KESTREL_SOCK", &path);
            // no scripts of the user's in the menu
            std::env::set_var("XDG_DATA_HOME", "/nonexistent");
        }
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

    #[gpui::test]
    fn search_scroll_and_errors(cx: &mut TestAppContext) {
        const TOTAL: usize = 2_400_256;
        fake_daemon(TOTAL);
        cx.update(|cx| {
            theme::apply(&theme::System::default(), cx);
            cx.set_global(Settings::default());
            crate::input::bind_keys(cx);
            crate::menu::bind_keys(cx);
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

        // a right click opens the menu on that row, in a popup with the keyboard
        let menu = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.menu.as_ref().map(|m| m.path.clone()));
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

        // the keys of a menu item work without the menu, unless the entry has a use for them
        view.update(cx, |v, _| v.notice = None);
        cx.simulate_keystrokes("ctrl-c");
        cx.run_until_parked();
        view.read_with(cx, |v, _| assert_eq!(v.notice.as_deref(), Some("The file is no longer there")));
        cx.simulate_keystrokes("delete");
        assert_eq!(selected(&view, cx), None);
        cx.run_until_parked();
        cx.simulate_input("ab");
        cx.run_until_parked();
        cx.simulate_keystrokes("down home delete");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(), v.notice.as_ref()), ("b".into(), None)));
        cx.simulate_keystrokes("delete");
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
        cx.simulate_input("z");
        cx.simulate_keystrokes("backspace");
        cx.run_until_parked();
        view.read_with(cx, |v, cx| assert_eq!((v.input.read(cx).text(), v.notice.as_ref()), ("".into(), None)));

        // all of one type are selected, too many are not, and the next click selects one again
        let marked = |view: &Entity<SearchView>, cx: &mut VisualTestContext| view.read_with(cx, |v, _| v.marked.as_ref().map(|m| m.paths.len()));
        cx.simulate_click(point(px(200.), px(68. + 60.)), Default::default());
        view.update(cx, |v, cx| v.select_type("/d/-2", cx));
        cx.run_until_parked();
        assert_eq!(marked(&view, cx), None);
        view.read_with(cx, |v, _| assert!(v.notice.as_ref().unwrap().contains("too many")));
        cx.simulate_input("few");
        cx.run_until_parked();
        cx.simulate_keystrokes("down");
        view.update(cx, |v, cx| v.select_type("/d/few-0", cx));
        cx.run_until_parked();
        assert_eq!(marked(&view, cx), Some(3));
        right_click(cx, 68. + 30.);
        assert_eq!((marked(&view, cx), selected(&view, cx).unwrap()), (Some(3), "/d/few-1".into()));
        popup(&view, cx).simulate_keystrokes("escape");
        cx.run_until_parked();
        cx.simulate_click(point(px(200.), px(68. + 60.)), Default::default());
        assert_eq!(marked(&view, cx), None);
        cx.simulate_keystrokes("ctrl-a backspace");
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
        cx.simulate_input("x");
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = false);
        cx.simulate_keystrokes("escape");
        view.read_with(cx, |v, cx| assert_eq!(v.input.read(cx).text(), ""));
        cx.update(|_, cx| cx.global_mut::<Settings>().esc_closes = true);
        cx.simulate_keystrokes("escape");
        cx.cx.update(|cx| assert_eq!(cx.windows(), []));
    }

    #[test]
    fn thumb() {
        assert_eq!(Thumb::new(0., 3, 500.).h, 500., "no scrollbar when everything fits");
        let end = Thumb::new(max_top(2_400_256, 500.), 2_400_256, 500.);
        assert!((end.y + end.h - 500.).abs() < 1e-6 && end.h == MIN_THUMB_H);
    }
}
