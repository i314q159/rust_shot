use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};

#[cfg(windows)]
pub use crate::platform::ipc::mutex_exists;
pub use crate::platform::ipc::{forward_to_running, instance_exists, release_instance};

pub const CMD_REGION: usize = 1;
pub const CMD_FULL: usize = 2;
pub const CMD_PANEL: usize = 4;
pub const CMD_CHECK_UPDATE: usize = 8;

#[derive(Clone, Copy, Debug)]
pub enum WorkerEvent {
    CaptureRegion,

    CaptureFull,

    CaptureFullOverlay,
    ShowPanel,

    CheckUpdate,

    #[cfg(windows)]
    ThemeChanged,
    Quit,
}

static EVENTS: OnceLock<Mutex<Sender<WorkerEvent>>> = OnceLock::new();

pub struct Worker {
    pub rx: Receiver<WorkerEvent>,
}

impl Worker {
    pub fn spawn() -> Self {
        let (tx, rx) = channel();
        let _ = EVENTS.set(Mutex::new(tx));
        crate::platform::ipc::start();
        Self { rx }
    }
}

/// 供平台层（隐藏窗口 / socket 线程 / 热键线程）投递事件。
pub(crate) fn emit(ev: WorkerEvent) {
    if let Some(m) = EVENTS.get()
        && let Ok(tx) = m.lock()
    {
        let _ = tx.send(ev);
    }
    crate::app::request_repaint();
}
