//! Grackle: a slim search window for kestrel-indexd, in the style of Everything.

mod activation;
mod client;
mod clipboard;
mod files;
mod frame;
mod input;
mod menu;
mod settings;
mod text;
mod theme;
mod view;

use gpui::{
    App, AssetSource, Bounds, Focusable, SharedString, Task, TitlebarOptions, WindowBounds, WindowDecorations, WindowHandle, WindowOptions, prelude::*, px,
    size,
};
use std::borrow::Cow;

struct Assets;

const ASSETS: [(&str, &[u8]); 8] = [
    ("folder.svg", include_bytes!("../assets/folder.svg")),
    ("file.svg", include_bytes!("../assets/file.svg")),
    ("minimize.svg", include_bytes!("../assets/minimize.svg")),
    ("maximize.svg", include_bytes!("../assets/maximize.svg")),
    ("restore.svg", include_bytes!("../assets/restore.svg")),
    ("clear.svg", include_bytes!("../assets/clear.svg")),
    ("close.svg", include_bytes!("../assets/close.svg")),
    ("icon.svg", include_bytes!("../data/se.cissikatt.grackle.svg")),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(ASSETS.iter().find(|(name, _)| *name == path).map(|(_, bytes)| Cow::Borrowed(*bytes)))
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(ASSETS.iter().map(|(name, _)| (*name).into()).collect())
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some(clipboard::HELPER_ARG) {
        return clipboard::serve();
    }
    // `grackle foo ext:pdf` opens with that search
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        cx.set_global(settings::Settings::default());
        input::bind_keys(cx);
        view::bind_keys(cx);
        menu::bind_keys(cx);
        let theme = theme::follow_system(cx);
        cx.spawn(async move |cx| {
            theme.await;
            let opened = cx.update(|cx| open_window(query, cx));
            if let Err(e) = opened.await {
                eprintln!("grackle: can't open a window: {e:#}");
                std::process::exit(1);
            }
        })
        .detach();
        cx.activate(true);
    });
}

fn open_window(query: String, cx: &mut App) -> Task<gpui::Result<WindowHandle<view::SearchView>>> {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(950.), px(650.)), cx))),
        window_min_size: Some(size(px(480.), px(300.))),
        // GNOME has none to offer: there, frame.rs draws them
        window_decorations: Some(WindowDecorations::Server),
        titlebar: Some(TitlebarOptions {
            title: Some("Grackle".into()),
            ..Default::default()
        }),
        // the desktop finds the icon through data/se.cissikatt.grackle.desktop, so the two must match
        app_id: Some("se.cissikatt.grackle".into()),
        ..Default::default()
    };
    cx.open_window(options, |window, cx| {
        let view = cx.new(|cx| view::SearchView::new(query, window, cx));
        view.focus_handle(cx).focus(window, cx);
        view
    })
}
