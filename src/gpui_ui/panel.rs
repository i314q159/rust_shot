use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use gpui::prelude::*;
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Div, FocusHandle, Focusable, FontWeight, Hsla,
    MouseButton, MouseDownEvent, MouseUpEvent, Pixels, Point, Render, ScrollHandle, SharedString,
    Stateful, Window, WindowControlArea, anchored, deferred, div, point, px,
};

use crate::app::tray::{MenuHandles, build_tray};
use crate::app::worker::{Worker, WorkerEvent};
use crate::app::{APP_VERSION, Install, InstallEvent};
use crate::config::i18n::{self, Preference as LangPref, strings, tr, tr1};
use crate::config::proxy::Proxy;
use crate::theme;
use crate::update::{self, AutoUpdate, Status as UpdateStatus};

use super::theme as gui_theme;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Dialog {
    License,
    Proxy,
    Update,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Menu {
    Capture,
    Theme,
    Language,
    Help,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Action {
    CaptureRegion,
    CaptureFull,
    OpenSaveFolder,
    Theme(theme::Preference),
    Language(LangPref),
    CheckUpdate,
    Releases,
    ProxyDialog,
    LicenseDialog,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum External {
    CaptureRegion,
    CaptureFullOverlay,
    CaptureFull,
    ShowPanel,
    CheckUpdate,
    ThemeChanged,
    Quit,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum CaptionAction {
    Min,
    Max,
    Close,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum ProxyField {
    Host,
    Port,
}

pub(super) struct Panel {
    pub(super) theme_pref: theme::Preference,
    pub(super) lang_pref: LangPref,
    pub(super) save_dir: PathBuf,
    pub(super) auto_save: bool,
    pub(super) status: String,

    pub(super) menu: Option<Menu>,
    menu_at: Point<Pixels>,
    pub(super) dialog: Option<Dialog>,

    pub(super) proxy: Proxy,
    pub(super) proxy_mode: u8,
    pub(super) proxy_host: String,
    pub(super) proxy_port: String,
    pub(super) proxy_bad: bool,

    pub(super) update: UpdateStatus,
    pub(super) auto_update: AutoUpdate,
    pub(super) update_rx: Option<Receiver<UpdateStatus>>,
    pub(super) install: Install,
    pub(super) install_rx: Option<Receiver<InstallEvent>>,

    dir_rx: Option<Receiver<Option<PathBuf>>>,

    pub(super) busy: std::rc::Rc<std::cell::Cell<bool>>,

    pub(super) license_scroll: ScrollHandle,
    focus_handle: FocusHandle,
    pub(super) host_focus: FocusHandle,
    pub(super) port_focus: FocusHandle,

    pub(super) window: Option<AnyWindowHandle>,
    tray: Option<tray_icon::TrayIcon>,
    tray_menu: Option<MenuHandles>,
    menu_events: Arc<Mutex<Vec<muda::MenuId>>>,
    tray_events: Arc<Mutex<Vec<tray_icon::TrayIconEvent>>>,
    worker: Worker,
    pub(super) hidden: bool,
    pub(super) restore_after_capture: bool,
    pub(super) reveal_on_update: bool,
    parked: Option<crate::platform::win::Parked>,
    /// 上一次标题栏按下的时间与位置，用于识别双击最大化。
    title_click: Option<(Instant, Point<Pixels>)>,
}

impl Panel {
    pub(super) fn new(cfg: crate::config::Config, cx: &mut Context<Self>) -> Self {
        let worker = Worker::spawn();
        let (tray, tray_menu) = build_tray();
        let menu_events: Arc<Mutex<Vec<muda::MenuId>>> = Arc::new(Mutex::new(Vec::new()));
        let tray_events: Arc<Mutex<Vec<tray_icon::TrayIconEvent>>> =
            Arc::new(Mutex::new(Vec::new()));
        {
            let queue = menu_events.clone();
            muda::MenuEvent::set_event_handler(Some(move |ev: muda::MenuEvent| {
                if let Ok(mut q) = queue.lock() {
                    q.push(ev.id);
                }
            }));
            let queue = tray_events.clone();
            tray_icon::TrayIconEvent::set_event_handler(Some(
                move |ev: tray_icon::TrayIconEvent| {
                    if let Ok(mut q) = queue.lock() {
                        q.push(ev);
                    }
                },
            ));
        }
        crate::platform::util::log(&format!("gpui panel created, tray={}", tray.is_some()));

        let panel = Self {
            theme_pref: cfg.theme,
            lang_pref: cfg.lang,
            save_dir: cfg.save_dir,
            auto_save: cfg.auto_save,
            status: String::new(),
            menu: None,
            menu_at: point(px(0.0), px(0.0)),
            dialog: None,
            proxy_mode: match cfg.proxy {
                Proxy::System => 0,
                Proxy::Direct => 1,
                Proxy::Manual { .. } => 2,
            },
            proxy_host: match &cfg.proxy {
                Proxy::Manual { host, .. } => host.clone(),
                _ => String::new(),
            },
            proxy_port: match &cfg.proxy {
                Proxy::Manual { port, .. } => port.to_string(),
                _ => String::new(),
            },
            proxy: cfg.proxy,
            proxy_bad: false,
            update: UpdateStatus::Idle,
            auto_update: cfg.auto_update,
            update_rx: None,
            install: Install::Idle,
            install_rx: None,
            dir_rx: None,
            busy: std::rc::Rc::new(std::cell::Cell::new(false)),
            license_scroll: ScrollHandle::new(),
            focus_handle: cx.focus_handle(),
            host_focus: cx.focus_handle(),
            port_focus: cx.focus_handle(),
            window: None,
            tray,
            tray_menu,
            menu_events,
            tray_events,
            worker,
            hidden: false,
            restore_after_capture: false,
            reveal_on_update: false,
            parked: None,
            title_click: None,
        };

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let Ok((action, handle)) =
                    this.update(cx, |panel, _| (panel.take_external(), panel.window))
                else {
                    break;
                };
                let (Some(action), Some(handle)) = (action, handle) else {
                    continue;
                };
                let Some(window) = handle.downcast::<Panel>() else {
                    continue;
                };
                if window
                    .update(cx, |panel, window, cx| {
                        panel.apply_external(action, window, cx);
                    })
                    .is_err()
                {
                    break;
                }
            }
        })
        .detach();

        panel
    }

    fn take_external(&mut self) -> Option<External> {
        let mut action = None;

        while let Ok(ev) = self.worker.rx.try_recv() {
            let next = match ev {
                WorkerEvent::CaptureRegion => External::CaptureRegion,
                WorkerEvent::CaptureFullOverlay => External::CaptureFullOverlay,
                WorkerEvent::CaptureFull => External::CaptureFull,
                WorkerEvent::ShowPanel => External::ShowPanel,
                WorkerEvent::CheckUpdate => External::CheckUpdate,
                WorkerEvent::ThemeChanged => External::ThemeChanged,
                WorkerEvent::Quit => External::Quit,
            };
            action = Some(next);
        }

        let ids = self
            .menu_events
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();
        let tray_events = self
            .tray_events
            .lock()
            .map(|mut q| std::mem::take(&mut *q))
            .unwrap_or_default();

        if let Some(m) = &self.tray_menu {
            for id in ids {
                if id == m.region.id() {
                    action = Some(External::CaptureRegion);
                } else if id == m.full.id() {
                    action = Some(External::CaptureFullOverlay);
                } else if id == m.panel.id() {
                    action = Some(External::ShowPanel);
                } else if id == m.quit.id() {
                    action = Some(External::Quit);
                }
            }
        }
        for ev in tray_events {
            if let tray_icon::TrayIconEvent::Click {
                button: tray_icon::MouseButton::Left,
                button_state: tray_icon::MouseButtonState::Up,
                ..
            } = ev
            {
                action = Some(External::CaptureRegion);
            }
        }

        if action.is_none()
            && self.reveal_on_update
            && !matches!(self.update, UpdateStatus::Idle | UpdateStatus::Checking)
        {
            self.reveal_on_update = false;
            action = Some(External::ShowPanel);
        }
        action
    }

    fn apply_external(&mut self, action: External, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            External::CaptureRegion => self.start_capture(false, false, window, cx),
            External::CaptureFullOverlay => self.start_capture(false, true, window, cx),
            External::CaptureFull => self.start_capture(true, false, window, cx),
            External::ShowPanel => self.show_panel(window, cx),
            External::CheckUpdate => {
                self.show_panel(window, cx);
                self.check_update(cx);
            }
            External::ThemeChanged => {
                let dark = theme::resolve(self.theme_pref);
                theme::set_dark(dark);
                if let Some(hwnd) = crate::platform::win::find_by_title(crate::app::panel_title()) {
                    crate::platform::win::configure_window_frame(hwnd, dark);
                }
                cx.notify();
            }
            External::Quit => cx.quit(),
        }
    }

    pub(super) fn has_tray(&self) -> bool {
        self.tray.is_some()
    }

    pub(super) fn hide_to_tray(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hidden {
            return;
        }
        self.hidden = true;
        match crate::platform::shell::park_offscreen(crate::app::panel_title()) {
            Some(parked) => {
                self.parked = Some(parked);
                crate::platform::util::log("gpui panel parked off screen");
            }
            None => {
                window.minimize_window();
                crate::platform::util::log("gpui panel minimize fallback");
            }
        }
        self.status = tr(strings::HIDDEN_TO_TRAY_F1_CAPTURES_RIGHT_CLICK_THE_TRAY).to_owned();
        cx.notify();
    }

    pub(super) fn show_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(parked) = self.parked.take() {
            crate::platform::shell::unpark(crate::app::panel_title(), parked);
        }
        self.hidden = false;
        window.activate_window();
        cx.notify();
    }

    pub(super) fn after_capture(&mut self) -> bool {
        self.capturing_done();
        let restore = self.restore_after_capture;
        self.restore_after_capture = false;
        if restore {
            if let Some(parked) = self.parked.take() {
                crate::platform::shell::unpark(crate::app::panel_title(), parked);
            } else if let Some(hwnd) =
                crate::platform::win::find_by_title(crate::app::panel_title())
            {
                crate::platform::win::cloak_hwnd(hwnd, false);
            }
            self.hidden = false;
        }
        restore
    }

    pub(super) fn persist(&self) {
        crate::config::Config {
            save_dir: self.save_dir.clone(),
            auto_save: self.auto_save,
            theme: self.theme_pref,
            lang: self.lang_pref,
            auto_update: self.auto_update,
            proxy: self.proxy.clone(),
        }
        .save();
    }

    fn set_theme(&mut self, pref: theme::Preference, cx: &mut Context<Self>) {
        self.theme_pref = pref;
        let dark = theme::resolve(pref);
        theme::set_dark(dark);
        if let Some(hwnd) = crate::platform::win::find_by_title(crate::app::panel_title()) {
            crate::platform::win::configure_window_frame(hwnd, dark);
        }
        self.persist();
        self.status = tr1(strings::THEME, pref.label());
        cx.notify();
    }

    fn set_lang(&mut self, pref: LangPref, window: &mut Window, cx: &mut Context<Self>) {
        self.lang_pref = pref;
        i18n::set(i18n::resolve(pref));
        self.persist();
        window.set_window_title(crate::app::panel_title());
        if let Some(m) = &self.tray_menu {
            m.region.set_text(tr(strings::REGION_CAPTURE));
            m.full.set_text(tr(strings::FULL_SCREEN));
            m.panel.set_text(tr(strings::SHOW_PANEL));
            m.quit.set_text(tr(strings::QUIT));
        }
        if let Some(tray) = &self.tray {
            let _ = tray.set_tooltip(Some(tr(strings::RUSTSHOT)));
        }
        self.status = tr1(strings::LANGUAGE, i18n::lang().label());
        cx.notify();
    }

    fn open_save_folder(&mut self) {
        let _ = std::fs::create_dir_all(&self.save_dir);
        crate::platform::util::open_path(&self.save_dir);
    }

    fn pick_dir(&mut self, cx: &mut Context<Self>) {
        if self.dir_rx.is_some() {
            self.status = tr(strings::THE_FOLDER_PICKER_IS_ALREADY_OPEN).to_owned();
            cx.notify();
            return;
        }
        let dir = self.save_dir.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        self.dir_rx = Some(rx);
        self.status = tr(strings::CHOOSING_A_SAVE_FOLDER).to_owned();
        std::thread::Builder::new()
            .name("rustshot-gpui-dir".into())
            .spawn(move || {
                let picked = rfd::FileDialog::new().set_directory(&dir).pick_folder();
                let _ = tx.send(picked);
            })
            .ok();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let done = this
                    .update(cx, |this, cx| {
                        let Some(rx) = &this.dir_rx else {
                            return true;
                        };
                        match rx.try_recv() {
                            Ok(picked) => {
                                this.dir_rx = None;
                                match picked {
                                    Some(path) => {
                                        this.save_dir = path;
                                        this.persist();
                                    }
                                    None => {
                                        this.status =
                                            tr(strings::FOLDER_SELECTION_CANCELLED).to_owned();
                                    }
                                }
                                cx.notify();
                                true
                            }
                            Err(TryRecvError::Empty) => false,
                            Err(TryRecvError::Disconnected) => {
                                this.dir_rx = None;
                                true
                            }
                        }
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn check_update(&mut self, cx: &mut Context<Self>) {
        if self.update_rx.is_some() {
            return;
        }
        self.update = UpdateStatus::Checking;
        self.dialog = Some(Dialog::Update);
        self.status = tr(strings::CHECKING_FOR_UPDATES).to_owned();
        self.update_rx = Some(update::check_async());

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let done = this
                    .update(cx, |this, cx| {
                        let Some(rx) = &this.update_rx else {
                            return true;
                        };
                        match rx.try_recv() {
                            Ok(status) => {
                                this.update_rx = None;
                                let silent = this.auto_update == AutoUpdate::Silent
                                    && matches!(status, UpdateStatus::Newer(_));
                                this.status = match &status {
                                    UpdateStatus::Latest(v) => {
                                        tr1(strings::UP_TO_DATE_GITHUB_LATEST_V, v)
                                    }
                                    UpdateStatus::Newer(rel) if silent => tr1(
                                        strings::NEW_VERSION_V_FOUND_UPDATING_SILENTLY,
                                        &rel.version,
                                    ),
                                    UpdateStatus::Newer(rel) => tr1(
                                        strings::NEW_VERSION_V_IS_AVAILABLE_SEE_THE_UPDATE_WINDOW,
                                        &rel.version,
                                    ),
                                    UpdateStatus::Failed(e) => tr1(strings::UPDATE_CHECK_FAILED, e),
                                    _ => String::new(),
                                };
                                this.update = status;
                                if silent {
                                    this.start_install(cx);
                                }
                                cx.notify();
                                true
                            }
                            Err(TryRecvError::Empty) => false,
                            Err(TryRecvError::Disconnected) => {
                                this.update_rx = None;
                                true
                            }
                        }
                    })
                    .unwrap_or(true);
                if done {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn start_install(&mut self, cx: &mut Context<Self>) {
        if self.install_rx.is_some() {
            return;
        }
        let UpdateStatus::Newer(rel) = self.update.clone() else {
            return;
        };
        self.install = Install::Downloading { got: 0, total: 0 };
        self.status = tr(strings::DOWNLOADING_THE_UPDATE).to_owned();
        let (tx, rx) = std::sync::mpsc::channel();
        self.install_rx = Some(rx);

        std::thread::Builder::new()
            .name("rustshot-gpui-update".into())
            .spawn(move || {
                let asset = update::setup_name(&rel.version);
                let dest = update::update_dir().join(&asset);
                let result = (|| -> Result<(), String> {
                    let expected = update::expected_sha(&rel.version, &asset)?;
                    let url = update::asset_url(&rel.version, &asset);
                    let _ = tx.send(InstallEvent::Progress(0, 0));
                    update::download(&url, &dest, |got, total| {
                        let _ = tx.send(InstallEvent::Progress(got, total));
                    })?;
                    let _ = tx.send(InstallEvent::Verifying);
                    let actual = update::sha256_file(&dest)?;
                    if actual != expected {
                        return Err(
                            tr(strings::THE_DOWNLOAD_DOES_NOT_MATCH_SHA256SUMS_TXT).to_owned()
                        );
                    }
                    update::apply::spawn_helper(&dest)
                })();
                match result {
                    Ok(()) => {
                        let _ = tx.send(InstallEvent::Done);
                    }
                    Err(e) => {
                        let _ = tx.send(InstallEvent::Failed(e));
                    }
                }
            })
            .ok();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(120))
                    .await;
                let (done, launch) = this
                    .update(cx, |this, cx| {
                        let Some(rx) = &this.install_rx else {
                            return (true, false);
                        };
                        let mut finished = false;
                        let mut launch = false;
                        loop {
                            match rx.try_recv() {
                                Ok(InstallEvent::Progress(got, total)) => {
                                    this.install = Install::Downloading { got, total };
                                }
                                Ok(InstallEvent::Verifying) => {
                                    this.install = Install::Verifying;
                                }
                                Ok(InstallEvent::Failed(e)) => {
                                    this.install = Install::Failed(e);
                                    finished = true;
                                }
                                Ok(InstallEvent::Done) => {
                                    this.install = Install::Launching;
                                    finished = true;
                                    launch = true;
                                }
                                Err(TryRecvError::Empty) => break,
                                Err(TryRecvError::Disconnected) => {
                                    if matches!(
                                        this.install,
                                        Install::Downloading { .. } | Install::Verifying
                                    ) {
                                        this.install = Install::Failed(
                                            tr(strings::THE_UPDATE_THREAD_EXITED_UNEXPECTEDLY_2)
                                                .to_owned(),
                                        );
                                    }
                                    finished = true;
                                    break;
                                }
                            }
                        }
                        if finished {
                            this.install_rx = None;
                        }
                        cx.notify();
                        (finished, launch)
                    })
                    .unwrap_or((true, false));
                if launch {
                    crate::platform::util::log(
                        "update: verified, quitting so the helper can install",
                    );
                    crate::app::worker::release_instance();
                    let _ = cx.update(|cx| cx.quit());
                    break;
                }
                if done {
                    break;
                }
            }
        })
        .detach();
        cx.notify();
    }

    pub(super) fn manual_proxy(&self) -> Option<Proxy> {
        let host = self.proxy_host.trim();
        let port = self
            .proxy_port
            .trim()
            .parse::<u16>()
            .ok()
            .filter(|port| *port > 0)?;
        if host.is_empty() {
            return None;
        }
        Some(Proxy::Manual {
            host: host.to_owned(),
            port,
        })
    }

    pub(super) fn apply_proxy(&mut self, mode: u8, cx: &mut Context<Self>) {
        self.proxy_mode = mode;
        match mode {
            1 => {
                self.proxy = Proxy::Direct;
                self.proxy_bad = false;
            }
            2 => {
                if let Some(parsed) = self.manual_proxy() {
                    self.proxy = parsed;
                    self.proxy_bad = false;
                } else {
                    self.proxy_bad = true;
                    self.status =
                        tr(strings::INVALID_PROXY_ADDRESS_KEEPING_THE_CURRENT_ONE).to_owned();
                    cx.notify();
                    return;
                }
            }
            _ => {
                self.proxy = Proxy::System;
                self.proxy_bad = false;
            }
        }
        match &self.proxy {
            Proxy::Manual { host, port } => {
                self.proxy_host = host.clone();
                self.proxy_port = port.to_string();
            }
            _ => {
                self.proxy_host.clear();
                self.proxy_port.clear();
            }
        }
        self.persist();
        self.status = tr1(strings::PROXY, self.proxy.label());
        cx.notify();
    }

    fn activate(&mut self, action: Action, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            Action::CaptureRegion => self.start_capture(false, false, window, cx),
            Action::CaptureFull => self.start_capture(false, true, window, cx),
            Action::OpenSaveFolder => self.open_save_folder(),
            Action::Theme(pref) => self.set_theme(pref, cx),
            Action::Language(pref) => self.set_lang(pref, window, cx),
            Action::CheckUpdate => self.check_update(cx),
            Action::Releases => update::open_page(update::RELEASES_URL),
            Action::ProxyDialog => {
                self.dialog = Some(Dialog::Proxy);
                cx.notify();
            }
            Action::LicenseDialog => {
                self.dialog = Some(Dialog::License);
                cx.notify();
            }
        }
    }

    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        match event.keystroke.key.as_str() {
            "escape" => {
                let had = self.menu.is_some() || self.dialog.is_some();
                self.menu = None;
                self.dialog = None;
                if had {
                    cx.notify();
                }
            }
            "f1" => self.start_capture(false, false, window, cx),
            "f2" => self.start_capture(false, true, window, cx),
            _ => {}
        }
    }

    /// 顶部玻璃高光，让半透明表面有一点「液态玻璃」的折射感。
    /// 自绘标题栏：左侧应用图标与标题，右侧是 Windows 风格的最小化 / 最大化 / 关闭按钮。
    fn title_bar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let maximized = window.is_maximized();
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(46.0))
            .flex_shrink_0()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .h_full()
                    .pl(px(16.0))
                    .pr(px(10.0))
                    .gap(px(7.0))
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::title_drag_mouse_down))
                    .child(app_glyph())
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(gui_theme::color(p.text))
                            .child("RustShot"),
                    ),
            )
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .window_control_area(WindowControlArea::Drag)
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::title_drag_mouse_down)),
            )
            .child(self.caption_button(WindowControlArea::Min, CaptionAction::Min, "\u{E921}", cx))
            .child(self.caption_button(
                WindowControlArea::Max,
                CaptionAction::Max,
                if maximized { "\u{E923}" } else { "\u{E922}" },
                cx,
            ))
            .child(self.caption_button(
                WindowControlArea::Close,
                CaptionAction::Close,
                "\u{E8BB}",
                cx,
            ))
    }

    fn menu_bar(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(40.0))
            .flex_shrink_0()
            .px(px(16.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(1.0))
                    .p(px(3.0))
                    .rounded(px(8.0))
                    .bg(gui_theme::surface_soft())
                    .border_1()
                    .border_color(gui_theme::border())
                    .child(self.menu_button(tr(strings::CAPTURE), Menu::Capture, cx))
                    .child(self.menu_button(tr(strings::THEME_2), Menu::Theme, cx))
                    .child(self.menu_button(tr(strings::LANGUAGE_2), Menu::Language, cx))
                    .child(self.menu_button(tr(strings::HELP), Menu::Help, cx)),
            )
            .child(div().flex_1())
            .child(self.version_badge(cx))
    }

    fn menu_button(
        &self,
        label: &'static str,
        menu: Menu,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = theme::palette();
        let hover = gui_theme::surface_hover();
        div()
            .id(SharedString::from(format!("menu-{label}")))
            .h(px(25.0))
            .px(px(11.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .text_size(px(12.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(gui_theme::color(p.text_weak))
            .when(self.menu == Some(menu), |d| {
                d.bg(hover).text_color(gui_theme::color(p.text))
            })
            .hover(move |s| s.bg(hover).text_color(gui_theme::color(p.text)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                    if this.menu == Some(menu) {
                        this.menu = None;
                    } else {
                        this.menu = Some(menu);
                        this.menu_at = event.position;
                    }
                    cx.notify();
                }),
            )
            .child(label)
    }

    fn version_badge(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let version = format!("v{APP_VERSION} · MIT");
        match &self.update {
            UpdateStatus::Newer(rel) => {
                let text = tr1(strings::UPDATE_V, &rel.version);
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px(px(8.0))
                    .py(px(2.0))
                    .rounded_full()
                    .bg(gui_theme::surface_soft())
                    .cursor_pointer()
                    .hover(move |s| s.text_color(gui_theme::color(p.accent)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                            this.dialog = Some(Dialog::Update);
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(gui_theme::color(p.accent))
                            .child(text),
                    )
                    .child(
                        div()
                            .text_size(px(10.5))
                            .text_color(gui_theme::color(p.text_faint))
                            .child(version),
                    )
                    .into_any_element()
            }
            UpdateStatus::Checking => div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(gui_theme::surface_soft())
                .text_size(px(10.5))
                .text_color(gui_theme::color(p.text_faint))
                .child(format!("{} · {version}", tr(strings::CHECKING)))
                .into_any_element(),
            _ => div()
                .px(px(8.0))
                .py(px(2.0))
                .rounded_full()
                .bg(gui_theme::surface_soft())
                .text_size(px(10.5))
                .text_color(gui_theme::color(p.text_faint))
                .child(version)
                .into_any_element(),
        }
    }

    fn menu_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let mut col = div()
            .flex()
            .flex_col()
            .min_w(px(208.0))
            .p(px(6.0))
            .rounded(px(8.0))
            .bg(gui_theme::surface_strong())
            .border_1()
            .border_color(gui_theme::border())
            .shadow(gui_theme::shadow_lg())
            .occlude();

        let menu = self
            .menu
            .expect("menu_dropdown is only built while a menu is open");
        match menu {
            Menu::Capture => {
                col = col
                    .child(self.menu_row(
                        tr(strings::REGION_CAPTURE).into(),
                        Some(SharedString::from("F1")),
                        false,
                        Action::CaptureRegion,
                        cx,
                    ))
                    .child(self.menu_row(
                        tr(strings::FULL_SCREEN).into(),
                        Some(SharedString::from("F2")),
                        false,
                        Action::CaptureFull,
                        cx,
                    ))
                    .child(menu_separator())
                    .child(self.menu_row(
                        tr(strings::OPEN_SAVE_FOLDER).into(),
                        None,
                        false,
                        Action::OpenSaveFolder,
                        cx,
                    ));
            }
            Menu::Theme => {
                let system_dark = theme::system_is_dark();
                for pref in [
                    theme::Preference::System,
                    theme::Preference::Light,
                    theme::Preference::Dark,
                ] {
                    let label = match pref {
                        theme::Preference::System => tr1(
                            strings::FOLLOW_SYSTEM_NOW,
                            if system_dark {
                                tr(strings::DARK_2)
                            } else {
                                tr(strings::LIGHT_2)
                            },
                        ),
                        other => other.label().to_owned(),
                    };
                    col = col.child(self.menu_row(
                        label.into(),
                        None,
                        self.theme_pref == pref,
                        Action::Theme(pref),
                        cx,
                    ));
                }
            }
            Menu::Language => {
                let system = i18n::detect();
                for pref in [LangPref::System, LangPref::Zh, LangPref::En] {
                    let label = match pref {
                        LangPref::System => tr1(strings::FOLLOW_SYSTEM_NOW, system.label()),
                        other => other.label().to_owned(),
                    };
                    col = col.child(self.menu_row(
                        label.into(),
                        None,
                        self.lang_pref == pref,
                        Action::Language(pref),
                        cx,
                    ));
                }
            }
            Menu::Help => {
                col = col
                    .child(self.menu_row(
                        tr(strings::CHECK_FOR_UPDATES).into(),
                        None,
                        false,
                        Action::CheckUpdate,
                        cx,
                    ))
                    .child(self.menu_row(
                        tr(strings::OPEN_RELEASES_PAGE_GITHUB).into(),
                        None,
                        false,
                        Action::Releases,
                        cx,
                    ))
                    .child(menu_separator())
                    .child(self.menu_row(
                        tr1(strings::PROXY_NOW, self.proxy.label()).into(),
                        None,
                        false,
                        Action::ProxyDialog,
                        cx,
                    ))
                    .child(menu_separator())
                    .child(self.menu_row(
                        tr(strings::LICENSE_MIT_2).into(),
                        None,
                        false,
                        Action::LicenseDialog,
                        cx,
                    ));
            }
        }

        deferred(
            anchored()
                .position(point(self.menu_at.x, self.menu_at.y + px(22.0)))
                .snap_to_window()
                .child(col),
        )
        .with_priority(2)
        .into_any_element()
    }

    fn menu_row(
        &self,
        label: SharedString,
        hint: Option<SharedString>,
        selected: bool,
        action: Action,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette();
        let hover = gui_theme::surface_hover();
        let selected_bg = gui_theme::accent_glass(0.16);
        let text = if selected {
            gui_theme::color(p.accent)
        } else {
            gui_theme::color(p.text)
        };
        div()
            .h(px(29.0))
            .px(px(10.0))
            .rounded(px(6.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(16.0))
            .cursor_pointer()
            .text_size(px(12.5))
            .text_color(text)
            .when(selected, |d| d.bg(selected_bg))
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.menu = None;
                    this.activate(action, window, cx);
                }),
            )
            .child(div().flex_1().child(label))
            .children(hint.map(|hint| {
                div()
                    .text_size(px(10.5))
                    .text_color(gui_theme::color(p.text_faint))
                    .child(hint)
            }))
            .into_any_element()
    }

    fn body(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = theme::palette();

        let path = self.save_dir.display().to_string();
        let config_hint = match crate::config::path() {
            Some(path) => tr1(
                strings::CONFIG_EDIT_SAVE_DIR_AUTO_SAVE_THEME_LANG_BY,
                path.display(),
            ),
            None => tr(strings::CONFIG_LIVES_IN_CONFIG_TOML_NEXT_TO_THE_EXE).to_owned(),
        };

        let card = div()
            .relative()
            .flex()
            .flex_shrink_0()
            .flex_col()
            .rounded(px(8.0))
            .bg(gui_theme::surface())
            .border_1()
            .border_color(gui_theme::border())
            .shadow(gui_theme::shadow_sm())
            .overflow_hidden();

        div()
            .id("panel-body")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(18.0))
            .pt(px(14.0))
            .pb(px(10.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap(px(10.0))
                    .pt(px(2.0))
                    .child(
                        div()
                            .text_size(px(24.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("RustShot"),
                    )
                    .child(
                        div()
                            .text_size(px(12.0))
                            .text_color(gui_theme::color(p.text_faint))
                            .child(tr(strings::SCREENSHOT_ANNOTATE)),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(10.0))
                    .child(self.big_button(
                        tr(strings::REGION_CAPTURE),
                        "F1",
                        CaptureIcon::Region,
                        Action::CaptureRegion,
                        true,
                        cx,
                    ))
                    .child(self.big_button(
                        tr(strings::FULL_SCREEN),
                        "F2",
                        CaptureIcon::Full,
                        Action::CaptureFull,
                        false,
                        cx,
                    )),
            )
            .child(
                card.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(8.0))
                        .p(px(14.0))
                        .child(
                            div()
                                .id("save-folder-label")
                                .text_size(px(11.0))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(gui_theme::color(p.text_weak))
                                .child(tr(strings::SAVE_FOLDER_2))
                                .tooltip(move |_, cx| {
                                    cx.new(|_| HintText {
                                        text: config_hint.clone().into(),
                                    })
                                    .into()
                                }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_row()
                                .items_center()
                                .gap(px(6.0))
                                .h(px(24.0))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w(px(0.0))
                                        .truncate()
                                        .font_family(gui_theme::MONO)
                                        .text_size(px(11.5))
                                        .text_color(gui_theme::color(p.text))
                                        .child(path),
                                )
                                .child(self.small_button(
                                    tr(strings::CHANGE),
                                    SmallAction::Pick,
                                    cx,
                                ))
                                .child(self.small_button(tr(strings::OPEN), SmallAction::Open, cx))
                                .child(self.small_button(
                                    tr(strings::RESET),
                                    SmallAction::Reset,
                                    cx,
                                )),
                        ),
                )
                .child(div().h(px(1.0)).mx(px(14.0)).bg(gui_theme::border()))
                .child(
                    div()
                        .p(px(14.0))
                        .pt(px(12.0))
                        .pb(px(12.0))
                        .child(self.toggle(
                            tr(strings::ALSO_SAVE_A_PNG_WHEN_COPYING),
                            self.auto_save,
                            cx,
                        )),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .flex_col()
                    .gap(px(4.0))
                    .p(px(14.0))
                    .rounded(px(8.0))
                    .bg(gui_theme::surface_soft())
                    .border_1()
                    .border_color(gui_theme::border())
                    .children(strings::TIPS.iter().map(|line| {
                        div()
                            .text_size(px(11.5))
                            .text_color(gui_theme::color(p.text_weak))
                            .child(tr(*line))
                    })),
            )
            .children((!self.status.is_empty()).then(|| {
                div()
                    .pt(px(2.0))
                    .text_size(px(12.0))
                    .text_color(gui_theme::color(p.ok))
                    .child(self.status.clone())
            }))
    }

    fn big_button(
        &self,
        title: &'static str,
        hint: &'static str,
        icon: CaptureIcon,
        action: Action,
        primary: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette();
        let accent = gui_theme::accent_fill();
        let icon_color = if primary {
            gpui::white()
        } else {
            gui_theme::color(p.text_weak).into()
        };
        div()
            .id(SharedString::from(format!("capture-{title}")))
            .flex_1()
            .h(px(70.0))
            .rounded(px(8.0))
            .when(primary, |d| d.bg(accent))
            .when(!primary, |d| d.bg(gui_theme::surface()))
            .border_1()
            .border_color(if primary {
                Hsla::from(gui_theme::white_alpha(64))
            } else {
                gui_theme::border()
            })
            .shadow(if primary {
                gui_theme::shadow_md()
            } else {
                gui_theme::shadow_sm()
            })
            .flex()
            .flex_row()
            .items_center()
            .gap(px(11.0))
            .px(px(13.0))
            .cursor_pointer()
            .when(!primary, |d| {
                d.hover(|s| {
                    s.bg(gui_theme::surface_hover())
                        .border_color(gui_theme::border_bright())
                })
            })
            .when(primary, |d| d.hover(|s| s.shadow(gui_theme::shadow_lg())))
            .active(|s| s.opacity(0.9))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.activate(action, window, cx);
                }),
            )
            .child(
                div()
                    .size(px(34.0))
                    .rounded(px(8.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(if primary {
                        Hsla::from(gui_theme::white_alpha(44))
                    } else {
                        gui_theme::surface_soft()
                    })
                    .border_1()
                    .border_color(if primary {
                        Hsla::from(gui_theme::white_alpha(92))
                    } else {
                        gui_theme::border()
                    })
                    .child(capture_icon(icon, icon_color)),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .text_size(px(14.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(if primary {
                        gpui::white()
                    } else {
                        gui_theme::color(p.text).into()
                    })
                    .child(title),
            )
            .child(keycap(hint, primary))
            .into_any_element()
    }

    fn small_button(
        &self,
        label: &'static str,
        action: SmallAction,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        div()
            .h(px(22.0))
            .px(px(9.0))
            .rounded(px(5.0))
            .flex()
            .items_center()
            .bg(gui_theme::surface_soft())
            .border_1()
            .border_color(gui_theme::border())
            .text_size(px(11.5))
            .text_color(gui_theme::color(theme::palette().text_weak))
            .cursor_pointer()
            .hover(|s| {
                s.bg(gui_theme::surface_hover())
                    .border_color(gui_theme::border_bright())
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _window, cx| match action {
                    SmallAction::Pick => this.pick_dir(cx),
                    SmallAction::Open => {
                        this.open_save_folder();
                        cx.notify();
                    }
                    SmallAction::Reset => {
                        this.save_dir = crate::platform::util::default_save_dir();
                        this.persist();
                        this.status = tr1(
                            strings::RESET_TO_THE_DEFAULT_FOLDER,
                            this.save_dir.display(),
                        );
                        cx.notify();
                    }
                }),
            )
            .child(label)
            .into_any_element()
    }

    fn toggle(&self, label: &'static str, checked: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let accent = gui_theme::accent_fill();
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(9.0))
            .h(px(24.0))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                    this.auto_save = !this.auto_save;
                    this.persist();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .w(px(40.0))
                    .h(px(23.0))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .px(px(2.0))
                    .when(checked, |d| d.justify_end())
                    .bg(if checked {
                        accent
                    } else {
                        gui_theme::surface_hover()
                    })
                    .border_1()
                    .border_color(if checked {
                        Hsla::from(gui_theme::white_alpha(70))
                    } else {
                        gui_theme::border()
                    })
                    .child(
                        div()
                            .size(px(19.0))
                            .rounded_full()
                            .bg(gpui::white())
                            .shadow(gui_theme::shadow_sm()),
                    ),
            )
            .child(
                div()
                    .text_size(px(12.5))
                    .text_color(gui_theme::color(p.text))
                    .child(label),
            )
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let button = |label: &'static str| {
            div()
                .h(px(25.0))
                .px(px(11.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .bg(gui_theme::surface_soft())
                .border_1()
                .border_color(gui_theme::border())
                .text_size(px(12.0))
                .text_color(gui_theme::color(p.text_weak))
                .cursor_pointer()
                .hover(|s| {
                    s.bg(gui_theme::surface_hover())
                        .border_color(gui_theme::border_bright())
                        .text_color(gui_theme::color(p.text))
                })
                .child(label)
        };

        div()
            .h(px(44.0))
            .flex_shrink_0()
            .px(px(16.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .border_t_1()
            .border_color(gui_theme::border())
            .bg(gui_theme::surface_soft())
            .children(self.tray.is_none().then(|| {
                div()
                    .text_size(px(11.0))
                    .text_color(gui_theme::color(p.warn))
                    .child(tr(strings::TRAY_UNAVAILABLE))
            }))
            .child(
                div()
                    .text_size(px(10.5))
                    .text_color(gui_theme::color(p.text_faint))
                    .child(tr1(strings::FONT, gui_theme::FONT)),
            )
            .child(div().flex_1())
            .child(button(tr(strings::HIDE_TO_TRAY)).on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.hide_to_tray(window, cx);
                }),
            ))
            .child(button(tr(strings::QUIT)).on_mouse_down(
                MouseButton::Left,
                cx.listener(|_, _: &MouseDownEvent, _window, cx| cx.quit()),
            ))
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SmallAction {
    Pick,
    Open,
    Reset,
}

#[derive(Clone, Copy)]
enum CaptureIcon {
    Region,
    Full,
}

fn keycap(label: &'static str, primary: bool) -> Div {
    div()
        .h(px(21.0))
        .min_w(px(28.0))
        .px(px(7.0))
        .rounded(px(7.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(if primary {
            Hsla::from(gui_theme::white_alpha(44))
        } else {
            gui_theme::surface_soft()
        })
        .border_1()
        .border_color(if primary {
            Hsla::from(gui_theme::white_alpha(88))
        } else {
            gui_theme::border()
        })
        .text_size(px(10.5))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(if primary {
            gpui::white()
        } else {
            gui_theme::color(theme::palette().text_faint).into()
        })
        .child(label)
}

fn capture_icon(icon: CaptureIcon, color: Hsla) -> Div {
    match icon {
        CaptureIcon::Region => div()
            .size(px(15.0))
            .rounded(px(4.0))
            .border_2()
            .border_color(color)
            .p(px(2.0))
            .child(div().size(px(5.0)).rounded(px(1.0)).bg(color)),
        CaptureIcon::Full => div()
            .relative()
            .size(px(16.0))
            .child(capture_corner(color, true, true))
            .child(capture_corner(color, true, false))
            .child(capture_corner(color, false, true))
            .child(capture_corner(color, false, false)),
    }
}

fn capture_corner(color: Hsla, top: bool, left: bool) -> Div {
    let corner = div().absolute().size(px(6.0)).border_color(color);
    let corner = if top {
        corner.top_0().border_t_2()
    } else {
        corner.bottom_0().border_b_2()
    };
    if left {
        corner.left_0().border_l_2()
    } else {
        corner.right_0().border_r_2()
    }
}

impl Focusable for Panel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = theme::resolve(self.theme_pref);
        theme::set_dark(dark);
        let p = theme::palette();

        div()
            .size_full()
            .relative()
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key))
            .bg(gui_theme::window_bg())
            .text_color(gui_theme::color(p.text))
            .text_size(px(12.5))
            .font_family(gui_theme::FONT)
            .child(self.title_bar(window, cx))
            .child(self.menu_bar(cx))
            .children((self.menu.is_some()).then(|| self.menu_dropdown(cx)))
            .child(self.body(cx))
            .child(self.footer(cx))
            .children(self.dialog_layer(window, cx))
    }
}

fn menu_separator() -> Div {
    div()
        .h(px(1.0))
        .w_full()
        .my(px(5.0))
        .bg(gui_theme::border())
}

impl Panel {
    /// Windows 风格的标题栏按钮：最小化 / 最大化 / 关闭。
    fn caption_button(
        &self,
        area: WindowControlArea,
        action: CaptionAction,
        glyph: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let close = action == CaptionAction::Close;
        let icon = gui_theme::color(crate::theme::palette().text);
        let hover_bg = if close {
            gpui::rgba(0xC42B_1CFF)
        } else if gui_theme::dark() {
            gui_theme::white_alpha(20)
        } else {
            gui_theme::black_alpha(16)
        };
        div()
            .w(px(46.0))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .window_control_area(area)
            .text_color(icon)
            .hover(move |s| {
                let s = s.bg(hover_bg);
                if close {
                    s.text_color(gui_theme::white_alpha(255))
                } else {
                    s
                }
            })
            // 主面板根节点跟踪焦点，会在鼠标按下时 prevent_default，从而拦截
            // Windows 对自绘标题栏按钮的默认处理，所以这里显式执行窗口操作。
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |panel, _: &MouseUpEvent, window, cx| {
                    cx.stop_propagation();
                    panel.caption_action(action, window, cx);
                }),
            )
            .child(
                div()
                    .font_family(gui_theme::ICON_FONT)
                    .text_size(px(10.0))
                    .child(glyph),
            )
    }

    fn caption_action(
        &mut self,
        action: CaptionAction,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match action {
            CaptionAction::Min => window.minimize_window(),
            CaptionAction::Max | CaptionAction::Close => {
                let Some(hwnd) = crate::platform::win::find_by_title(crate::app::panel_title())
                else {
                    return;
                };
                if action == CaptionAction::Max {
                    crate::platform::win::toggle_maximize(hwnd);
                } else {
                    crate::platform::win::close_window(hwnd);
                }
            }
        }
        cx.notify();
    }

    /// 标题栏拖动：双击切换最大化，单击交给系统开始拖动。
    fn title_drag_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        let now = Instant::now();
        let prev = self.title_click.take();
        // 第一下会启动系统拖动，窗口可能已经跟着鼠标挪了几像素，所以容差放宽。
        let double_click = prev.is_some_and(|(at, pos)| {
            now.duration_since(at) <= Duration::from_millis(400)
                && (pos.x - event.position.x).abs() <= px(32.0)
                && (pos.y - event.position.y).abs() <= px(32.0)
        });
        let Some(hwnd) = crate::platform::win::find_by_title(crate::app::panel_title()) else {
            return;
        };
        if double_click {
            crate::platform::win::toggle_maximize(hwnd);
            cx.notify();
        } else {
            self.title_click = Some((now, event.position));
            crate::platform::win::begin_window_drag(hwnd);
        }
    }
}

fn app_glyph() -> Div {
    div()
        .size(px(17.0))
        .rounded(px(4.0))
        .flex()
        .items_center()
        .justify_center()
        .bg(gui_theme::accent_fill())
        .child(
            div()
                .size(px(7.0))
                .rounded_full()
                .border_1()
                .border_color(gui_theme::white_alpha(235)),
        )
}

struct HintText {
    text: SharedString,
}

impl Render for HintText {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(10.0))
            .py(px(6.0))
            .rounded(px(6.0))
            .bg(gui_theme::surface_strong())
            .border_1()
            .border_color(gui_theme::border())
            .shadow(gui_theme::shadow_md())
            .text_color(gui_theme::color(theme::palette().text))
            .text_size(px(11.5))
            .child(self.text.clone())
    }
}
