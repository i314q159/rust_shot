use std::io::Write;
use std::path::{Path, PathBuf};

#[cfg(windows)]
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "linux")]
pub fn home_dir() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
}

#[cfg(windows)]
pub fn home_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("C:\\"))
}

#[cfg(target_os = "linux")]
pub fn xdg_config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home_dir().join(".config"))
}

#[cfg(target_os = "linux")]
pub fn xdg_state_home() -> PathBuf {
    std::env::var_os("XDG_STATE_HOME")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .unwrap_or_else(|| home_dir().join(".local").join("state"))
}

#[cfg(target_os = "linux")]
fn xdg_pictures_dir() -> PathBuf {
    let home = home_dir();
    let config = xdg_config_home().join("user-dirs.dirs");
    if let Ok(text) = std::fs::read_to_string(config) {
        for line in text.lines() {
            let Some(rest) = line.trim().strip_prefix("XDG_PICTURES_DIR=") else {
                continue;
            };
            let value = rest.trim().trim_matches('"');
            if !value.is_empty() {
                let expanded = value.replace("$HOME", &home.to_string_lossy());
                return PathBuf::from(expanded);
            }
        }
    }
    home.join("Pictures")
}

#[cfg(windows)]
pub fn default_save_dir() -> PathBuf {
    home_dir().join("Pictures").join("RustShot")
}

#[cfg(target_os = "linux")]
pub fn default_save_dir() -> PathBuf {
    xdg_pictures_dir().join("RustShot")
}

#[cfg(windows)]
pub fn log_path() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("RustShot").join("rustshot.log")
}

#[cfg(target_os = "linux")]
pub fn log_path() -> PathBuf {
    xdg_state_home().join("rustshot").join("rustshot.log")
}

#[cfg(unix)]
fn local_now() -> (i32, u32, u32, u32, u32, u32, u32) {
    unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        if libc::localtime_r(&now, &mut tm).is_null() {
            return (1970, 1, 1, 0, 0, 0, 0);
        }
        (
            tm.tm_year + 1900,
            (tm.tm_mon + 1) as u32,
            tm.tm_mday as u32,
            tm.tm_hour as u32,
            tm.tm_min as u32,
            tm.tm_sec as u32,
            0,
        )
    }
}

#[cfg(unix)]
pub fn timestamp() -> String {
    let (y, mo, d, h, mi, s, _) = local_now();
    format!("{y:04}{mo:02}{d:02}_{h:02}{mi:02}{s:02}")
}

#[cfg(unix)]
fn log_stamp() -> String {
    let (y, mo, d, h, mi, s, ms) = local_now();
    format!("{y:04}{mo:02}{d:02}_{h:02}{mi:02}{s:02}.{ms:03}")
}

#[cfg(windows)]
pub fn timestamp() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond
    )
}

#[cfg(windows)]
fn log_stamp() -> String {
    let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    format!(
        "{:04}{:02}{:02}_{:02}{:02}{:02}.{:03}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute, st.wSecond, st.wMilliseconds
    )
}

pub fn log(msg: &str) {
    let path = log_path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Ok(meta) = std::fs::metadata(&path)
        && meta.len() > 512 * 1024
    {
        let _ = std::fs::remove_file(&path);
    }
    if let Ok(mut f) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        let _ = writeln!(f, "[{}] {}", log_stamp(), msg);
    }
}

pub fn install_panic_logger() {
    std::panic::set_hook(Box::new(|info| {
        let location = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_else(|| "?".to_string());
        let payload = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| (*s).to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_default();
        log(&format!("PANIC at {location}: {payload}"));
    }));
}

/// 用桌面默认程序打开 URL。
pub fn open_url(url: &str) {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    let _ = std::process::Command::new(program).arg(url).spawn();
    log(&format!("opened {url}"));
}

/// 用桌面文件管理器打开目录。
pub fn open_path(path: &Path) {
    #[cfg(windows)]
    let program = "explorer";
    #[cfg(target_os = "linux")]
    let program = "xdg-open";
    let _ = std::process::Command::new(program).arg(path).spawn();
    log(&format!("opened {}", path.display()));
}
