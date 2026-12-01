use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::{Mutex, OnceLock};

use crate::app::worker::{WorkerEvent, emit};
use crate::platform::util::log;

static LISTENER: OnceLock<Mutex<Option<UnixListener>>> = OnceLock::new();

fn listener_slot() -> &'static Mutex<Option<UnixListener>> {
    LISTENER.get_or_init(|| Mutex::new(None))
}

fn socket_addr() -> Option<SocketAddr> {
    let uid = std::fs::metadata("/proc/self")
        .map(|m| m.uid())
        .unwrap_or(0);
    let name = format!("rustshot-{uid}");
    match SocketAddr::from_abstract_name(name.as_bytes()) {
        Ok(addr) => Some(addr),
        Err(e) => {
            log(&format!("ipc: cannot build abstract socket address: {e}"));
            None
        }
    }
}

/// 第一个实例绑定抽象 Unix socket；后续实例连接它转发命令。
pub fn instance_exists() -> bool {
    let Some(addr) = socket_addr() else {
        return false;
    };
    match UnixListener::bind_addr(&addr) {
        Ok(listener) => {
            if let Ok(mut slot) = listener_slot().lock() {
                *slot = Some(listener);
            }
            false
        }
        Err(e) if e.kind() == std::io::ErrorKind::AddrInUse => {
            // 抽象地址在进程退出时自动释放，能连上就说明确实有实例在跑。
            UnixStream::connect_addr(&addr).is_ok()
        }
        Err(e) => {
            log(&format!("ipc: cannot bind single-instance socket: {e}"));
            false
        }
    }
}

pub fn start() {
    if let Ok(mut slot) = listener_slot().lock()
        && let Some(listener) = slot.take()
    {
        std::thread::Builder::new()
            .name("rustshot-ipc".into())
            .spawn(move || {
                for stream in listener.incoming() {
                    match stream {
                        Ok(mut stream) => {
                            let mut byte = [0u8; 1];
                            if stream.read_exact(&mut byte).is_err() {
                                continue;
                            }
                            let event = match byte[0] {
                                1 => Some(WorkerEvent::CaptureRegion),
                                2 => Some(WorkerEvent::CaptureFull),
                                4 => Some(WorkerEvent::ShowPanel),
                                8 => Some(WorkerEvent::CheckUpdate),
                                _ => None,
                            };
                            if let Some(event) = event {
                                emit(event);
                            }
                        }
                        Err(e) => {
                            log(&format!("ipc: accept failed: {e}"));
                            break;
                        }
                    }
                }
            })
            .ok();
    }

    if crate::platform::linux::is_x11_session() {
        if crate::platform::x11::spawn_hotkeys() {
            log("ipc: X11 global hotkeys started");
        }
    } else {
        log("ipc: Wayland session, no global hotkeys (use --install-shortcuts)");
    }
}

pub fn forward_to_running(cmd: usize) -> bool {
    let Some(addr) = socket_addr() else {
        return false;
    };
    let Ok(mut stream) = UnixStream::connect_addr(&addr) else {
        return false;
    };
    stream.write_all(&[cmd as u8]).is_ok() && stream.flush().is_ok()
}

pub fn release_instance() {
    // 抽象 socket 随进程退出自动释放；这个进程本来就准备退出了。
    log("ipc: release_instance (abstract socket closes on exit)");
}
