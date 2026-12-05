use crate::config::i18n::strings;
use std::sync::atomic::{AtomicBool, Ordering};

mod dark;
mod light;

/// 与前端无关的 sRGB 颜色，替代原先仅用于携带调色板值的 `egui::Color32`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color32(pub u8, pub u8, pub u8, pub u8);

impl Color32 {
    pub const WHITE: Self = Self(255, 255, 255, 255);

    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Self {
        Self(r, g, b, 255)
    }

    pub const fn r(self) -> u8 {
        self.0
    }

    pub const fn g(self) -> u8 {
        self.1
    }

    pub const fn b(self) -> u8 {
        self.2
    }

    pub const fn a(self) -> u8 {
        self.3
    }
}

pub use dark::DARK;
pub use light::LIGHT;

pub struct Palette {
    pub bg: Color32,

    pub line: Color32,

    pub text: Color32,

    pub text_weak: Color32,

    pub text_faint: Color32,

    pub accent: Color32,

    /// 强调色填充（按钮底色）。暗色主题使用更深的蓝，保证白色文字可读。
    pub accent_fill: Color32,

    pub ok: Color32,

    pub warn: Color32,

    pub widget: Color32,

    pub widget_stroke: Color32,
}

static DARK_ACTIVE: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preference {
    #[default]
    System,
    Light,
    Dark,
}

impl Preference {
    pub fn key(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn parse(text: &str) -> Self {
        match text.trim().to_ascii_lowercase().as_str() {
            "light" => Self::Light,
            "dark" => Self::Dark,
            _ => Self::System,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::System => crate::config::i18n::tr(strings::FOLLOW_SYSTEM),
            Self::Light => crate::config::i18n::tr(strings::LIGHT),
            Self::Dark => crate::config::i18n::tr(strings::DARK),
        }
    }
}

pub fn resolve(pref: Preference) -> bool {
    match pref {
        Preference::System => system_is_dark(),
        Preference::Light => false,
        Preference::Dark => true,
    }
}

pub fn palette() -> &'static Palette {
    if DARK_ACTIVE.load(Ordering::Relaxed) {
        &DARK
    } else {
        &LIGHT
    }
}

pub fn is_dark() -> bool {
    DARK_ACTIVE.load(Ordering::Relaxed)
}

pub fn set_dark(dark: bool) {
    DARK_ACTIVE.store(dark, Ordering::Relaxed);
}

pub fn system_is_dark() -> bool {
    use windows::Win32::Foundation::WIN32_ERROR;
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows::core::PCWSTR;

    let subkey = crate::platform::util::wide(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
    );
    let name = crate::platform::util::wide("AppsUseLightTheme");
    let mut value = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            PCWSTR(subkey.as_ptr()),
            PCWSTR(name.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut std::ffi::c_void),
            Some(&mut size),
        )
    };
    status == WIN32_ERROR(0) && value == 0
}
