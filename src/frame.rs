//! The title bar, shadow and resize edges, in GNOME's style. They are only drawn when the desktop
//! doesn't decorate windows itself; to have them everywhere, ask for `WindowDecorations::Client` in main.rs.

use crate::theme::{self, Colors};
use gpui::{
    AnyElement, App, Bounds, BoxShadow, CursorStyle, Decorations, Div, FontWeight, MouseButton, Pixels, ResizeEdge, SharedString, Tiling, Window, WindowButton,
    WindowButtonLayout, div, img, point, prelude::*, px, rgba, svg,
};

const TITLE_H: f32 = 46.;
const RADIUS: f32 = 15.;
/// The transparent margin that holds the shadow, and where the mouse can grab the edges.
const MARGIN: f32 = 16.;

/// The edges that touch the screen or another window, if Grackle draws the frame. Those have no margin.
fn tiling(window: &Window) -> Option<Tiling> {
    match window.window_decorations() {
        Decorations::Server => None,
        Decorations::Client { tiling } => Some(tiling),
    }
}

/// What the frame takes from the window's height: above and below the content.
pub fn insets(window: &Window) -> (f32, f32) {
    let Some(t) = tiling(window) else { return (0., 0.) };
    let title = if window.is_fullscreen() { 0. } else { TITLE_H };
    (margin(t.top) + title, margin(t.bottom))
}

/// Where a menu can be: the window without its shadow, and a little away from the edges.
pub fn area(window: &Window) -> Bounds<Pixels> {
    let gap = |tiled: Option<bool>| px(4. + tiled.map_or(0., margin));
    let t = tiling(window);
    let size = window.viewport_size();
    Bounds::from_corners(
        point(gap(t.map(|t| t.left)), gap(t.map(|t| t.top))),
        point(size.width - gap(t.map(|t| t.right)), size.height - gap(t.map(|t| t.bottom))),
    )
}

fn margin(tiled: bool) -> f32 {
    if tiled { 0. } else { MARGIN }
}

/// Put `content` in a frame, or fill the window with it if the desktop draws one.
pub fn frame(content: Div, title: SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(t) = tiling(window) else {
        window.set_client_inset(px(0.));
        return content.size_full().bg(theme::colors(cx).window).into_any_element();
    };
    window.set_client_inset(px(MARGIN));
    let c = theme::colors(cx);
    let round = |a: bool, b: bool| px(if a || b { 0. } else { RADIUS });
    let shadow = |y, blur, spread, color| {
        BoxShadow::new(px(0.), px(y), rgba(color).into())
            .blur_radius(px(blur))
            .spread_radius(px(spread))
    };

    div()
        .size_full()
        .relative()
        .pt(px(margin(t.top)))
        .pb(px(margin(t.bottom)))
        .pl(px(margin(t.left)))
        .pr(px(margin(t.right)))
        .child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(c.window)
                .rounded_tl(round(t.top, t.left))
                .rounded_tr(round(t.top, t.right))
                .rounded_bl(round(t.bottom, t.left))
                .rounded_br(round(t.bottom, t.right))
                .when(!t.is_tiled(), |d| {
                    d.shadow(vec![shadow(2., 12., 0., 0x00000059), shadow(0., 0., 1., 0x00000026)])
                })
                .when(!window.is_fullscreen(), |d| d.child(title_bar(title, c, window, cx)))
                .child(content.flex_1().min_h_0().w_full()),
        )
        .children(resize_edges(t))
        .into_any_element()
}

fn title_bar(title: SharedString, c: Colors, window: &mut Window, cx: &mut App) -> impl IntoElement + use<> {
    let layout = cx.button_layout().unwrap_or_else(WindowButtonLayout::linux_default);
    // the compositor swallows the button's release once it moves the window, so a press starts a
    // move only when the mouse moves: otherwise there would be no double clicks
    let pressed = window.use_keyed_state("title pressed", cx, |_, _| false);
    let window = &*window;
    let side = |buttons: &[Option<WindowButton>]| {
        div()
            .flex()
            .items_center()
            .gap(px(13.))
            .children(buttons.iter().flatten().filter_map(|b| button(*b, c, window)))
    };
    let (down, up) = (pressed.clone(), pressed.clone());

    div()
        .id("title bar")
        .relative()
        .h(px(TITLE_H))
        .flex_none()
        .flex()
        .items_center()
        .justify_between()
        .px(px(12.))
        .on_mouse_down(MouseButton::Left, move |_, _, cx| down.update(cx, |p, _| *p = true))
        .on_mouse_up(MouseButton::Left, move |_, _, cx| up.update(cx, |p, _| *p = false))
        .on_mouse_move(move |e, window, cx| {
            if pressed.update(cx, |p, _| std::mem::take(p)) && e.dragging() {
                window.start_window_move();
            }
        })
        .on_mouse_down(MouseButton::Right, |e, window, _| window.show_window_menu(e.position))
        .on_click(|e, window, _| {
            if e.click_count() == 2 {
                window.zoom_window();
            }
        })
        .child(
            div()
                .absolute()
                .inset_0()
                .px(px(130.))
                .flex()
                .items_center()
                .child(div().w_full().text_center().truncate().font_weight(FontWeight::BOLD).child(title))
                .text_color(if window.is_window_active() { c.strong_text } else { c.dim_text }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(13.))
                .when(layout.left[0].is_some(), |d| d.child(side(&layout.left)))
                .child(img("icon.svg").size(px(20.))),
        )
        .child(side(&layout.right))
}

/// None if the desktop can't do what the button is for.
fn button(button: WindowButton, c: Colors, window: &Window) -> Option<impl IntoElement + use<>> {
    let can = window.window_controls();
    let icon = match button {
        WindowButton::Minimize if can.minimize => "minimize.svg",
        WindowButton::Maximize if can.maximize && window.is_maximized() => "restore.svg",
        WindowButton::Maximize if can.maximize => "maximize.svg",
        WindowButton::Close => "close.svg",
        _ => return None,
    };
    let circle = div()
        .id(button.id())
        .size(px(24.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(c.header_sorted)
        .hover(|s| s.bg(c.hover))
        // not a press on the title bar
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match button {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                WindowButton::Close => window.remove_window(),
            }
        })
        .child(svg().path(icon).size(px(14.)).text_color(c.strong_text));
    Some(circle)
}

/// Invisible handles in the margin, one for each side and corner that is free.
fn resize_edges(t: Tiling) -> impl Iterator<Item = Div> {
    use ResizeEdge::*;
    [Top, Bottom, Left, Right, TopLeft, TopRight, BottomLeft, BottomRight]
        .into_iter()
        .filter_map(move |edge| {
            let m = px(MARGIN);
            let d = div().absolute();
            let (free, d, cursor) = match edge {
                Top => (!t.top, d.top_0().left(m).right(m).h(m), CursorStyle::ResizeUpDown),
                Bottom => (!t.bottom, d.bottom_0().left(m).right(m).h(m), CursorStyle::ResizeUpDown),
                Left => (!t.left, d.left_0().top(m).bottom(m).w(m), CursorStyle::ResizeLeftRight),
                Right => (!t.right, d.right_0().top(m).bottom(m).w(m), CursorStyle::ResizeLeftRight),
                TopLeft => (!t.top && !t.left, d.top_0().left_0().size(m), CursorStyle::ResizeUpLeftDownRight),
                TopRight => (!t.top && !t.right, d.top_0().right_0().size(m), CursorStyle::ResizeUpRightDownLeft),
                BottomLeft => (!t.bottom && !t.left, d.bottom_0().left_0().size(m), CursorStyle::ResizeUpRightDownLeft),
                BottomRight => (!t.bottom && !t.right, d.bottom_0().right_0().size(m), CursorStyle::ResizeUpLeftDownRight),
            };
            free.then(|| {
                d.cursor(cursor)
                    .on_mouse_down(MouseButton::Left, move |_, window, _| window.start_window_resize(edge))
            })
        })
}
