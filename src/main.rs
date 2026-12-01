#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod app;
mod capture;
mod config;
mod platform;
mod theme;
mod ui;
mod update;

use config::i18n::{strings, tr};

fn main() {
    platform::util::install_panic_logger();
    capture::set_dpi_aware();

    config::i18n::set(config::i18n::resolve(config::Config::load().lang));
    platform::util::log(&format!(
        "start args={:?}",
        std::env::args().skip(1).collect::<Vec<_>>()
    ));

    let args: Vec<String> = std::env::args().skip(1).collect();

    // 内置 X11 剪贴板服务：由 copy_image 以子进程方式拉起，不进入 GUI。
    #[cfg(target_os = "linux")]
    if let Some(pos) = args.iter().position(|a| a == "--clipboard-server") {
        let png_path = args.get(pos + 1).cloned().unwrap_or_default();
        let ready_path = args.get(pos + 2).cloned().unwrap_or_default();
        std::process::exit(crate::platform::x11_clipboard::run(&png_path, &ready_path));
    }

    #[cfg(windows)]
    {
        if let Some(pos) = args.iter().position(|a| a == "--apply-update") {
            let pid = args
                .get(pos + 1)
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(0);
            if let Some(source) = args.get(pos + 2) {
                let app = args
                    .get(pos + 3)
                    .map(std::path::PathBuf::from)
                    .or_else(|| std::env::current_exe().ok())
                    .unwrap_or_else(|| std::path::PathBuf::from(source));
                update::apply::run(pid, std::path::Path::new(source), &app);
            }
            return;
        }
    }

    for arg in &args {
        match arg.as_str() {
            "--version" | "-V" => {
                println!("RustShot {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            #[cfg(target_os = "linux")]
            "--install-shortcuts" => {
                report(platform::linux::install_shortcuts());
                return;
            }
            #[cfg(target_os = "linux")]
            "--uninstall-shortcuts" => {
                report(platform::linux::uninstall_shortcuts());
                return;
            }
            _ => {}
        }
    }

    let mut requested: Option<app::Start> = None;
    for arg in &args {
        match arg.as_str() {
            "--panel" | "--show" => requested = Some(app::Start::Panel),
            "--capture" | "-c" => requested = Some(app::Start::Region),
            "--full" | "-f" => requested = Some(app::Start::Full),
            "--tray" | "--silent" => requested = Some(app::Start::Tray),
            "--check-update" => requested = Some(app::Start::Check),
            "--help" | "-h" => {
                show_help();
                return;
            }
            _ => {}
        }
    }

    // Linux 上面板是主要入口：无参数启动等同于打开面板；托盘图标能否显示
    // 取决于桌面是否提供 StatusNotifier 宿主（如 GNOME 的 AppIndicator 扩展）。
    #[cfg(target_os = "linux")]
    let requested = requested.or(Some(app::Start::Panel));

    let already = app::worker::instance_exists();
    let (start, forward) = resolve_launch(requested, already);
    if let Some(cmd) = forward
        && app::worker::forward_to_running(cmd)
    {
        return;
    }
    let Some(start) = start else {
        return;
    };

    let quit_after_capture =
        cfg!(target_os = "linux") && matches!(start, app::Start::Region | app::Start::Full);

    let icon = ui::app_icon(64);
    let viewport = egui::ViewportBuilder::default()
        .with_title(app::panel_title())
        .with_inner_size([470.0, 460.0])
        .with_min_inner_size([400.0, 300.0])
        .with_icon(std::sync::Arc::new(icon))
        .with_app_id("rustshot");

    // Linux 上先隐藏主窗口，避免它出现在截图里；面板按需再显示。
    #[cfg(target_os = "linux")]
    let viewport = if matches!(start, app::Start::Panel) {
        viewport
    } else {
        viewport.with_visible(false)
    };

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    if let Err(e) = eframe::run_native(
        "RustShot",
        options,
        Box::new(move |cc| Ok(Box::new(app::App::new(cc, start, quit_after_capture)))),
    ) {
        platform::util::log(&format!("eframe exited with error: {e}"));
    }
    platform::util::log("app loop finished");
}

fn resolve_launch(
    requested: Option<app::Start>,
    already_running: bool,
) -> (Option<app::Start>, Option<usize>) {
    match (requested, already_running) {
        (None, true) | (Some(app::Start::Tray), true) => (None, None),
        (None, false) | (Some(app::Start::Tray), false) => (Some(app::Start::Tray), None),

        (Some(app::Start::Panel), true) => (None, Some(app::worker::CMD_PANEL)),
        (Some(app::Start::Region), true) => (None, Some(app::worker::CMD_REGION)),
        (Some(app::Start::Full), true) => (None, Some(app::worker::CMD_FULL)),
        (Some(app::Start::Check), true) => (None, Some(app::worker::CMD_CHECK_UPDATE)),
        (Some(start), false) => (Some(start), None),
    }
}

#[cfg(target_os = "linux")]
fn report(result: Result<String, String>) {
    match result {
        Ok(msg) => println!("{msg}"),
        Err(e) => {
            eprintln!("rustshot: {e}");
            std::process::exit(1);
        }
    }
}

#[cfg(windows)]
fn show_help() {
    use windows::Win32::UI::WindowsAndMessaging::{MB_ICONINFORMATION, MB_OK, MessageBoxW};
    use windows::core::PCWSTR;
    let text = platform::util::wide(tr(strings::HELP_MESSAGE));
    let title = platform::util::wide("RustShot");
    unsafe {
        MessageBoxW(
            None,
            PCWSTR(text.as_ptr()),
            PCWSTR(title.as_ptr()),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

#[cfg(not(windows))]
fn show_help() {
    println!("{}", tr(strings::LINUX_HELP_MESSAGE));
}
