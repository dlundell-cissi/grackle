//! The context menus of a search result, of the search entry and of the column headers, and the menu of the button
//! beside the entry. GPUI has no menu of its own. On Wayland this one gets
//! native popups, which can reach outside the window. GPUI has no popups on X11, so there it is
//! drawn inside the window.
//!
//! `Menu` holds all levels and has the keyboard. The popup of a submenu only draws its level.

use crate::columns::{Column, Columns};
use crate::files::{self, Program, Script};
use crate::icons;
use crate::input::Edit;
use crate::settings::Match;
use crate::theme::{self, Sizes};
use gpui_kit::{
    Action, AnyElement, AnyWindowHandle, App, Bounds, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, KeyBinding, MouseMoveEvent, Pixels, Point,
    SharedString, Size, Stateful, Subscription, Task, Window, WindowBackgroundAppearance, WindowBounds, WindowHandle, WindowKind, WindowOptions, actions, div,
    img, point,
    popup::{PopupAnchor, PopupConstraintAdjustment, PopupGravity, PopupOptions},
    prelude::*,
    px, size, svg,
};
use grackle_index::query::Matching;
use std::path::PathBuf;
use std::time::Duration;

const WIDTH: f32 = 290.;
const SUBMENU_WIDTH: f32 = 250.;
const ITEM_H: f32 = 27.;
const SEPARATOR_H: f32 = 9.;
/// Above the first and below the last item, including the border.
const PADDING: f32 = 5.;
/// The transparent edge of the popup that holds the shadow.
const MARGIN: f32 = 14.;
/// How far a submenu lies over the menu it belongs to.
const OVERLAP: f32 = 3.;
/// A higher menu scrolls.
const MAX_HEIGHT: f32 = 640.;
/// How long the mouse rests on an item before its submenu opens, or the one of another item closes.
/// That leaves time to cross other items on the way into a submenu.
const HOVER_DELAY: Duration = Duration::from_millis(180);

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Open,
    /// In a program from the submenu.
    OpenIn(Program),
    /// In a program picked from the desktop's own dialog.
    OpenWith,
    OpenFolder,
    OpenTerminal,
    Script(PathBuf),
    Copy,
    CopyName,
    CopyPath,
    Cut,
    SelectAll,
    SelectType,
    Rename,
    /// Files from the clipboard, into the selected folder. Not in the menu.
    Paste,
    Trash,
    /// For good, after a question. Not in the menu.
    Delete,
    Properties,
    /// On the text in the search entry.
    Edit(Edit),
    /// Show or hide a column of the results. All up to these two are for files.
    ShowColumn(Column, bool),
    /// These are in the menu of the button.
    NewWindow,
    Refresh,
    ClearHistory,
    /// Switch a way to match on or off.
    Match(Match, bool),
    Preferences,
    About,
}

impl Command {
    /// The key that does the same without the menu, as GPUI writes it.
    fn keys(&self) -> Option<&'static str> {
        Some(match self {
            Command::Open => "enter",
            Command::OpenFolder => "ctrl-enter",
            Command::Cut => "ctrl-x",
            Command::Copy => "ctrl-c",
            Command::CopyPath => "ctrl-shift-c",
            Command::SelectAll => "ctrl-a",
            Command::Rename => "f2",
            Command::Paste => "ctrl-v",
            Command::Trash => "delete",
            Command::Delete => "shift-delete",
            Command::Properties => "alt-enter",
            Command::Edit(edit) => return edit.keys(),
            Command::NewWindow => "ctrl-n",
            Command::Refresh => "ctrl-r",
            Command::Match(Match::Case, _) => "alt-c",
            Command::Match(Match::Diacritics, _) => "alt-d",
            Command::Match(Match::Path, _) => "alt-p",
            Command::Match(Match::WholeWords, _) => "alt-w",
            Command::Match(Match::Regex, _) => "alt-r",
            Command::Preferences => "ctrl-,",
            _ => return None,
        })
    }

    /// Whether it opens the file, or the place where it is.
    pub fn opens(&self) -> bool {
        matches!(
            self,
            Command::Open | Command::OpenWith | Command::OpenIn(_) | Command::OpenFolder | Command::OpenTerminal
        )
    }

    /// Whether another program's window should come to the front.
    pub fn activates(&self) -> bool {
        matches!(self, Command::OpenFolder | Command::OpenIn(_) | Command::Script(_))
    }
}

/// Run a command on the selected files.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = menu, no_json)]
pub struct Run(pub Command);

#[derive(Clone)]
enum Entry {
    Item(Command),
    /// It would do nothing now.
    Disabled(Command),
    Submenu(SharedString, Submenu),
    Separator,
}

#[derive(Clone)]
enum Submenu {
    Programs,
    Scripts(Vec<Script>),
}

use Entry::*;

fn main_entries(scripts: Vec<Script>) -> Vec<Entry> {
    let mut entries = vec![
        Item(Command::Open),
        Submenu("Open With".into(), Submenu::Programs),
        Item(Command::OpenFolder),
        Item(Command::OpenTerminal),
        Separator,
        Item(Command::Cut),
        Item(Command::Copy),
        Item(Command::CopyName),
        Item(Command::CopyPath),
        Separator,
        Item(Command::SelectAll),
        Item(Command::SelectType),
        Separator,
        Item(Command::Rename),
        Item(Command::Trash),
        Separator,
        Item(Command::Properties),
    ];
    if !scripts.is_empty() {
        entries.insert(4, Submenu("Scripts".into(), Submenu::Scripts(scripts)));
    }
    entries
}

/// `can` tells whether a command would do anything now.
fn text_entries(can: impl Fn(Edit) -> bool) -> Vec<Entry> {
    let entry = |edit| {
        if can(edit) {
            Item(Command::Edit(edit))
        } else {
            Disabled(Command::Edit(edit))
        }
    };
    vec![
        entry(Edit::Cut),
        entry(Edit::Copy),
        entry(Edit::Paste),
        entry(Edit::Delete),
        Separator,
        entry(Edit::SelectAll),
    ]
}

/// Those that are shown have a tick, and picking one switches it. Name can't be hidden.
fn column_entries(shown: &Columns) -> Vec<Entry> {
    let entry = |column| {
        let command = Command::ShowColumn(column, !shown.has(column));
        if column == Column::Name { Disabled(command) } else { Item(command) }
    };
    Column::ALL.map(entry).into()
}

/// The menu of the button. Clearing the history needs one.
fn window_entries(matching: Matching, any_history: bool) -> Vec<Entry> {
    let clear = if any_history { Item } else { Disabled };
    let mut entries = vec![Item(Command::NewWindow), Item(Command::Refresh), clear(Command::ClearHistory), Separator];
    entries.extend(Match::ALL.map(|m| Item(Command::Match(m, !m.is_on(matching)))));
    entries.extend([Separator, Item(Command::Preferences), Item(Command::About)]);
    entries
}

fn script_entries(scripts: &[Script]) -> Vec<Entry> {
    let entry = |script: &Script| match script {
        Script::File(path) => Item(Command::Script(path.clone())),
        Script::Folder(path, scripts) => Submenu(file_name(path), Submenu::Scripts(scripts.clone())),
    };
    scripts.iter().map(entry).collect()
}

fn program_entries(programs: &[Program]) -> Vec<Entry> {
    let mut entries: Vec<_> = programs.iter().cloned().map(|p| Item(Command::OpenIn(p))).collect();
    if !entries.is_empty() {
        entries.push(Separator);
    }
    entries.push(Item(Command::OpenWith));
    entries
}

fn file_name(path: &std::path::Path) -> SharedString {
    crate::text::printable(&path.file_name().unwrap_or_default().to_string_lossy()).into()
}

/// `count` files are selected. A command that works on all of them says so; the others are for the
/// file that was clicked.
fn label(command: &Command, count: usize) -> SharedString {
    let many = count > 1;
    match command {
        Command::Open if many => format!("Open {count} Items").into(),
        Command::Open => "Open".into(),
        Command::OpenIn(program) => program.name.clone().into(),
        Command::OpenWith => "Other Application…".into(),
        Command::OpenFolder => "Open Folder".into(),
        Command::OpenTerminal => "Open in Terminal".into(),
        Command::Script(path) => file_name(path),
        Command::Copy if many => format!("Copy {count} Items").into(),
        Command::Copy => "Copy".into(),
        Command::CopyName if many => format!("Copy {count} Names").into(),
        Command::CopyName => "Copy Name".into(),
        Command::CopyPath if many => format!("Copy {count} Full Paths").into(),
        Command::CopyPath => "Copy Full Path".into(),
        Command::Cut if many => format!("Cut {count} Items").into(),
        Command::Cut => "Cut".into(),
        Command::SelectAll => "Select All".into(),
        Command::SelectType => "Select All of This Type".into(),
        Command::Rename => "Rename".into(),
        Command::Paste => "Paste Into Folder".into(),
        Command::Delete => "Delete Permanently".into(),
        Command::Trash if many => format!("Move {count} Items to Trash").into(),
        Command::Trash => "Move to Trash".into(),
        Command::Properties if many => format!("Properties of {count} Items").into(),
        Command::Properties => "Properties".into(),
        Command::Edit(Edit::Cut) => "Cut".into(),
        Command::Edit(Edit::Copy) => "Copy".into(),
        Command::Edit(Edit::Paste) => "Paste".into(),
        Command::Edit(Edit::Delete) => "Delete".into(),
        Command::Edit(Edit::SelectAll) => "Select All".into(),
        Command::ShowColumn(column, _) => column.title().into(),
        Command::NewWindow => "New Window".into(),
        Command::Refresh => "Refresh".into(),
        Command::ClearHistory => "Clear History".into(),
        Command::Match(Match::Case, _) => "Match Case".into(),
        Command::Match(Match::Diacritics, _) => "Match Diacritics".into(),
        Command::Match(Match::Path, _) => "Match Path".into(),
        Command::Match(Match::WholeWords, _) => "Match Whole Words".into(),
        Command::Match(Match::Regex, _) => "Regular Expressions".into(),
        Command::Preferences => "Preferences".into(),
        Command::About => "About Grackle".into(),
    }
}

/// "ctrl-shift-c" as people write it: "Ctrl+Shift+C".
fn key_label(keys: &str) -> String {
    let capital = |key: &str| key[..1].to_uppercase() + &key[1..];
    keys.split('-').map(capital).collect::<Vec<_>>().join("+")
}

actions!(menu, [Up, Down, Left, Right, Pick, Close]);

pub fn bind_keys(cx: &mut App) {
    let c = Some("Menu");
    cx.bind_keys([
        KeyBinding::new("up", Up, c),
        KeyBinding::new("down", Down, c),
        KeyBinding::new("left", Left, c),
        KeyBinding::new("right", Right, c),
        KeyBinding::new("enter", Pick, c),
        KeyBinding::new("escape", Close, c),
    ]);
    // the same commands without the menu, when the results have the focus; Enter is up to the window
    let commands = main_entries(Vec::new()).into_iter().filter_map(|e| match e {
        Item(command) if command != Command::Open => Some(command),
        _ => None,
    });
    let commands = commands.chain([Command::Paste, Command::Delete]);
    let more = [("ctrl-insert", Command::Copy), ("shift-insert", Command::Paste)];
    cx.bind_keys(more.map(|(keys, command)| KeyBinding::new(keys, Run(command), Some("Results"))));
    cx.bind_keys(commands.filter_map(|command| Some(KeyBinding::new(command.keys()?, Run(command), Some("Results")))));
}

/// The menu is done: a command was picked, or it was closed without one. A way to match leaves it open.
pub struct Done(pub Option<Command>);

pub struct Menu {
    focus: FocusHandle,
    /// Where it was asked for, in the main window.
    at: Point<Pixels>,
    /// It goes to the left from there, and not to the right.
    to_left: bool,
    count: usize,
    /// The menu itself, and the submenus that are open.
    levels: Vec<Level>,
    /// Tells one submenu from the next at the same level.
    last_id: usize,
    /// None until they are known.
    programs: Option<Vec<Program>>,
    /// The submenu to open when the programs are known: its level, its item and `select`.
    wanted: Option<(usize, usize, bool)>,
    /// Waits until the mouse rests.
    hover: Option<Task<()>>,
    /// The window with the first level, if that is a popup.
    popup: Option<AnyWindowHandle>,
    in_popup: bool,
    hidden: bool,
    _load: Task<()>,
}

struct Level {
    id: usize,
    entries: Vec<Entry>,
    active: Option<usize>,
    /// The item of the level before that this is the submenu of.
    parent: usize,
    popup: Option<WindowHandle<SubmenuView>>,
}

impl EventEmitter<Done> for Menu {}

impl Focusable for Menu {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// Open `menu` in a native popup of `parent`. Call this while handling the press that asks for the
/// menu: the desktop only lets a popup take the keyboard and mouse in answer to one. Fails where
/// GPUI has no popups; then draw the menu inside the window.
pub fn open_popup(menu: Entity<Menu>, parent: AnyWindowHandle, cx: &mut App) -> Task<gpui_kit::Result<WindowHandle<Menu>>> {
    let margin = point(px(MARGIN), px(MARGIN));
    let (at, to_left, panel) = menu.update(cx, |menu, cx| {
        menu.in_popup = true;
        (menu.at, menu.to_left, panel_size(&menu.levels[0].entries, 0, theme::sizes(cx)))
    });
    let options = popup_options(
        panel,
        PopupOptions {
            parent,
            // The desktop puts the popup's corner on a corner of this. With the margin on all sides,
            // the corner of the visible panel is at the mouse, whichever way the menu opens.
            anchor_rect: Bounds::from_corners(at - margin, at + margin),
            anchor: if to_left { PopupAnchor::TopRight } else { PopupAnchor::TopLeft },
            gravity: if to_left { PopupGravity::BottomLeft } else { PopupGravity::BottomRight },
            constraint_adjustment: PopupConstraintAdjustment::FLIP_X
                | PopupConstraintAdjustment::FLIP_Y
                | PopupConstraintAdjustment::SLIDE_X
                | PopupConstraintAdjustment::SLIDE_Y,
            offset: Point::default(),
            grab: true,
        },
    );
    cx.open_window(options, move |window, cx| {
        menu.update(cx, |menu, _| menu.popup = Some(Window::window_handle(window)));
        menu.focus_handle(cx).focus(window, cx);
        menu
    })
}

/// Close the popup and those of its submenus. Not at once: the popup may be handling a click, and
/// closing it tells the `SearchView`, which may be busy as well.
pub fn close_popup(popup: WindowHandle<Menu>, cx: &mut App) {
    cx.defer(move |cx| {
        // the last one first, as Wayland wants it
        let submenus = popup.update(cx, |menu, _, _| menu.levels.drain(1..).rev().filter_map(|l| l.popup).collect::<Vec<_>>());
        for submenu in submenus.unwrap_or_default() {
            submenu.update(cx, |_, window, _| window.remove_window()).ok();
        }
        popup.update(cx, |_, window, _| window.remove_window()).ok();
    });
}

/// `panel` is what can be seen of the popup.
fn popup_options(panel: Size<Pixels>, options: PopupOptions) -> WindowOptions {
    let margins = px(2. * MARGIN);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::new(
            Point::default(),
            size(panel.width + margins, panel.height + margins),
        ))),
        window_background: WindowBackgroundAppearance::Transparent,
        titlebar: None,
        kind: WindowKind::AnchoredPopup(options),
        ..Default::default()
    }
}

impl Menu {
    /// For the file `path`, one of `count` selected ones.
    pub fn new(at: Point<Pixels>, path: PathBuf, count: usize, cx: &mut Context<Self>) -> Self {
        let icons = icons::for_programs(cx);
        let programs = cx.background_executor().spawn(async move { files::programs(&path, &icons) });
        let load = cx.spawn(async move |this, cx| {
            let programs = programs.await;
            this.update(cx, |this, cx| {
                this.programs = Some(programs);
                if let Some((level, ix, select)) = this.wanted.take()
                    && this.levels.get(level).is_some_and(|l| l.active == Some(ix))
                {
                    this.open_submenu(level, select, cx);
                }
            })
            .ok();
        });
        Self::with_entries(at, main_entries(files::scripts()), count, load, cx)
    }

    /// For the text in the search entry.
    pub fn for_text(at: Point<Pixels>, can: impl Fn(Edit) -> bool, cx: &mut Context<Self>) -> Self {
        Self::with_entries(at, text_entries(can), 1, Task::ready(()), cx)
    }

    /// For the column headers.
    pub fn for_columns(at: Point<Pixels>, shown: &Columns, cx: &mut Context<Self>) -> Self {
        Self::with_entries(at, column_entries(shown), 1, Task::ready(()), cx)
    }

    /// For the button beside the search entry. `at` is its lower right corner.
    pub fn for_window(at: Point<Pixels>, matching: Matching, any_history: bool, cx: &mut Context<Self>) -> Self {
        let menu = Self::with_entries(at, window_entries(matching, any_history), 1, Task::ready(()), cx);
        Menu { to_left: true, ..menu }
    }

    /// For the button: show what is on now, and stay open.
    pub fn set_matching(&mut self, matching: Matching, any_history: bool, cx: &mut Context<Self>) {
        self.levels[0].entries = window_entries(matching, any_history);
        cx.notify();
    }

    fn with_entries(at: Point<Pixels>, entries: Vec<Entry>, count: usize, load: Task<()>, cx: &mut Context<Self>) -> Self {
        Menu {
            focus: cx.focus_handle(),
            at,
            to_left: false,
            count,
            levels: vec![Level {
                id: 0,
                entries,
                active: None,
                parent: 0,
                popup: None,
            }],
            last_id: 0,
            programs: None,
            wanted: None,
            hover: None,
            popup: None,
            in_popup: false,
            hidden: false,
            _load: load,
        }
    }

    pub fn move_into_window(&mut self, cx: &mut Context<Self>) {
        self.in_popup = false;
        cx.notify();
    }

    /// The menu is done, but its popups are still needed.
    pub fn hide(&mut self, cx: &mut Context<Self>) {
        self.hidden = true;
        self.hover = None;
        self.wanted = None;
        cx.notify();
    }

    /// The level that the keyboard is in.
    fn current(&self) -> usize {
        self.levels.iter().rposition(|l| l.active.is_some()).unwrap_or(0)
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let current = self.current();
        self.close_submenus(current, cx);
        let level = &mut self.levels[current];
        level.active = Some(next(&level.entries, level.active, forward));
        cx.notify();
    }

    fn left(&mut self, cx: &mut Context<Self>) {
        // a submenu that the mouse opened has no active item yet, and closes as well
        self.close_submenus(self.current().saturating_sub(1), cx);
    }

    fn right(&mut self, cx: &mut Context<Self>) {
        self.open_submenu(self.current(), true, cx);
    }

    fn pick(&mut self, cx: &mut Context<Self>) {
        let current = self.current();
        let level = &self.levels[current];
        match level.active.map(|ix| &level.entries[ix]) {
            Some(Item(command)) => cx.emit(Done(Some(command.clone()))),
            Some(Submenu(..)) => self.open_submenu(current, true, cx),
            _ => {}
        }
    }

    fn close_submenus(&mut self, level: usize, cx: &mut Context<Self>) {
        self.hover = None;
        self.wanted = None;
        for level in self.levels.drain(level + 1..).rev() {
            if let Some(popup) = level.popup {
                cx.defer(move |cx| {
                    popup.update(cx, |_, window, _| window.remove_window()).ok();
                });
            }
        }
        cx.notify();
    }

    /// Open the submenu of the active item of `level`, if it has one. `select` its first item, for
    /// the keyboard.
    fn open_submenu(&mut self, level: usize, select: bool, cx: &mut Context<Self>) {
        let Some(parent) = self.levels[level].active else { return };
        let Submenu(_, submenu) = self.levels[level].entries[parent].clone() else {
            return;
        };
        if let Some(open) = self.levels.get_mut(level + 1)
            && open.parent == parent
        {
            if select && open.active.is_none() {
                open.active = Some(next(&open.entries, None, true));
            }
            return cx.notify();
        }
        let entries = match (submenu, &self.programs) {
            (Submenu::Scripts(scripts), _) => script_entries(&scripts),
            (Submenu::Programs, Some(programs)) => program_entries(programs),
            (Submenu::Programs, None) => {
                self.close_submenus(level, cx);
                self.wanted = Some((level, parent, select));
                return;
            }
        };
        self.close_submenus(level, cx);
        self.last_id += 1;
        let id = self.last_id;
        self.levels.push(Level {
            id,
            active: select.then(|| next(&entries, None, true)),
            entries,
            parent,
            popup: None,
        });
        if self.in_popup {
            self.open_submenu_popup(level + 1, cx);
        }
        cx.notify();
    }

    fn open_submenu_popup(&mut self, level: usize, cx: &mut Context<Self>) {
        let sizes = theme::sizes(cx);
        let above = &self.levels[level - 1];
        let Some(parent) = above.popup.map(AnyWindowHandle::from).or(self.popup) else {
            return;
        };
        let Level { id, entries, parent: item, .. } = &self.levels[level];
        let id = *id;
        // `anchor_rect` is narrower than the panel, so that the margins of the two overlap
        let x = MARGIN + MARGIN + OVERLAP;
        let anchor_rect = Bounds::new(
            point(px(x), item_top(&above.entries, *item, sizes)),
            size(
                panel_size(&above.entries, level - 1, sizes).width - px(2. * (MARGIN + OVERLAP)),
                px(sizes.high(ITEM_H)),
            ),
        );
        let options = popup_options(
            panel_size(entries, level, sizes),
            PopupOptions {
                parent,
                anchor_rect,
                anchor: PopupAnchor::TopRight,
                gravity: PopupGravity::BottomRight,
                constraint_adjustment: PopupConstraintAdjustment::FLIP_X | PopupConstraintAdjustment::SLIDE_X | PopupConstraintAdjustment::SLIDE_Y,
                offset: Point::default(),
                // the keyboard stays with the first popup
                grab: false,
            },
        );
        let menu = cx.entity();
        let popup = cx.open_window(options, move |_, cx| {
            cx.new(|cx| SubmenuView {
                level,
                id,
                _changed: cx.observe(&menu, |_, _, cx| cx.notify()),
                menu,
            })
        });
        cx.spawn(async move |this, cx| {
            let popup = match popup.await {
                Ok(popup) => popup,
                Err(e) => return eprintln!("grackle: can't open a submenu: {e:#}"),
            };
            let kept = this.update(cx, |this, _| match this.levels.get_mut(level) {
                Some(l) if l.id == id => {
                    l.popup = Some(popup);
                    true
                }
                _ => false,
            });
            if !kept.unwrap_or(false) {
                // it was closed before it opened
                popup.update(cx, |_, window, _| window.remove_window()).ok();
            }
        })
        .detach();
    }

    /// The mouse is on an item.
    fn point_at(&mut self, level: usize, ix: usize, cx: &mut Context<Self>) {
        // the mouse may have crossed other items on its way into the submenu
        for l in 1..=level {
            self.levels[l - 1].active = Some(self.levels[l].parent);
        }
        if self.levels[level].active == Some(ix) {
            if level + 1 == self.levels.len() || self.levels[level + 1].parent == ix {
                return;
            }
        } else {
            self.levels[level].active = Some(ix);
        }
        cx.notify();
        self.hover = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HOVER_DELAY).await;
            this.update(cx, |this, cx| {
                let Some(l) = this.levels.get(level).filter(|l| l.active == Some(ix)) else {
                    return;
                };
                if matches!(l.entries[ix], Submenu(..)) {
                    this.open_submenu(level, false, cx);
                } else {
                    this.close_submenus(level, cx);
                }
            })
            .ok();
        }));
    }

    fn render_item(&self, level: usize, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let c = theme::colors(cx);
        let entry = &self.levels[level].entries[ix];
        let (label, right, icon) = match entry {
            Separator => {
                let line = div().w_full().h(px(1.)).bg(c.border);
                return div().flex_none().h(px(SEPARATOR_H)).flex().items_center().child(line).into_any_element();
            }
            Item(command) | Disabled(command) => {
                let icon = match command {
                    Command::OpenIn(program) => Some(program.icon.clone().map(|path| img(path).size_full().into_any_element())),
                    // in line with the programs
                    Command::OpenWith => Some(None),
                    Command::ShowColumn(_, show) => Some((!show).then(|| {
                        let color = if matches!(entry, Disabled(_)) { c.dim_text } else { c.text };
                        svg().path("check.svg").size_full().text_color(color).into_any_element()
                    })),
                    _ => None,
                };
                (label(command, self.count), command.keys().map(key_label), icon)
            }
            Submenu(label, _) => (label.clone(), Some("▸".to_string()), None),
        };
        let disabled = matches!(entry, Disabled(_));
        // at the right, also when it is off
        let tick_box = match entry {
            Item(Command::Match(_, switch_on)) => Some(!switch_on),
            _ => None,
        };
        let tick_box = tick_box.map(|on| {
            let tick = || svg().path("check.svg").size(px(12.)).text_color(c.tick());
            div()
                .flex_none()
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(3.))
                .border_1()
                .border_color(if on { c.progress } else { c.dim_text })
                .when(on, |d| d.bg(c.progress).child(tick()))
        });
        div()
            .id(ix)
            .flex_none()
            .h(px(theme::sizes(cx).high(ITEM_H)))
            .mx(px(4.))
            .px(px(10.))
            .rounded(px(4.))
            .flex()
            .items_center()
            .gap(px(8.))
            .whitespace_nowrap()
            .when(disabled, |d| d.text_color(c.dim_text))
            .when(self.levels[level].active == Some(ix) && !disabled, |d| d.bg(c.row_selected))
            .children(icon.map(|icon| div().flex_none().size(px(16.)).children(icon)))
            .child(div().flex_1().min_w_0().truncate().child(label))
            .children(right.map(|keys| div().flex_none().text_color(c.dim_text).child(keys)))
            .children(tick_box)
            .on_mouse_move(cx.listener(move |this, _: &MouseMoveEvent, _, cx| {
                if level < this.levels.len() {
                    this.point_at(level, ix, cx);
                }
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                if level >= this.levels.len() {
                    return;
                }
                this.point_at(level, ix, cx);
                match &this.levels[level].entries[ix] {
                    Item(command) => cx.emit(Done(Some(command.clone()))),
                    Disabled(_) => {}
                    _ => this.open_submenu(level, false, cx),
                }
            }))
            .into_any_element()
    }

    fn render_panel(&self, level: usize, bounds: Bounds<Pixels>, cx: &mut Context<Self>) -> Stateful<Div> {
        let c = theme::colors(cx);
        div()
            .id(("panel", level))
            .absolute()
            .left(bounds.origin.x)
            .top(bounds.origin.y)
            .w(bounds.size.width)
            .h(bounds.size.height)
            .py(px(PADDING - 1.))
            .flex()
            .flex_col()
            // only needed inside a very low window, or with very many programs or scripts
            .overflow_y_scroll()
            .bg(c.window)
            .border_1()
            .border_color(c.border)
            .rounded(px(7.))
            .shadow_md()
            // a press between the items doesn't close the menu
            .occlude()
            .on_any_mouse_down(|_, _, cx| cx.stop_propagation())
            .children((0..self.levels[level].entries.len()).map(|ix| self.render_item(level, ix, cx)))
    }

    fn render_panels(&self, window: &Window, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        if self.hidden {
            return Vec::new();
        }
        let sizes = theme::sizes(cx);
        if self.in_popup {
            let bounds = Bounds::new(point(px(MARGIN), px(MARGIN)), panel_size(&self.levels[0].entries, 0, sizes));
            return vec![self.render_panel(0, bounds, cx)];
        }
        let area = crate::frame::area(window);
        let panel = panel_size(&self.levels[0].entries, 0, sizes);
        let left = if self.to_left { panel.width } else { px(0.) };
        let mut bounds = place(self.at - point(left, px(0.)), panel, area);
        let mut panels = vec![self.render_panel(0, bounds, cx)];
        for level in 1..self.levels.len() {
            let y = bounds.top() + item_top(&self.levels[level - 1].entries, self.levels[level].parent, sizes);
            bounds = place_beside(bounds, y, panel_size(&self.levels[level].entries, level, sizes), area);
            panels.push(self.render_panel(level, bounds, cx));
        }
        panels
    }
}

impl Render for Menu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // covers the window, so that a press outside the menu closes it and does nothing else
        theme::text(div(), cx)
            .absolute()
            .inset_0()
            .occlude()
            .track_focus(&self.focus)
            .key_context("Menu")
            .on_action(cx.listener(|this, _: &Up, _, cx| this.step(false, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.step(true, cx)))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.left(cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.right(cx)))
            .on_action(cx.listener(|this, _: &Pick, _, cx| this.pick(cx)))
            .on_action(cx.listener(|_, _: &Close, _, cx| cx.emit(Done(None))))
            .on_any_mouse_down(cx.listener(|_, _, _, cx| cx.emit(Done(None))))
            .children(self.render_panels(window, cx))
    }
}

/// The popup of a submenu.
struct SubmenuView {
    menu: Entity<Menu>,
    level: usize,
    id: usize,
    _changed: Subscription,
}

impl Render for SubmenuView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let panel = self.menu.update(cx, |menu, cx| {
            let level = menu.levels.get(self.level).filter(|l| l.id == self.id && !menu.hidden)?;
            let bounds = Bounds::new(point(px(MARGIN), px(MARGIN)), panel_size(&level.entries, self.level, theme::sizes(cx)));
            Some(menu.render_panel(self.level, bounds, cx))
        });
        theme::text(div(), cx).size_full().relative().children(panel)
    }
}

/// The item after or before `active`, skipping separators and disabled items and going round at the ends.
fn next(entries: &[Entry], active: Option<usize>, forward: bool) -> usize {
    let n = entries.len();
    let start = active.unwrap_or(if forward { n - 1 } else { 0 });
    (1..=n)
        .map(|i| if forward { (start + i) % n } else { (start + n - i) % n })
        .find(|ix| !matches!(entries[*ix], Separator | Disabled(_)))
        .unwrap_or(start)
}

fn height(entries: &[Entry], sizes: Sizes) -> f32 {
    let height = |e: &Entry| if matches!(e, Separator) { SEPARATOR_H } else { sizes.high(ITEM_H) };
    entries.iter().map(height).sum()
}

fn panel_size(entries: &[Entry], level: usize, sizes: Sizes) -> Size<Pixels> {
    let width = if level == 0 { WIDTH } else { SUBMENU_WIDTH };
    size(px(sizes.wide(width)), px((height(entries, sizes) + 2. * PADDING).min(MAX_HEIGHT)))
}

/// Where a submenu's panel starts for its first item to be beside item `ix`, from the panel's top.
fn item_top(entries: &[Entry], ix: usize, sizes: Sizes) -> Pixels {
    px(height(&entries[..ix], sizes))
}

/// Beside `menu`, on the right if there is room, and no lower than fits.
fn place_beside(menu: Bounds<Pixels>, y: Pixels, size: Size<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let height = size.height.min(area.size.height);
    let right = menu.right() - px(OVERLAP);
    let x = if right + size.width > area.right() {
        menu.left() + px(OVERLAP) - size.width
    } else {
        right
    };
    Bounds::new(
        point(x.min(area.right() - size.width).max(area.left()), y.min(area.bottom() - height).max(area.top())),
        gpui_kit::size(size.width, height),
    )
}

/// Inside the window, with a corner at the mouse: the menu goes to the other side of it where there
/// is no room. The desktop does the same for a popup.
fn place(at: Point<Pixels>, size: Size<Pixels>, area: Bounds<Pixels>) -> Bounds<Pixels> {
    let axis = |at: Pixels, len: Pixels, start: Pixels, end: Pixels| {
        let len = len.min(end - start);
        let pos = if at + len > end { at - len } else { at };
        // neither side has room
        (pos.min(end - len).max(start), len)
    };
    let (x, width) = axis(at.x, size.width, area.left(), area.right());
    let (y, height) = axis(at.y, size.height, area.top(), area.bottom());
    Bounds::new(point(x, y), gpui_kit::size(width, height))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_the_window() {
        let area = Bounds::new(point(px(4.), px(4.)), size(px(900.), px(600.)));
        let menu = panel_size(&main_entries(Vec::new()), 0, Sizes { text: 14. });
        for (x, y) in [(5., 5.), (450., 300.), (900., 600.), (5., 600.), (900., 5.)] {
            let at = point(px(x), px(y));
            let m = place(at, menu, area);
            assert_eq!((area.intersect(&m), m.size), (m, menu), "menu at {at:?}");
            assert!(m.left() == at.x || m.right() == at.x);
        }
        // in a window that is too small it fills the window, and scrolls
        let small = Bounds::new(area.origin, size(px(300.), px(100.)));
        let m = place(point(px(50.), px(50.)), menu, small);
        assert_eq!((m.top(), m.bottom(), m.size.width), (small.top(), small.bottom(), menu.width));
    }

    #[test]
    fn steps_over_separators() {
        let entries = main_entries(Vec::new());
        let n = |active, forward| next(&entries, active, forward);
        assert_eq!(n(None, true), 0);
        assert_eq!(n(Some(3), true), 5);
        assert_eq!(n(Some(5), false), 3);
        assert_eq!(n(Some(entries.len() - 1), true), 0);
        assert_eq!(n(None, false), entries.len() - 1);
    }

    #[test]
    fn steps_over_disabled_items() {
        // nothing is selected and there is nothing to paste
        let entries = text_entries(|edit| edit == Edit::SelectAll);
        assert_eq!([(None, true), (Some(5), true), (Some(5), false)].map(|(a, f)| next(&entries, a, f)), [5; 3]);
        let entries = text_entries(|edit| edit != Edit::Paste);
        assert_eq!((next(&entries, Some(1), true), next(&entries, Some(3), false)), (3, 1));
    }

    #[test]
    fn columns() {
        let entries = column_entries(&Columns::default());
        assert!(matches!(entries[0], Disabled(Command::ShowColumn(Column::Name, false))));
        assert!(
            matches!(entries[1], Item(Command::ShowColumn(Column::Path, false))),
            "it is shown, so this hides it"
        );
        assert!(matches!(entries[2], Item(Command::ShowColumn(Column::Extension, true))));
        assert_eq!(entries.len(), Column::ALL.len());
    }

    #[test]
    fn ways_to_match() {
        let matching = Matching {
            path: true,
            ..Default::default()
        };
        let entries = window_entries(matching, false);
        assert!(matches!(entries[2], Disabled(Command::ClearHistory)));
        assert!(matches!(entries[4], Item(Command::Match(Match::Case, true))));
        assert!(
            matches!(entries[6], Item(Command::Match(Match::Path, false))),
            "it is on, so this switches it off"
        );
        assert!(matches!(window_entries(matching, true)[2], Item(Command::ClearHistory)));
    }

    #[test]
    fn submenus_stay_in_the_window() {
        let area = Bounds::new(point(px(0.), px(0.)), size(px(900.), px(600.)));
        let sub = size(px(SUBMENU_WIDTH), px(200.));
        let menu = |x| Bounds::new(point(px(x), px(100.)), size(px(WIDTH), px(300.)));
        assert_eq!(place_beside(menu(10.), px(130.), sub, area).origin, point(px(10. + WIDTH - OVERLAP), px(130.)));
        let left = place_beside(menu(600.), px(550.), sub, area);
        assert_eq!((left.right(), left.bottom()), (px(600. + OVERLAP), px(600.)));
    }

    #[test]
    fn keys_as_people_write_them() {
        assert_eq!(["ctrl-shift-c", "delete", "ctrl-,"].map(key_label), ["Ctrl+Shift+C", "Delete", "Ctrl+,"]);
    }
}
