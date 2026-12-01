//! 内置 X11 剪贴板服务进程。
//!
//! GNOME Shell 在剪贴板换主时会立刻请求内容；超过单个 X 请求上限的图片必须走
//! ICCCM 的 INCR 分块传输。xclip 0.13 在请求方不完成 INCR 握手时会卡在传输
//! 状态，之后连 TARGETS 都不再响应，整个剪贴板就废了。这里用 x11rb 自己持有
//! CLIPBOARD：每笔 INCR 只是独立状态，不会阻塞其它请求。

use std::collections::HashMap;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, CreateWindowAux, EventMask,
    PropMode, Property, PropertyNotifyEvent, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent,
    SelectionRequestEvent, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;
use x11rb::{COPY_DEPTH_FROM_PARENT, COPY_FROM_PARENT, CURRENT_TIME};

struct Atoms {
    clipboard: Atom,
    targets: Atom,
    incr: Atom,
    png: Atom,
}

struct Transfer {
    offset: usize,
}

/// 由截图进程调用：把 PNG 交给一个常驻的剪贴板服务进程，等它拿到 selection 后返回。
///
/// 服务进程是指向本程序自身的 `--clipboard-server`；它会 setsid 脱离当前会话，
/// 因此截图进程退出后剪贴板仍然有效（和 xclip 的行为一致）。
pub fn spawn_server(png: &[u8]) -> Result<(), String> {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir();
    let pid = std::process::id();
    let png_path = dir.join(format!("rustshot-clipboard-{pid}-{stamp}.png"));
    let ready_path = dir.join(format!("rustshot-clipboard-{pid}-{stamp}.ready"));
    std::fs::write(&png_path, png).map_err(|e| format!("clipboard: {e}"))?;

    let exe = std::env::current_exe().map_err(|e| format!("clipboard: {e}"))?;
    let mut child = std::process::Command::new(exe)
        .arg("--clipboard-server")
        .arg(&png_path)
        .arg(&ready_path)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| format!("clipboard: {e}"))?;

    let deadline = Instant::now() + Duration::from_millis(1500);
    loop {
        if ready_path.exists() {
            let _ = std::fs::remove_file(&ready_path);
            // 服务进程会一直持有 selection；后台等它退出，避免留下僵尸进程。
            std::thread::Builder::new()
                .name("rustshot-clipboard-reaper".into())
                .spawn(move || {
                    let _ = child.wait();
                })
                .ok();
            return Ok(());
        }
        if let Ok(Some(status)) = child.try_wait() {
            let _ = std::fs::remove_file(&png_path);
            let _ = std::fs::remove_file(&ready_path);
            return Err(format!("clipboard: helper exited ({status})"));
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&png_path);
            let _ = std::fs::remove_file(&ready_path);
            return Err("clipboard: helper start timed out".to_owned());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// `--clipboard-server` 入口，返回进程退出码。
pub fn run(png_path: &str, ready_path: &str) -> i32 {
    // 脱离调用方会话，截图进程退出后仍能继续持有剪贴板。
    unsafe {
        libc::setsid();
    }
    match serve(png_path, ready_path) {
        Ok(()) => 0,
        Err(e) => {
            crate::platform::util::log(&format!("clipboard server: {e}"));
            1
        }
    }
}

fn serve(png_path: &str, ready_path: &str) -> Result<(), String> {
    let png = std::fs::read(png_path).map_err(|e| format!("read png: {e}"))?;
    let _ = std::fs::remove_file(png_path);

    let (conn, screen_num) = x11rb::connect(None).map_err(|e| format!("connect X11: {e}"))?;
    let root = conn.setup().roots[screen_num].root;

    let win = conn.generate_id().map_err(|e| e.to_string())?;
    conn.create_window(
        COPY_DEPTH_FROM_PARENT,
        win,
        root,
        0,
        0,
        1,
        1,
        0,
        WindowClass::INPUT_OUTPUT,
        COPY_FROM_PARENT,
        &CreateWindowAux::new(),
    )
    .map_err(|e| e.to_string())?;

    let atoms = Atoms {
        clipboard: intern(&conn, b"CLIPBOARD")?,
        targets: intern(&conn, b"TARGETS")?,
        incr: intern(&conn, b"INCR")?,
        png: intern(&conn, b"image/png")?,
    };

    conn.set_selection_owner(win, atoms.clipboard, CURRENT_TIME)
        .map_err(|e| e.to_string())?;
    let owner = conn
        .get_selection_owner(atoms.clipboard)
        .map_err(|e| e.to_string())?
        .reply()
        .map_err(|e| e.to_string())?
        .owner;
    if owner != win {
        return Err("another client kept the clipboard".to_owned());
    }
    std::fs::write(ready_path, b"ready").map_err(|e| format!("ready file: {e}"))?;

    let chunk = chunk_size(&conn);
    let mut transfers: HashMap<(Window, Atom), Transfer> = HashMap::new();
    loop {
        let event = conn.wait_for_event().map_err(|e| e.to_string())?;
        match event {
            Event::SelectionRequest(req) => {
                handle_request(&conn, &atoms, &png, chunk, &mut transfers, req);
            }
            Event::PropertyNotify(ev) => {
                handle_property(&conn, &atoms, &png, chunk, &mut transfers, ev);
            }
            Event::SelectionClear(clear) if clear.selection == atoms.clipboard => return Ok(()),
            _ => {}
        }
    }
}

fn handle_request(
    conn: &RustConnection,
    atoms: &Atoms,
    png: &[u8],
    chunk: usize,
    transfers: &mut HashMap<(Window, Atom), Transfer>,
    req: SelectionRequestEvent,
) {
    let mut property = AtomEnum::NONE.into();
    if req.selection == atoms.clipboard {
        if req.target == atoms.targets {
            if conn
                .change_property32(
                    PropMode::REPLACE,
                    req.requestor,
                    req.property,
                    AtomEnum::ATOM,
                    &[atoms.targets, atoms.png],
                )
                .is_ok()
            {
                property = req.property;
            }
        } else if req.target == atoms.png {
            if png.len() <= chunk {
                if conn
                    .change_property8(
                        PropMode::REPLACE,
                        req.requestor,
                        req.property,
                        atoms.png,
                        png,
                    )
                    .is_ok()
                {
                    property = req.property;
                }
            } else if conn
                .change_property32(
                    PropMode::REPLACE,
                    req.requestor,
                    req.property,
                    atoms.incr,
                    &[png.len() as u32],
                )
                .is_ok()
            {
                // 请求方每删一次属性就发下一块；这里只登记状态，不阻塞其它请求。
                let _ = conn.change_window_attributes(
                    req.requestor,
                    &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
                );
                transfers.insert((req.requestor, req.property), Transfer { offset: 0 });
                property = req.property;
            }
        }
    }
    send_notify(conn, req, property);
}

fn handle_property(
    conn: &RustConnection,
    atoms: &Atoms,
    png: &[u8],
    chunk: usize,
    transfers: &mut HashMap<(Window, Atom), Transfer>,
    ev: PropertyNotifyEvent,
) {
    if ev.state != Property::DELETE {
        return;
    }
    let key = (ev.window, ev.atom);
    let Some(transfer) = transfers.get_mut(&key) else {
        return;
    };
    let done = if transfer.offset < png.len() {
        let end = (transfer.offset + chunk).min(png.len());
        let _ = conn.change_property8(
            PropMode::REPLACE,
            ev.window,
            ev.atom,
            atoms.png,
            &png[transfer.offset..end],
        );
        transfer.offset = end;
        false
    } else {
        true
    };
    if done {
        // 空属性表示传输结束（ICCCM 2.7.2）。
        let _ = conn.change_property8(PropMode::REPLACE, ev.window, ev.atom, atoms.png, &[]);
        transfers.remove(&key);
    }
    let _ = conn.flush();
}

fn send_notify(conn: &RustConnection, req: SelectionRequestEvent, property: Atom) {
    let event = SelectionNotifyEvent {
        response_type: SELECTION_NOTIFY_EVENT,
        sequence: 0,
        time: req.time,
        requestor: req.requestor,
        selection: req.selection,
        target: req.target,
        property,
    };
    let _ = conn.send_event(false, req.requestor, EventMask::NO_EVENT, event);
    let _ = conn.flush();
}

fn intern(conn: &RustConnection, name: &[u8]) -> Result<Atom, String> {
    conn.intern_atom(false, name)
        .map_err(|e| e.to_string())?
        .reply()
        .map(|r| r.atom)
        .map_err(|e| e.to_string())
}

fn chunk_size(conn: &RustConnection) -> usize {
    // setup 里给出的最大请求长度单位是 4 字节；留一点头部余量。
    let max = conn.setup().maximum_request_length as usize * 4;
    max.saturating_sub(1024).max(4096)
}
