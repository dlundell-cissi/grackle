//! Where the window opens, and how large.

use crate::state::State;
use gpui_kit::{App, Bounds, Pixels, Point, Size, Window, bounds, point, px, size};
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use x11rb::connection::Connection as _;
use x11rb::protocol::randr::ConnectionExt as _;
use x11rb::protocol::xproto::{ClientMessageEvent, ConnectionExt as _, EventMask, Gravity};

pub const MIN_SIZE: Size<Pixels> = size(px(480.), px(300.));

pub fn on_x11(cx: &App) -> bool {
    cx.compositor_name() == "X11"
}

/// The bounds for a new window. On Wayland a window can't know or choose its place, and its screen is
/// only known when it is there: see `shrink_to_screen`.
pub fn opening(state: &State, cx: &App) -> Bounds<Pixels> {
    let wanted = size(px(state.width), px(state.height)).max(&MIN_SIZE);
    if !on_x11(cx) {
        return Bounds::centered(None, wanted, cx);
    }
    let screens = x11_screens(cx).unwrap_or_else(|e| {
        eprintln!("grackle: can't ask X11 for the screens: {e}");
        cx.displays().iter().map(|d| d.bounds()).collect()
    });
    fit(wanted, state.position, &screens)
}

/// GPUI takes all monitors together for one display on X11, with the places that none of them shows.
fn x11_screens(cx: &App) -> Result<Vec<Bounds<Pixels>>, Box<dyn std::error::Error>> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = &conn.setup().roots[screen];
    let display = cx.primary_display().ok_or("no display")?;
    let scale = root.width_in_pixels as f32 / f32::from(display.bounds().size.width);
    let mut monitors = conn.randr_get_monitors(root.root, true)?.reply()?.monitors;
    monitors.sort_by_key(|m| !m.primary);
    let screens = monitors.iter().map(|m| {
        let [x, y, w, h] = [m.x as f32, m.y as f32, m.width as f32, m.height as f32].map(|n| px(n / scale));
        bounds(point(x, y), size(w, h))
    });
    Ok(screens.collect())
}

/// X11 window managers choose the place of a window themselves, unless they are asked again when it is
/// there. GPUI has no way to ask.
pub fn move_on_x11(window: &Window, to: Point<Pixels>) -> Result<(), Box<dyn std::error::Error>> {
    let id = match HasWindowHandle::window_handle(window)?.as_raw() {
        RawWindowHandle::Xcb(handle) => handle.window.get(),
        RawWindowHandle::Xlib(handle) => handle.window as u32,
        _ => return Ok(()),
    };
    let (conn, screen) = x11rb::connect(None)?;
    let message = conn.intern_atom(false, b"_NET_MOVERESIZE_WINDOW")?.reply()?.atom;
    // x and y are given, for the window without its title bar, by a program
    let flags = u32::from(Gravity::STATIC) | 1 << 8 | 1 << 9 | 1 << 12;
    let [x, y] = [to.x, to.y].map(|n| (f32::from(n) * window.scale_factor()).round() as i32 as u32);
    let event = ClientMessageEvent::new(32, id, message, [flags, x, y, 0, 0]);
    let mask = EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY;
    conn.send_event(false, conn.setup().roots[screen].root, mask, event)?.check()?;
    Ok(())
}

/// `wanted` at `position`, moved and made smaller as needed to be wholly on one of `screens`. The first
/// is the main one: the window is centred there if it has no place on any.
fn fit(wanted: Size<Pixels>, position: Option<(f32, f32)>, screens: &[Bounds<Pixels>]) -> Bounds<Pixels> {
    let place = position.map(|(x, y)| bounds(point(px(x), px(y)), wanted));
    let Some(main) = screens.first() else {
        return place.unwrap_or(bounds(point(px(0.), px(0.)), wanted));
    };
    let shown = |screen: &Bounds<Pixels>| {
        let part = place.unwrap_or_default().intersect(screen).size;
        f32::from(part.width).max(0.) * f32::from(part.height).max(0.)
    };
    let best = screens.iter().max_by(|a, b| shown(a).total_cmp(&shown(b))).filter(|s| shown(s) > 0.);
    let screen = best.unwrap_or(main);
    let size = wanted.min(&screen.size);
    let Some(place) = place.filter(|_| best.is_some()) else {
        return Bounds::centered_at(screen.center(), size);
    };
    let last = screen.bottom_right() - point(size.width, size.height);
    bounds(place.origin.max(&screen.origin).min(&last), size)
}

/// For Wayland, once the window is on a screen. Returns the size that the window has when it isn't
/// maximized: GNOME maximizes one that opens too large, and then ignores the new size.
pub fn shrink_to_screen(window: &mut Window, cx: &App) -> Option<Size<Pixels>> {
    let display = window.display(cx)?;
    let screen = logical(display.bounds().size, window.scale_factor());
    let now = window.window_bounds().get_bounds().size;
    let fitting = now.min(&screen);
    if fitting != now {
        window.resize(fitting);
    }
    Some(fitting)
}

/// GPUI divides a Wayland screen by its scale rounded up, so that a screen at 125 % seems far too small.
fn logical(reported: Size<Pixels>, scale: f32) -> Size<Pixels> {
    reported.map(|n| n * (scale.ceil() / scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(x: f32, y: f32, w: f32, h: f32) -> Bounds<Pixels> {
        bounds(point(px(x), px(y)), size(px(w), px(h)))
    }

    #[test]
    fn windows_open_on_a_screen() {
        // the second one is smaller and lower, so that there is nothing above it
        let screens = [b(0., 0., 1920., 1080.), b(1920., 400., 1280., 680.)];
        let want = size(px(900.), px(600.));
        for (position, expected) in [
            (Some((100., 50.)), b(100., 50., 900., 600.)),
            (Some((2000., 450.)), b(2000., 450., 900., 600.)),
            (None, b(510., 240., 900., 600.)),
            // a screen that is gone
            (Some((-2000., 50.)), b(510., 240., 900., 600.)),
            (Some((2000., 0.)), b(2000., 400., 900., 600.)),
            (Some((1700., 1000.)), b(1920., 480., 900., 600.)),
            (Some((-50., -20.)), b(0., 0., 900., 600.)),
        ] {
            assert_eq!(fit(want, position, &screens), expected, "{position:?}");
        }
        let huge = size(px(9000.), px(700.));
        assert_eq!(fit(huge, Some((2000., 500.)), &screens[1..]), b(1920., 400., 1280., 680.));
        assert_eq!(fit(huge, None, &screens), b(0., 190., 1920., 700.));
    }

    #[test]
    fn fractional_scales() {
        // 3840 × 2160 at 125 %
        assert_eq!(logical(size(px(1920.), px(1080.)), 1.25), size(px(3072.), px(1728.)));
        assert_eq!(logical(size(px(1920.), px(1080.)), 2.), size(px(1920.), px(1080.)));
    }
}
