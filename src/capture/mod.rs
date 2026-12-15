pub(crate) mod overlay;
pub(crate) mod shapes;

use crate::config::i18n::{strings, tr};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PhysRect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl PhysRect {
    pub fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
}

/// 吸附层级：顶层窗口，或窗口内部最深一层的真实子窗口控件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Window,
    Element,
}

impl Level {
    pub fn next(self) -> Self {
        match self {
            Level::Window => Level::Element,
            Level::Element => Level::Window,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Level::Window => tr(strings::WINDOW),
            Level::Element => tr(strings::ELEMENT),
        }
    }
}

#[derive(Clone)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    /// RGBA8，按行优先排列。
    pub rgba: Vec<u8>,
    /// 这张画面左上角在桌面坐标系中的位置。
    pub origin: PhysRect,
}

impl Frame {
    pub fn pixel(&self, x: i32, y: i32) -> [u8; 3] {
        if self.w == 0 || self.h == 0 || self.rgba.len() < 4 {
            return [0, 0, 0];
        }
        let x = x.clamp(0, self.w as i32 - 1);
        let y = y.clamp(0, self.h as i32 - 1);
        let i = ((y as u32 * self.w + x as u32) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2]]
    }

    pub fn to_color_image(&self) -> egui::ColorImage {
        egui::ColorImage::from_rgba_premultiplied([self.w as usize, self.h as usize], &self.rgba)
    }
}

pub fn set_dpi_aware() {
    crate::platform::screen::set_dpi_aware();
}

pub fn monitor_at_cursor() -> PhysRect {
    crate::platform::screen::monitor_at_cursor()
}

pub fn monitor_scale(monitor: PhysRect) -> f32 {
    crate::platform::screen::monitor_scale(monitor)
}

pub fn capture(region: PhysRect) -> Option<Frame> {
    crate::platform::screen::capture(region)
}

pub fn probe_at(x: i32, y: i32, level: Level) -> Option<PhysRect> {
    crate::platform::screen::probe_at(x, y, level)
}

pub fn probe_at_cursor(level: Level) -> Option<PhysRect> {
    crate::platform::screen::probe_at_cursor(level)
}

/// 吸附候选边：当前所有可被吸附的顶层窗口矩形。
pub fn top_level_rects() -> Vec<PhysRect> {
    crate::platform::screen::top_level_rects()
}
