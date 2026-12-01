// 文案按平台全部收录；另一个平台用不到的条目不应产生 dead_code 警告。
#![cfg_attr(target_os = "linux", allow(dead_code))]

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
