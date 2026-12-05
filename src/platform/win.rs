use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAK, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::UI::Input::KeyboardAndMouse::ReleaseCapture;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GWL_EXSTYLE, GetWindowLongW, GetWindowPlacement, IsZoomed, PostMessageW, SC_MOVE,
    SW_MAXIMIZE, SW_RESTORE, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER,
    SetWindowLongW, SetWindowPos, ShowWindow, ShowWindowAsync, WINDOWPLACEMENT, WM_CLOSE,
    WM_SYSCOMMAND, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::PCWSTR;

use crate::capture::PhysRect;
use crate::platform::util::wide;

pub fn find_by_title(title: &str) -> Option<HWND> {
    let t = wide(title);
    let hwnd = unsafe { FindWindowW(None, PCWSTR(t.as_ptr())) }.ok()?;
    if hwnd.is_invalid() { None } else { Some(hwnd) }
}

/// 配置窗口外框，使其符合 Apple 风格的圆角悬浮面板：
/// Windows 11 圆角、跟随主题的深色边框，并尽量启用系统模糊背景。
pub fn configure_window_frame(hwnd: HWND, dark: bool) {
    // DWMSBT_MAINWINDOW = 2 (Mica)；Win10 / 旧版本会直接失败，忽略即可。
    const DWMSBT_MAINWINDOW: i32 = 2;
    let dark_mode = i32::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &DWMWCP_ROUND as *const _ as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark_mode as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &DWMSBT_MAINWINDOW as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

pub fn cloak_hwnd(hwnd: HWND, on: bool) {
    let value = i32::from(on);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_CLOAK,
            &value as *const i32 as *const std::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }
}

/// 让系统进入标题栏拖动流程。
///
/// GPUI 的根节点跟踪焦点，会拦截非客户区按钮的默认处理，因此自绘标题栏需要
/// 显式把拖动交还给系统。这里用 `PostMessage(WM_SYSCOMMAND, SC_MOVE)`：
/// 同步发送会在鼠标事件回调中重入窗口过程，触发 `RefCell already borrowed`；
/// 而 `WM_NCLBUTTONDOWN` 会被 GPUI 自己拦截。
pub fn begin_window_drag(hwnd: HWND) {
    unsafe {
        let _ = ReleaseCapture();
        let _ = PostMessageW(
            Some(hwnd),
            WM_SYSCOMMAND,
            WPARAM(SC_MOVE as usize),
            LPARAM(0),
        );
    }
}

/// 在最大化与还原之间切换。
pub fn toggle_maximize(hwnd: HWND) {
    let command = if unsafe { IsZoomed(hwnd) }.as_bool() {
        SW_RESTORE
    } else {
        SW_MAXIMIZE
    };
    unsafe {
        let _ = ShowWindowAsync(hwnd, command);
    }
}

/// 请求关闭窗口，走 `WM_CLOSE` / `on_window_should_close` 的正常流程（例如隐藏到托盘）。
pub fn close_window(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM::default(), LPARAM::default());
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Parked {
    pub rect: PhysRect,

    pub app_window: bool,
}

fn normal_rect(hwnd: HWND) -> Option<PhysRect> {
    unsafe {
        let mut wp = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        GetWindowPlacement(hwnd, &mut wp).ok()?;
        let r = wp.rcNormalPosition;
        let rect = PhysRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top);
        (rect.w > 0 && rect.h > 0).then_some(rect)
    }
}

pub fn park_offscreen(title: &str) -> Option<Parked> {
    let hwnd = find_by_title(title)?;
    let rect = normal_rect(hwnd)?;
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let tool = WS_EX_TOOLWINDOW.0 as i32;
        let app = WS_EX_APPWINDOW.0 as i32;
        let app_window = ex & app != 0;
        if ex & tool == 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (ex | tool) & !app);
        }

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        cloak_hwnd(hwnd, true);
        Some(Parked { rect, app_window })
    }
}

pub fn unpark(title: &str, parked: Parked) -> bool {
    let Some(hwnd) = find_by_title(title) else {
        return false;
    };
    unsafe {
        cloak_hwnd(hwnd, false);
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let tool = WS_EX_TOOLWINDOW.0 as i32;
        let app = WS_EX_APPWINDOW.0 as i32;
        let mut ex = ex & !tool;
        if parked.app_window {
            ex |= app;
        }
        if ex != GetWindowLongW(hwnd, GWL_EXSTYLE) {
            SetWindowLongW(hwnd, GWL_EXSTYLE, ex);
        }
        SetWindowPos(
            hwnd,
            None,
            parked.rect.x,
            parked.rect.y,
            parked.rect.w,
            parked.rect.h,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        )
        .is_ok()
    }
}
