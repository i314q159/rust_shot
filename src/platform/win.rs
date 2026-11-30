use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAK, DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GWL_EXSTYLE, GetWindowLongW, GetWindowPlacement, GetWindowRect, SW_SHOWNOACTIVATE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowLongW, SetWindowPos, ShowWindow,
    WINDOWPLACEMENT, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::PCWSTR;

use crate::capture::PhysRect;
use crate::platform::util::wide;

pub fn find_by_title(title: &str) -> Option<HWND> {
    let t = wide(title);
    let hwnd = unsafe { FindWindowW(None, PCWSTR(t.as_ptr())) }.ok()?;
    if hwnd.is_invalid() { None } else { Some(hwnd) }
}

pub fn force_rect(hwnd: HWND, r: PhysRect) -> bool {
    unsafe {
        let mut actual = RECT::default();
        if GetWindowRect(hwnd, &mut actual).is_ok() {
            let aw = actual.right - actual.left;
            let ah = actual.bottom - actual.top;
            if aw == r.w && ah == r.h && actual.left == r.x && actual.top == r.y {
                return true;
            }
        }
        SetWindowPos(
            hwnd,
            None,
            r.x,
            r.y,
            r.w,
            r.h,
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
        .is_ok()
    }
}

pub fn force_rect_by_title(title: &str, r: PhysRect) -> bool {
    match find_by_title(title) {
        Some(h) => force_rect(h, r),
        None => false,
    }
}

pub fn disable_transitions(title: &str) {
    if let Some(hwnd) = find_by_title(title) {
        disable_transitions_hwnd(hwnd);
    }
}

pub fn disable_transitions_hwnd(hwnd: HWND) {
    let value = 1i32;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_TRANSITIONS_FORCEDISABLED,
            &value as *const i32 as *const std::ffi::c_void,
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

/// 让面板从桌面“消失”，但保持在屏幕坐标内继续绘制。
///
/// 早先的做法是把窗口挪到 (-32000, -32000)：完全在屏幕外的窗口收不到
/// WM_PAINT，eframe 会把逻辑帧降频到 250ms 一次。截图覆盖层完全依赖
/// 主窗口的 logic 帧来创建/显示/收尾，于是按下 Enter 后要等半秒才响应。
/// 改用 DWM cloak：窗口仍在原位、仍以正常帧率绘制，只是不参与合成，
/// 用户看不见，也不会被 BitBlt 截进图里。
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

pub fn hide_from_taskbar(title: &str) {
    let Some(hwnd) = find_by_title(title) else {
        return;
    };
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let tool = WS_EX_TOOLWINDOW.0 as i32;
        let app = WS_EX_APPWINDOW.0 as i32;
        if ex & tool == 0 || ex & app != 0 {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (ex | tool) & !app);
        }
    }
}
