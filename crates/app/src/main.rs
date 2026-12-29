#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod cert;
mod claim;
mod clip;
mod commands;
mod door;
#[cfg(feature = "drive")]
mod drive;
mod ocr;
mod pointer;
mod post;
mod press;
mod print;
mod renew;
mod rescue;
mod saved;
mod shelf;
mod theme;
mod ui;
mod vault;
mod view;

use futures::StreamExt;
use futures::channel::mpsc::UnboundedReceiver;
use gpui::{App, AppContext, Bounds, KeyBinding, NoAction, TitlebarOptions, WindowBounds, WindowOptions, point, px, size};
use gpui_component::Root;
use shelf::{Shelf, shelf};
use std::path::PathBuf;
use ui::window::Main;

fn main() {
    let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).map(|path| std::path::absolute(&path).unwrap_or(path)).collect();
    let Some(heard) = door::enter(&paths) else { return };
    gpui_platform::application().with_assets(assets::Assets).run(move |cx: &mut App| {
        gpui_component::init(cx);
        cx.bind_keys(["tab", "shift-tab"].map(|key| KeyBinding::new(key, NoAction {}, Some("View"))));
        assets::load_fonts(cx);
        Shelf::install(cx);
        renew::Renew::install(cx);
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        open(paths, heard, cx);
    });
}

fn open(paths: Vec<PathBuf>, mut heard: UnboundedReceiver<Vec<PathBuf>>, cx: &mut App) {
    let saved = shelf(cx).read(cx).saved.clone();
    let hidden = std::env::var_os("VIBEVIEW_DRIVE").is_some();
    let middle = Bounds::centered(None, size(px(1240.), px(860.)), cx);
    let old = saved.place.map(|[x, y, wide, high]| Bounds::new(point(px(x), px(y)), size(px(wide), px(high))));
    let bounds = old.filter(|old| cx.displays().iter().any(|display| display.bounds().contains(&old.center()))).unwrap_or(middle);
    let options = WindowOptions {
        window_bounds: Some(if saved.full { WindowBounds::Maximized(bounds) } else { WindowBounds::Windowed(bounds) }),
        window_min_size: Some(size(px(720.), px(460.))),
        titlebar: Some(TitlebarOptions { title: Some("VibeView".into()), appears_transparent: true, traffic_light_position: None }),
        show: !hidden,
        focus: !hidden,
        ..Default::default()
    };
    let opened = cx.open_window(options, move |window, cx| {
        theme::apply(window, cx);
        pointer::install(window, cx);
        let main = cx.new(|cx| Main::new(window, cx));
        main.update(cx, |main, cx| main.open(paths, window, cx));
        let closing = main.clone();
        window.on_window_should_close(cx, move |window, cx| closing.update(cx, |main, cx| main.may_shut(window, cx)));
        let (handle, listening) = (window.window_handle(), main.downgrade());
        cx.spawn(async move |cx| {
            while let Some(paths) = heard.next().await {
                let _ = handle.update(cx, |_, window, cx| {
                    window.activate_window();
                    let _ = listening.update(cx, |main, cx| main.open(paths, window, cx));
                });
            }
        })
        .detach();
        #[cfg(feature = "drive")]
        drive::start(window.window_handle(), main.clone(), cx);
        cx.new(|cx| Root::new(main, window, cx))
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            eprintln!("{error:#}");
        }
    })
    .detach();
}
