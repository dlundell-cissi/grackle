//! Grackle: a slim search window for kestrel-indexd, in the style of Everything.

mod client;
mod input;
mod text;
mod view;

use gpui::{App, AssetSource, Bounds, Focusable, SharedString, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, prelude::*, px, size};
use std::borrow::Cow;

struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
        Ok(match path {
            "folder.svg" => Some(Cow::Borrowed(include_bytes!("../assets/folder.svg"))),
            "file.svg" => Some(Cow::Borrowed(include_bytes!("../assets/file.svg"))),
            _ => None,
        })
    }

    fn list(&self, _: &str) -> gpui::Result<Vec<SharedString>> {
        Ok(vec!["folder.svg".into(), "file.svg".into()])
    }
}

fn main() {
    // `grackle foo ext:pdf` opens with that search
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    gpui_platform::application().with_assets(Assets).run(move |cx: &mut App| {
        input::bind_keys(cx);
        view::bind_keys(cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(950.), px(650.)), cx))),
            window_min_size: Some(size(px(480.), px(240.))),
            window_decorations: Some(WindowDecorations::Server),
            titlebar: Some(TitlebarOptions {
                title: Some("Grackle".into()),
                ..Default::default()
            }),
            app_id: Some("dev.kestrel.Grackle".into()),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| view::SearchView::new(query, window, cx));
            view.focus_handle(cx).focus(window, cx);
            view
        });
        cx.spawn(async move |_| {
            if let Err(e) = opened.await {
                eprintln!("grackle: can't open a window: {e:#}");
                std::process::exit(1);
            }
        })
        .detach();
        cx.activate(true);
    });
}
