pub(crate) mod util;

pub(crate) mod ipc_win;
pub(crate) mod screen_win;
pub(crate) mod win;

// 平台无关代码只使用下面三个别名。
pub(crate) use ipc_win as ipc;

pub(crate) use screen_win as screen;

pub(crate) use win as shell;
