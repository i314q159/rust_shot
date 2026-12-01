use super::*;
use crate::app::files::{copy_and_save, save_png};

fn lock(shared: &Arc<Mutex<Session>>) -> std::sync::MutexGuard<'_, Session> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

impl App {
    pub(crate) fn run_overlay(&mut self, ctx: &egui::Context) {
        let Some(shared) = self.session.clone() else {
            return;
        };

        let (monitor, scale, outcome, cancelled, revealed) = {
            let mut sess = lock(&shared);
            (
                sess.monitor,
                sess.scale,
                sess.outcome.take(),
                sess.cancelled,
                sess.stage >= 2,
            )
        };
        if revealed && let Some(t) = self.overlay_started.take() {
            crate::platform::util::log(&format!(
                "overlay revealed in {}ms",
                t.elapsed().as_millis()
            ));
        }

        if let Some(o) = outcome {
            self.end_overlay();
            self.deliver(o);
            self.maybe_restore_panel(ctx);
            // 复制 / 保存可能在线程里进行；只有在没有后台任务时才立即退出。
            if self.quit_after_capture && self.copy_rx.is_none() && self.save_rx.is_none() {
                self.finish_oneshot(ctx);
            }
            return;
        }
        if cancelled {
            self.end_overlay();
            self.status = tr(strings::CANCELLED).to_owned();
            self.finish_oneshot(ctx);
            self.maybe_restore_panel(ctx);
            return;
        }

        let id = egui::ViewportId::from_hash_of(("rustshot_overlay", self.serial));
        let title = overlay::overlay_title(self.serial);
        let mut builder = egui::ViewportBuilder::default()
            .with_title(&title)
            .with_decorations(false)
            .with_always_on_top()
            .with_taskbar(false)
            .with_active(true)
            .with_visible(false)
            .with_app_id("rustshot");
        if capture::overlay_fullscreen() {
            // Wayland 不允许应用摆放窗口；X11 的 Mutter 也只把 ConfigureWindow 当请求。
            // 注意不能在这里保留 resizable(false)：winit 会把当前尺寸写成 min=max 的
            // size hints，Mutter 会因此拒绝全屏请求（窗口固定在 800×600）。
            builder = builder.with_fullscreen(true).with_resizable(true);
        } else {
            let scale = scale.max(0.5);
            builder = builder
                .with_resizable(false)
                .with_inner_size(egui::vec2(
                    monitor.w as f32 / scale,
                    monitor.h as f32 / scale,
                ))
                .with_position(egui::pos2(
                    monitor.x as f32 / scale,
                    monitor.y as f32 / scale,
                ));
        }

        let sess = shared.clone();
        let shown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            ctx.show_viewport_deferred(id, builder, move |ui, _class| {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    lock(&sess).ui(ui);
                }));
                if result.is_err() {
                    lock(&sess).cancelled = true;
                    ui.ctx().request_repaint_of(egui::ViewportId::ROOT);
                }
            });
        }));
        if shown.is_err() {
            crate::platform::util::log("overlay viewport creation failed, capture aborted");
            self.end_overlay();
            self.status = tr(strings::COULD_NOT_CREATE_THE_CAPTURE_OVERLAY_TRY_AGAIN).to_owned();
            self.finish_oneshot(ctx);
            return;
        }
        if !revealed {
            ctx.request_repaint();
        }
    }

    fn end_overlay(&mut self) {
        self.session = None;
        self.overlay_started = None;
    }

    pub(crate) fn deliver(&mut self, outcome: Outcome) {
        let Outcome {
            action,
            frame,
            rect,
            shapes,
        } = outcome;
        match action {
            Export::Copy => {
                if self.copy_rx.is_some() {
                    self.status = tr(strings::COPYING_THE_IMAGE).to_owned();
                    return;
                }
                let dir = self.save_dir.clone();
                let auto_save = self.auto_save;
                let (tx, rx) = std::sync::mpsc::channel();
                self.copy_rx = Some(rx);
                self.status = tr(strings::COPYING_THE_IMAGE).to_owned();
                std::thread::Builder::new()
                    .name("rustshot-copy".into())
                    .spawn(move || {
                        let img = crate::capture::shapes::render(&frame, rect, &shapes);
                        let msg = copy_and_save(&img, &dir, auto_save);
                        let _ = tx.send(msg);
                        crate::app::request_repaint();
                    })
                    .ok();
            }
            Export::Save => {
                if self.save_rx.is_some() {
                    self.status = tr(strings::THE_SAVE_DIALOG_IS_ALREADY_OPEN).to_owned();
                    return;
                }
                let dir = self.save_dir.clone();
                let stem = format!("RustShot_{}", crate::platform::util::timestamp());

                let file_name = crate::config::unique_png(&dir, &stem)
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "RustShot.png".to_owned());
                let (tx, rx) = std::sync::mpsc::channel();
                self.save_rx = Some(rx);
                self.status = tr(strings::CHOOSING_WHERE_TO_SAVE).to_owned();

                std::thread::Builder::new()
                    .name("rustshot-save".into())
                    .spawn(move || {
                        let picked = rfd::FileDialog::new()
                            .set_directory(&dir)
                            .set_file_name(file_name)
                            .add_filter(tr(strings::PNG_IMAGE), &["png"])
                            .save_file();
                        let result = match picked {
                            Some(path) => {
                                let img = crate::capture::shapes::render(&frame, rect, &shapes);
                                match save_png(&img, &path) {
                                    Ok(()) => SaveResult::Saved(path),
                                    Err(e) => SaveResult::Failed(e),
                                }
                            }
                            None => SaveResult::Cancelled,
                        };
                        let _ = tx.send(result);
                        crate::app::request_repaint();
                    })
                    .ok();
            }
        }
    }

    pub(crate) fn persist(&self) {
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
}
