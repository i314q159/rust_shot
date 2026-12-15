use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, ReleaseDC, SRCCOPY, ScreenToClient, SelectObject,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CWP_SKIPDISABLED, CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, ChildWindowFromPointEx, EnumWindows,
    GW_HWNDNEXT, GWL_EXSTYLE, GetClassNameW, GetCursorPos, GetTopWindow, GetWindow, GetWindowLongW,
    GetWindowRect, GetWindowThreadProcessId, IsIconic, IsWindowVisible, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT,
};
use windows::core::BOOL;

use crate::capture::{Frame, Level, PhysRect};

pub fn set_dpi_aware() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

pub fn cursor_pos() -> (i32, i32) {
    let mut p = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut p);
    }
    (p.x, p.y)
}

pub fn monitor_at_cursor() -> PhysRect {
    monitor_of(cursor_pos())
}

fn monitor_of((x, y): (i32, i32)) -> PhysRect {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            let r = info.rcMonitor;
            PhysRect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
        } else {
            PhysRect::new(0, 0, 1920, 1080)
        }
    }
}

pub fn monitor_scale(monitor: PhysRect) -> f32 {
    let center = (monitor.x + monitor.w / 2, monitor.y + monitor.h / 2);
    unsafe {
        let hmon = MonitorFromPoint(
            POINT {
                x: center.0,
                y: center.1,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut dx = 0u32;
        let mut dy = 0u32;
        if GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx > 0 {
            dx as f32 / 96.0
        } else {
            1.0
        }
    }
}

pub fn capture(region: PhysRect) -> Option<Frame> {
    let w = region.w.max(1);
    let h = region.h.max(1);
    unsafe {
        let screen = GetDC(None);
        if screen.is_invalid() {
            return None;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: 0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut c_void = std::ptr::null_mut();
        let bmp = match CreateDIBSection(Some(screen), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
            Ok(bmp) if !bits.is_null() => bmp,
            _ => {
                let _ = ReleaseDC(None, screen);
                return None;
            }
        };
        let mem = CreateCompatibleDC(Some(screen));
        if mem.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(bmp.0));
            let _ = ReleaseDC(None, screen);
            return None;
        }
        let old = SelectObject(mem, HGDIOBJ(bmp.0));
        // CAPTUREBLT 会让 BitBlt 走一条极慢的路径（实测 1920x1200 要 100ms+，
        // 不带它只要 10~25ms）。代价是分层窗口（部分游戏/播放器的浮层）可能
        // 截不到；对截图取景来说这个取舍很划算。
        let t_blit = std::time::Instant::now();
        let blit_ok = BitBlt(mem, 0, 0, w, h, Some(screen), region.x, region.y, SRCCOPY).is_ok();
        let blit_ms = t_blit.elapsed().as_millis();
        let mut buf = vec![0u8; (w as usize) * (h as usize) * 4];
        if blit_ok {
            std::ptr::copy_nonoverlapping(bits as *const u8, buf.as_mut_ptr(), buf.len());
        }
        SelectObject(mem, old);
        let _ = DeleteDC(mem);
        let _ = DeleteObject(HGDIOBJ(bmp.0));
        let _ = ReleaseDC(None, screen);
        if !blit_ok {
            return None;
        }
        for px in buf.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = 255;
        }
        crate::platform::util::log(&format!(
            "capture {w}x{h}: blit {blit_ms}ms, convert {}ms",
            t_blit.elapsed().as_millis().saturating_sub(blit_ms)
        ));

        Some(Frame {
            w: w as u32,
            h: h as u32,
            rgba: buf,
            origin: region,
        })
    }
}

/// 光标下命中的窗口矩形。
///
/// 覆盖层是覆盖整个监视器的置顶窗口，`WindowFromPoint` 永远先命中它自己，
/// 所以这里按 Z 序自上而下遍历顶层窗口，取第一个可见、非本进程且包含该点的窗口。
pub fn probe_at(x: i32, y: i32, level: Level) -> Option<PhysRect> {
    let pt = POINT { x, y };
    let mut hwnd = unsafe { GetTopWindow(None) }.ok()?;
    let mut guard = 0;
    while !hwnd.is_invalid() && guard < 512 {
        guard += 1;
        let hit = if usable(hwnd) {
            window_rect(hwnd).filter(|r| contains(r, x, y))
        } else {
            None
        };
        if let Some(rect) = hit {
            let rect = match level {
                Level::Window => rect,
                Level::Element => {
                    // 元素太小时退回整窗，别滑到被它挡住的下一层窗口。
                    let element = deepest_child(hwnd, pt).unwrap_or(rect);
                    let w = element.right - element.left;
                    let h = element.bottom - element.top;
                    if w >= 8 && h >= 8 { element } else { rect }
                }
            };
            let w = rect.right - rect.left;
            let h = rect.bottom - rect.top;
            if w >= 8 && h >= 8 {
                return Some(PhysRect::new(rect.left, rect.top, w, h));
            }
        }
        hwnd = match unsafe { GetWindow(hwnd, GW_HWNDNEXT) } {
            Ok(next) if !next.is_invalid() => next,
            _ => break,
        };
    }
    None
}

pub fn probe_at_cursor(level: Level) -> Option<PhysRect> {
    let (x, y) = cursor_pos();
    probe_at(x, y, level)
}

/// 吸附候选：与 `probe_at` 同一套过滤规则，一次性枚举全部顶层窗口。
pub fn top_level_rects() -> Vec<PhysRect> {
    let mut out: Vec<PhysRect> = Vec::new();
    unsafe {
        let _ = EnumWindows(
            Some(collect_window),
            LPARAM(&mut out as *mut Vec<PhysRect> as isize),
        );
    }
    out
}

unsafe extern "system" fn collect_window(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if usable(hwnd)
        && let Some(r) = window_rect(hwnd)
    {
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        if w >= 8 && h >= 8 {
            let out = unsafe { &mut *(lparam.0 as *mut Vec<PhysRect>) };
            out.push(PhysRect::new(r.left, r.top, w, h));
        }
    }
    BOOL(1)
}

fn contains(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

/// 能不能被吸附：可见、非最小化、非本进程、未被 DWM cloak、无工具窗口/点击穿透样式、不是桌面与任务栏。
fn usable(hwnd: HWND) -> bool {
    if hwnd.is_invalid() {
        return false;
    }
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 || pid == GetCurrentProcessId() {
            return false;
        }
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_TRANSPARENT.0 != 0 {
            return false;
        }
    }
    if cloaked(hwnd) {
        return false;
    }
    !matches!(
        class_name(hwnd).as_deref(),
        Some("Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
    )
}

fn cloaked(hwnd: HWND) -> bool {
    let mut value = 0u32;
    let r = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut value as *mut u32 as *mut c_void,
            std::mem::size_of::<u32>() as u32,
        )
    };
    r.is_ok() && value != 0
}

fn class_name(hwnd: HWND) -> Option<String> {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut buf) };
    if n <= 0 {
        return None;
    }
    Some(String::from_utf16_lossy(&buf[..n as usize]))
}

fn window_rect(hwnd: HWND) -> Option<RECT> {
    extended_frame(hwnd).or_else(|| {
        let mut r = RECT::default();
        unsafe { GetWindowRect(hwnd, &mut r) }.ok().map(|_| r)
    })
}

/// 元素级：逐层下钻到包含该点的最深的真实子窗口。
fn deepest_child(mut hwnd: HWND, pt: POINT) -> Option<RECT> {
    let root = window_rect(hwnd)?;
    let mut rect = root;
    for _ in 0..16 {
        let mut local = pt;
        if !unsafe { ScreenToClient(hwnd, &mut local) }.as_bool() {
            break;
        }
        let child = unsafe {
            ChildWindowFromPointEx(
                hwnd,
                local,
                CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT,
            )
        };
        if child.is_invalid() || child == hwnd {
            break;
        }
        let mut r = RECT::default();
        if unsafe { GetWindowRect(child, &mut r) }.is_err() {
            break;
        }
        hwnd = child;
        rect = r;
    }
    rect.left = rect.left.max(root.left);
    rect.top = rect.top.max(root.top);
    rect.right = rect.right.min(root.right);
    rect.bottom = rect.bottom.min(root.bottom);
    Some(rect)
}

fn extended_frame(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    let r = unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut rect as *mut RECT as *mut c_void,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if r.is_ok() { Some(rect) } else { None }
}
