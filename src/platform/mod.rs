pub(crate) mod util;

pub(crate) mod autostart_win;
pub(crate) mod ipc_win;
pub(crate) mod screen_win;
pub(crate) mod win;

// 平台无关代码只使用下面这些别名。
pub(crate) use autostart_win as autostart;

pub(crate) use ipc_win as ipc;

pub(crate) use screen_win as screen;

pub(crate) use win as shell;
