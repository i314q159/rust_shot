pub(crate) mod worker;

use crate::config::i18n::strings;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, OnceLock};

use crate::app::worker::{Worker, WorkerEvent};
use crate::capture::overlay::{self, Export, Outcome, Session, Tool};
use crate::capture::{self, PhysRect};
use crate::config::i18n::{tr, tr1};
use crate::ui::tray::{MenuHandles, build_tray};
use crate::update::{self, Status as UpdateStatus};

pub fn panel_title() -> &'static str {
    crate::config::i18n::tr(strings::RUSTSHOT_SCREENSHOT)
}

pub(crate) const LICENSE_TEXT: &str = include_str!("../../LICENSE-MIT.md");
pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const APP_AUTHOR: &str = "i314q159";

static UI_CTX: OnceLock<egui::Context> = OnceLock::new();

pub fn request_repaint() {
    if let Some(ctx) = UI_CTX.get() {
        // 后台线程只驱动根视口的 logic：如果恰好撞上覆盖层视口正在渲染，
        // 无参 request_repaint() 会落到覆盖层（甚至已销毁的视口）上，根视口
        // 不会醒来，一次性截图就会卡在复制完成的回调前无法退出。
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Panel,
    Region,
    Full,

    Tray,

    Check,
}

/// 截图前先把面板藏起来，等它真正离开屏幕再抓屏；否则冻结画面里会带上 RustShot 自己。
#[derive(Clone, Copy, Debug)]
pub(crate) enum CaptureKind {
    Overlay { tool: Tool, full_frame: bool },
    Full,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PendingCapture {
    pub(crate) kind: CaptureKind,
    pub(crate) since: std::time::Instant,
    /// 首次观察到面板已 unmap 的时刻；X11 下还要再等合成器重绘。
    pub(crate) unmapped_at: Option<std::time::Instant>,
}

/// unmap 之后 Mutter 会把窗口做一次淡出（面板已提前设为全透明，不会留下残影）；
/// 这里等的是焦点转移和顶栏重绘。
const COMPOSITOR_SETTLE: std::time::Duration = std::time::Duration::from_millis(120);

#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) enum Install {
    Idle,
    Downloading { got: u64, total: u64 },
    Verifying,
    Launching,
    Failed(String),
}

#[cfg_attr(target_os = "linux", allow(dead_code))]
pub(crate) enum InstallEvent {
    Progress(u64, u64),
    Verifying,
    Failed(String),
    Done,
}

pub(crate) enum SaveResult {
    Saved(PathBuf),
    Failed(String),
    Cancelled,
}

pub struct App {
    pub(crate) worker: Worker,
    pub(crate) session: Option<Arc<Mutex<Session>>>,
    pub(crate) save_dir: PathBuf,
    pub(crate) auto_save: bool,
    pub(crate) status: String,
    pub(crate) tray: Option<tray_icon::TrayIcon>,
    pub(crate) menu: Option<MenuHandles>,
    pub(crate) start: Option<Start>,

    pub(crate) quitting: bool,

    /// Linux 上由 --capture / --full 启动时，交付完结果就退出（GNOME 没有托盘）。
    pub(crate) quit_after_capture: bool,

    pub(crate) overlay_started: Option<std::time::Instant>,

    pub(crate) serial: u64,

    pub(crate) panel_park: Option<crate::platform::shell::Parked>,

    pub(crate) paint_hidden_sent: bool,

    pub(crate) save_rx: Option<std::sync::mpsc::Receiver<SaveResult>>,

    pub(crate) dir_rx: Option<std::sync::mpsc::Receiver<Option<PathBuf>>>,

    pub(crate) menu_events: Arc<Mutex<Vec<muda::MenuId>>>,

    pub(crate) tray_events: Arc<Mutex<Vec<tray_icon::TrayIconEvent>>>,

    pub(crate) show_license: bool,

    pub(crate) theme_pref: crate::theme::Preference,

    pub(crate) lang_pref: crate::config::i18n::Preference,

    #[cfg(target_os = "linux")]
    pub(crate) theme_tick: std::time::Instant,

    pub(crate) update: UpdateStatus,

    pub(crate) update_rx: Option<std::sync::mpsc::Receiver<UpdateStatus>>,

    pub(crate) show_update: bool,

    pub(crate) auto_update: crate::update::AutoUpdate,

    pub(crate) proxy: crate::config::proxy::Proxy,

    pub(crate) proxy_host: String,

    pub(crate) proxy_port: String,

    pub(crate) proxy_mode: u8,

    pub(crate) proxy_bad: bool,

    pub(crate) show_proxy: bool,

    pub(crate) install: Install,

    pub(crate) install_rx: Option<std::sync::mpsc::Receiver<InstallEvent>>,

    pub(crate) copy_rx: Option<std::sync::mpsc::Receiver<String>>,

    pub(crate) reveal_on_update: bool,

    /// 面板当前是否已经藏起来（parked / minimized / 启动即隐藏）。
    pub(crate) panel_hidden: bool,

    /// 这次截图是为了它临时隐藏了面板，截图结束要把面板恢复出来。
    pub(crate) restore_panel: bool,

    /// 已隐藏面板、正在等它从屏幕上消失的截图请求。
    pub(crate) pending_capture: Option<PendingCapture>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, start: Start, quit_after_capture: bool) -> Self {
        let _ = UI_CTX.set(cc.egui_ctx.clone());
        crate::config::fonts::install_egui_font(&cc.egui_ctx);
        let cfg = crate::config::Config::load();

        if !crate::config::exists() {
            let _ = cfg.save();
        }
        crate::config::i18n::set(crate::config::i18n::resolve(cfg.lang));
        let dark = crate::theme::resolve(cfg.theme);
        crate::theme::apply(&cc.egui_ctx, dark);
        crate::platform::util::log(&format!(
            "theme -> {} ({}), lang -> {} ({})",
            if dark { "dark" } else { "light" },
            cfg.theme.key(),
            crate::config::i18n::lang().key(),
            cfg.lang.key()
        ));
        cc.egui_ctx.all_styles_mut(|style| {
            style.spacing.item_spacing = egui::vec2(8.0, 8.0);
            style.spacing.button_padding = egui::vec2(10.0, 6.0);

            style.spacing.scroll.floating = false;
            style.spacing.scroll.foreground_color = true;
            style.spacing.scroll.bar_width = 9.0;
            style.spacing.scroll.bar_inner_margin = 3.0;
        });

        let worker = Worker::spawn();
        let (tray, menu) = build_tray();
        crate::platform::util::log(&format!("app created, tray={}", tray.is_some()));

        let panel_park = if matches!(
            start,
            Start::Tray | Start::Check | Start::Region | Start::Full
        ) {
            let parked = crate::platform::shell::park_offscreen(panel_title());
            crate::platform::util::log(&format!("started hidden, parked={}", parked.is_some()));
            parked
        } else {
            None
        };

        let menu_events: Arc<Mutex<Vec<muda::MenuId>>> = Arc::new(Mutex::new(Vec::new()));
        let tray_events: Arc<Mutex<Vec<tray_icon::TrayIconEvent>>> =
            Arc::new(Mutex::new(Vec::new()));
        {
            let queue = menu_events.clone();
            muda::MenuEvent::set_event_handler(Some(move |ev: muda::MenuEvent| {
                if let Ok(mut q) = queue.lock() {
                    q.push(ev.id);
                }
                request_repaint();
            }));
            let queue = tray_events.clone();
            tray_icon::TrayIconEvent::set_event_handler(Some(
                move |ev: tray_icon::TrayIconEvent| {
                    if let Ok(mut q) = queue.lock() {
                        q.push(ev);
                    }
                    request_repaint();
                },
            ));
        }

        Self {
            worker,
            session: None,
            save_dir: cfg.save_dir,
            auto_save: cfg.auto_save,
            theme_pref: cfg.theme,
            auto_update: cfg.auto_update,
            proxy: cfg.proxy.clone(),
            proxy_host: match &cfg.proxy {
                crate::config::proxy::Proxy::Manual { host, .. } => host.clone(),
                _ => String::new(),
            },
            proxy_port: match &cfg.proxy {
                crate::config::proxy::Proxy::Manual { port, .. } => port.to_string(),
                _ => String::new(),
            },
            proxy_mode: match cfg.proxy {
                crate::config::proxy::Proxy::System => 0,
                crate::config::proxy::Proxy::Direct => 1,
                crate::config::proxy::Proxy::Manual { .. } => 2,
            },
            proxy_bad: false,
            show_proxy: false,
            lang_pref: cfg.lang,
            status: String::new(),
            tray,
            menu,
            start: Some(start),
            quitting: false,
            quit_after_capture,
            overlay_started: None,
            serial: 0,
            panel_park,
            paint_hidden_sent: false,
            save_rx: None,
            dir_rx: None,
            menu_events,
            tray_events,
            show_license: false,
            update: UpdateStatus::Idle,
            update_rx: None,
            show_update: false,
            install: Install::Idle,
            install_rx: None,
            copy_rx: None,
            reveal_on_update: false,
            panel_hidden: !matches!(start, Start::Panel),
            restore_panel: false,
            pending_capture: None,
            #[cfg(target_os = "linux")]
            theme_tick: std::time::Instant::now(),
        }
    }

    pub(crate) fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    /// 等面板真正从屏幕上消失（X11 能查映射状态，其它平台用计时兜底）再抓屏。
    pub(crate) fn poll_pending_capture(&mut self, ctx: &egui::Context) {
        let unmapped = self.panel_unmapped();
        let Some(pending) = self.pending_capture.as_mut() else {
            return;
        };
        let waited = pending.since.elapsed();
        let ready = if unmapped {
            let at = *pending
                .unmapped_at
                .get_or_insert_with(std::time::Instant::now);
            at.elapsed() >= COMPOSITOR_SETTLE
        } else {
            waited >= std::time::Duration::from_millis(400)
        };
        if ready {
            let Some(pending) = self.pending_capture.take() else {
                return;
            };
            crate::platform::util::log(&format!(
                "panel hidden before capture after {}ms",
                waited.as_millis()
            ));
            match pending.kind {
                CaptureKind::Overlay { tool, full_frame } => {
                    self.start_overlay_capture(ctx, tool, full_frame);
                }
                CaptureKind::Full => self.start_full_capture(),
            }
        } else {
            ctx.request_repaint_after(std::time::Duration::from_millis(16));
        }
    }

    #[cfg(target_os = "linux")]
    fn panel_unmapped(&self) -> bool {
        crate::platform::linux::is_x11_session()
            && !crate::platform::x11::window_viewable(panel_title()).unwrap_or(false)
    }

    #[cfg(not(target_os = "linux"))]
    fn panel_unmapped(&self) -> bool {
        false
    }

    /// 截图结束后把为此临时隐藏的面板放回来（一次性截图会直接退出）。
    pub(crate) fn maybe_restore_panel(&mut self, ctx: &egui::Context) {
        if !self.restore_panel {
            return;
        }
        self.restore_panel = false;
        if !self.quitting {
            self.show_panel(ctx);
        }
    }

    /// 一次性截图（Linux --capture / --full）完成交付后退出进程。
    pub(crate) fn finish_oneshot(&mut self, ctx: &egui::Context) {
        if !self.quit_after_capture {
            return;
        }
        self.quit_after_capture = false;
        self.quitting = true;
        crate::platform::util::log("oneshot capture finished, quitting");
        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    pub(crate) fn check_update(&mut self) {
        if self.update_rx.is_some() {
            return;
        }
        self.update = UpdateStatus::Checking;
        self.update_rx = Some(update::check_async());
        self.show_update = true;
        self.status = tr(strings::CHECKING_FOR_UPDATES).to_owned();
    }
}

impl eframe::App for App {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if ctx.input(|i| i.viewport().close_requested()) && !self.quitting {
            if self.has_tray() {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                self.hide_to_tray(ctx);
                self.status =
                    tr(strings::HIDDEN_TO_TRAY_F1_CAPTURES_RIGHT_CLICK_THE_TRAY).to_owned();
                crate::platform::util::log("panel close -> hidden to tray");
            } else {
                // GNOME 默认没有托盘图标：关闭窗口就是退出。
                self.quitting = true;
            }
        }
        self.poll_save(ctx);
        self.poll_copy(ctx);
        self.poll_dir();
        self.poll_update();
        #[cfg(target_os = "linux")]
        if self.theme_tick.elapsed() >= std::time::Duration::from_secs(2) {
            self.theme_tick = std::time::Instant::now();
            self.refresh_theme(ctx);
        }
        if self.reveal_on_update
            && !matches!(self.update, UpdateStatus::Idle | UpdateStatus::Checking)
        {
            self.reveal_on_update = false;
            self.show_panel(ctx);
        }
        self.poll_install(ctx);
        self.pump_worker(ctx);
        self.pump_tray(ctx);
        self.poll_pending_capture(ctx);
        if self.panel_park.is_some() {
            crate::platform::shell::hide_from_taskbar(panel_title());
        }
        if let Some(start) = self.start.take() {
            match start {
                Start::Panel => {}
                Start::Region => self.begin_capture(ctx, Tool::Select, false),
                Start::Full => self.capture_full(ctx),
                Start::Tray => {
                    self.hide_to_tray(ctx);
                    self.status =
                        tr(strings::RUNNING_IN_THE_TRAY_F1_REGION_F2_FULL_SCREEN).to_owned();
                    crate::platform::util::log("started in tray");
                }
                Start::Check => {
                    self.hide_to_tray(ctx);
                    self.reveal_on_update = true;
                    crate::platform::util::log("started to check for updates");
                    self.check_update();
                }
            }
        }
        self.run_overlay(ctx);
        if self.session.is_some() && !self.paint_hidden_sent {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaintWhileHidden);
            self.paint_hidden_sent = true;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.panel(ui);
        self.dialogs(&ctx);
    }

    fn clear_color(&self, visuals: &egui::Visuals) -> [f32; 4] {
        if self.session.is_some() {
            return [0.0, 0.0, 0.0, 1.0];
        }
        let c = visuals.panel_fill;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }
}

mod files;
mod poll;
mod session;
mod theme;
mod window;
