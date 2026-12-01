pub(crate) mod util;

#[cfg(windows)]
pub(crate) mod ipc_win;
#[cfg(windows)]
pub(crate) mod screen_win;
#[cfg(windows)]
pub(crate) mod win;

#[cfg(target_os = "linux")]
pub(crate) mod ipc_linux;
#[cfg(target_os = "linux")]
pub(crate) mod linux;
#[cfg(target_os = "linux")]
pub(crate) mod screen_linux;
#[cfg(target_os = "linux")]
pub(crate) mod x11;
#[cfg(target_os = "linux")]
pub(crate) mod x11_clipboard;

// 平台无关代码只使用下面三个别名；具体实现按目标系统选择。
#[cfg(target_os = "linux")]
pub(crate) use ipc_linux as ipc;
#[cfg(windows)]
pub(crate) use ipc_win as ipc;

#[cfg(target_os = "linux")]
pub(crate) use screen_linux as screen;
#[cfg(windows)]
pub(crate) use screen_win as screen;

#[cfg(target_os = "linux")]
pub(crate) use linux as shell;
#[cfg(windows)]
pub(crate) use win as shell;
