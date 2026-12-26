//! The Preferences dialog, on Ctrl+, and in the menu. A change counts at once and is saved, so it has no OK.

use crate::icons;
use crate::question;
use crate::settings::{Settings, Switch};
use crate::state::Store;
use crate::theme::{self, Font, SYSTEM};
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants};
use gpui_kit::component::select::{Select, SelectDelegate, SelectEvent, SelectItem, SelectState};
use gpui_kit::component::switch::Switch as SwitchBox;
use gpui_kit::component::{IndexPath, Sizable, WindowExt};
use gpui_kit::{AnyElement, App, Context, DismissEvent, Entity, SharedString, StyleRefinement, Subscription, Task, Window, div, prelude::*, px};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// One line of a list: what is chosen, and how the list calls it.
#[derive(Clone)]
struct Item<T> {
    value: T,
    name: SharedString,
}

impl<T: Clone + PartialEq> SelectItem for Item<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.name.clone()
    }

    fn value(&self) -> &T {
        &self.value
    }
}

/// The lines of a list, in groups with a line between them.
struct Groups<T> {
    all: Vec<Vec<Item<T>>>,
    /// Those that fit what is searched for, without empty groups.
    shown: Shown<T>,
    /// The same, for `preview`: a `SelectState` doesn't let go of this delegate.
    outside: Rc<RefCell<Shown<T>>>,
}

type Shown<T> = Rc<Vec<Vec<Item<T>>>>;

impl<T: Clone + PartialEq + 'static> SelectDelegate for Groups<T> {
    type Item = Item<T>;

    fn sections_count(&self, _: &App) -> usize {
        self.shown.len()
    }

    fn items_count(&self, section: usize) -> usize {
        self.shown.get(section).map_or(0, Vec::len)
    }

    fn item(&self, ix: IndexPath) -> Option<&Item<T>> {
        self.shown.get(ix.section)?.get(ix.row)
    }

    fn position<V>(&self, value: &V) -> Option<IndexPath>
    where
        Item<T>: SelectItem<Value = V>,
        V: PartialEq,
    {
        self.shown.iter().enumerate().find_map(|(section, items)| {
            let row = items.iter().position(|i| SelectItem::value(i) == value)?;
            Some(IndexPath::default().section(section).row(row))
        })
    }

    fn perform_search(&mut self, query: &str, _: &mut Window, _: &mut App) -> Task<()> {
        let fitting = |group: &Vec<Item<T>>| group.iter().filter(|i| i.matches(query)).cloned().collect::<Vec<_>>();
        self.shown = Rc::new(self.all.iter().map(fitting).filter(|g| !g.is_empty()).collect());
        *self.outside.borrow_mut() = self.shown.clone();
        Task::ready(())
    }

    fn render_section_header(&self, section: usize, _: &mut Window, cx: &mut App) -> Option<AnyElement> {
        if self.shown.len() < 2 {
            return None;
        }
        // gpui-kit gives all of these the height of the first, so that one is there too, without a line
        let line = div().h_px().w_full().when(section > 0, |d| d.bg(theme::colors(cx).separator()));
        Some(div().h(px(5.)).w_full().flex().items_center().child(line).into_any_element())
    }
}

type List<T> = Entity<SelectState<Groups<T>>>;

struct Preferences {
    icons: List<SharedString>,
    theme: List<SharedString>,
    /// Whether a theme with two styles is dark.
    family: List<Option<String>>,
    /// In points.
    size: List<Option<f32>>,
    style: List<Option<bool>>,
    /// Whether times have AM and PM.
    time: List<Option<bool>>,
    _subscriptions: Vec<Subscription>,
}

pub fn open(window: &mut Window, cx: &mut App) {
    if window.has_active_dialog(cx) {
        return;
    }
    let preferences = cx.new(|cx| Preferences::new(window, cx));
    window.open_dialog(cx, move |dialog, _, cx| {
        dialog
            .w(px(theme::sizes(cx).wide(450.)))
            // the results behind it show what a change does, so they aren't dimmed
            .overlay(false)
            .child(preferences.clone())
    });
}

/// `keep` gets what is chosen in the list. `show` gets what Up and Down go to, and what was chosen before if the list is
/// closed without choosing another.
fn list<T: Clone + PartialEq + 'static>(
    groups: Vec<Vec<(T, SharedString)>>,
    now: &T,
    window: &mut Window,
    cx: &mut Context<Preferences>,
    show: Option<fn(&T, &mut App)>,
    keep: impl Fn(&mut Preferences, T, &mut Window, &mut Context<Preferences>) + 'static,
) -> (List<T>, Vec<Subscription>) {
    let item = |(value, name)| Item { value, name };
    let all: Vec<Vec<_>> = groups.into_iter().map(|g| g.into_iter().map(item).collect()).collect();
    // for a few, looking is faster than typing
    let many = all.iter().map(Vec::len).sum::<usize>() > 10;
    let shown = Rc::new(all.clone());
    let outside = Rc::new(RefCell::new(shown.clone()));
    let groups = Groups {
        all,
        shown,
        outside: outside.clone(),
    };
    let at = groups.position(now).unwrap_or_default();
    let list = cx.new(|cx| SelectState::new(groups, Some(at), window, cx).searchable(many));
    let previewing = Rc::new(Cell::new(false));
    let kept = previewing.clone();
    let chosen = cx.subscribe_in(&list, window, move |this, _, event, window, cx| {
        let SelectEvent::Confirm(value) = event;
        kept.set(false);
        if let Some(value) = value {
            keep(this, value.clone(), window, cx);
            window.defer(cx, question::tell_problem);
        }
    });
    let mut subscriptions = vec![chosen];
    if let Some(show) = show {
        subscriptions.extend(preview(&list, outside, previewing, show, cx));
    }
    (list, subscriptions)
}

fn preview<T: Clone + PartialEq + 'static>(
    list: &List<T>,
    shown: Rc<RefCell<Shown<T>>>,
    previewing: Rc<Cell<bool>>,
    show: fn(&T, &mut App),
    cx: &mut Context<Preferences>,
) -> [Subscription; 3] {
    let state = list.clone();
    let go_back = {
        let previewing = previewing.clone();
        move |cx: &mut App| {
            if previewing.take()
                && let Some(value) = state.read(cx).selected_value().cloned()
            {
                show(&value, cx);
            }
        }
    };
    let on_release = go_back.clone();
    let state = list.clone();
    [
        // this comes after the list has moved. While it is closed, it is on what is chosen
        cx.observe_keystrokes(move |_, event, _, cx| {
            if !["up", "down"].contains(&event.keystroke.key.as_str()) {
                return;
            }
            let list = state.read(cx);
            let Some(at) = list.selected_index(cx) else { return };
            let value = shown.borrow().get(at.section).and_then(|g| g.get(at.row)).map(|i| i.value.clone());
            if let Some(value) = value
                && (previewing.get() || list.selected_value() != Some(&value))
            {
                previewing.set(true);
                show(&value, cx);
            }
        }),
        cx.subscribe(list, move |_, _, _: &DismissEvent, cx| go_back(cx)),
        // also when the window closes with the list open
        cx.on_release(move |_, cx| on_release(cx)),
    ]
}

impl Preferences {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let keep_font = |cx: &mut App| {
            let font = theme::chosen(cx).font.clone();
            cx.global_mut::<Settings>().set_font(font);
        };
        let Font { family: now, size } = theme::chosen(cx).font.clone();
        let (now, families) = families(now, cx.text_system().all_font_names());
        let names = with_system(families.into_iter().map(|f| (f.clone(), f.into())));
        let (family, on_family) = list(names, &now, window, cx, Some(show_family), move |_, family, _, cx| {
            show_family(&family, cx);
            keep_font(cx);
        });
        let names = with_system(sizes(size).into_iter().map(|s| (s, s.to_string().into())));
        // not shown before it is chosen: the open list would grow with it, and the line that Up and Down are on be elsewhere
        let (size, on_size) = list(names, &size, window, cx, None, move |_, size, _, cx| {
            theme::change(|c| c.font.size = size, cx);
            keep_font(cx);
        });
        let choices = icons::choices()
            .into_iter()
            .map(|part| part.into_iter().map(|i| (i.id, i.name)).collect())
            .collect();
        let (icons, on_icons) = list(
            choices,
            &icons::current(cx),
            window,
            cx,
            Some(|id, cx| icons::choose(id, cx)),
            |_, id, _, cx| {
                icons::choose(&id, cx);
                cx.global_mut::<Settings>().set_icon_theme(id.to_string());
            },
        );
        let names = theme::groups().map(|g| g.into_iter().map(|n| (n.clone(), n)).collect()).to_vec();
        let current = theme::chosen(cx).name.clone();
        let (theme, on_theme) = list(names, &current, window, cx, Some(show_theme), |this, name, window, cx| {
            show_theme(&name, cx);
            cx.global_mut::<Settings>().set_theme(name.to_string());
            let style = Self::style(cx);
            this.style.update(cx, |list, cx| list.set_selected_value(&style, window, cx));
        });
        let styles = [(None, SYSTEM), (Some(false), "Light"), (Some(true), "Dark")].map(|(v, n)| (v, n.into()));
        let (style, on_style) = list(vec![styles.to_vec()], &Self::style(cx), window, cx, None, |_, dark, _, cx| {
            theme::change(|c| c.dark = dark, cx);
            cx.global_mut::<Settings>().set_dark(dark);
        });
        let formats = [(None, SYSTEM), (Some(false), "24h"), (Some(true), "12h")].map(|(v, n)| (v, n.into()));
        let now = cx.global::<Settings>().twelve_hours;
        let (time, on_time) = list(vec![formats.to_vec()], &now, window, cx, None, |_, twelve, _, cx| {
            cx.global_mut::<Settings>().set_twelve_hours(twelve);
            cx.refresh_windows();
        });
        Preferences {
            family,
            size,
            icons,
            theme,
            style,
            time,
            _subscriptions: [on_family, on_size, on_icons, on_theme, on_style, on_time].into_iter().flatten().collect(),
        }
    }

    /// What the list of styles shows. A theme with one style shows that; what was chosen for the others stays saved.
    fn style(cx: &App) -> Option<bool> {
        if theme::has_styles(&theme::chosen(cx).name) {
            theme::chosen(cx).dark
        } else {
            Some(theme::is_dark(cx))
        }
    }

    fn select<T: Clone + PartialEq + 'static>(name: &'static str, list: &List<T>, note: Option<SharedString>, cx: &App) -> impl IntoElement {
        let select = Select::new(list)
            .small()
            .disabled(note.is_some())
            .menu_max_h(px(theme::sizes(cx).high(26.) * 10.))
            .accessibility_label(name);
        row(name, note, div().flex_none().w(px(theme::sizes(cx).wide(200.))).child(select), cx)
    }
}

/// A list that begins with the desktop's, which has no value.
fn with_system<T>(items: impl Iterator<Item = (T, SharedString)>) -> Vec<Vec<(Option<T>, SharedString)>> {
    let items: Vec<_> = items.map(|(value, name)| (Some(value), name)).collect();
    [vec![(None, SYSTEM.into())], items].into_iter().filter(|part| !part.is_empty()).collect()
}

/// The fonts to choose from, and the chosen one as it is written there. That one is there even if it isn't installed.
fn families(now: Option<String>, installed: Vec<String>) -> (Option<String>, Vec<String>) {
    // names with a dot are for the system's own use
    let mut families: Vec<_> = installed.into_iter().filter(|f| !f.starts_with('.')).collect();
    let now = now.map(|now| {
        families.iter().find(|f| f.eq_ignore_ascii_case(&now)).cloned().unwrap_or_else(|| {
            families.push(now.clone());
            now
        })
    });
    families.sort_by_key(|f| f.to_lowercase());
    (now, families)
}

/// The sizes to choose from, in points. The chosen one is there too, if it was written in the file.
fn sizes(now: Option<f32>) -> Vec<f32> {
    let mut sizes = vec![6., 7., 8., 9., 10., 11., 12., 13., 14., 15., 16., 18., 20., 24.];
    if let Some(now) = now.filter(|s| !sizes.contains(s)) {
        sizes.push(now);
    }
    sizes.sort_by(f32::total_cmp);
    sizes
}

fn show_family(family: &Option<String>, cx: &mut App) {
    theme::change(|c| c.font.family = family.clone(), cx);
}

fn show_theme(name: &SharedString, cx: &mut App) {
    theme::change(|c| c.name = name.clone(), cx);
}

fn switch(name: &'static str, note: Option<&'static str>, which: Switch, on: bool, cx: &App) -> impl IntoElement {
    let switch = SwitchBox::new(name)
        .small()
        .checked(on)
        .accessibility_label(name)
        .on_change(move |on, window, cx| {
            cx.global_mut::<Settings>().switch(which, *on);
            if which == Switch::History && !on {
                cx.global_mut::<Store>().delete_history();
            }
            window.defer(cx, question::tell_problem);
            cx.refresh_windows();
        });
    row(name, note.map(Into::into), switch, cx)
}

fn row(name: &'static str, note: Option<SharedString>, control: impl IntoElement, cx: &App) -> impl IntoElement {
    let note = note.map(|note| div().text_xs().text_color(theme::colors(cx).dim_text).child(note));
    div()
        .flex()
        .items_center()
        .gap_4()
        .child(div().flex_1().min_w_0().child(name).children(note))
        .child(control)
}

fn group(title: &'static str) -> GroupBox {
    let content = StyleRefinement::default().p_3().gap_2p5();
    GroupBox::new().id(title).outline().title(title).gap_1p5().content_style(content)
}

impl Render for Preferences {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // of the theme that is chosen, and not the one that Up and Down show: the lines would jump
        let theme = self.theme.read(cx).selected_value().cloned().unwrap_or_default();
        let one_style = (!theme::has_styles(&theme)).then(|| format!("{theme} has only one style").into());
        let s: &Settings = cx.global();
        div()
            .flex()
            .flex_col()
            .gap_4()
            // the size of the results: gpui-kit's normal text is larger, see `apply_to_kit`
            .text_sm()
            .child(
                group("Appearance")
                    .child(Self::select("Font", &self.family, None, cx))
                    .child(Self::select("Font Size", &self.size, None, cx))
                    .child(Self::select("Icons", &self.icons, None, cx))
                    .child(Self::select("Theme", &self.theme, None, cx))
                    .child(Self::select("Style", &self.style, one_style, cx))
                    .child(Self::select("Time Format", &self.time, None, cx)),
            )
            .child(
                group("Results")
                    .child(switch("Folders First", None, Switch::FoldersFirst, s.folders_first, cx))
                    .child(switch("Natural Sort", None, Switch::NaturalSort, s.natural_sort, cx))
                    .child(switch("Show Hidden Files", None, Switch::HiddenFiles, s.show_hidden_files, cx)),
            )
            .child(
                group("General")
                    .child(switch(
                        "Exit on Escape",
                        Some("Otherwise Escape clears the search"),
                        Switch::EscCloses,
                        s.esc_closes,
                        cx,
                    ))
                    .child(switch(
                        "Keep History",
                        Some("Turning off deletes saved searches"),
                        Switch::History,
                        s.search_history_enabled,
                        cx,
                    )),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_was_chosen_is_in_the_lists() {
        let fonts = |now: Option<&str>| families(now.map(String::from), ["b", "A", ".C"].map(String::from).to_vec());
        let is = |now: Option<&str>, all: &[&str]| (now.map(String::from), all.iter().map(|f| f.to_string()).collect::<Vec<_>>());
        assert_eq!(fonts(None), is(None, &["A", "b"]));
        assert_eq!(fonts(Some("a")), is(Some("A"), &["A", "b"]));
        assert_eq!(fonts(Some("Aa")), is(Some("Aa"), &["A", "Aa", "b"]));
        assert_eq!((sizes(None).len(), sizes(Some(12.)).len()), (14, 14));
        assert_eq!(sizes(Some(5.5))[..2], [5.5, 6.]);
    }
}
