#![allow(dead_code)] // 保留完整文案目录，部分条目暂未被 GPUI 界面使用。

mod capture;
mod general;
mod net;
mod panel;
mod update;

pub use capture::*;
pub use general::*;
pub use net::*;
pub use panel::*;
pub use update::*;

#[derive(Clone, Copy, Debug)]
pub struct Text {
    pub zh: &'static str,
    pub en: &'static str,
}

pub const LANGUAGE_ZH: &str = "中文";
pub const LANGUAGE_EN: &str = "English";
