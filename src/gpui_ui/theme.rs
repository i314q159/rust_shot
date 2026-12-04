//! 把现有 egui 调色板映射到 GPUI 的颜色/字体，保证两套界面的视觉一致。

use gpui::{rgba, Rgba};

/// egui `Color32` -> GPUI `Rgba`（GPUI 的 `rgba` 使用 0xRRGGBBAA）。
pub fn color(c: egui::Color32) -> Rgba {
    rgba(u32::from_be_bytes([c.r(), c.g(), c.b(), c.a()]))
}

/// 半透明黑，用于遮罩与阴影。
pub fn black_alpha(alpha: u8) -> Rgba {
    rgba(alpha as u32)
}

/// 半透明白。
pub fn white_alpha(alpha: u8) -> Rgba {
    rgba(0xFFFF_FF00 | alpha as u32)
}

pub const FONT: &str = "Microsoft YaHei UI";
pub const MONO: &str = "Consolas";