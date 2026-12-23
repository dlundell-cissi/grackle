//! Lets a program that Grackle starts put its window in front. The desktop only allows that with a
//! token, and gives one in answer to a click or a key press. GPUI keeps its own tokens to itself,
//! so this listens for the clicks a second time, on GPUI's connection. Wayland only.

use raw_window_handle::RawDisplayHandle;
use wayland_backend::client::Backend;
use wayland_client::protocol::{wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_surface::WlSurface};
use wayland_client::{Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop};
use wayland_protocols::xdg::activation::v1::client::{xdg_activation_token_v1, xdg_activation_v1::XdgActivationV1};

/// Knows the last click or key press since it was made.
pub struct Presses {
    queue: EventQueue<State>,
    state: State,
}

#[derive(Default)]
struct State {
    activation: Option<XdgActivationV1>,
    seat: Option<wl_seat::WlSeat>,
    pointer: Option<wl_pointer::WlPointer>,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    /// What the mouse is on, and what has the keyboard.
    pointed: Option<WlSurface>,
    focused: Option<WlSurface>,
    last: Option<(u32, WlSurface)>,
    token: Option<String>,
}

/// The connection of a window, to be sent to another thread.
pub struct Display(*mut std::ffi::c_void);

// libwayland's connections can be used from any thread
unsafe impl Send for Display {}

impl Display {
    pub fn new(handle: RawDisplayHandle) -> Option<Display> {
        match handle {
            RawDisplayHandle::Wayland(h) => Some(Display(h.display.as_ptr())),
            _ => None,
        }
    }
}

impl Presses {
    /// Listen from now on. Waits for the desktop to answer, so not for the main thread.
    pub fn listen(display: Display) -> Option<Presses> {
        // Safe: GPUI's connection stays open until the program ends.
        let backend = unsafe { Backend::from_foreign_display(display.0.cast()) };
        let conn = Connection::from_backend(backend);
        let mut queue = conn.new_event_queue();
        conn.display().get_registry(&queue.handle(), ());
        let mut state = State::default();
        // the first finds the seat, the second what it has
        queue.roundtrip(&mut state).ok()?;
        queue.roundtrip(&mut state).ok()?;
        Some(Presses { queue, state })
    }

    /// A token for the last press. The surface that got the press must exist until the token is
    /// used. Waits for the desktop to answer.
    pub fn token(mut self) -> Option<String> {
        // GPUI has read the press from the connection, but it is still in this queue
        self.queue.dispatch_pending(&mut self.state).ok()?;
        let (serial, surface) = self.state.last.take()?;
        let token = self.state.activation.as_ref()?.get_activation_token(&self.queue.handle(), ());
        token.set_serial(serial, self.state.seat.as_ref()?);
        token.set_surface(&surface);
        token.commit();
        let answered = self.queue.roundtrip(&mut self.state);
        token.destroy();
        answered.ok()?;
        self.state.token.take()
    }
}

impl Drop for Presses {
    fn drop(&mut self) {
        // these requests came with version 3
        if let Some(p) = self.state.pointer.take().filter(|p| p.version() >= 3) {
            p.release();
        }
        if let Some(k) = self.state.keyboard.take().filter(|k| k.version() >= 3) {
            k.release();
        }
        if let Some(a) = self.state.activation.take() {
            a.destroy();
        }
        let _ = self.queue.flush();
    }
}

impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(state: &mut Self, registry: &wl_registry::WlRegistry, event: wl_registry::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_registry::Event::Global { name, interface, version } = event else {
            return;
        };
        if interface == XdgActivationV1::interface().name {
            state.activation = Some(registry.bind(name, 1, qh, ()));
        } else if interface == wl_seat::WlSeat::interface().name && state.seat.is_none() {
            state.seat = Some(registry.bind(name, version.min(3), qh, ()));
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for State {
    fn event(state: &mut Self, seat: &wl_seat::WlSeat, event: wl_seat::Event, _: &(), _: &Connection, qh: &QueueHandle<Self>) {
        let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(has),
        } = event
        else {
            return;
        };
        if has.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
            state.pointer = Some(seat.get_pointer(qh, ()));
        }
        if has.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
            state.keyboard = Some(seat.get_keyboard(qh, ()));
        }
    }
}

impl Dispatch<wl_pointer::WlPointer, ()> for State {
    fn event(state: &mut Self, _: &wl_pointer::WlPointer, event: wl_pointer::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_pointer::Event::Enter { surface, .. } => state.pointed = Some(surface),
            wl_pointer::Event::Leave { .. } => state.pointed = None,
            wl_pointer::Event::Button {
                serial,
                state: WEnum::Value(wl_pointer::ButtonState::Pressed),
                ..
            } => state.last = state.pointed.clone().map(|s| (serial, s)),
            _ => {}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for State {
    fn event(state: &mut Self, _: &wl_keyboard::WlKeyboard, event: wl_keyboard::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {
        match event {
            wl_keyboard::Event::Enter { surface, .. } => state.focused = Some(surface),
            wl_keyboard::Event::Leave { .. } => state.focused = None,
            wl_keyboard::Event::Key {
                serial,
                state: WEnum::Value(wl_keyboard::KeyState::Pressed),
                ..
            } => state.last = state.focused.clone().map(|s| (serial, s)),
            _ => {}
        }
    }
}

impl Dispatch<xdg_activation_token_v1::XdgActivationTokenV1, ()> for State {
    fn event(
        state: &mut Self,
        _: &xdg_activation_token_v1::XdgActivationTokenV1,
        event: xdg_activation_token_v1::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let xdg_activation_token_v1::Event::Done { token } = event {
            state.token = Some(token);
        }
    }
}

delegate_noop!(State: XdgActivationV1);
