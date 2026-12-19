#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod assets;
mod config;
mod git;
mod state;
mod ui;
mod updater;

use std::path::PathBuf;

use gpui::{App, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size};
use gpui_platform::application;

use crate::app::{GitFastApp, bind_app_keys};
use crate::assets::Assets;

fn main() {
    let initial_repo = std::env::args_os().nth(1).map(PathBuf::from);

    application().with_assets(Assets).run(move |cx: &mut App| {
        bind_app_keys(cx);

        let bounds = Bounds::centered(None, size(px(1240.0), px(800.0)), cx);
        let initial = initial_repo.clone();

        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("gitfast".into()),
                    ..Default::default()
                }),
                focus: true,
                show: true,
                ..Default::default()
            },
            move |window, cx| {
                let view = cx.new(|cx| GitFastApp::new(initial, cx));
                let focus = view.read(cx).focus_handle.clone();
                window.focus(&focus, cx);
                view
            },
        )
        .detach_and_log_err(cx);

        cx.activate(true);
    });
}
