pub(crate) mod shapes;

use crate::theme::Color32;

pub const PALETTE: [Color32; 6] = [
    Color32::from_rgb(232, 69, 60),
    Color32::from_rgb(247, 201, 72),
    Color32::from_rgb(47, 191, 113),
    Color32::from_rgb(42, 127, 255),
    Color32::from_rgb(250, 250, 250),
    Color32::from_rgb(24, 24, 26),
];

pub const WIDTHS: [f32; 3] = [2.0, 4.0, 7.0];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Rect,
    Arrow,
    Pen,
    Text,
    Mosaic,
    Number,
}

impl Tool {
    pub fn all() -> [Tool; 7] {
        [
            Tool::Select,
            Tool::Rect,
            Tool::Arrow,
            Tool::Pen,
            Tool::Text,
            Tool::Mosaic,
            Tool::Number,
        ]
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Export {
    Copy,
    Save,
}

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

#[derive(Clone)]
pub struct Frame {
    pub w: u32,
    pub h: u32,
    pub rgba: Vec<u8>,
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

pub fn window_rect_at_cursor() -> Option<PhysRect> {
    crate::platform::screen::window_rect_at_cursor()
}
