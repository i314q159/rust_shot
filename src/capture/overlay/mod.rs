use crate::config::i18n::strings;
use std::collections::HashSet;
use std::sync::Arc;

use crate::capture::shapes::{self, Col, Px, Shape};
use crate::capture::{Frame, Level, PhysRect};
use crate::config::i18n::tr;

pub fn overlay_title(serial: u64) -> String {
    format!("RustShot Overlay {serial}")
}

pub const PALETTE: [Col; 6] = [
    egui::Color32::from_rgb(232, 69, 60),
    egui::Color32::from_rgb(247, 201, 72),
    egui::Color32::from_rgb(47, 191, 113),
    egui::Color32::from_rgb(42, 127, 255),
    egui::Color32::from_rgb(250, 250, 250),
    egui::Color32::from_rgb(24, 24, 26),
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
    pub fn label(self) -> &'static str {
        match self {
            Tool::Select => tr(strings::SELECT),
            Tool::Rect => tr(strings::RECT),
            Tool::Arrow => tr(strings::ARROW),
            Tool::Pen => tr(strings::PEN),
            Tool::Text => tr(strings::TEXT),
            Tool::Mosaic => tr(strings::MOSAIC),
            Tool::Number => tr(strings::NUMBER),
        }
    }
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

pub struct Outcome {
    pub action: Export,
    pub frame: Arc<Frame>,
    pub rect: PhysRect,
    pub shapes: Vec<Shape>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    Select,
    Move { start: egui::Pos2, sel0: egui::Rect },
    Resize { handle: usize, sel0: egui::Rect },
    Draw,
}

pub struct Session {
    pub frame: Arc<Frame>,
    pub monitor: PhysRect,
    pub scale: f32,

    title: String,
    tex: Option<egui::TextureHandle>,
    pub stage: u8,
    painted: bool,
    created: std::time::Instant,

    sel: Option<egui::Rect>,
    anchor: Option<egui::Pos2>,
    tool: Tool,
    color: Col,
    width: f32,
    shapes: Vec<Shape>,
    drag: Drag,
    text_idx: Option<usize>,
    text_focus_done: bool,
    counter: u32,
    probe: Option<egui::Rect>,
    level: Level,
    last_probe: Option<egui::Pos2>,
    edges: snap::Edges,
    mosaic_seen: HashSet<(i32, i32)>,
    fix_tries: u32,

    rx: f32,
    ry: f32,

    repick: bool,

    toolbar_h: f32,
    toolbar_above: bool,

    pub outcome: Option<Outcome>,
    pub cancelled: bool,
}

fn clamp_rect_to(r: egui::Rect, bounds: egui::Rect) -> egui::Rect {
    let w = r.width().min(bounds.width());
    let h = r.height().min(bounds.height());
    let x = r.min.x.max(bounds.min.x).min(bounds.max.x - w);
    let y = r.min.y.max(bounds.min.y).min(bounds.max.y - h);
    egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
}

/// 把物理坐标矩形裁到冻结画面内，并换算成帧内坐标；不足 8px 视为没有目标。
fn clip_to_frame(frame: &Frame, r: PhysRect) -> Option<egui::Rect> {
    let left = (r.x - frame.origin.x) as f32;
    let top = (r.y - frame.origin.y) as f32;
    let min = egui::pos2(left.max(0.0), top.max(0.0));
    let max = egui::pos2(
        (left + r.w as f32).min(frame.w as f32),
        (top + r.h as f32).min(frame.h as f32),
    );
    (max.x - min.x >= 8.0 && max.y - min.y >= 8.0).then(|| egui::Rect::from_min_max(min, max))
}

fn is_bright(c: egui::Color32) -> bool {
    0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32 > 150.0
}

const MOSAIC_CELL: f32 = 9.0;

fn hit_handle(sel: egui::Rect, p: egui::Pos2, tol: f32) -> Option<usize> {
    let c = sel.center();
    let pts = [
        sel.left_top(),
        egui::pos2(c.x, sel.top()),
        sel.right_top(),
        egui::pos2(sel.right(), c.y),
        sel.right_bottom(),
        egui::pos2(c.x, sel.bottom()),
        sel.left_bottom(),
        egui::pos2(sel.left(), c.y),
    ];
    for (i, hp) in pts.iter().enumerate() {
        if (hp.x - p.x).abs() <= tol && (hp.y - p.y).abs() <= tol {
            return Some(i);
        }
    }
    None
}

impl Session {
    pub fn new(
        ctx: &egui::Context,
        frame: Arc<Frame>,
        monitor: PhysRect,
        title: String,
        tool: Tool,
        probe: Option<PhysRect>,
        full_frame: bool,
    ) -> Self {
        let probe = probe.and_then(|p| clip_to_frame(&frame, p));

        let full_sel = full_frame.then(|| {
            egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(frame.w as f32, frame.h as f32))
        });
        let tex = Some(ctx.load_texture(
            format!("rustshot_frozen_{title}"),
            frame.to_color_image(),
            egui::TextureOptions::NEAREST,
        ));
        let scale = crate::capture::monitor_scale(monitor);
        let edges = snap::Edges::build(&frame);
        Self {
            frame,
            monitor,
            scale,
            title,
            tex,
            stage: 0,
            painted: false,
            created: std::time::Instant::now(),
            sel: full_sel,
            anchor: None,
            tool,
            color: PALETTE[0],
            width: WIDTHS[1],
            shapes: Vec::new(),
            drag: Drag::None,
            text_idx: None,
            text_focus_done: false,
            counter: 0,
            probe,
            level: Level::Window,
            last_probe: None,
            edges,
            mosaic_seen: HashSet::new(),
            fix_tries: 0,
            rx: 1.0,
            ry: 1.0,
            repick: full_frame,
            toolbar_h: 42.0,
            toolbar_above: false,
            outcome: None,
            cancelled: false,
        }
    }

    fn bounds(&self) -> egui::Rect {
        egui::Rect::from_min_size(
            egui::Pos2::ZERO,
            egui::vec2(self.frame.w as f32, self.frame.h as f32),
        )
    }

    /// 指针移动到新位置（帧内物理坐标）后重新探测窗口/元素。
    pub(crate) fn refresh_probe(&mut self, local: egui::Pos2) {
        let x = self.frame.origin.x + local.x.round() as i32;
        let y = self.frame.origin.y + local.y.round() as i32;
        self.probe =
            crate::capture::probe_at(x, y, self.level).and_then(|r| clip_to_frame(&self.frame, r));
        self.last_probe = Some(local);
    }

    fn candidates_x(&self) -> impl Iterator<Item = f32> + '_ {
        let extra = self.probe.map(|p| [p.left(), p.right()]);
        self.edges
            .xs
            .iter()
            .copied()
            .chain(extra.into_iter().flatten())
    }

    fn candidates_y(&self) -> impl Iterator<Item = f32> + '_ {
        let extra = self.probe.map(|p| [p.top(), p.bottom()]);
        self.edges
            .ys
            .iter()
            .copied()
            .chain(extra.into_iter().flatten())
    }

    pub(crate) fn snap_x(&self, v: f32) -> f32 {
        snap::snap_value(v, self.candidates_x(), snap::SNAP_PX * self.rx)
    }

    pub(crate) fn snap_y(&self, v: f32) -> f32 {
        snap::snap_value(v, self.candidates_y(), snap::SNAP_PX * self.ry)
    }

    /// 移动选区时的整体吸附位移。
    pub(crate) fn snap_shift(&self, r: egui::Rect) -> egui::Vec2 {
        egui::vec2(
            snap::snap_delta(
                [r.left(), r.right()],
                self.candidates_x(),
                snap::SNAP_PX * self.rx,
            ),
            snap::snap_delta(
                [r.top(), r.bottom()],
                self.candidates_y(),
                snap::SNAP_PX * self.ry,
            ),
        )
    }
}

mod canvas;
mod draw;
mod export;
mod history;
mod input;
mod snap;
mod text;
mod toolbar;
