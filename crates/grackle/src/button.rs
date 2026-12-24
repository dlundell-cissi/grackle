//! The buttons with only an icon: gpui-kit's, in Grackle's colours.

use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonRounded, ButtonVariants};
use gpui_kit::component::{Icon, Sizable};
use gpui_kit::{App, Pixels, Rgba, Size, prelude::*, px};

pub struct Look {
    pub size: Size<Pixels>,
    pub icon: f32,
    pub color: Rgba,
    pub hover: Rgba,
}

/// `name` is for a screen reader.
pub fn icon_button(id: &'static str, icon: &'static str, name: &'static str, look: Look, cx: &App) -> Button {
    let colors = ButtonCustomVariant::new(cx)
        .foreground(look.color.into())
        .hover(look.hover.into())
        .active(look.hover.into());
    Button::new(id)
        .custom(colors)
        .icon(Icon::default().path(icon).with_size(px(look.icon)))
        // gpui-kit draws the icon at three quarters of this
        .with_size(px(look.icon / 0.75))
        .w(look.size.width)
        .h(look.size.height)
        .rounded(ButtonRounded::None)
        .accessibility_label(name)
        // Tab goes between the entry and the results
        .tab_stop(false)
}
