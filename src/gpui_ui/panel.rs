use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Div, FocusHandle, Focusable, FontWeight,
    MouseButton, MouseDownEvent, Pixels, Point, Render, ScrollHandle, SharedString, Stateful,
    Window, anchored, deferred, div, point, px,
};

use crate::app::worker::{Worker, WorkerEvent};
use crate::app::{APP_VERSION, Install, InstallEvent};
use crate::config::i18n::{self, Preference as LangPref, strings, tr, tr1};
use crate::config::proxy::Proxy;
use crate::theme;
use crate::ui::tray::{MenuHandles, build_tray};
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

    fn menu_bar(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        div()
            .flex()
            .flex_row()
            .items_center()
            .h(px(30.0))
            .flex_shrink_0()
            .px(px(10.0))
            .gap(px(2.0))
            .bg(gui_theme::color(p.bar))
            .child(self.menu_button(tr(strings::CAPTURE), Menu::Capture, cx))
            .child(self.menu_button(tr(strings::THEME_2), Menu::Theme, cx))
            .child(self.menu_button(tr(strings::LANGUAGE_2), Menu::Language, cx))
            .child(self.menu_button(tr(strings::HELP), Menu::Help, cx))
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
        let hover = gui_theme::color(p.widget_hover);
        div()
            .id(SharedString::from(format!("menu-{label}")))
            .h(px(24.0))
            .px(px(8.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .cursor_pointer()
            .when(self.menu == Some(menu), |d| d.bg(hover))
            .hover(move |s| s.bg(hover))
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
                .text_size(px(10.5))
                .text_color(gui_theme::color(p.text_faint))
                .child(format!("{} · {version}", tr(strings::CHECKING)))
                .into_any_element(),
            _ => div()
                .text_size(px(10.5))
                .text_color(gui_theme::color(p.text_faint))
                .child(version)
                .into_any_element(),
        }
    }

    fn menu_dropdown(&self, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let mut col = div()
            .flex()
            .flex_col()
            .min_w(px(196.0))
            .p(px(4.0))
            .rounded(px(6.0))
            .bg(gui_theme::color(p.card))
            .border_1()
            .border_color(gui_theme::color(p.line))
            .shadow_lg()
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
                .position(point(self.menu_at.x, px(28.0)))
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
        let hover = gui_theme::color(p.widget_hover);
        let selected_bg = gui_theme::color(p.accent_soft);
        let text = if selected {
            gui_theme::color(p.accent)
        } else {
            gui_theme::color(p.text)
        };
        div()
            .h(px(26.0))
            .px(px(8.0))
            .rounded(px(4.0))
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

        div()
            .id("panel-body")
            .flex_1()
            .min_h(px(0.0))
            .overflow_y_scroll()
            .px(px(18.0))
            .pt(px(16.0))
            .pb(px(8.0))
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_baseline()
                    .gap(px(10.0))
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
            .child(div().h(px(10.0)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap(px(16.0))
                    .child(self.big_button(
                        tr(strings::REGION_CAPTURE),
                        "F1",
                        Action::CaptureRegion,
                        cx,
                    ))
                    .child(self.big_button(
                        tr(strings::FULL_SCREEN),
                        "F2",
                        Action::CaptureFull,
                        cx,
                    )),
            )
            .child(div().h(px(12.0)))
            .child(div().h(px(1.0)).w_full().bg(gui_theme::color(p.line)))
            .child(div().h(px(8.0)))
            .child(
                div()
                    .id("save-folder-label")
                    .text_size(px(12.5))
                    .text_color(gui_theme::color(p.text_weak))
                    .child(tr(strings::SAVE_FOLDER_2))
                    .tooltip(move |_, cx| {
                        cx.new(|_| HintText {
                            text: config_hint.clone().into(),
                        })
                        .into()
                    }),
            )
            .child(div().h(px(4.0)))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(6.0))
                    .h(px(22.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .truncate()
                            .font_family(gui_theme::MONO)
                            .text_size(px(12.0))
                            .child(path),
                    )
                    .child(self.small_button(tr(strings::CHANGE), SmallAction::Pick, cx))
                    .child(self.small_button(tr(strings::OPEN), SmallAction::Open, cx))
                    .child(self.small_button(tr(strings::RESET), SmallAction::Reset, cx)),
            )
            .child(div().h(px(6.0)))
            .child(self.checkbox(
                tr(strings::ALSO_SAVE_A_PNG_WHEN_COPYING),
                self.auto_save,
                cx,
            ))
            .child(div().h(px(8.0)))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(2.0))
                    .p(px(10.0))
                    .rounded(px(8.0))
                    .bg(gui_theme::color(p.hint))
                    .border_1()
                    .border_color(gui_theme::color(p.line))
                    .children(strings::TIPS.iter().map(|line| {
                        div()
                            .text_size(px(11.5))
                            .text_color(gui_theme::color(p.text_weak))
                            .child(tr(*line))
                    })),
            )
            .children((!self.status.is_empty()).then(|| {
                div()
                    .pt(px(8.0))
                    .text_size(px(12.0))
                    .text_color(gui_theme::color(p.ok))
                    .child(self.status.clone())
            }))
    }

    fn big_button(
        &self,
        title: &'static str,
        hint: &'static str,
        action: Action,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette();
        let hover = gui_theme::color(p.widget_hover);
        div()
            .flex_1()
            .h(px(58.0))
            .rounded(px(9.0))
            .bg(gui_theme::color(p.widget))
            .border_1()
            .border_color(gui_theme::color(p.line))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(1.0))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.activate(action, window, cx);
                }),
            )
            .child(div().text_size(px(13.5)).child(title))
            .child(
                div()
                    .text_size(px(11.5))
                    .text_color(gui_theme::color(p.text_weak))
                    .child(hint),
            )
            .into_any_element()
    }

    fn small_button(
        &self,
        label: &'static str,
        action: SmallAction,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::palette();
        let hover = gui_theme::color(p.widget_hover);
        div()
            .h(px(20.0))
            .px(px(8.0))
            .rounded(px(4.0))
            .flex()
            .items_center()
            .bg(gui_theme::color(p.widget))
            .border_1()
            .border_color(gui_theme::color(p.line))
            .text_size(px(12.0))
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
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

    fn checkbox(&self, label: &'static str, checked: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = theme::palette();
        let accent = gui_theme::color(p.accent);
        let line = gui_theme::color(p.line);
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.0))
            .h(px(22.0))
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
                    .size(px(16.0))
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(if checked { accent } else { line })
                    .bg(if checked {
                        accent
                    } else {
                        gui_theme::white_alpha(0)
                    })
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(11.0))
                    .text_color(gpui::white())
                    .children(checked.then_some("✓")),
            )
            .child(div().text_size(px(12.5)).child(label))
            .into_any_element()
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let p = theme::palette();
        let hover = gui_theme::color(p.widget_hover);
        let button = |label: &'static str| {
            div()
                .h(px(24.0))
                .px(px(10.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .bg(gui_theme::color(p.widget))
                .border_1()
                .border_color(gui_theme::color(p.line))
                .text_size(px(12.5))
                .cursor_pointer()
                .hover(move |s| s.bg(hover))
                .child(label)
        };

        div()
            .h(px(42.0))
            .flex_shrink_0()
            .px(px(18.0))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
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
            .flex()
            .flex_col()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key))
            .bg(gui_theme::color(p.bg))
            .text_color(gui_theme::color(p.text))
            .text_size(px(12.5))
            .font_family(gui_theme::FONT)
            .child(self.menu_bar(cx))
            .children((self.menu.is_some()).then(|| self.menu_dropdown(cx)))
            .child(self.body(cx))
            .child(self.footer(cx))
            .children(self.dialog_layer(window, cx))
    }
}

fn menu_separator() -> Div {
    let p = theme::palette();
    div()
        .h(px(1.0))
        .w_full()
        .my(px(4.0))
        .bg(gui_theme::color(p.line))
}

struct HintText {
    text: SharedString,
}

impl Render for HintText {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .px(px(8.0))
            .py(px(5.0))
            .rounded(px(5.0))
            .bg(gpui::rgba(0x1F23_29F2))
            .text_color(gpui::white())
            .text_size(px(11.5))
            .child(self.text.clone())
    }
}
