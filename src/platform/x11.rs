//! X11 后端：抓屏、窗口拾取、显示器布局和全局热键。
//!
//! 全部使用 x11rb 的纯 Rust 连接，不需要 libxcb。

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::randr::ConnectionExt as RandrExt;
use x11rb::protocol::xproto::{
    AtomEnum, ConfigureWindowAux, ConnectionExt as XprotoExt, GrabMode, ImageFormat, MapState,
    ModMask, PropMode, Window,
};
use x11rb::rust_connection::RustConnection;

use crate::app::worker::{WorkerEvent, emit};
use crate::capture::{Frame, PhysRect};
use crate::platform::util::log;

fn connect() -> Option<(RustConnection, usize)> {
    match x11rb::connect(None) {
        Ok(pair) => Some(pair),
        Err(e) => {
            log(&format!("x11: cannot connect to X server: {e}"));
            None
        }
    }
}

fn root_of(conn: &RustConnection, screen_num: usize) -> Window {
    conn.setup().roots[screen_num].root
}

fn monitor_list(conn: &RustConnection, screen_num: usize) -> Vec<PhysRect> {
    let root = root_of(conn, screen_num);
    if let Ok(cookie) = conn.randr_get_monitors(root, true)
        && let Ok(reply) = cookie.reply()
    {
        let list: Vec<PhysRect> = reply
            .monitors
            .iter()
            .map(|m| PhysRect::new(m.x as i32, m.y as i32, m.width as i32, m.height as i32))
            .collect();
        if !list.is_empty() {
            return list;
        }
    }
    let screen = &conn.setup().roots[screen_num];
    vec![PhysRect::new(
        0,
        0,
        screen.width_in_pixels as i32,
        screen.height_in_pixels as i32,
    )]
}

pub fn monitor_at_cursor() -> Option<PhysRect> {
    let (conn, screen_num) = connect()?;
    let root = root_of(&conn, screen_num);
    let reply = conn.query_pointer(root).ok()?.reply().ok()?;
    let (x, y) = (reply.root_x as i32, reply.root_y as i32);
    let list = monitor_list(&conn, screen_num);
    let hit = list
        .iter()
        .copied()
        .find(|m| x >= m.x && x < m.x + m.w && y >= m.y && y < m.y + m.h);
    Some(hit.unwrap_or(list[0]))
}

pub fn capture(region: PhysRect) -> Option<Frame> {
    let (conn, screen_num) = connect()?;
    let root = root_of(&conn, screen_num);
    let w = region.w.max(1).min(u16::MAX as i32) as u16;
    let h = region.h.max(1).min(u16::MAX as i32) as u16;
    let reply = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            root,
            region.x as i16,
            region.y as i16,
            w,
            h,
            u32::MAX,
        )
        .ok()?
        .reply()
        .ok()?;

    let screen = &conn.setup().roots[screen_num];
    let bits = conn
        .setup()
        .pixmap_formats
        .iter()
        .find(|f| f.depth == screen.root_depth)?
        .bits_per_pixel;
    let visual = screen
        .allowed_depths
        .iter()
        .flat_map(|d| d.visuals.iter())
        .find(|v| v.visual_id == screen.root_visual)?;
    let lsb = conn.setup().image_byte_order == x11rb::protocol::xproto::ImageOrder::LSB_FIRST;

    let (wu, hu) = (w as usize, h as usize);
    let stride = reply.data.len() / hu;
    let bytes = (bits as usize).div_ceil(8);
    if stride < wu * bytes {
        log(&format!(
            "x11 capture: unexpected stride {stride} for {wu}x{hu} @ {bits}bpp"
        ));
        return None;
    }

    let mut rgba = vec![0u8; wu * hu * 4];
    for y in 0..hu {
        let row = &reply.data[y * stride..(y + 1) * stride];
        for x in 0..wu {
            let p = &row[x * bytes..x * bytes + bytes];
            let value = match (bits, lsb) {
                (32, true) => u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
                (32, false) => u32::from_be_bytes([p[0], p[1], p[2], p[3]]),
                (24, true) => u32::from_le_bytes([p[0], p[1], p[2], 0]),
                (24, false) => u32::from_be_bytes([0, p[0], p[1], p[2]]),
                (16, true) => u16::from_le_bytes([p[0], p[1]]) as u32,
                (16, false) => u16::from_be_bytes([p[0], p[1]]) as u32,
                _ => {
                    log(&format!("x11 capture: unsupported {bits} bpp"));
                    return None;
                }
            };
            let o = (y * wu + x) * 4;
            rgba[o] = channel(value, visual.red_mask);
            rgba[o + 1] = channel(value, visual.green_mask);
            rgba[o + 2] = channel(value, visual.blue_mask);
            rgba[o + 3] = 255;
        }
    }

    log(&format!("x11 capture {wu}x{hu} @ {bits}bpp"));
    Some(Frame {
        w: w as u32,
        h: h as u32,
        rgba,
        origin: region,
    })
}

fn channel(value: u32, mask: u32) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    let v = (value & mask) >> shift;
    (((v as u64) * 255 + (max as u64) / 2) / max as u64) as u8
}

fn window_title(conn: &RustConnection, win: Window) -> Option<String> {
    // 优先读 _NET_WM_NAME（UTF8_STRING）：winit 把中文标题写进 WM_NAME 时是
    // UTF-8 字节 + STRING 类型，按 Latin-1 解码会变成乱码，和 panel_title() 对不上。
    let net_wm_name = conn
        .intern_atom(false, b"_NET_WM_NAME")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let utf8 = conn
        .intern_atom(false, b"UTF8_STRING")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let reply = conn
        .get_property(false, win, net_wm_name, utf8, 0, 1024)
        .ok()?
        .reply()
        .ok()?;
    if !reply.value.is_empty() {
        return Some(String::from_utf8_lossy(&reply.value).into_owned());
    }
    let reply = conn
        .get_property(false, win, AtomEnum::WM_NAME, AtomEnum::STRING, 0, 1024)
        .ok()?
        .reply()
        .ok()?;
    if reply.value.is_empty() {
        return None;
    }
    Some(String::from_utf8_lossy(&reply.value).into_owned())
}

fn net_wm_pid(conn: &RustConnection, win: Window) -> Option<u32> {
    let atom = conn
        .intern_atom(false, b"_NET_WM_PID")
        .ok()?
        .reply()
        .ok()?
        .atom;
    let reply = conn
        .get_property(false, win, atom, AtomEnum::CARDINAL, 0, 1)
        .ok()?
        .reply()
        .ok()?;
    reply.value32().and_then(|mut it| it.next())
}

fn is_own_window(conn: &RustConnection, win: Window) -> bool {
    if net_wm_pid(conn, win) == Some(std::process::id()) {
        return true;
    }
    conn.query_tree(win)
        .ok()
        .and_then(|c| c.reply().ok())
        .is_some_and(|tree| {
            tree.children
                .iter()
                .any(|child| net_wm_pid(conn, *child) == Some(std::process::id()))
        })
}

pub fn window_rect_at_cursor() -> Option<PhysRect> {
    let (conn, screen_num) = connect()?;
    let root = root_of(&conn, screen_num);
    let pointer = conn.query_pointer(root).ok()?.reply().ok()?;
    if pointer.child == 0 || is_own_window(&conn, pointer.child) {
        return None;
    }
    let win = pointer.child;
    let geo = conn.get_geometry(win).ok()?.reply().ok()?;
    let abs = conn
        .translate_coordinates(win, root, 0, 0)
        .ok()?
        .reply()
        .ok()?;
    let (mut x, mut y) = (abs.dst_x as i32, abs.dst_y as i32);
    let (mut w, mut h) = (geo.width as i32, geo.height as i32);
    // GTK 的 CSD 窗口把阴影边距算进了窗口几何，可见区域要按 _GTK_FRAME_EXTENTS 内缩；
    // 被 WM 重父化的窗口正相反，frame / 标题栏在 client 外面，要按 _NET_FRAME_EXTENTS 外扩。
    if let Some([l, r, t, b]) = frame_extents(&conn, win, b"_GTK_FRAME_EXTENTS") {
        x += l;
        y += t;
        w -= l + r;
        h -= t + b;
    } else if let Some([l, r, t, b]) = frame_extents(&conn, win, b"_NET_FRAME_EXTENTS") {
        x -= l;
        y -= t;
        w += l + r;
        h += t + b;
    }
    if w < 8 || h < 8 {
        return None;
    }
    Some(PhysRect::new(x, y, w, h))
}

fn frame_extents(conn: &RustConnection, win: Window, name: &[u8]) -> Option<[i32; 4]> {
    let atom = conn.intern_atom(false, name).ok()?.reply().ok()?.atom;
    let reply = conn
        .get_property(false, win, atom, AtomEnum::CARDINAL, 0, 4)
        .ok()?
        .reply()
        .ok()?;
    let v: Vec<u32> = reply.value32()?.collect();
    if v.len() != 4 || v.iter().all(|&n| n == 0) {
        return None;
    }
    Some([v[0] as i32, v[1] as i32, v[2] as i32, v[3] as i32])
}

/// EWMH 的客户端窗口列表。Mutter 会把窗口 reparent 到自己的 frame 里，
/// 直接查 root 的子窗口只能拿到 frame（没有标题），必须走 _NET_CLIENT_LIST。
fn client_windows(conn: &RustConnection, root: Window) -> Vec<Window> {
    let Ok(atom) = conn.intern_atom(false, b"_NET_CLIENT_LIST") else {
        return Vec::new();
    };
    let Ok(atom) = atom.reply() else {
        return Vec::new();
    };
    let Ok(reply) = conn.get_property(false, root, atom.atom, AtomEnum::WINDOW, 0, 4096) else {
        return Vec::new();
    };
    let Ok(reply) = reply.reply() else {
        return Vec::new();
    };
    reply.value32().map(|it| it.collect()).unwrap_or_default()
}

/// 按标题查窗口当前是否真的显示在屏幕上（最小化 / 未映射时为 false）。
pub fn window_viewable(title: &str) -> Option<bool> {
    let (conn, screen_num) = connect()?;
    let root = root_of(&conn, screen_num);
    let win = find_window(&conn, root, title)?;
    let attrs = conn.get_window_attributes(win).ok()?.reply().ok()?;
    Some(attrs.map_state == MapState::VIEWABLE)
}

fn find_window(conn: &RustConnection, root: Window, title: &str) -> Option<Window> {
    let mut windows = client_windows(conn, root);
    if windows.is_empty() {
        windows = conn.query_tree(root).ok()?.reply().ok()?.children;
    }
    windows
        .into_iter()
        .find(|w| window_title(conn, *w).as_deref() == Some(title))
}

/// 设置窗口整体不透明度；`None` 删除属性、恢复不透明。
///
/// Mutter 在窗口 unmap 时会做一次淡出，结束前抓屏会拍到半透明残影；
/// 抓屏前先用 `Some(0.0)` 把面板变透明，淡出就看不见了。
pub fn set_window_opacity(title: &str, opacity: Option<f32>) -> bool {
    let Some((conn, screen_num)) = connect() else {
        return false;
    };
    let root = root_of(&conn, screen_num);
    let Some(win) = find_window(&conn, root, title) else {
        return false;
    };
    let Ok(atom) = conn.intern_atom(false, b"_NET_WM_WINDOW_OPACITY") else {
        return false;
    };
    let Ok(atom) = atom.reply() else {
        return false;
    };
    match opacity {
        Some(alpha) => {
            let value = (alpha.clamp(0.0, 1.0) * u32::MAX as f32) as u32;
            conn.change_property(
                PropMode::REPLACE,
                win,
                atom.atom,
                AtomEnum::CARDINAL,
                32,
                1,
                &value.to_ne_bytes(),
            )
            .is_ok()
        }
        None => conn.delete_property(win, atom.atom).is_ok(),
    }
}

/// 按窗口标题找到覆盖层，强制移动到物理像素矩形。
///
/// X11 下 winit 会把 ViewportBuilder 的逻辑坐标再乘一次缩放系数，直接用
/// ConfigureWindow 对齐可以绕开缩放差异。
pub fn force_rect_by_title(title: &str, rect: PhysRect) -> bool {
    let Some((conn, screen_num)) = connect() else {
        return false;
    };
    let root = root_of(&conn, screen_num);
    let Ok(cookie) = conn.query_tree(root) else {
        return false;
    };
    let Ok(tree) = cookie.reply() else {
        return false;
    };
    for win in tree.children {
        if window_title(&conn, win).as_deref() != Some(title) {
            continue;
        }
        let aux = ConfigureWindowAux::new()
            .x(rect.x)
            .y(rect.y)
            .width(rect.w.max(1) as u32)
            .height(rect.h.max(1) as u32);
        if conn.configure_window(win, &aux).is_ok() && conn.flush().is_ok() {
            return true;
        }
    }
    false
}

/// 在 X11 会话里注册 F1 / F2 / Ctrl+Alt+S / Ctrl+Alt+Q。
///
/// Wayland 下 X11 的键盘抓取拿不到全局按键，调用方必须先确认是 X11 会话。
pub fn spawn_hotkeys() -> bool {
    std::thread::Builder::new()
        .name("rustshot-hotkeys".into())
        .spawn(|| {
            let Some((conn, screen_num)) = connect() else {
                return;
            };
            let root = root_of(&conn, screen_num);
            let combos: [(u8, u16, WorkerEvent); 4] = [
                (67, 0, WorkerEvent::CaptureRegion),
                (68, 0, WorkerEvent::CaptureFullOverlay),
                (
                    39,
                    u16::from(ModMask::CONTROL) | u16::from(ModMask::M1),
                    WorkerEvent::CaptureRegion,
                ),
                (
                    24,
                    u16::from(ModMask::CONTROL) | u16::from(ModMask::M1),
                    WorkerEvent::Quit,
                ),
            ];
            // 锁屏键 / 数字锁定键会让修饰键状态多出 Lock / Mod2，必须一并抓取。
            let locks = [
                0u16,
                u16::from(ModMask::LOCK),
                u16::from(ModMask::M2),
                u16::from(ModMask::LOCK) | u16::from(ModMask::M2),
            ];
            let mut grabbed = 0;
            for (keycode, mods, _) in combos {
                for lock in locks {
                    let mask = ModMask::from(mods | lock);
                    match conn.grab_key(true, root, mask, keycode, GrabMode::ASYNC, GrabMode::ASYNC)
                    {
                        Ok(cookie) => {
                            if cookie.check().is_ok() {
                                grabbed += 1;
                            } else {
                                log(&format!("x11: cannot grab key {keycode} with {mask:?}"));
                            }
                        }
                        Err(e) => log(&format!("x11: grab_key failed: {e}")),
                    }
                }
            }
            let _ = conn.flush();
            if grabbed == 0 {
                log("x11: no global hotkey could be grabbed");
                return;
            }
            log(&format!("x11: {grabbed} hotkey grabs active"));

            loop {
                match conn.wait_for_event() {
                    Ok(Event::KeyPress(ev)) => {
                        let event = match ev.detail {
                            67 => Some(WorkerEvent::CaptureRegion),
                            68 => Some(WorkerEvent::CaptureFullOverlay),
                            39 => Some(WorkerEvent::CaptureRegion),
                            24 => Some(WorkerEvent::Quit),
                            _ => None,
                        };
                        if let Some(event) = event {
                            emit(event);
                        }
                    }
                    Ok(_) => {}
                    Err(e) => {
                        log(&format!("x11: hotkey connection closed: {e}"));
                        return;
                    }
                }
            }
        })
        .is_ok()
}
