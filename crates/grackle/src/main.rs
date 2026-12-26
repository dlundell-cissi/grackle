//! Grackle: a slim search window for grackle-indexd, in the style of Everything.

mod activation;
mod button;
mod client;
mod clipboard;
mod columns;
mod files;
mod frame;
mod icons;
mod input;
mod menu;
mod place;
mod preferences;
mod question;
mod searches;
mod settings;
mod shares;
mod state;
mod table;
mod text;
mod theme;
mod undo;
mod units;
mod view;

use gpui_icons::LucideAssetSource;
use gpui_kit::{
    AnyWindowHandle, App, AssetSource, Entity, Focusable, SharedString, Task, TitlebarOptions, WindowBounds, WindowDecorations, WindowOptions, prelude::*,
};
use std::borrow::Cow;

struct Assets;

const ASSETS: [(&str, &[u8]); 10] = [
    ("minimize.svg", include_bytes!("../assets/minimize.svg")),
    ("maximize.svg", include_bytes!("../assets/maximize.svg")),
    ("restore.svg", include_bytes!("../assets/restore.svg")),
    ("clear.svg", include_bytes!("../assets/clear.svg")),
    ("close.svg", include_bytes!("../assets/close.svg")),
    ("menu.svg", include_bytes!("../assets/menu.svg")),
    ("search.svg", include_bytes!("../assets/search.svg")),
    ("check.svg", include_bytes!("../assets/check.svg")),
    ("down.svg", include_bytes!("../assets/down.svg")),
    (
        "icon.svg",
        include_bytes!("../../../packaging/icons/hicolor/scalable/apps/se.cissikatt.grackle.svg"),
    ),
];

impl AssetSource for Assets {
    fn load(&self, path: &str) -> gpui_kit::Result<Option<Cow<'static, [u8]>>> {
        // gpui-kit's own names, for the ones in its lists and dialogs
        let path = match path {
            "icons/check.svg" => "check.svg",
            "icons/chevron-down.svg" => "down.svg",
            "icons/close.svg" => "close.svg",
            "icons/search.svg" => "search.svg",
            _ => path,
        };
        let own = ASSETS.iter().find(|(name, _)| *name == path).map(|(_, bytes)| Cow::Borrowed(*bytes));
        own.map_or_else(|| LucideAssetSource.load(path), |bytes| Ok(Some(bytes)))
    }

    fn list(&self, _: &str) -> gpui_kit::Result<Vec<SharedString>> {
        Ok(ASSETS.iter().map(|(name, _)| (*name).into()).collect())
    }
}

fn main() {
    if std::env::args().nth(1).as_deref() == Some(clipboard::HELPER_ARG) {
        return clipboard::serve();
    }
    // `grackle foo ext:pdf` opens with that search
    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    gpui_kit::application().with_assets(Assets).run(move |cx: &mut App| {
        // first, because of keys for the same thing the last ones count
        gpui_kit::init(cx);
        cx.set_global(settings::Settings::open(settings::path()));
        cx.set_global(undo::History::default());
        let mut store = state::Store::open(state::path());
        if !cx.global::<settings::Settings>().search_history_enabled {
            store.delete_history();
        }
        cx.set_global(store);
        input::bind_keys(cx);
        view::bind_keys(cx);
        menu::bind_keys(cx);
        icons::init(cx);
        let settings = cx.global::<settings::Settings>();
        let icon_theme = settings.icon_theme.clone().unwrap_or(icons::BUILT_IN.into());
        let chosen = theme::Chosen {
            name: settings.theme.clone().unwrap_or(theme::SYSTEM.into()).into(),
            dark: settings.dark,
            font: settings.font.clone(),
            correct: settings.correct_colors,
        };
        icons::choose(&icon_theme, cx);
        let theme = theme::follow_system(chosen, cx);
        cx.spawn(async move |cx| {
            theme.await;
            let opened = cx.update(|cx| open_window(query, true, cx));
            match opened.await {
                Ok((window, _)) => {
                    window.update(cx, |_, window, cx| question::tell_problem(window, cx)).ok();
                }
                Err(e) => {
                    eprintln!("grackle: can't open a window: {e:#}");
                    std::process::exit(1);
                }
            }
        })
        .detach();
        cx.activate(true);
    });
}

/// Ctrl+N. It belongs to the same process, so Ctrl+Q closes it too.
fn open_another_window(cx: &mut App) {
    let opened = open_window(String::new(), false, cx);
    cx.spawn(async move |_| {
        if let Err(e) = opened.await {
            eprintln!("grackle: can't open another window: {e:#}");
        }
    })
    .detach();
}

/// Only the first window goes to the place where the last one was; another would cover it.
fn open_window(query: String, first: bool, cx: &mut App) -> Task<gpui_kit::Result<(AnyWindowHandle, Entity<view::SearchView>)>> {
    let state = cx.global::<state::Store>().state();
    let bounds = place::opening(state, cx);
    let has_place = first && place::on_x11(cx) && state.position.is_some();
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(place::MIN_SIZE),
        // GNOME has none to offer: there, frame.rs draws them
        window_decorations: Some(WindowDecorations::Server),
        titlebar: Some(TitlebarOptions {
            title: Some("Grackle".into()),
            ..Default::default()
        }),
        // the desktop finds the icon through packaging/se.cissikatt.grackle.desktop, so the two must match
        app_id: Some("se.cissikatt.grackle".into()),
        ..Default::default()
    };
    gpui_kit::open_window(options, cx, move |window, cx| {
        if has_place && let Err(e) = place::move_on_x11(window, bounds.origin) {
            eprintln!("grackle: can't move the window to its place: {e}");
        }
        let view = cx.new(|cx| view::SearchView::new(query, window, cx));
        view.focus_handle(cx).focus(window, cx);
        view
    })
}
