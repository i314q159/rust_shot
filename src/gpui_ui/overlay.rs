//! 截图覆盖层（GPUI 版）：冻结画面 + 选区 + 标注工具 + 浮动工具栏。
//!
//! 布局与操作对齐 egui 版 `capture/overlay`：
//! 整屏冻结画面、选区外压暗 64/255、蓝色选区框与 8 个控制点、左上角尺寸标签，
//! 工具栏（7 个工具、S/M/L 线宽、6 色板、撤销/复制/保存/取消）。
//! 标注的几何与导出都复用 `crate::capture::shapes`，这里只负责交互与预览合成。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, AnyWindowHandle, App, BorderStyle, Bounds, Context, CursorStyle, Div, Edges,
    FocusHandle, Focusable, Hsla, IntoElement, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ObjectFit, PaintQuad, PathBuilder, Pixels, Render, RenderImage, Stateful,
    StyledImage, Window, canvas, div, img, point, px, size,
};
use windows::Win32::Foundation::HWND;

use crate::capture::overlay::{Export, PALETTE, Tool, WIDTHS};
use crate::capture::shapes::{self, Col, Px, Shape};
use crate::capture::{self, Frame, PhysRect};
use crate::config::i18n::{strings, tr, tr1};
use crate::theme;

use super::panel::Panel;
use super::theme as gui_theme;

const TOOL_W: f32 = 30.0;
const WIDTH_W: f32 = 26.0;
const SWATCH_SLOT: f32 = 22.0;
const ACTION_W: f32 = 48.0;
const DIVIDER_W: f32 = 9.0;
const GAP: f32 = 2.0;
const PAD_X: f32 = 8.0;
const TOOLBAR_H: f32 = 40.0;
const TOOLBAR_GAP: f32 = 10.0;
const MOSAIC_CELL: f32 = 9.0;

const SELECTION_BLUE: u32 = 0x409E_FFFF;

fn selection_blue() -> Hsla {
    gpui::rgba(SELECTION_BLUE).into()
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct RectF {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl RectF {
    fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    fn from_points(a: (f32, f32), b: (f32, f32)) -> Self {
        let x = a.0.min(b.0);
        let y = a.1.min(b.1);
        Self::new(x, y, (a.0 - b.0).abs(), (a.1 - b.1).abs())
    }

    fn right(&self) -> f32 {
        self.x + self.w
    }

    fn bottom(&self) -> f32 {
        self.y + self.h
    }

    fn center_x(&self) -> f32 {
        self.x + self.w / 2.0
    }

    fn contains(&self, p: (f32, f32)) -> bool {
        p.0 >= self.x && p.0 <= self.right() && p.1 >= self.y && p.1 <= self.bottom()
    }

    fn translated(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.w, self.h)
    }

    /// 限制在 [0, max_w] × [0, max_h] 内，保持宽高。
    fn clamped(&self, max_w: f32, max_h: f32) -> Self {
        let w = self.w.min(max_w);
        let h = self.h.min(max_h);
        let x = self.x.max(0.0).min(max_w - w);
        let y = self.y.max(0.0).min(max_h - h);
        Self::new(x, y, w, h)
    }
}

/// 八个控制点的位置：左上、上、右上、右、右下、下、左下、左。
fn handle_points(sel: RectF) -> [(f32, f32); 8] {
    let cx = sel.center_x();
    let cy = sel.y + sel.h / 2.0;
    [
        (sel.x, sel.y),
        (cx, sel.y),
        (sel.right(), sel.y),
        (sel.right(), cy),
        (sel.right(), sel.bottom()),
        (cx, sel.bottom()),
        (sel.x, sel.bottom()),
        (sel.x, cy),
    ]
}

fn hit_handle(sel: RectF, p: (f32, f32), tol: f32) -> Option<usize> {
    handle_points(sel)
        .iter()
        .position(|hp| (hp.0 - p.0).abs() <= tol && (hp.1 - p.1).abs() <= tol)
}

fn resize_rect(sel0: RectF, handle: usize, p: (f32, f32), max_w: f32, max_h: f32) -> RectF {
    let (mut l, mut t, mut r, mut b) = (sel0.x, sel0.y, sel0.right(), sel0.bottom());
    match handle {
        0 => {
            l = p.0;
            t = p.1;
        }
        1 => t = p.1,
        2 => {
            r = p.0;
            t = p.1;
        }
        3 => r = p.0,
        4 => {
            r = p.0;
            b = p.1;
        }
        5 => b = p.1,
        6 => {
            l = p.0;
            b = p.1;
        }
        _ => l = p.0,
    }
    let x0 = l.min(r).clamp(0.0, max_w);
    let y0 = t.min(b).clamp(0.0, max_h);
    let x1 = l.max(r).clamp(0.0, max_w);
    let y1 = t.max(b).clamp(0.0, max_h);
    RectF::new(x0, y0, x1 - x0, y1 - y0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Drag {
    None,
    Select { anchor: (f32, f32) },
    Move { start: (f32, f32), sel0: RectF },
    Resize { handle: usize, sel0: RectF },
    Draw,
}

struct OverlayInit {
    frame: Arc<Frame>,
    scale: f32,
    hover: Option<RectF>,
    panel: gpui::WeakEntity<Panel>,
    panel_window: AnyWindowHandle,
    panel_hwnd: Option<HWND>,
    busy: std::rc::Rc<std::cell::Cell<bool>>,
    save_dir: PathBuf,
    auto_save: bool,
}

pub(super) struct Overlay {
    frame: Arc<Frame>,
    scale: f32,
    win_w: f32,
    win_h: f32,
    image: Arc<RenderImage>,

    panel: gpui::WeakEntity<Panel>,
    panel_window: AnyWindowHandle,
    panel_hwnd: Option<HWND>,
    busy: std::rc::Rc<std::cell::Cell<bool>>,
    save_dir: PathBuf,
    auto_save: bool,

    sel: Option<RectF>,
    hover: Option<RectF>,
    drag: Drag,
    toolbar_above: bool,
    tool: Tool,
    color: usize,
    width: f32,

    /// 已提交的标注，坐标是冻结画面的物理像素。
    shapes: Vec<Shape>,
    /// 选区内的“底图 + 标注”合成结果，用于实时预览。
    preview: Option<(RectF, Arc<RenderImage>)>,
    mosaic_seen: HashSet<(i32, i32)>,
    counter: u32,
    text_idx: Option<usize>,

    focus_handle: FocusHandle,
}

impl Overlay {
    fn new(init: OverlayInit, cx: &mut Context<Self>) -> Self {
        let rgba = image::RgbaImage::from_raw(init.frame.w, init.frame.h, init.frame.rgba.clone())
            .unwrap_or_else(|| image::RgbaImage::new(init.frame.w.max(1), init.frame.h.max(1)));
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]));
        let scale = init.scale.max(0.5);

        Self {
            win_w: init.frame.w as f32 / scale,
            win_h: init.frame.h as f32 / scale,
            frame: init.frame,
            scale,
            image,
            panel: init.panel,
            panel_window: init.panel_window,
            panel_hwnd: init.panel_hwnd,
            busy: init.busy,
            save_dir: init.save_dir,
            auto_save: init.auto_save,
            sel: None,
            hover: init.hover,
            drag: Drag::None,
            toolbar_above: false,
            tool: Tool::Select,
            color: 0,
            width: WIDTHS[1],
            shapes: Vec::new(),
            preview: None,
            mosaic_seen: HashSet::new(),
            counter: 0,
            text_idx: None,
            focus_handle: cx.focus_handle(),
        }
    }

    fn pos(event: &MouseDownEvent) -> (f32, f32) {
        (f32::from(event.position.x), f32::from(event.position.y))
    }

    fn pos_move(event: &MouseMoveEvent) -> (f32, f32) {
        (f32::from(event.position.x), f32::from(event.position.y))
    }

    fn on_mouse_down(&mut self, event: &MouseDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        if self.text_idx.is_some() {
            self.commit_text(cx);
        }
        let p = Self::pos(event);
        let p = (p.0.clamp(0.0, self.win_w), p.1.clamp(0.0, self.win_h));

        if let Some(sel) = self.sel {
            let tol = 8.0;
            if let Some(handle) = hit_handle(sel, p, tol) {
                self.drag = Drag::Resize { handle, sel0: sel };
                cx.notify();
                return;
            }
            if sel.contains(p) {
                match self.tool {
                    Tool::Select => self.drag = Drag::Move { start: p, sel0: sel },
                    Tool::Text => self.start_text(p, cx),
                    Tool::Number => self.push_number(p, cx),
                    _ => self.start_shape(p, cx),
                }
                cx.notify();
                return;
            }
        }

        if self.sel.is_some() && self.tool != Tool::Select {
            return;
        }
        self.begin_selection(p, cx);
    }

    fn begin_selection(&mut self, p: (f32, f32), cx: &mut Context<Self>) {
        self.drag = Drag::Select { anchor: p };
        self.sel = Some(RectF::new(p.0, p.1, 0.0, 0.0));
        self.toolbar_above = p.1 > self.win_h * 0.5;
        cx.notify();
    }

    fn on_mouse_move(&mut self, event: &MouseMoveEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let p = Self::pos_move(event);
        let p = (p.0.clamp(0.0, self.win_w), p.1.clamp(0.0, self.win_h));
        match self.drag {
            Drag::Select { anchor } => {
                self.sel = Some(RectF::from_points(anchor, p));
            }
            Drag::Move { start, sel0 } => {
                let moved = sel0.translated(p.0 - start.0, p.1 - start.1);
                self.sel = Some(moved.clamped(self.win_w, self.win_h));
            }
            Drag::Resize { handle, sel0 } => {
                self.sel = Some(resize_rect(sel0, handle, p, self.win_w, self.win_h));
            }
            Drag::Draw => {
                let p = self.to_phys(p);
                self.update_shape(p);
            }
            Drag::None => return,
        }
        self.rebuild_preview();
        cx.notify();
    }

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        match self.drag {
            Drag::Select { .. } => {
                let clicked = self.sel.is_none_or(|s| s.w <= 3.0 && s.h <= 3.0);
                if clicked {
                    self.sel = Some(
                        self.hover
                            .unwrap_or(RectF::new(0.0, 0.0, self.win_w, self.win_h)),
                    );
                }
            }
            Drag::Draw => self.finish_shape(),
            _ => {}
        }
        self.drag = Drag::None;
        self.rebuild_preview();
        cx.notify();
    }

    fn on_key(&mut self, event: &gpui::KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let control = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        if self.text_idx.is_some() {
            self.text_key(event, cx);
            return;
        }
        match key {
            "escape" => self.close(window, cx),
            "enter" => self.export(Export::Copy, window, cx),
            _ if control => match key {
                "s" => self.export(Export::Save, window, cx),
                "z" => self.undo(cx),
                "a" => {
                    self.sel = Some(RectF::new(0.0, 0.0, self.win_w, self.win_h));
                    self.rebuild_preview();
                    cx.notify();
                }
                "c" => self.export(Export::Copy, window, cx),
                _ => {}
            },
            "1" | "2" | "3" | "4" | "5" | "6" | "7" => {
                if let Ok(index) = key.parse::<usize>() {
                    if let Some(tool) = Tool::all().get(index.saturating_sub(1)) {
                        self.tool = *tool;
                        cx.notify();
                    }
                }
            }
            _ => {}
        }
    }

    // ------------------------------------------------------------ 标注绘制

    fn color(&self) -> Col {
        PALETTE[self.color.min(PALETTE.len() - 1)]
    }

    fn to_phys(&self, p: (f32, f32)) -> Px {
        (p.0 * self.scale, p.1 * self.scale)
    }

    /// 把选区“底图 + 当前标注”合成成一张小图做实时预览。
    /// 正在输入的文字不参与合成，由 GPUI 编辑框直接显示。
    fn rebuild_preview(&mut self) {
        let Some(sel) = self.sel else {
            self.preview = None;
            return;
        };
        if self.shapes.is_empty() || sel.w < 0.5 || sel.h < 0.5 {
            self.preview = None;
            return;
        }

        let x = ((sel.x * self.scale).round() as i32).clamp(0, self.frame.w as i32 - 1);
        let y = ((sel.y * self.scale).round() as i32).clamp(0, self.frame.h as i32 - 1);
        let w = ((sel.w * self.scale).round() as i32)
            .min(self.frame.w as i32 - x)
            .max(1);
        let h = ((sel.h * self.scale).round() as i32)
            .min(self.frame.h as i32 - y)
            .max(1);
        let rect = PhysRect::new(x, y, w, h);

        let img = if let Some(idx) = self.text_idx {
            let others: Vec<Shape> = self
                .shapes
                .iter()
                .enumerate()
                .filter(|(index, _)| *index != idx)
                .map(|(_, shape)| shape.clone())
                .collect();
            shapes::render(&self.frame, rect, &others)
        } else {
            shapes::render(&self.frame, rect, &self.shapes)
        };
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(img)]));
        self.preview = Some((sel, image));
    }

    fn start_shape(&mut self, p: (f32, f32), cx: &mut Context<Self>) {
        let p = self.to_phys(p);
        let color = self.color();
        let width = self.width;
        let shape = match self.tool {
            Tool::Rect => Shape::Rect {
                a: p,
                b: p,
                color,
                w: width,
            },
            Tool::Arrow => Shape::Arrow {
                a: p,
                b: p,
                color,
                w: width,
            },
            Tool::Pen => Shape::Pen {
                pts: vec![p],
                color,
                w: width,
            },
            Tool::Mosaic => Shape::Mosaic {
                cell: MOSAIC_CELL,
                blocks: Vec::new(),
            },
            _ => return,
        };
        self.shapes.push(shape);
        self.mosaic_seen.clear();
        if self.tool == Tool::Mosaic {
            self.stamp_mosaic(p, p);
        }
        self.drag = Drag::Draw;
        self.rebuild_preview();
        cx.notify();
    }

    fn update_shape(&mut self, p: Px) {
        if matches!(self.shapes.last(), Some(Shape::Mosaic { .. })) {
            let from = self.mosaic_last().unwrap_or(p);
            self.stamp_mosaic(from, p);
            return;
        }
        if let Some(last) = self.shapes.last_mut() {
            match last {
                Shape::Rect { b, .. } | Shape::Arrow { b, .. } => *b = p,
                Shape::Pen { pts, .. } => {
                    if let Some(prev) = pts.last().copied() {
                        let d = ((p.0 - prev.0).powi(2) + (p.1 - prev.1).powi(2)).sqrt();
                        if d > 1.5 {
                            pts.push(p);
                        }
                    }
                }
                _ => {}
            }
        }
    }

    fn mosaic_last(&self) -> Option<Px> {
        match self.shapes.last() {
            Some(Shape::Mosaic { blocks, .. }) => blocks
                .last()
                .map(|(x, y, _)| (*x + MOSAIC_CELL * 0.5, *y + MOSAIC_CELL * 0.5)),
            _ => None,
        }
    }

    fn stamp_mosaic(&mut self, from: Px, to: Px) {
        let radius = 15.0f32;
        let cell = MOSAIC_CELL;
        let frame = self.frame.clone();
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        let len = (dx * dx + dy * dy).sqrt();
        let steps = ((len / (radius * 0.35)).ceil() as i32).max(1);

        let Some(Shape::Mosaic { blocks, .. }) = self.shapes.last_mut() else {
            return;
        };
        let bounds_w = frame.w as i32;
        let bounds_h = frame.h as i32;

        for s in 0..=steps {
            let t = s as f32 / steps as f32;
            let cx = from.0 + dx * t;
            let cy = from.1 + dy * t;
            let x0 = ((cx - radius) / cell).floor() as i32;
            let x1 = ((cx + radius) / cell).ceil() as i32;
            let y0 = ((cy - radius) / cell).floor() as i32;
            let y1 = ((cy + radius) / cell).ceil() as i32;
            for gy in y0..=y1 {
                for gx in x0..=x1 {
                    let px = gx as f32 * cell;
                    let py = gy as f32 * cell;
                    let ccx = px + cell * 0.5;
                    let ccy = py + cell * 0.5;
                    let d = ((ccx - cx).powi(2) + (ccy - cy).powi(2)).sqrt();
                    if d > radius * 1.05 {
                        continue;
                    }
                    if px < 0.0
                        || py < 0.0
                        || px + cell > bounds_w as f32
                        || py + cell > bounds_h as f32
                    {
                        continue;
                    }
                    if !self.mosaic_seen.insert((gx, gy)) {
                        continue;
                    }

                    let mut acc = [0u32; 3];
                    let mut n = 0u32;
                    let step = 2i32;
                    let mut sy = py as i32;
                    while sy < py as i32 + cell as i32 {
                        let mut sx = px as i32;
                        while sx < px as i32 + cell as i32 {
                            let c = frame.pixel(sx, sy);
                            acc[0] += c[0] as u32;
                            acc[1] += c[1] as u32;
                            acc[2] += c[2] as u32;
                            n += 1;
                            sx += step;
                        }
                        sy += step;
                    }
                    let n = n.max(1);
                    blocks.push((
                        px,
                        py,
                        [(acc[0] / n) as u8, (acc[1] / n) as u8, (acc[2] / n) as u8],
                    ));
                }
            }
        }
    }

    fn finish_shape(&mut self) {
        self.mosaic_seen.clear();
        let remove = match self.shapes.last() {
            Some(Shape::Rect { a, b, .. }) | Some(Shape::Arrow { a, b, .. }) => {
                ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt() < 6.0
            }
            Some(Shape::Pen { pts, .. }) => pts.is_empty(),
            Some(Shape::Mosaic { blocks, .. }) => blocks.is_empty(),
            _ => false,
        };
        if remove {
            self.shapes.pop();
        }
    }

    fn push_number(&mut self, p: (f32, f32), cx: &mut Context<Self>) {
        self.counter += 1;
        let r = (self.width * 5.0).clamp(12.0, 22.0);
        self.shapes.push(Shape::Number {
            center: self.to_phys(p),
            n: self.counter,
            color: self.color(),
            r,
        });
        self.rebuild_preview();
        cx.notify();
    }

    fn start_text(&mut self, p: (f32, f32), cx: &mut Context<Self>) {
        let size = (self.width * 6.5).clamp(14.0, 64.0);
        self.shapes.push(Shape::Text {
            pos: self.to_phys(p),
            text: String::new(),
            color: self.color(),
            size,
        });
        self.text_idx = Some(self.shapes.len() - 1);
        self.drag = Drag::None;
        self.rebuild_preview();
        cx.notify();
    }

    fn commit_text(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.text_idx.take() else {
            return;
        };
        if let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) {
            while text.ends_with('\n') || text.ends_with('\r') {
                text.pop();
            }
            if text.trim().is_empty() {
                self.shapes.remove(idx);
            }
        }
        self.rebuild_preview();
        cx.notify();
    }

    fn cancel_text(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.text_idx.take() else {
            return;
        };
        if idx < self.shapes.len() {
            self.shapes.remove(idx);
        }
        self.rebuild_preview();
        cx.notify();
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        if self.text_idx.is_some() {
            self.commit_text(cx);
        }
        self.shapes.pop();
        self.rebuild_preview();
        cx.notify();
    }

    fn text_key(&mut self, event: &gpui::KeyDownEvent, cx: &mut Context<Self>) {
        let Some(idx) = self.text_idx else {
            return;
        };
        let key = event.keystroke.key.as_str();
        let control = event.keystroke.modifiers.control || event.keystroke.modifiers.platform;
        match key {
            "escape" => {
                self.cancel_text(cx);
                return;
            }
            "enter" => {
                self.commit_text(cx);
                return;
            }
            "backspace" => {
                if let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) {
                    text.pop();
                }
            }
            _ if control => {
                if key == "v"
                    && let Some(text) = cx.read_from_clipboard().and_then(|item| item.text())
                    && let Some(Shape::Text { text: buffer, .. }) = self.shapes.get_mut(idx)
                {
                    for ch in text.chars().filter(|ch| !ch.is_control()) {
                        buffer.push(ch);
                    }
                }
            }
            _ => {
                if event.keystroke.modifiers.alt {
                    return;
                }
                if let Some(text) = &event.keystroke.key_char {
                    if let Some(Shape::Text { text: buffer, .. }) = self.shapes.get_mut(idx) {
                        for ch in text.chars().filter(|ch| !ch.is_control()) {
                            buffer.push(ch);
                        }
                    }
                }
            }
        }
        self.rebuild_preview();
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(hwnd) = self.panel_hwnd {
            crate::platform::win::cloak_hwnd(hwnd, false);
        }
        self.busy.set(false);
        let _ = self.panel.update(cx, |panel, cx| {
            panel.capturing_done();
            cx.notify();
        });
        let _ = self.panel_window.update(cx, |_, window, _| window.activate_window());
        window.remove_window();
    }

    fn export(&mut self, action: Export, window: &mut Window, cx: &mut Context<Self>) {
        let Some(sel) = self.sel else {
            return;
        };
        let rect = PhysRect::new(
            (sel.x * self.scale).round() as i32,
            (sel.y * self.scale).round() as i32,
            ((sel.w * self.scale).round() as i32).max(1),
            ((sel.h * self.scale).round() as i32).max(1),
        );
        let x = rect.x.clamp(0, self.frame.w as i32 - 1);
        let y = rect.y.clamp(0, self.frame.h as i32 - 1);
        let rect = PhysRect::new(
            x,
            y,
            rect.w.min(self.frame.w as i32 - x).max(1),
            rect.h.min(self.frame.h as i32 - y).max(1),
        );

        let frame = self.frame.clone();
        let shapes = self.shapes.clone();
        let panel = self.panel.clone();
        let (tx, rx) = std::sync::mpsc::channel::<String>();

        match action {
            Export::Copy => {
                let dir = self.save_dir.clone();
                let auto_save = self.auto_save;
                std::thread::Builder::new()
                    .name("rustshot-gpui-copy".into())
                    .spawn(move || {
                        let img = crate::capture::shapes::render(&frame, rect, &shapes);
                        let msg = crate::app::files::copy_and_save(&img, &dir, auto_save);
                        let _ = tx.send(msg);
                    })
                    .ok();
            }
            Export::Save => {
                let dir = self.save_dir.clone();
                let stem = format!("RustShot_{}", crate::platform::util::timestamp());
                std::thread::Builder::new()
                    .name("rustshot-gpui-save".into())
                    .spawn(move || {
                        let file_name = crate::config::unique_png(&dir, &stem)
                            .file_name()
                            .map(|name| name.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "RustShot.png".to_owned());
                        let picked = rfd::FileDialog::new()
                            .set_directory(&dir)
                            .set_file_name(file_name)
                            .add_filter(tr(strings::PNG_IMAGE), &["png"])
                            .save_file();
                        let msg = match picked {
                            Some(path) => {
                                let img = crate::capture::shapes::render(&frame, rect, &shapes);
                                match crate::app::files::save_png(&img, &path) {
                                    Ok(()) => tr1(strings::SAVED_2, path.display()),
                                    Err(e) => tr1(strings::SAVE_FAILED, e),
                                }
                            }
                            None => tr(strings::SAVE_CANCELLED).to_owned(),
                        };
                        let _ = tx.send(msg);
                    })
                    .ok();
            }
        }

        cx.spawn(async move |_this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                match rx.try_recv() {
                    Ok(msg) => {
                        let _ = panel.update(cx, |panel, cx| {
                            panel.status = msg;
                            cx.notify();
                        });
                        break;
                    }
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => break,
                }
            }
        })
        .detach();

        self.close(window, cx);
    }

    /// 选区内的实时预览：底图 + 已提交标注的合成结果。
    fn preview_layer(&self) -> Option<AnyElement> {
        let (rect, image) = self.preview.as_ref()?;
        Some(
            img(image.clone())
                .absolute()
                .left(px(rect.x))
                .top(px(rect.y))
                .w(px(rect.w.max(0.0)))
                .h(px(rect.h.max(0.0)))
                .object_fit(ObjectFit::Fill)
                .into_any_element(),
        )
    }

    /// 正在输入文字时的浮层编辑框（真正的编辑逻辑在 `text_key` 里）。
    fn text_editor(&self) -> Option<AnyElement> {
        let idx = self.text_idx?;
        let Some(Shape::Text {
            pos, text, color, size, ..
        }) = self.shapes.get(idx)
        else {
            return None;
        };
        let px_pos = (pos.0 / self.scale, pos.1 / self.scale);
        let at = (
            (px_pos.0 - 4.0).min(self.win_w - 244.0).max(4.0),
            (px_pos.1 - 4.0).min(self.win_h - 48.0).max(4.0),
        );
        let lum = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
        let fill = if lum > 150.0 {
            gpui::rgba(0x0000_00C8)
        } else {
            gpui::rgba(0xFFFF_FFEB)
        };
        let font = (size / self.scale).max(8.0);
        let p = theme::palette();

        Some(
            div()
                .absolute()
                .left(px(at.0))
                .top(px(at.1))
                .min_w(px(30.0))
                .cursor(CursorStyle::IBeam)
                .px(px(4.0))
                .py(px(2.0))
                .rounded(px(3.0))
                .bg(fill)
                .border_1()
                .border_color(gui_theme::color(p.accent))
                .text_size(px(font))
                .text_color(gui_theme::color(*color))
                .font_family(gui_theme::FONT)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(format!("{text}▏"))
                .into_any_element(),
        )
    }

    fn dim_layer(&self) -> Vec<AnyElement> {
        let (w, h) = (self.win_w, self.win_h);
        let mut out = Vec::new();
        let mut push = |x: f32, y: f32, rw: f32, rh: f32, alpha: u8| {
            if rw > 0.5 && rh > 0.5 {
                out.push(
                    div()
                        .absolute()
                        .left(px(x))
                        .top(px(y))
                        .w(px(rw))
                        .h(px(rh))
                        .bg(gui_theme::black_alpha(alpha))
                        .into_any_element(),
                );
            }
        };

        match self.sel {
            Some(sel) => {
                push(0.0, 0.0, w, sel.y, 64);
                push(0.0, sel.bottom(), w, h - sel.bottom(), 64);
                push(0.0, sel.y, sel.x, sel.h, 64);
                push(sel.right(), sel.y, w - sel.right(), sel.h, 64);
            }
            None => push(0.0, 0.0, w, h, 52),
        }
        out
    }

    fn size_tag(&self, sel: RectF) -> AnyElement {
        let p = theme::palette();
        let text = format!(
            "{} × {}",
            (sel.w * self.scale).round().max(1.0),
            (sel.h * self.scale).round().max(1.0)
        );
        let mut y = sel.y - 26.0;
        if y < 4.0 {
            y = sel.y + 6.0;
        }
        div()
            .absolute()
            .left(px(sel.x))
            .top(px(y))
            .px(px(5.0))
            .py(px(2.0))
            .rounded(px(4.0))
            .bg(gui_theme::color(p.card))
            .border_1()
            .border_color(gui_theme::color(p.line))
            .text_size(px(12.5))
            .text_color(gui_theme::color(p.text))
            .child(text)
            .into_any_element()
    }

    fn selection_layer(&self) -> Vec<AnyElement> {
        let blue = selection_blue();
        let mut out = Vec::new();

        if let Some(sel) = self.sel {
            out.push(
                div()
                    .absolute()
                    .left(px(sel.x))
                    .top(px(sel.y))
                    .w(px(sel.w.max(0.0)))
                    .h(px(sel.h.max(0.0)))
                    .border_1()
                    .border_color(blue)
                    .into_any_element(),
            );
            for (hx, hy) in handle_points(sel) {
                out.push(
                    div()
                        .absolute()
                        .left(px(hx - 3.5))
                        .top(px(hy - 3.5))
                        .size(px(7.0))
                        .rounded(px(1.0))
                        .bg(gpui::white())
                        .border_1()
                        .border_color(blue)
                        .into_any_element(),
                );
            }
            out.push(self.size_tag(sel));
        } else if let Some(hover) = self.hover {
            out.push(
                div()
                    .absolute()
                    .left(px(hover.x))
                    .top(px(hover.y))
                    .w(px(hover.w.max(0.0)))
                    .h(px(hover.h.max(0.0)))
                    .border_1()
                    .border_color(selection_blue())
                    .into_any_element(),
            );
            out.push(self.size_tag(hover));
        }

        out
    }

    fn hint(&self) -> Option<AnyElement> {
        if self.sel.is_some() || !matches!(self.drag, Drag::None) {
            return None;
        }
        Some(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(42.0))
                .flex()
                .justify_center()
                .child(
                    div()
                        .px(px(10.0))
                        .py(px(5.0))
                        .rounded(px(5.0))
                        .bg(gpui::rgba(0x0000_00B0))
                        .text_size(px(12.0))
                        .text_color(gpui::white())
                        .child(tr(strings::DRAG_A_REGION_CLICK_A_WINDOW_RIGHT_CLICK_OR_ESC)),
                )
                .into_any_element(),
        )
    }

    fn toolbar_width() -> f32 {
        let tools = 7.0 * TOOL_W;
        let dividers = 3.0 * DIVIDER_W;
        let widths = 3.0 * WIDTH_W;
        let swatches = 6.0 * SWATCH_SLOT;
        let actions = 4.0 * ACTION_W;
        let items = 7.0 + 3.0 + 3.0 + 6.0 + 4.0;
        // 左右边框 1px 也占布局宽度。
        PAD_X * 2.0 + 2.0 + tools + dividers + widths + swatches + actions + (items - 1.0) * GAP
    }

    fn toolbar_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // 拖动选区时先收起工具栏，避免鼠标移到覆盖层上方时丢失拖动事件。
        let sel = self.sel.filter(|_| matches!(self.drag, Drag::None))?;

        let toolbar_w = Self::toolbar_width();
        let above = self.toolbar_above;
        let mut y = if above {
            sel.y - TOOLBAR_GAP - TOOLBAR_H
        } else {
            sel.bottom() + TOOLBAR_GAP
        };
        y = y
            .max(4.0)
            .min((self.win_h - TOOLBAR_H - 4.0).max(4.0));
        let x = (sel.center_x() - toolbar_w / 2.0)
            .max(8.0)
            .min((self.win_w - toolbar_w - 8.0).max(8.0));

        let toolbar = self.toolbar(cx);
        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(toolbar_w))
                .flex()
                .flex_row()
                .items_center()
                .gap(px(GAP))
                .px(px(PAD_X))
                .py(px(6.0))
                .rounded(px(9.0))
                .bg(gui_theme::color(theme::palette().card))
                .border_1()
                .border_color(gui_theme::color(theme::palette().line))
                .shadow_lg()
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(toolbar)
                .into_any_element(),
        )
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let mut row = div().flex().flex_row().items_center().gap(px(GAP));

        for tool in Tool::all() {
            row = row.child(self.tool_button(tool, cx));
        }
        row = row.child(toolbar_divider());
        for width in WIDTHS {
            let label = if width < 3.0 {
                tr(strings::S)
            } else if width < 6.0 {
                tr(strings::M)
            } else {
                tr(strings::L)
            };
            row = row.child(self.width_button(label, width, cx));
        }
        row = row.child(toolbar_divider());
        for (index, color) in PALETTE.iter().enumerate() {
            row = row.child(self.swatch(index, gui_theme::color(*color).into(), cx));
        }
        row = row.child(toolbar_divider());
        row.child(action_button(tr(strings::UNDO), false, cx.listener(
            |this, _: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.undo(cx);
            },
        )))
        .child(action_button(tr(strings::COPY), true, cx.listener(
            |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.export(Export::Copy, window, cx);
            },
        )))
        .child(action_button(tr(strings::SAVE), false, cx.listener(
            |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.export(Export::Save, window, cx);
            },
        )))
        .child(action_button(tr(strings::CANCEL), false, cx.listener(
            |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.close(window, cx);
            },
        )))
    }

    fn tool_button(&self, tool: Tool, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = theme::palette();
        let active = self.tool == tool;
        let icon_color: Hsla = if active {
            gpui::white()
        } else {
            gui_theme::color(p.text_weak).into()
        };
        div()
            .id(gpui::SharedString::from(format!("gpui-tool-{:?}", tool)))
            .w(px(TOOL_W))
            .h(px(28.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .when(active, |d| d.bg(gui_theme::color(p.accent)))
            .hover(move |s| s.bg(gui_theme::color(p.widget_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    if this.text_idx.is_some() {
                        this.commit_text(cx);
                    }
                    this.tool = tool;
                    cx.notify();
                }),
            )
            .child(tool_icon(tool, icon_color))
    }

    fn width_button(&self, label: &'static str, width: f32, cx: &mut Context<Self>) -> Stateful<Div> {
        let p = theme::palette();
        let active = (self.width - width).abs() < 0.01;
        div()
            .id(gpui::SharedString::from(format!("gpui-width-{width}")))
            .w(px(WIDTH_W))
            .h(px(28.0))
            .rounded(px(6.0))
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(12.0))
            .cursor_pointer()
            .when(active, |d| {
                d.bg(gui_theme::color(p.accent_soft))
                    .border_1()
                    .border_color(gui_theme::color(p.accent))
                    .text_color(gui_theme::color(p.accent))
            })
            .when(!active, |d| {
                d.text_color(gui_theme::color(p.text_weak))
                    .hover(move |s| s.bg(gui_theme::color(p.widget_hover)))
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.width = width;
                    cx.notify();
                }),
            )
            .child(label)
    }

    fn swatch(
        &self,
        index: usize,
        color: Hsla,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let p = theme::palette();
        let selected = self.color == index;
        let outline = if selected {
            gui_theme::color(p.accent)
        } else {
            gui_theme::black_alpha(28)
        };
        div()
            .id(gpui::SharedString::from(format!("gpui-swatch-{index}")))
            .w(px(SWATCH_SLOT))
            .h(px(SWATCH_SLOT))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(7.0))
            .cursor_pointer()
            .when(selected, |d| {
                d.border_2().border_color(gui_theme::color(p.accent))
            })
            .hover(move |s| s.bg(gui_theme::color(p.widget_hover)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _window, cx| {
                    cx.stop_propagation();
                    this.color = index;
                    cx.notify();
                }),
            )
            .child(
                div()
                    .size(px(18.0))
                    .rounded(px(5.0))
                    .bg(color)
                    .border_1()
                    .border_color(outline),
            )
    }
}

impl Panel {
    /// 截图入口：F1 → 覆盖层；F2 → 直接整屏复制。
    pub(super) fn start_capture(&mut self, full: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);

        // 先把面板从桌面合成里藏起来，避免冻结画面里带上自己。
        let panel_hwnd = crate::platform::win::find_by_title(crate::app::panel_title());
        if let Some(hwnd) = panel_hwnd {
            crate::platform::win::cloak_hwnd(hwnd, true);
        }
        std::thread::sleep(Duration::from_millis(80));

        let monitor = capture::monitor_at_cursor();
        let hover_phys = if full {
            None
        } else {
            capture::window_rect_at_cursor()
        };
        let frame = capture::capture(monitor);

        if full {
            if let Some(hwnd) = panel_hwnd {
                crate::platform::win::cloak_hwnd(hwnd, false);
            }
            window.activate_window();
            match frame {
                Some(frame) => self.copy_full_frame(frame, cx),
                None => {
                    self.capturing_done();
                    self.status = tr(strings::CAPTURE_FAILED_CANNOT_READ_THE_SCREEN).to_owned();
                    cx.notify();
                }
            }
            return;
        }

        let Some(frame) = frame else {
            if let Some(hwnd) = panel_hwnd {
                crate::platform::win::cloak_hwnd(hwnd, false);
            }
            window.activate_window();
            self.capturing_done();
            self.status = tr(strings::CAPTURE_FAILED_CANNOT_READ_THE_SCREEN).to_owned();
            cx.notify();
            return;
        };

        let scale = capture::monitor_scale(monitor).max(0.5);
        let win_w = frame.w as f32 / scale;
        let win_h = frame.h as f32 / scale;
        let hover = hover_phys
            .map(|h| {
                let x = (h.x - monitor.x) as f32 / scale;
                let y = (h.y - monitor.y) as f32 / scale;
                RectF::new(x, y, h.w as f32 / scale, h.h as f32 / scale).clamped(win_w, win_h)
            })
            .filter(|r| r.w > 8.0 && r.h > 8.0);

        let display = cx
            .displays()
            .into_iter()
            .find(|display| {
                let b = display.bounds();
                let cx0 = f32::from(b.origin.x) + f32::from(b.size.width) / 2.0;
                let cy0 = f32::from(b.origin.y) + f32::from(b.size.height) / 2.0;
                let mx = (monitor.x + monitor.w / 2) as f32 / scale;
                let my = (monitor.y + monitor.h / 2) as f32 / scale;
                (cx0 - mx).abs() < 2.0 && (cy0 - my).abs() < 2.0
            })
            .or_else(|| cx.primary_display());

        let bounds = display
            .as_ref()
            .map(|display| display.bounds())
            .unwrap_or_else(|| Bounds::new(point(px(0.0), px(0.0)), size(px(win_w), px(win_h))));

        let options = gpui::WindowOptions {
            window_bounds: Some(gpui::WindowBounds::Windowed(bounds)),
            titlebar: Some(gpui::TitlebarOptions {
                appears_transparent: true,
                ..Default::default()
            }),
            focus: true,
            show: true,
            kind: gpui::WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            display_id: display.as_ref().map(|display| display.id()),
            app_id: Some("rustshot".to_owned()),
            ..Default::default()
        };

        let init = OverlayInit {
            frame: Arc::new(frame),
            scale,
            hover,
            panel: cx.weak_entity(),
            panel_window: window.window_handle(),
            panel_hwnd,
            busy: self.busy.clone(),
            save_dir: self.save_dir.clone(),
            auto_save: self.auto_save,
        };

        let opened = cx.open_window(options, move |window, cx| {
            let overlay = cx.new(|cx| Overlay::new(init, cx));
            let focus = overlay.read(cx).focus_handle.clone();
            window.focus(&focus);
            overlay
        });

        if opened.is_err() {
            crate::platform::util::log("gpui: failed to open the capture overlay window");
            if let Some(hwnd) = panel_hwnd {
                crate::platform::win::cloak_hwnd(hwnd, false);
            }
            window.activate_window();
            self.capturing_done();
            self.status = tr(strings::COULD_NOT_CREATE_THE_CAPTURE_OVERLAY_TRY_AGAIN).to_owned();
            cx.notify();
        }
    }

    fn copy_full_frame(&mut self, frame: Frame, cx: &mut Context<Self>) {
        let dir = self.save_dir.clone();
        let auto_save = self.auto_save;
        let (tx, rx) = std::sync::mpsc::channel::<String>();
        self.status = tr(strings::COPYING_THE_IMAGE).to_owned();

        std::thread::Builder::new()
            .name("rustshot-gpui-capture".into())
            .spawn(move || {
                let rect = PhysRect::new(0, 0, frame.w as i32, frame.h as i32);
                let img = crate::capture::shapes::render(&frame, rect, &[]);
                let msg = crate::app::files::copy_and_save(&img, &dir, auto_save);
                let _ = tx.send(msg);
            })
            .ok();

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                match rx.try_recv() {
                    Ok(msg) => {
                        let _ = this.update(cx, |this, cx| {
                            this.capturing_done();
                            this.status = msg;
                            cx.notify();
                        });
                        break;
                    }
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => {
                        let _ = this.update(cx, |this, cx| {
                            this.capturing_done();
                            cx.notify();
                        });
                        break;
                    }
                }
            }
        })
        .detach();
        cx.notify();
    }

    fn capturing_done(&mut self) {
        self.busy.set(false);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.busy.set(false);
        if let Some(hwnd) = self.panel_hwnd {
            crate::platform::win::cloak_hwnd(hwnd, false);
        }
    }
}

impl Focusable for Overlay {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for Overlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();

        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .cursor(CursorStyle::Crosshair)
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.on_mouse_down(event, window, cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _: &MouseDownEvent, window, cx| {
                    this.close(window, cx);
                }),
            )
            .on_mouse_move(
                cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                    this.on_mouse_move(event, window, cx);
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, event: &MouseUpEvent, window, cx| {
                    this.on_mouse_up(event, window, cx);
                }),
            )
            .bg(gui_theme::color(p.bg))
            .text_color(gui_theme::color(p.text))
            .text_size(px(12.5))
            .font_family(gui_theme::FONT);

        let mut root = root.child(
            img(self.image.clone())
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .object_fit(ObjectFit::Fill),
        );
        root = root.children(self.dim_layer());
        root = root.children(self.preview_layer());
        root = root.children(self.selection_layer());
        root = root.children(self.hint());
        root = root.children(self.toolbar_layer(cx));
        root = root.children(self.text_editor());
        root
    }
}

// ---------------------------------------------------------------- 工具栏零件

fn toolbar_divider() -> AnyElement {
    let p = theme::palette();
    div()
        .w(px(DIVIDER_W))
        .h(px(22.0))
        .flex()
        .items_center()
        .justify_center()
        .child(div().w(px(1.0)).h_full().bg(gui_theme::color(p.line)))
        .into_any_element()
}

fn action_button(
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let p = theme::palette();
    let hover = gui_theme::color(p.widget_hover);
    div()
        .w(px(ACTION_W))
        .h(px(28.0))
        .rounded(px(6.0))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(12.0))
        .cursor_pointer()
        .when(primary, |d| {
            d.bg(gui_theme::color(p.accent)).text_color(gpui::white())
        })
        .when(!primary, |d| {
            d.bg(gui_theme::color(p.widget))
                .border_1()
                .border_color(gui_theme::color(p.line))
                .hover(move |s| s.bg(hover))
        })
        .on_mouse_down(MouseButton::Left, on_click)
        .child(label)
        .into_any_element()
}

fn tool_icon(tool: Tool, color: Hsla) -> AnyElement {
    match tool {
        Tool::Text => div()
            .text_size(px(15.0))
            .text_color(color)
            .child("T")
            .into_any_element(),
        Tool::Number => div()
            .size(px(14.0))
            .rounded(px(7.0))
            .border_1()
            .border_color(color)
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(10.0))
            .text_color(color)
            .child("1")
            .into_any_element(),
        _ => canvas(
            |bounds, _window, _cx| bounds,
            move |_bounds, bounds, window, _cx| draw_tool_icon(window, bounds, tool, color),
        )
        .w(px(TOOL_W))
        .h(px(28.0))
        .into_any_element(),
    }
}

fn draw_tool_icon(window: &mut Window, bounds: Bounds<Pixels>, tool: Tool, color: Hsla) {
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let cx = ox + f32::from(bounds.size.width) / 2.0;
    let cy = oy + f32::from(bounds.size.height) / 2.0;
    let half = 7.0;
    let sw = 1.6;

    match tool {
        Tool::Select => {
            line(window, cx - half, cy, cx + half, cy, sw, color);
            line(window, cx, cy - half, cx, cy + half, sw, color);
            arrow_head(window, cx - half, cy, -1.0, 0.0, 4.0, sw, color);
            arrow_head(window, cx + half, cy, 1.0, 0.0, 4.0, sw, color);
            arrow_head(window, cx, cy - half, 0.0, -1.0, 4.0, sw, color);
            arrow_head(window, cx, cy + half, 0.0, 1.0, 4.0, sw, color);
        }
        Tool::Rect => stroke_rect(window, cx - 7.0, cy - 5.5, 14.0, 11.0, 1.5, sw, color),
        Tool::Arrow => {
            line(window, cx - 6.0, cy + 6.0, cx + 6.0, cy - 6.0, sw, color);
            arrow_head(window, cx + 6.0, cy - 6.0, 12.0, -12.0, 5.5, sw, color);
        }
        Tool::Pen => {
            let tip = (cx - 6.0, cy + 6.0);
            let top = (cx + 5.0, cy - 5.0);
            let (dx, dy) = (top.0 - tip.0, top.1 - tip.1);
            let len = (dx * dx + dy * dy).sqrt().max(0.001);
            let (ux, uy) = (dx / len, dy / len);
            let (nx, ny) = (-uy, ux);
            let base = (tip.0 + ux * 4.5, tip.1 + uy * 4.5);
            fill_polygon(
                window,
                &[
                    tip,
                    (base.0 + nx * 1.6, base.1 + ny * 1.6),
                    (base.0 - nx * 1.6, base.1 - ny * 1.6),
                ],
                color,
            );
            line(window, base.0, base.1, top.0, top.1, 2.4, color);
        }
        Tool::Mosaic => {
            let cell = 4.2;
            let gap = 0.9;
            let total = 3.0 * cell + 2.0 * gap;
            let ox0 = cx - total * 0.5;
            let oy0 = cy - total * 0.5;
            for gy in 0..3 {
                for gx in 0..3 {
                    if (gx + gy) % 2 != 0 {
                        continue;
                    }
                    fill_rect(
                        window,
                        ox0 + gx as f32 * (cell + gap),
                        oy0 + gy as f32 * (cell + gap),
                        cell,
                        cell,
                        0.5,
                        color,
                    );
                }
            }
        }
        Tool::Number => stroke_circle(window, cx, cy, 7.0, sw, color),
        Tool::Text => {}
    }
}

fn arrow_head(
    window: &mut Window,
    x: f32,
    y: f32,
    dx: f32,
    dy: f32,
    size: f32,
    stroke: f32,
    color: Hsla,
) {
    let len = (dx * dx + dy * dy).sqrt().max(0.001);
    let (ux, uy) = (dx / len, dy / len);
    let (bx, by) = (x - ux * size, y - uy * size);
    let (nx, ny) = (-uy * size * 0.6, ux * size * 0.6);
    line(window, x, y, bx + nx, by + ny, stroke, color);
    line(window, x, y, bx - nx, by - ny, stroke, color);
}

// ---------------------------------------------------------------- 低层绘制

fn line(window: &mut Window, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: Hsla) {
    let mut builder = PathBuilder::stroke(px(width));
    builder.move_to(point(px(x0), px(y0)));
    builder.line_to(point(px(x1), px(y1)));
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn fill_polygon(window: &mut Window, points: &[(f32, f32)], color: Hsla) {
    let mut builder = PathBuilder::fill();
    builder.add_polygon(
        &points
            .iter()
            .map(|(x, y)| point(px(*x), px(*y)))
            .collect::<Vec<_>>(),
        true,
    );
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn stroke_circle(window: &mut Window, cx: f32, cy: f32, radius: f32, width: f32, color: Hsla) {
    let mut builder = PathBuilder::stroke(px(width));
    let steps = 40;
    for i in 0..steps {
        let a = i as f32 / steps as f32 * std::f32::consts::TAU;
        let x = cx + radius * a.cos();
        let y = cy + radius * a.sin();
        if i == 0 {
            builder.move_to(point(px(x), px(y)));
        } else {
            builder.line_to(point(px(x), px(y)));
        }
    }
    builder.close();
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

fn fill_rect(
    window: &mut Window,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    color: Hsla,
) {
    window.paint_quad(PaintQuad {
        bounds: Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        corner_radii: gpui::Corners::all(px(radius)),
        background: color.into(),
        border_widths: Edges::all(px(0.0)),
        border_color: gpui::transparent_black(),
        border_style: BorderStyle::Solid,
    });
}

#[allow(clippy::too_many_arguments)]
fn stroke_rect(
    window: &mut Window,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    width: f32,
    color: Hsla,
) {
    window.paint_quad(PaintQuad {
        bounds: Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
        corner_radii: gpui::Corners::all(px(radius)),
        background: gpui::transparent_black().into(),
        border_widths: Edges::all(px(width)),
        border_color: color,
        border_style: BorderStyle::Solid,
    });
}