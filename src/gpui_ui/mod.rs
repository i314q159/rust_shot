//! GPUI 界面层（实验分支）。
//!
//! 默认不参与编译；用 `cargo run --features gpui-ui -- --gpui` 启动。
//! 这里按 egui 版现有设计重新排布主面板与对话框，复用同一套主题、文案与配置。

pub(crate) mod dialogs;
pub(crate) mod overlay;
pub(crate) mod panel;
pub(crate) mod theme;

use gpui::{
    App, AppContext as _, Application, Bounds, Focusable, TitlebarOptions, WindowBounds,
    WindowOptions, px, size,
};

pub fn run() {
    let cfg = crate::config::Config::load();
    crate::config::i18n::set(crate::config::i18n::resolve(cfg.lang));
    crate::theme::set_dark(crate::theme::resolve(cfg.theme));
    crate::platform::util::log("starting gpui ui");

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(470.0), px(460.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(400.0), px(300.0))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::app::panel_title().into()),
                ..Default::default()
            }),
            app_id: Some("rustshot".to_owned()),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| panel::Panel::new(cfg.clone(), cx));
            let focus = view.read(cx).focus_handle(cx);
            window.focus(&focus);
            view
        });
        if opened.is_err() {
            crate::platform::util::log("gpui: failed to open the panel window");
            cx.quit();
            return;
        }
        cx.activate(true);
    });
}