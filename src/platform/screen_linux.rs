use std::process::Command;
use std::sync::OnceLock;
use std::time::Instant;

use crate::capture::{Frame, PhysRect};

pub fn set_dpi_aware() {}

/// GNOME 下覆盖层统一用全屏窗口。
///
/// Wayland 不允许应用摆放窗口；X11 里 Mutter 也只把 ConfigureWindow 当请求，
/// 会把普通窗口压到顶栏下方（y=27），导致冻屏整体偏移。用全屏窗口交给合成器
/// 对齐当前显示器，两种会话的行为就一致了。
pub fn overlay_fullscreen() -> bool {
    true
}

pub fn monitor_at_cursor() -> PhysRect {
    if super::linux::is_wayland() {
        return PhysRect::new(0, 0, 1920, 1080);
    }
    super::x11::monitor_at_cursor().unwrap_or(PhysRect::new(0, 0, 1920, 1080))
}

pub fn monitor_scale(monitor: PhysRect) -> f32 {
    if super::linux::is_wayland() {
        return 1.0;
    }
    let _ = monitor;
    x11_scale()
}

/// X11 下 winit 用 Xft.dpi 推导缩放；这里用同一个值，覆盖层初始位置才能大致正确
/// （之后还会用 X11 强制窗口矩形做精确对齐）。
fn x11_scale() -> f32 {
    static SCALE: OnceLock<f32> = OnceLock::new();
    *SCALE.get_or_init(|| {
        Command::new("xrdb")
            .arg("-query")
            .output()
            .ok()
            .and_then(|out| {
                String::from_utf8_lossy(&out.stdout)
                    .lines()
                    .find_map(|line| {
                        let dpi = line
                            .trim()
                            .strip_prefix("Xft.dpi:")?
                            .trim()
                            .parse::<f32>()
                            .ok()?;
                        (dpi > 0.0).then_some(dpi / 96.0)
                    })
            })
            .unwrap_or(1.0)
            .clamp(1.0, 4.0)
    })
}

pub fn capture(region: PhysRect) -> Option<Frame> {
    if super::linux::is_wayland() {
        gnome_capture()
    } else {
        super::x11::capture(region)
    }
}

pub fn window_rect_at_cursor() -> Option<PhysRect> {
    if super::linux::is_wayland() {
        return None;
    }
    super::x11::window_rect_at_cursor()
}

/// GNOME Wayland：通过 GNOME Shell 的 D-Bus 截图接口抓取整个桌面。
///
/// 返回的画面包含所有显示器，覆盖层随后按全屏窗口的实际尺寸缩放显示；
/// 选取 / 标注仍然按原始像素坐标工作，导出分辨率不受影响。
fn gnome_capture() -> Option<Frame> {
    use crate::platform::util::log;

    if !super::linux::is_gnome() {
        log("wayland capture is only implemented for GNOME Shell");
        return None;
    }

    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let path =
        std::env::temp_dir().join(format!("rustshot-shot-{}-{stamp}.png", std::process::id()));

    let started = Instant::now();
    let out = Command::new("gdbus")
        .args([
            "call",
            "--session",
            "--dest",
            "org.gnome.Shell.Screenshot",
            "--object-path",
            "/org/gnome/Shell/Screenshot",
            "--method",
            "org.gnome.Shell.Screenshot.Screenshot",
            "false",
            "false",
        ])
        .arg(&path)
        .output();

    let out = match out {
        Ok(out) => out,
        Err(e) => {
            log(&format!("gnome capture: cannot run gdbus: {e}"));
            return None;
        }
    };
    let stdout = String::from_utf8_lossy(&out.stdout);
    if !out.status.success() || !stdout.trim_start().starts_with("(true") {
        log(&format!(
            "gnome capture failed: status={:?} stdout={} stderr={}",
            out.status.code(),
            stdout.trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ));
        let _ = std::fs::remove_file(&path);
        return None;
    }

    let decoded = image::open(&path).map(|img| img.to_rgba8());
    let _ = std::fs::remove_file(&path);
    let img = match decoded {
        Ok(img) => img,
        Err(e) => {
            log(&format!(
                "gnome capture: cannot decode {}: {e}",
                path.display()
            ));
            return None;
        }
    };
    let (w, h) = (img.width(), img.height());
    log(&format!(
        "gnome capture {w}x{h} in {}ms",
        started.elapsed().as_millis()
    ));
    Some(Frame {
        w,
        h,
        rgba: img.into_raw(),
        origin: PhysRect::new(0, 0, w as i32, h as i32),
    })
}
