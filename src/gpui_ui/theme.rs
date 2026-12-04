use gpui::{Rgba, rgba};

pub fn color(c: egui::Color32) -> Rgba {
    rgba(u32::from_be_bytes([c.r(), c.g(), c.b(), c.a()]))
}

pub fn black_alpha(alpha: u8) -> Rgba {
    rgba(alpha as u32)
}

pub fn white_alpha(alpha: u8) -> Rgba {
    rgba(0xFFFF_FF00 | alpha as u32)
}

pub const FONT: &str = "Microsoft YaHei UI";
pub const MONO: &str = "Consolas";
