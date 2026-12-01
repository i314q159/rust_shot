use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use crate::capture::PhysRect;

/// Linux 上不搬动窗口：隐藏面板直接走最小化（eframe 在最小化时仍会调用 logic）。
/// 这个类型只为与 Windows 保持同一套调用签名。
pub struct Parked;

pub fn park_offscreen(_title: &str) -> Option<Parked> {
    None
}

pub fn unpark(_title: &str, _parked: Parked) {}

pub fn hide_from_taskbar(_title: &str) {}

pub fn disable_transitions(_title: &str) {}

pub fn force_rect_by_title(title: &str, rect: PhysRect) -> bool {
    if is_wayland() {
        return false;
    }
    crate::platform::x11::force_rect_by_title(title, rect)
}

pub fn is_gnome() -> bool {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("XDG_SESSION_DESKTOP"))
        .unwrap_or_default()
        .to_ascii_lowercase();
    desktop.contains("gnome")
}

pub fn is_wayland() -> bool {
    match std::env::var("XDG_SESSION_TYPE") {
        Ok(t) if t.eq_ignore_ascii_case("wayland") => true,
        Ok(t) if t.eq_ignore_ascii_case("x11") => false,
        _ => std::env::var_os("WAYLAND_DISPLAY").is_some(),
    }
}

pub fn is_x11_session() -> bool {
    !is_wayland() && std::env::var_os("DISPLAY").is_some()
}

/// 把 PNG 放进系统剪贴板。
///
/// X11 / Wayland 的剪贴板都是“所有者模式”：进程退出后内容就没了，所以优先用
/// wl-copy / xclip 这类会常驻的小工具；只有在它们都不可用时才退回 arboard
/// （此时一次性截图进程退出后可能丢失剪贴板内容）。
///
/// GNOME Wayland 不实现 wlr-data-control，wl-copy 往往不可用；但 XWayland 的
/// X11 selection 会被 Mutter 桥接到 Wayland，所以 xclip 也要尝试。
pub fn copy_image(img: &image::RgbaImage) -> Result<(), String> {
    let mut png = Vec::new();
    {
        use image::ImageEncoder;
        image::codecs::png::PngEncoder::new(&mut png)
            .write_image(
                img.as_raw(),
                img.width(),
                img.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| e.to_string())?;
    }

    type ClipWriter = fn(&[u8]) -> Result<(), String>;
    let helpers: [ClipWriter; 3] = if is_wayland() && !is_gnome() {
        [copy_with_wl_copy, copy_with_xclip, copy_with_own_server]
    } else if is_wayland() {
        [copy_with_xclip, copy_with_wl_copy, copy_with_own_server]
    } else {
        // X11：自带服务能正确处理大图的 INCR；xclip 在 GNOME 下会把剪贴板卡死。
        [copy_with_own_server, copy_with_xclip, copy_with_wl_copy]
    };
    let mut helper_err = None;
    for helper in helpers {
        match helper(&png) {
            Ok(()) => return Ok(()),
            Err(e) => {
                crate::platform::util::log(&e);
                helper_err.get_or_insert(e);
            }
        }
    }

    let mut cb = arboard::Clipboard::new().map_err(|e| e.to_string())?;
    cb.set_image(arboard::ImageData {
        width: img.width() as usize,
        height: img.height() as usize,
        bytes: std::borrow::Cow::Borrowed(img.as_raw()),
    })
    .map_err(|e| helper_err.unwrap_or_else(|| e.to_string()))
}

fn clip_stamp() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0)
}

/// wl-copy / xclip 都会 fork 到后台常驻，后台进程会继承 stdout / stderr。
/// 用 `output()` / `wait_with_output()` 会一直等不到管道 EOF（复制线程会永久卡住），
/// 所以把 stderr 落进临时文件，只 wait 直接子进程。
fn clip_stderr_file(tool: &str, stamp: u128) -> Result<(std::fs::File, PathBuf), String> {
    let path = std::env::temp_dir().join(format!(
        "rustshot-{tool}-{}-{stamp}.err",
        std::process::id()
    ));
    let file = std::fs::File::create(&path).map_err(|e| format!("{tool}: {e}"))?;
    Ok((file, path))
}

fn clip_result(
    tool: &str,
    status: std::process::ExitStatus,
    err_path: &std::path::Path,
) -> Result<(), String> {
    let stderr = std::fs::read_to_string(err_path).unwrap_or_default();
    let _ = std::fs::remove_file(err_path);
    if status.success() {
        Ok(())
    } else if stderr.trim().is_empty() {
        Err(format!("{tool}: {status}"))
    } else {
        Err(format!("{tool}: {}", stderr.trim()))
    }
}

fn copy_with_own_server(png: &[u8]) -> Result<(), String> {
    crate::platform::x11_clipboard::spawn_server(png)
}

fn copy_with_wl_copy(png: &[u8]) -> Result<(), String> {
    let stamp = clip_stamp();
    let (err, err_path) = clip_stderr_file("wl-copy", stamp)?;
    let mut child = Command::new("wl-copy")
        .args(["--type", "image/png"])
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::from(err))
        .spawn()
        .map_err(|e| format!("wl-copy: {e}"))?;
    child
        .stdin
        .take()
        .ok_or_else(|| "wl-copy: stdin unavailable".to_string())?
        .write_all(png)
        .map_err(|e| format!("wl-copy: {e}"))?;
    let status = child.wait().map_err(|e| format!("wl-copy: {e}"))?;
    clip_result("wl-copy", status, &err_path)
}

fn copy_with_xclip(png: &[u8]) -> Result<(), String> {
    // xclip 在 -i 模式下会 fork 到后台继续持有 selection；留下的临时文件由它自己读取。
    // 每次用新文件名，避免旧的 xclip 进程还在懒读取时被新内容覆盖。
    let stamp = clip_stamp();
    let path = std::env::temp_dir().join(format!(
        "rustshot-clipboard-{}-{stamp}.png",
        std::process::id()
    ));
    std::fs::write(&path, png).map_err(|e| format!("xclip: {e}"))?;
    let (err, err_path) = clip_stderr_file("xclip", stamp)?;
    let status = Command::new("xclip")
        .args(["-selection", "clipboard", "-t", "image/png", "-i"])
        .arg(&path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::from(err))
        .status()
        .map_err(|e| format!("xclip: {e}"))?;
    clip_result("xclip", status, &err_path)
}

const MEDIA_KEYS: &str = "org.gnome.settings-daemon.plugins.media-keys";
const KEYBINDING_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys.custom-keybinding";
const REGION_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/rustshot-region/";
const FULL_PATH: &str =
    "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/rustshot-full/";

fn gsettings_get(key: &str) -> Result<String, String> {
    let out = Command::new("gsettings")
        .args(["get", MEDIA_KEYS, key])
        .output()
        .map_err(|e| format!("gsettings: {e}"))?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

fn gsettings_set(schema: &str, key: &str, value: &str) -> Result<(), String> {
    let out = Command::new("gsettings")
        .args(["set", schema, key, value])
        .output()
        .map_err(|e| format!("gsettings: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

fn parse_string_list(raw: &str) -> Vec<String> {
    raw.split('\'')
        .enumerate()
        .filter(|(i, part)| i % 2 == 1 && !part.is_empty())
        .map(|(_, part)| part.to_string())
        .collect()
}

fn render_string_list(items: &[String]) -> String {
    let body = items
        .iter()
        .map(|p| format!("'{p}'"))
        .collect::<Vec<_>>()
        .join(", ");
    format!("[{body}]")
}

fn set_custom_keybindings(items: &[String]) -> Result<(), String> {
    gsettings_set(MEDIA_KEYS, "custom-keybindings", &render_string_list(items))
}

fn shortcut_command(flag: &str) -> String {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("rust_shot"));
    format!("\"{}\" {flag}", exe.display())
}

/// gsettings 把取值当 GVariant 文本解析：含空格、引号的字符串必须整体转义成
/// 一个带引号的字面量，否则 `"/usr/bin/rust_shot" --capture` 会在第一个引号后报错。
fn gvariant_string(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            _ => out.push(ch),
        }
    }
    out.push('"');
    out
}

/// 在 GNOME 设置里注册两条自定义快捷键（Ctrl+Alt+S / Ctrl+Alt+F）。
pub fn install_shortcuts() -> Result<String, String> {
    if !is_gnome() {
        return Err(
            "当前桌面不是 GNOME；请在系统设置 → 键盘 → 自定义快捷键里手动绑定 rust_shot --capture"
                .to_string(),
        );
    }
    let current = gsettings_get("custom-keybindings")?;
    let mut list = parse_string_list(&current);
    list.retain(|p| p != REGION_PATH && p != FULL_PATH);
    list.push(REGION_PATH.to_string());
    list.push(FULL_PATH.to_string());
    set_custom_keybindings(&list)?;

    for (path, name, command, binding) in [
        (
            REGION_PATH,
            "RustShot 区域截图",
            shortcut_command("--capture"),
            "<Control><Alt>s",
        ),
        (
            FULL_PATH,
            "RustShot 整屏截图",
            shortcut_command("--full"),
            "<Control><Alt>f",
        ),
    ] {
        let schema = format!("{KEYBINDING_SCHEMA}:{path}");
        gsettings_set(&schema, "name", &gvariant_string(name))?;
        gsettings_set(&schema, "command", &gvariant_string(&command))?;
        gsettings_set(&schema, "binding", &gvariant_string(binding))?;
    }
    crate::platform::util::log("gnome shortcuts installed");
    Ok("已注册 GNOME 快捷键：Ctrl+Alt+S 区域截图，Ctrl+Alt+F 整屏截图".to_string())
}

pub fn uninstall_shortcuts() -> Result<String, String> {
    let current = gsettings_get("custom-keybindings")?;
    let mut list = parse_string_list(&current);
    list.retain(|p| p != REGION_PATH && p != FULL_PATH);
    set_custom_keybindings(&list)?;
    for path in [REGION_PATH, FULL_PATH] {
        let _ = Command::new("gsettings")
            .args(["reset-recursively", &format!("{KEYBINDING_SCHEMA}:{path}")])
            .output();
    }
    crate::platform::util::log("gnome shortcuts removed");
    Ok("已移除 RustShot 的 GNOME 快捷键".to_string())
}
