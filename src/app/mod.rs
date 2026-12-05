pub(crate) mod files;
pub(crate) mod tray;
pub(crate) mod worker;

use crate::config::i18n::strings;

pub fn panel_title() -> &'static str {
    crate::config::i18n::tr(strings::RUSTSHOT_SCREENSHOT)
}

pub(crate) const LICENSE_TEXT: &str = include_str!("../../LICENSE-MIT.md");
pub(crate) const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const APP_AUTHOR: &str = "i314q159";

/// GPUI 面板以固定节奏轮询后台事件，这里保留为空实现，
/// 供 worker / update 等共享代码调用。
pub fn request_repaint() {}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Start {
    Panel,
    Region,
    Full,

    Tray,

    Check,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Install {
    Idle,
    Downloading { got: u64, total: u64 },
    Verifying,
    Launching,
    Failed(String),
}

pub(crate) enum InstallEvent {
    Progress(u64, u64),
    Verifying,
    Failed(String),
    Done,
}
