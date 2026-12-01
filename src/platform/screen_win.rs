use std::ffi::c_void;

use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetMonitorInfoW, HGDIOBJ, MONITOR_DEFAULTTONEAREST, MONITORINFO,
    MonitorFromPoint, ReleaseDC, SRCCOPY, SelectObject,
};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GA_ROOT, GetAncestor, GetCursorPos, GetWindowRect, GetWindowThreadProcessId, WindowFromPoint,
};

use crate::capture::{Frame, PhysRect};

pub fn set_dpi_aware() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// Windows 通过移动 / 调整覆盖层窗口来对齐显示器，不需要全屏窗口。
pub fn overlay_fullscreen() -> bool {
    false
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

pub fn window_rect_at_cursor() -> Option<PhysRect> {
    let (x, y) = cursor_pos();
    unsafe {
        let hwnd = WindowFromPoint(POINT { x, y });
        if hwnd.is_invalid() {
            return None;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let root = GetAncestor(hwnd, GA_ROOT);
        if root.is_invalid() {
            return None;
        }
        let rect = extended_frame(root).or_else(|| {
            let mut r = RECT::default();
            GetWindowRect(root, &mut r).ok().map(|_| r)
        })?;
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w < 8 || h < 8 {
            return None;
        }
        Some(PhysRect::new(rect.left, rect.top, w, h))
    }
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
