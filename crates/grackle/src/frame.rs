//! The title bar, in GNOME's style. It is only drawn when the desktop doesn't decorate windows
//! itself; to have it everywhere, ask for `WindowDecorations::Client` in main.rs. The shadow around
//! it and the edges to resize the window with come from gpui-kit's `Root`.

use crate::button::{Look, icon_button};
use crate::theme::{self, Colors};
use gpui_kit::component::button::ButtonRounded;
use gpui_kit::component::{window_corner_radii, window_paddings};
use gpui_kit::{
    AnyElement, App, Bounds, Decorations, Div, Edges, FontWeight, MouseButton, Pixels, SharedString, Window, WindowButton, WindowButtonLayout, div, img, point,
    prelude::*, px, size,
};

const TITLE_H: f32 = 46.;
/// Of the corners that touch neither the screen's edge nor another window.
pub const RADIUS: f32 = 15.;
/// The line around the window, which `Root` draws inside its shadow.
const LINE: f32 = 1.;

fn draws_frame(window: &Window) -> bool {
    matches!(window.window_decorations(), Decorations::Client { .. })
}

/// How far the content is from the window's edges: the shadow and the line. An edge that touches the
/// screen or another window has neither.
fn edges(window: &Window) -> Edges<Pixels> {
    let edge = |shadow: Pixels| if shadow > px(0.) { shadow + px(LINE) } else { px(0.) };
    let shadow = window_paddings(window);
    Edges {
        top: edge(shadow.top),
        right: edge(shadow.right),
        bottom: edge(shadow.bottom),
        left: edge(shadow.left),
    }
}

/// What the frame takes from the window's height: above and below the content.
pub fn insets(window: &Window) -> (f32, f32) {
    let edges = edges(window);
    let title = if draws_frame(window) && !window.is_fullscreen() { TITLE_H } else { 0. };
    (f32::from(edges.top) + title, f32::from(edges.bottom))
}

/// The width of the content.
pub fn width(window: &Window) -> f32 {
    let edges = edges(window);
    f32::from(window.viewport_size().width - edges.left - edges.right)
}

/// Where a menu can be: the window without its shadow, and a little away from the edges.
pub fn area(window: &Window) -> Bounds<Pixels> {
    let (gap, edges, size) = (px(4.), edges(window), window.viewport_size());
    Bounds::from_corners(
        point(edges.left + gap, edges.top + gap),
        point(size.width - edges.right - gap, size.height - edges.bottom - gap),
    )
}

/// Put `layer` over the content, with the window's own coordinates.
pub fn over(layer: impl IntoElement, window: &Window) -> Div {
    let (edges, size) = (edges(window), window.viewport_size());
    div().absolute().left(-edges.left).top(-edges.top).w(size.width).h(size.height).child(layer)
}

/// Put `content` under a title bar, or fill the window with it if the desktop draws one.
pub fn frame(content: Div, title: SharedString, window: &mut Window, cx: &mut App) -> AnyElement {
    let c = theme::colors(cx);
    if !draws_frame(window) {
        return content.size_full().bg(c.window).into_any_element();
    }
    let corners = window_corner_radii(window, cx);
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(c.window)
        .rounded_tl(corners.top_left)
        .rounded_tr(corners.top_right)
        .rounded_bl(corners.bottom_left)
        .rounded_br(corners.bottom_right)
        .when(!window.is_fullscreen(), |d| d.child(title_bar(title, c, window, cx)))
        .child(content.flex_1().min_h_0().w_full())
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
            .children(buttons.iter().flatten().filter_map(|b| button(*b, c, window, cx)))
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
fn button(button: WindowButton, c: Colors, window: &Window, cx: &App) -> Option<impl IntoElement + use<>> {
    let can = window.window_controls();
    let (icon, name) = match button {
        WindowButton::Minimize if can.minimize => ("minimize.svg", "Minimize"),
        WindowButton::Maximize if can.maximize && window.is_maximized() => ("restore.svg", "Restore"),
        WindowButton::Maximize if can.maximize => ("maximize.svg", "Maximize"),
        WindowButton::Close => ("close.svg", "Close"),
        _ => return None,
    };
    let look = Look {
        size: size(px(24.), px(24.)),
        icon: 14.,
        color: c.strong_text,
        hover: c.hover,
    };
    let circle = icon_button(button.id(), icon, name, look, cx)
        .rounded(ButtonRounded::Size(px(12.)))
        .bg(c.header_sorted)
        // not a press on the title bar
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            match button {
                WindowButton::Minimize => window.minimize_window(),
                WindowButton::Maximize => window.zoom_window(),
                WindowButton::Close => window.remove_window(),
            }
        });
    Some(circle)
}
