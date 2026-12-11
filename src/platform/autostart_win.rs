//! 开机自启：直接读写注册表 Run 项。
//!
//! 注册表是唯一事实来源，不在 config.toml 里另存一份；这样安装器、任务管理器
//! 和面板三处的状态始终一致。

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_BINARY,
    RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};
use windows::core::PCWSTR;

use crate::platform::util::{log, wide};

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APPROVAL_KEY: &str =
    r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
const VALUE_NAME: &str = "RustShot";

fn succeeded(status: WIN32_ERROR) -> bool {
    status.0 == 0
}

/// 读取某个根键下 Run 项里的 RustShot 值。
fn read_at(root: HKEY) -> Option<String> {
    let subkey = wide(RUN_KEY);
    let name = wide(VALUE_NAME);

    let mut bytes = 0u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if !succeeded(status) || bytes < 2 {
        return None;
    }

    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut cap = (buf.len() * std::mem::size_of::<u16>()) as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut cap),
        )
    };
    if !succeeded(status) {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len]))
}

/// 任务管理器的“启动应用”开关不删除 Run 值，只把状态写进 StartupApproved。
/// 首字节 02 / 06 表示启用，03 表示禁用；没有记录时 Windows 默认启用。
fn approved_at(root: HKEY) -> bool {
    let subkey = wide(APPROVAL_KEY);
    let name = wide(VALUE_NAME);
    let mut buf = [0u8; 64];
    let mut bytes = buf.len() as u32;
    let status = unsafe {
        RegGetValueW(
            root,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut bytes),
        )
    };
    if !succeeded(status) || bytes == 0 {
        return true;
    }
    matches!(buf[0], 2 | 6)
}

/// HKCU（新位置）或 HKLM（旧版本安装器写入）任一存在且未被任务管理器禁用，
/// 才算真正会随登录启动。
pub fn enabled() -> bool {
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .any(|root| read_at(root).is_some() && approved_at(root))
}

/// 是否残留旧版本写在 HKLM 的机器级启动项（移除它需要管理员权限）。
pub fn machine_entry() -> bool {
    read_at(HKEY_LOCAL_MACHINE).is_some()
}

fn write_at(root: HKEY, command: &str) -> bool {
    let subkey = wide(RUN_KEY);
    let mut key = HKEY::default();
    let status =
        unsafe { RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), None, KEY_SET_VALUE, &mut key) };
    if !succeeded(status) {
        log(&format!("autostart: open Run key failed ({})", status.0));
        return false;
    }

    let name = wide(VALUE_NAME);
    let data = wide(command);
    let raw = unsafe {
        std::slice::from_raw_parts(
            data.as_ptr() as *const u8,
            data.len() * std::mem::size_of::<u16>(),
        )
    };
    let status = unsafe { RegSetValueExW(key, PCWSTR(name.as_ptr()), None, REG_SZ, Some(raw)) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    succeeded(status)
}

fn remove_at(root: HKEY) -> bool {
    let subkey = wide(RUN_KEY);
    let mut key = HKEY::default();
    let status =
        unsafe { RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), None, KEY_SET_VALUE, &mut key) };
    if !succeeded(status) {
        return false;
    }
    let name = wide(VALUE_NAME);
    let status = unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    succeeded(status) || status == ERROR_FILE_NOT_FOUND
}

/// 打开或关闭自启；返回操作后注册表里的真实状态，供界面回显。
pub fn set(enable: bool) -> bool {
    if enable {
        let command = command();
        if !write_at(HKEY_CURRENT_USER, &command) {
            log("autostart: write HKCU failed");
            return false;
        }
        // 任务管理器里的“禁用”可能还留着，清掉审批记录才能真的生效。
        let _ = remove_approval_at(HKEY_CURRENT_USER);
        // 旧版本写在 HKLM：迁移到 HKCU 后清掉，避免登录时启动两份。
        let _ = remove_at(HKEY_LOCAL_MACHINE);
        if read_at(HKEY_LOCAL_MACHINE).is_none() {
            let _ = remove_approval_at(HKEY_LOCAL_MACHINE);
        }
        let ok = enabled();
        log(if ok {
            "autostart: enabled"
        } else {
            "autostart: verification failed"
        });
        ok
    } else {
        let _ = remove_at(HKEY_CURRENT_USER);
        if read_at(HKEY_CURRENT_USER).is_none() {
            let _ = remove_approval_at(HKEY_CURRENT_USER);
        }
        let _ = remove_at(HKEY_LOCAL_MACHINE);
        if read_at(HKEY_LOCAL_MACHINE).is_none() {
            let _ = remove_approval_at(HKEY_LOCAL_MACHINE);
        }
        let ok = !enabled();
        log(if ok {
            "autostart: disabled"
        } else {
            "autostart: HKLM entry needs admin to remove"
        });
        ok
    }
}

/// 删除 StartupApproved 记录（没有记录时 Windows 按启用处理）。
fn remove_approval_at(root: HKEY) -> bool {
    let subkey = wide(APPROVAL_KEY);
    let mut key = HKEY::default();
    let status =
        unsafe { RegOpenKeyExW(root, PCWSTR(subkey.as_ptr()), None, KEY_SET_VALUE, &mut key) };
    if !succeeded(status) {
        return true;
    }
    let name = wide(VALUE_NAME);
    let status = unsafe { RegDeleteValueW(key, PCWSTR(name.as_ptr())) };
    unsafe {
        let _ = RegCloseKey(key);
    }
    succeeded(status) || status == ERROR_FILE_NOT_FOUND
}

fn command() -> String {
    let exe = std::env::current_exe().unwrap_or_default();
    format!("\"{}\" --tray", exe.display())
}
