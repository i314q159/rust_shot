pub(crate) mod dialogs;
pub(crate) mod overlay;
pub(crate) mod panel;
pub(crate) mod theme;

use gpui::{
    App, AppContext as _, Application, Bounds, Focusable, TitlebarOptions,
    WindowBackgroundAppearance, WindowBounds, WindowOptions, px, size,
};

use crate::app::Start;

pub fn run(start: Start) {
    let cfg = crate::config::Config::load();
    crate::config::i18n::set(crate::config::i18n::resolve(cfg.lang));
    crate::theme::set_dark(crate::theme::resolve(cfg.theme));
    crate::platform::util::log(&format!("starting gpui ui, start={start:?}"));

    Application::new().run(move |cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(480.0), px(540.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            window_min_size: Some(size(px(400.0), px(300.0))),
            titlebar: Some(TitlebarOptions {
                title: Some(crate::app::panel_title().into()),
                // 隐藏系统标题栏，改用自绘的 Windows 风格标题栏。
                appears_transparent: true,
                ..Default::default()
            }),
            // 面板自己绘制 Mica 纯色底，不再依赖系统亚克力（DirectComposition 下不稳定）。
            window_background: WindowBackgroundAppearance::Opaque,
            app_id: Some("rustshot".to_owned()),
            ..Default::default()
        };
        let opened = cx.open_window(options, |window, cx| {
            let view = cx.new(|cx| panel::Panel::new(cfg.clone(), cx));
            view.update(cx, |panel, _| {
                panel.window = Some(window.window_handle());
            });

            let weak = view.downgrade();
            window.on_window_should_close(cx, move |window, cx| {
                let Some(panel) = weak.upgrade() else {
                    return true;
                };
                if panel.read(cx).has_tray() {
                    panel.update(cx, |panel, cx| panel.hide_to_tray(window, cx));
                    false
                } else {
                    cx.quit();
                    true
                }
            });

            let focus = view.read(cx).focus_handle(cx);
            window.focus(&focus);
            view
        });

        let Ok(handle) = opened else {
            crate::platform::util::log("gpui: failed to open the panel window");
            cx.quit();
            return;
        };
        if let Some(hwnd) = crate::platform::win::find_by_title(crate::app::panel_title()) {
            crate::platform::win::configure_window_frame(hwnd, crate::theme::is_dark());
        }
        cx.activate(true);

        match start {
            Start::Panel => {}
            Start::Tray => {
                handle
                    .update(cx, |panel, window, cx| panel.hide_to_tray(window, cx))
                    .ok();
                crate::platform::util::log("started gpui hidden in tray");
            }
            Start::Region => {
                handle
                    .update(cx, |panel, window, cx| {
                        // 与 egui 版一致：一次性截图启动时面板全程留在托盘，
                        // 截图结束后不自动回到前台。
                        panel.hide_to_tray(window, cx);
                        panel.start_capture(false, false, window, cx);
                    })
                    .ok();
            }
            Start::Full => {
                handle
                    .update(cx, |panel, window, cx| {
                        panel.hide_to_tray(window, cx);
                        panel.start_capture(true, false, window, cx);
                    })
                    .ok();
            }
            Start::Check => {
                handle
                    .update(cx, |panel, window, cx| {
                        panel.hide_to_tray(window, cx);
                        panel.reveal_on_update = true;
                        panel.check_update(cx);
                    })
                    .ok();
            }
        }
    });
}
