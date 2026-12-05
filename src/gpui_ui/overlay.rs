use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::TryRecvError;
use std::time::Duration;

use gpui::prelude::*;
use gpui::{
    AnyElement, AnyWindowHandle, App, BorderStyle, Bounds, Context, CursorStyle, Div, Edges,
    ElementInputHandler, EntityInputHandler, FocusHandle, Focusable, FontWeight, Hsla, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, PaintQuad, PathBuilder,
    Pixels, Render, RenderImage, ScrollDelta, Stateful, StyledImage, UTF16Selection, Window,
    canvas, div, img, point, px, size,
};
use unicode_segmentation::UnicodeSegmentation;

use crate::capture::shapes::{self, Col, Px, Shape};
use crate::capture::{self, Frame, PhysRect};
use crate::capture::{Export, PALETTE, Tool, WIDTHS};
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
const TOOLBAR_H: f32 = 42.0;
const TOOLBAR_GAP: f32 = 10.0;
const MOSAIC_CELL: f32 = 9.0;

const EDITOR_W: f32 = 220.0;
const EDITOR_PAD_X: f32 = 4.0;
const EDITOR_PAD_Y: f32 = 2.0;
/// 长文本编辑框最多占用的高度，超出后内部滚动。
const EDITOR_MAX_H: f32 = 320.0;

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

    fn clamped(&self, max_w: f32, max_h: f32) -> Self {
        let w = self.w.min(max_w);
        let h = self.h.min(max_h);
        let x = self.x.max(0.0).min(max_w - w);
        let y = self.y.max(0.0).min(max_h - h);
        Self::new(x, y, w, h)
    }
}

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
    busy: std::rc::Rc<std::cell::Cell<bool>>,
    save_dir: PathBuf,
    auto_save: bool,
    full_sel: bool,
}

/// 选区内的标注预览。绘制时按选区尺寸渲染；移动/缩放选区时标注不变，
/// 直接复用整屏合成图并裁切，避免每次鼠标移动都重跑 `shapes::render`。
enum Preview {
    Region {
        rect: RectF,
        image: Arc<RenderImage>,
    },
    FullFrame {
        rect: RectF,
        image: Arc<RenderImage>,
    },
}

pub(super) struct Overlay {
    frame: Arc<Frame>,
    scale: f32,
    win_w: f32,
    win_h: f32,
    image: Arc<RenderImage>,
    /// 整屏截图的低分辨率模糊版本，用作工具栏玻璃的模糊底。
    backdrop: Arc<RenderImage>,

    panel: gpui::WeakEntity<Panel>,
    panel_window: AnyWindowHandle,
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

    shapes: Vec<Shape>,
    preview: Option<Preview>,
    /// 整屏标注合成缓存，只在移动/缩放选区期间使用。
    composite: Option<Arc<RenderImage>>,
    mosaic_seen: HashSet<(i32, i32)>,
    counter: u32,
    text_idx: Option<usize>,
    text_cursor: usize,
    text_anchor: Option<usize>,
    /// 输入法组合中的字符范围（字符下标），用于下划线显示与替换。
    ime_marked: Option<(usize, usize)>,
    /// 长文本编辑框内部的纵向滚动偏移（逻辑像素）。
    editor_scroll: f32,
    /// 光标停在软折行点时，显示在上一行行尾还是下一行行首。
    caret_wrap_end: bool,
    mouse: Option<(f32, f32)>,

    focus_handle: FocusHandle,
}

fn render_image(mut rgba: image::RgbaImage) -> Arc<RenderImage> {
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]))
}

/// 缩小 + 两次盒式模糊，得到工具条后面「毛玻璃」的底图。
/// 缩小后再模糊，用很小的代价就能得到大半径的模糊效果。
fn blurred_backdrop(rgba: &image::RgbaImage) -> Arc<RenderImage> {
    let (w, h) = rgba.dimensions();
    let small_w = (w / 10).clamp(24, 480);
    let small_h = ((h as f32 * small_w as f32 / w as f32).round() as u32).max(16);
    let mut small = image::imageops::resize(
        rgba,
        small_w,
        small_h,
        image::imageops::FilterType::Triangle,
    );
    box_blur(&mut small, 4);
    render_image(small)
}

fn box_blur(img: &mut image::RgbaImage, radius: i32) {
    let (w, h) = img.dimensions();
    if radius <= 0 || w == 0 || h == 0 {
        return;
    }
    let mut tmp = img.clone();
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for dx in -radius..=radius {
                let sx = (x as i32 + dx).clamp(0, w as i32 - 1) as u32;
                let p = img.get_pixel(sx, y);
                for c in 0..4 {
                    acc[c] += p[c] as u32;
                }
                n += 1;
            }
            tmp.put_pixel(
                x,
                y,
                image::Rgba([
                    (acc[0] / n) as u8,
                    (acc[1] / n) as u8,
                    (acc[2] / n) as u8,
                    (acc[3] / n) as u8,
                ]),
            );
        }
    }
    for y in 0..h {
        for x in 0..w {
            let mut acc = [0u32; 4];
            let mut n = 0u32;
            for dy in -radius..=radius {
                let sy = (y as i32 + dy).clamp(0, h as i32 - 1) as u32;
                let p = tmp.get_pixel(x, sy);
                for c in 0..4 {
                    acc[c] += p[c] as u32;
                }
                n += 1;
            }
            img.put_pixel(
                x,
                y,
                image::Rgba([
                    (acc[0] / n) as u8,
                    (acc[1] / n) as u8,
                    (acc[2] / n) as u8,
                    (acc[3] / n) as u8,
                ]),
            );
        }
    }
}

/// 文本按字符（而非字节）编辑，插入/删除前先换算成 UTF-8 字节偏移。
fn byte_of_char(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map(|(byte, _)| byte)
        .unwrap_or(text.len())
}

fn text_len(shape: &Shape) -> usize {
    match shape {
        Shape::Text { text, .. } => text.chars().count(),
        _ => 0,
    }
}

/// 单个字符的前进宽度。用 fontdue 的系统字体度量（与导出时 `shapes::render`
/// 使用同一份字体），比按 ASCII / 全角粗略估算更贴近实际排版。
fn glyph_width(ch: char, font: f32) -> f32 {
    if ch == '\n' {
        return 0.0;
    }
    let w = crate::config::fonts::raster()
        .map(|f| f.metrics(ch, font).advance_width)
        .unwrap_or(0.0);
    if w > 0.0 {
        w
    } else if ch.is_ascii() {
        font * 0.6
    } else {
        font
    }
}

/// 把字符序列按显式换行与编辑器宽度折成可视行，每行是 `[start, end)`
/// 的字符下标区间，不含换行符本身。
fn wrap_lines(chars: &[char], font: f32, wrap_w: f32) -> Vec<(usize, usize)> {
    wrap_lines_with(chars, wrap_w, |ch| glyph_width(ch, font))
}

fn wrap_lines_with(
    chars: &[char],
    wrap_w: f32,
    width: impl Fn(char) -> f32,
) -> Vec<(usize, usize)> {
    let mut lines = Vec::new();
    let mut start = 0usize;
    let mut x = 0.0f32;
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '\n' {
            lines.push((start, i));
            start = i + 1;
            x = 0.0;
            i += 1;
            continue;
        }
        let w = width(chars[i]);
        if x + w > wrap_w && i > start {
            let break_at = last_break(chars, start, i).unwrap_or(i);
            lines.push((start, break_at));
            x = chars[break_at..i].iter().map(|ch| width(*ch)).sum();
            start = break_at;
            continue;
        }
        x += w;
        i += 1;
    }
    lines.push((start, chars.len()));
    lines
}

/// `[start, end)` 里最后一个适合断行的位置：断在空格、连字符或 CJK 字符之后。
fn last_break(chars: &[char], start: usize, end: usize) -> Option<usize> {
    let mut best = None;
    for i in (start + 1)..=end {
        let prev = chars[i - 1];
        if prev == ' ' || prev == '\t' || prev == '-' || !prev.is_ascii() {
            best = Some(i);
        }
    }
    best
}

/// 字符下标落在第几个可视行、行内第几列。
fn line_of_char(lines: &[(usize, usize)], char_idx: usize) -> (usize, usize) {
    line_of_char_pref(lines, char_idx, false)
}

/// 同 [`line_of_char`]，但软折行点（上一行行尾同时是下一行行首）可以按
/// 光标亲和方向选择显示在上一行行尾还是下一行行首。
fn line_of_char_pref(
    lines: &[(usize, usize)],
    char_idx: usize,
    prefer_prev_end: bool,
) -> (usize, usize) {
    for (li, &(start, end)) in lines.iter().enumerate() {
        if char_idx < start {
            continue;
        }
        if char_idx < end {
            return (li, char_idx - start);
        }
        if char_idx == end {
            if lines.get(li + 1).is_some_and(|next| next.0 == char_idx) {
                return if prefer_prev_end {
                    (li, end - start)
                } else {
                    (li + 1, 0)
                };
            }
            return (li, end - start);
        }
    }
    // 落在显式换行符本身（上一行 end 与下一行 start 之间的空洞）时归到下一行行首。
    if let Some(li) = lines.iter().position(|(start, _)| *start == char_idx) {
        return (li, 0);
    }
    let last = lines.len().saturating_sub(1);
    (last, lines[last].1.saturating_sub(lines[last].0))
}

/// 上下方向键的目标光标：切换到相邻可视行，尽量保留列位置；目标行
/// 较短时贴到行尾。
fn vertical_target(
    lines: &[(usize, usize)],
    cursor: usize,
    delta: isize,
    prefer_prev_end: bool,
) -> usize {
    let (li, col) = line_of_char_pref(lines, cursor, prefer_prev_end);
    let target = (li as isize + delta).clamp(0, lines.len() as isize - 1) as usize;
    let line = lines[target];
    line.0 + col.min(line.1 - line.0)
}

/// 一行内前 `col` 个字符的总宽度。
fn x_in_line(chars: &[char], line: (usize, usize), col: usize, font: f32) -> f32 {
    let end = (line.0 + col).min(line.1);
    chars[line.0..end]
        .iter()
        .map(|ch| glyph_width(*ch, font))
        .sum()
}

/// 一行内按横坐标定位字符下标（返回绝对字符下标）。
fn char_at_line(chars: &[char], line: (usize, usize), dx: f32, font: f32) -> usize {
    let mut x = 0.0;
    for (offset, ch) in chars[line.0..line.1].iter().enumerate() {
        let w = glyph_width(*ch, font);
        if dx < x + w * 0.5 {
            return line.0 + offset;
        }
        x += w;
    }
    line.1
}

/// 光标左侧的字符簇边界（组合字符、代理对整体移动）。
fn prev_grapheme(text: &str, cursor: usize) -> usize {
    let mut prev = 0;
    let mut chars = 0;
    for g in text.graphemes(true) {
        chars += g.chars().count();
        if chars >= cursor {
            return prev;
        }
        prev = chars;
    }
    prev
}

/// 光标右侧的字符簇边界。
fn next_grapheme(text: &str, cursor: usize) -> usize {
    let mut chars = 0;
    for g in text.graphemes(true) {
        chars += g.chars().count();
        if chars > cursor {
            return chars;
        }
    }
    chars
}

/// 平台输入法使用 UTF-16 下标，内部编辑使用字符下标，这里做双向换算。
fn char_to_utf16(text: &str, char_idx: usize) -> usize {
    text.chars()
        .take(char_idx)
        .map(char::len_utf16)
        .sum::<usize>()
}

fn utf16_to_char(text: &str, utf16_idx: usize) -> usize {
    let mut units = 0;
    for (i, ch) in text.chars().enumerate() {
        if units >= utf16_idx {
            return i;
        }
        units += ch.len_utf16();
    }
    text.chars().count()
}

/// 文本编辑框的排版结果：折行、行高、滚动范围与屏幕位置。
struct EditorMetrics {
    at: (f32, f32),
    font: f32,
    line_h: f32,
    lines: Vec<(usize, usize)>,
    content_h: f32,
    box_w: f32,
    box_h: f32,
    max_scroll: f32,
}

impl Overlay {
    fn new(init: OverlayInit, cx: &mut Context<Self>) -> Self {
        let rgba = image::RgbaImage::from_raw(init.frame.w, init.frame.h, init.frame.rgba.clone())
            .unwrap_or_else(|| image::RgbaImage::new(init.frame.w.max(1), init.frame.h.max(1)));
        let backdrop = blurred_backdrop(&rgba);
        let image = render_image(rgba);
        let scale = init.scale.max(0.5);
        let win_w = init.frame.w as f32 / scale;
        let win_h = init.frame.h as f32 / scale;
        let sel = init.full_sel.then(|| RectF::new(0.0, 0.0, win_w, win_h));

        Self {
            win_w,
            win_h,
            frame: init.frame,
            scale,
            image,
            backdrop,
            panel: init.panel,
            panel_window: init.panel_window,
            busy: init.busy,
            save_dir: init.save_dir,
            auto_save: init.auto_save,
            sel,
            hover: init.hover,
            drag: Drag::None,
            toolbar_above: false,
            tool: Tool::Select,
            color: 0,
            width: WIDTHS[1],
            shapes: Vec::new(),
            preview: None,
            composite: None,
            mosaic_seen: HashSet::new(),
            counter: 0,
            text_idx: None,
            text_cursor: 0,
            text_anchor: None,
            ime_marked: None,
            editor_scroll: 0.0,
            caret_wrap_end: false,
            mouse: None,
            focus_handle: cx.focus_handle(),
        }
    }

    fn pos(event: &MouseDownEvent) -> (f32, f32) {
        (f32::from(event.position.x), f32::from(event.position.y))
    }

    fn pos_move(event: &MouseMoveEvent) -> (f32, f32) {
        (f32::from(event.position.x), f32::from(event.position.y))
    }

    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                    Tool::Select => {
                        self.drag = Drag::Move {
                            start: p,
                            sel0: sel,
                        }
                    }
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
        self.preview = None;
        self.toolbar_above = p.1 > self.win_h * 0.5;
        cx.notify();
    }

    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let p = Self::pos_move(event);
        let p = (p.0.clamp(0.0, self.win_w), p.1.clamp(0.0, self.win_h));
        self.mouse = Some(p);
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
                self.rebuild_preview();
                cx.notify();
                return;
            }
            Drag::None => {
                cx.notify();
                return;
            }
        }
        // 选区几何变化不影响标注内容：裁切缓存的整屏合成图即可。
        self.update_geometry_preview();
        cx.notify();
    }

    fn on_mouse_up(&mut self, _event: &MouseUpEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let settled = matches!(
            self.drag,
            Drag::Select { .. } | Drag::Move { .. } | Drag::Resize { .. }
        );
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
        if settled {
            // 拖动结束后释放整屏缓存，回到按选区尺寸渲染。
            self.composite = None;
        }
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
                if let Ok(index) = key.parse::<usize>()
                    && let Some(tool) = Tool::all().get(index.saturating_sub(1))
                {
                    self.tool = *tool;
                    cx.notify();
                }
            }
            _ => {}
        }
    }

    fn color(&self) -> Col {
        PALETTE[self.color.min(PALETTE.len() - 1)]
    }

    /// 与 egui 版一致：控制点显示缩放光标，选区上按工具显示移动/文本光标。
    fn cursor_style(&self) -> CursorStyle {
        let Some(p) = self.mouse else {
            return CursorStyle::Crosshair;
        };
        if let Some(sel) = self.sel {
            if let Some(handle) = hit_handle(sel, p, 8.0) {
                return match handle {
                    0 | 4 => CursorStyle::ResizeUpLeftDownRight,
                    2 | 6 => CursorStyle::ResizeUpRightDownLeft,
                    1 | 5 => CursorStyle::ResizeUpDown,
                    _ => CursorStyle::ResizeLeftRight,
                };
            }
            if sel.contains(p) {
                return match self.tool {
                    Tool::Select => CursorStyle::OpenHand,
                    Tool::Text => CursorStyle::IBeam,
                    _ => CursorStyle::Crosshair,
                };
            }
        }
        CursorStyle::Crosshair
    }

    fn to_phys(&self, p: (f32, f32)) -> Px {
        (p.0 * self.scale, p.1 * self.scale)
    }

    fn rebuild_preview(&mut self) {
        // 标注变化后整屏缓存失效。
        self.composite = None;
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
        self.preview = Some(Preview::Region {
            rect: sel,
            image: render_image(img),
        });
    }

    /// 选区移动/缩放时的预览：标注内容没变，只看整屏合成图在选区内的部分。
    /// 整屏合成图按需构建一次，后续鼠标移动不再触发 `shapes::render`。
    fn update_geometry_preview(&mut self) {
        let Some(sel) = self.sel else {
            self.preview = None;
            return;
        };
        if self.shapes.is_empty() || sel.w < 0.5 || sel.h < 0.5 {
            self.preview = None;
            return;
        }

        let image = match self.composite.clone() {
            Some(image) => image,
            None => {
                let full = PhysRect::new(0, 0, self.frame.w as i32, self.frame.h as i32);
                let image = render_image(shapes::render(&self.frame, full, &self.shapes));
                self.composite = Some(image.clone());
                image
            }
        };
        self.preview = Some(Preview::FullFrame { rect: sel, image });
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
        self.text_cursor = 0;
        self.text_anchor = None;
        self.ime_marked = None;
        self.editor_scroll = 0.0;
        self.caret_wrap_end = false;
        self.drag = Drag::None;
        self.rebuild_preview();
        cx.notify();
    }

    fn commit_text(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.text_idx.take() else {
            return;
        };
        self.text_cursor = 0;
        self.text_anchor = None;
        self.ime_marked = None;
        self.editor_scroll = 0.0;
        self.caret_wrap_end = false;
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
        self.text_cursor = 0;
        self.text_anchor = None;
        self.ime_marked = None;
        self.editor_scroll = 0.0;
        self.caret_wrap_end = false;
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
        let shift = event.keystroke.modifiers.shift;
        match key {
            "escape" => {
                self.cancel_text(cx);
                return;
            }
            "enter" if !shift => {
                self.commit_text(cx);
                return;
            }
            "enter" => self.insert_text(idx, "\n"),
            "backspace" => self.delete_before(idx),
            "delete" => self.delete_after(idx),
            "left" => {
                let text = match &self.shapes[idx] {
                    Shape::Text { text, .. } => text.clone(),
                    _ => return,
                };
                let to = prev_grapheme(&text, self.text_cursor);
                self.move_cursor(idx, to, shift);
            }
            "right" => {
                let text = match &self.shapes[idx] {
                    Shape::Text { text, .. } => text.clone(),
                    _ => return,
                };
                let to = next_grapheme(&text, self.text_cursor);
                self.move_cursor(idx, to, shift);
            }
            "up" => self.move_cursor_vertical(idx, -1, shift),
            "down" => self.move_cursor_vertical(idx, 1, shift),
            "home" => {
                let (start, _) = self.line_bounds(idx).unwrap_or((0, 0));
                self.move_cursor(idx, start, shift);
            }
            "end" => {
                let (_, end) = self.line_bounds(idx).unwrap_or((0, 0));
                self.move_cursor(idx, end, shift);
            }
            _ if control => match key {
                "a" => {
                    self.text_anchor = Some(0);
                    self.text_cursor = text_len(&self.shapes[idx]);
                }
                "home" => self.move_cursor(idx, 0, shift),
                "end" => {
                    let len = text_len(&self.shapes[idx]);
                    self.move_cursor(idx, len, shift);
                }
                "c" | "x" => {
                    if let Some(text) = self.selected_text(idx) {
                        cx.write_to_clipboard(gpui::ClipboardItem::new_string(text));
                        if key == "x" {
                            self.delete_selection(idx);
                        }
                    }
                }
                "v" => {
                    if let Some(text) = cx.read_from_clipboard().and_then(|item| item.text()) {
                        let filtered: String = text
                            .chars()
                            .filter(|ch| *ch == '\n' || !ch.is_control())
                            .collect();
                        self.insert_text(idx, &filtered);
                    }
                }
                _ => return,
            },
            // 普通字符与输入法文本由平台输入处理器（WM_CHAR / WM_IME_COMPOSITION）
            // 走 `EntityInputHandler`，这里不再用 key_char 插入，避免重复输入。
            _ => {}
        }
        self.caret_wrap_end = matches!(key, "left" | "up" | "end");
        self.ensure_editor_visible(self.text_cursor);
        self.rebuild_preview();
        cx.notify();
    }

    fn move_cursor(&mut self, idx: usize, to: usize, extend: bool) {
        if extend {
            self.text_anchor.get_or_insert(self.text_cursor);
        } else {
            self.text_anchor = None;
        }
        self.text_cursor = to.min(text_len(&self.shapes[idx]));
    }

    /// 当前选区的字符范围 `[start, end)`，没有选区时为 `None`。
    fn selection(&self, idx: usize) -> Option<(usize, usize)> {
        let anchor = self.text_anchor?;
        let len = text_len(&self.shapes[idx]);
        let cursor = self.text_cursor.min(len);
        let anchor = anchor.min(len);
        (anchor != cursor).then(|| (anchor.min(cursor), anchor.max(cursor)))
    }

    fn selected_text(&self, idx: usize) -> Option<String> {
        let (start, end) = self.selection(idx)?;
        let Shape::Text { text, .. } = self.shapes.get(idx)? else {
            return None;
        };
        Some(text.chars().skip(start).take(end - start).collect())
    }

    fn delete_selection(&mut self, idx: usize) -> bool {
        let Some((start, end)) = self.selection(idx) else {
            return false;
        };
        if let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) {
            let byte_start = byte_of_char(text, start);
            let byte_end = byte_of_char(text, end);
            text.replace_range(byte_start..byte_end, "");
        }
        self.text_cursor = start;
        self.text_anchor = None;
        self.ime_marked = None;
        true
    }

    fn insert_text(&mut self, idx: usize, inserted: &str) {
        self.delete_selection(idx);
        let cursor = self.text_cursor;
        if let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) {
            let byte = byte_of_char(text, cursor);
            text.insert_str(byte, inserted);
        }
        self.text_cursor = cursor + inserted.chars().count();
        self.text_anchor = None;
        self.ime_marked = None;
        self.caret_wrap_end = false;
    }

    fn delete_before(&mut self, idx: usize) {
        if self.delete_selection(idx) {
            return;
        }
        let cursor = self.text_cursor;
        if cursor == 0 {
            return;
        }
        let new_cursor;
        {
            let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) else {
                return;
            };
            new_cursor = prev_grapheme(text, cursor);
            let end = byte_of_char(text, cursor);
            let start = byte_of_char(text, new_cursor);
            text.replace_range(start..end, "");
        }
        self.text_cursor = new_cursor;
    }

    fn delete_after(&mut self, idx: usize) {
        if self.delete_selection(idx) {
            return;
        }
        let cursor = self.text_cursor;
        if let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) {
            let len = text.chars().count();
            if cursor >= len {
                return;
            }
            let start = byte_of_char(text, cursor);
            let end = byte_of_char(text, next_grapheme(text, cursor));
            text.replace_range(start..end, "");
        }
    }

    /// 编辑框的折行、行高、滚动范围与屏幕位置。点击定位、方向键、
    /// 输入法候选窗与渲染共用同一份排版结果。
    fn editor_metrics(&self) -> Option<EditorMetrics> {
        let idx = self.text_idx?;
        let Shape::Text {
            pos, text, size, ..
        } = self.shapes.get(idx)?
        else {
            return None;
        };
        let font = (size / self.scale).max(8.0);
        let text_x = pos.0 / self.scale;
        // 编辑器宽度不超过 220px；靠近选区右边缘时收窄到与导出时
        // `draw_text` 相同的折行宽度，保证提交前后排版一致。
        let sel_right = self.sel.map(|s| s.x + s.w).unwrap_or(self.win_w);
        let wrap_w = (EDITOR_W - 2.0 * EDITOR_PAD_X).min((sel_right - text_x).max(60.0));
        let box_w = wrap_w + 2.0 * EDITOR_PAD_X;
        let chars: Vec<char> = text.chars().collect();
        let lines = wrap_lines(&chars, font, wrap_w);
        let line_h = font * 1.25;
        let content_h = lines.len().max(1) as f32 * line_h + 2.0 * EDITOR_PAD_Y;
        let box_h = content_h.min(EDITOR_MAX_H);
        let max_scroll = (content_h - box_h).max(0.0);
        let x = (text_x - EDITOR_PAD_X)
            .min(self.win_w - box_w - 24.0)
            .max(4.0);
        let y = (pos.1 / self.scale - EDITOR_PAD_Y)
            .min(self.win_h - box_h - 4.0)
            .max(4.0);
        Some(EditorMetrics {
            at: (x, y),
            font,
            line_h,
            lines,
            content_h,
            box_w,
            box_h,
            max_scroll,
        })
    }

    /// 保证光标所在行在编辑框可视范围内；长文本随输入自动滚动。
    fn ensure_editor_visible(&mut self, cursor: usize) {
        let Some(m) = self.editor_metrics() else {
            return;
        };
        let (li, _) = line_of_char_pref(&m.lines, cursor, self.caret_wrap_end);
        let top = EDITOR_PAD_Y + li as f32 * m.line_h;
        let bottom = top + m.line_h;
        // 可视内容窗口是 [scroll, scroll + box_h - 2 * pad]。
        let min = top - EDITOR_PAD_Y;
        let max = bottom + EDITOR_PAD_Y - m.box_h;
        if self.editor_scroll < min {
            self.editor_scroll = min;
        }
        if self.editor_scroll > max {
            self.editor_scroll = max;
        }
        self.editor_scroll = self.editor_scroll.clamp(0.0, m.max_scroll);
    }

    /// 光标所在可视行的字符区间。
    fn line_bounds(&self, idx: usize) -> Option<(usize, usize)> {
        let m = self.editor_metrics()?;
        let len = text_len(self.shapes.get(idx)?);
        let (li, _) = line_of_char(&m.lines, self.text_cursor.min(len));
        Some(m.lines[li])
    }

    /// 上下方向键：在可视行之间移动，尽量保留列位置。
    fn move_cursor_vertical(&mut self, idx: usize, delta: isize, extend: bool) {
        let Some(m) = self.editor_metrics() else {
            return;
        };
        let len = text_len(&self.shapes[idx]);
        let cursor = self.text_cursor.min(len);
        let to = vertical_target(&m.lines, cursor, delta, self.caret_wrap_end);
        self.move_cursor(idx, to, extend);
    }

    /// 用平台输入（WM_CHAR / 输入法）替换编辑中的文本。
    /// `range_utf16` 为空时依次使用输入法组合范围、选区、光标。
    fn replace_editing(
        &mut self,
        range_utf16: Option<std::ops::Range<usize>>,
        new_text: &str,
        new_selected: Option<std::ops::Range<usize>>,
        mark: bool,
    ) {
        let Some(idx) = self.text_idx else {
            return;
        };
        let (start, end) = {
            let Some(Shape::Text { text, .. }) = self.shapes.get(idx) else {
                return;
            };
            match range_utf16 {
                Some(range) => (
                    utf16_to_char(text, range.start),
                    utf16_to_char(text, range.end),
                ),
                None => self
                    .ime_marked
                    .or_else(|| self.selection(idx))
                    .unwrap_or((self.text_cursor, self.text_cursor)),
            }
        };
        let inserted = new_text.chars().count();
        if let Some(Shape::Text { text, .. }) = self.shapes.get_mut(idx) {
            let byte_start = byte_of_char(text, start);
            let byte_end = byte_of_char(text, end);
            text.replace_range(byte_start..byte_end, new_text);
        }
        let caret = match new_selected {
            Some(range) => start + utf16_to_char(new_text, range.end),
            None => start + inserted,
        };
        self.text_cursor = caret.min(start + inserted);
        self.text_anchor = None;
        self.ime_marked = if mark && inserted > 0 {
            Some((start, start + inserted))
        } else {
            None
        };
        self.caret_wrap_end = false;
        self.ensure_editor_visible(self.text_cursor);
        self.rebuild_preview();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.busy.set(false);
        let restore = self
            .panel
            .update(cx, |panel, cx| {
                let restore = panel.after_capture();
                cx.notify();
                restore
            })
            .unwrap_or(false);
        if restore {
            let _ = self
                .panel_window
                .update(cx, |_, window, _| window.activate_window());
        }
        window.remove_window();
    }

    fn export(&mut self, action: Export, window: &mut Window, cx: &mut Context<Self>) {
        let sel = self
            .sel
            .unwrap_or_else(|| RectF::new(0.0, 0.0, self.win_w, self.win_h));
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

    fn preview_layer(&self) -> Option<AnyElement> {
        let (rect, image, full_frame) = match self.preview.as_ref()? {
            Preview::Region { rect, image } => (rect, image, false),
            Preview::FullFrame { rect, image } => (rect, image, true),
        };
        if !full_frame {
            return Some(
                img(image.clone())
                    .absolute()
                    .left(px(rect.x))
                    .top(px(rect.y))
                    .w(px(rect.w.max(0.0)))
                    .h(px(rect.h.max(0.0)))
                    .object_fit(ObjectFit::Fill)
                    .into_any_element(),
            );
        }

        // 整屏合成图按选区裁切：容器定位到选区，图片反向偏移。
        Some(
            div()
                .absolute()
                .left(px(rect.x))
                .top(px(rect.y))
                .w(px(rect.w.max(0.0)))
                .h(px(rect.h.max(0.0)))
                .overflow_hidden()
                .child(
                    img(image.clone())
                        .absolute()
                        .left(px(-rect.x))
                        .top(px(-rect.y))
                        .w(px(self.win_w))
                        .h(px(self.win_h))
                        .object_fit(ObjectFit::Fill),
                )
                .into_any_element(),
        )
    }

    /// 多行文字编辑框：显式换行与按宽度软折行、内部滚动、选区与
    /// 输入法组合下划线都画在同一份排版结果上。
    fn text_editor(&self, cx: &Context<Self>) -> Option<AnyElement> {
        let idx = self.text_idx?;
        let Some(Shape::Text { text, color, .. }) = self.shapes.get(idx) else {
            return None;
        };
        let m = self.editor_metrics()?;
        let lum = 0.299 * color.r() as f32 + 0.587 * color.g() as f32 + 0.114 * color.b() as f32;
        let fill = if lum > 150.0 {
            gpui::rgba(0x1F1F1FE6)
        } else {
            gpui::rgba(0xFFFFFFF0)
        };
        let p = theme::palette();
        let chars: Vec<char> = text.chars().collect();
        let cursor = self.text_cursor.min(chars.len());
        let scroll = self.editor_scroll;
        let font = m.font;
        let line_h = m.line_h;
        let lines = m.lines.clone();
        let at = m.at;
        let box_w = m.box_w;
        let box_h = m.box_h;
        let content_h = m.content_h;

        // 文字本体：每个可视行一个 div，整体按滚动偏移上移。
        let mut body = div()
            .absolute()
            .left(px(EDITOR_PAD_X))
            .top(px(EDITOR_PAD_Y - scroll))
            .w(px(box_w - 2.0 * EDITOR_PAD_X))
            .flex()
            .flex_col()
            .text_size(px(font))
            .line_height(px(line_h))
            .text_color(gui_theme::color(*color))
            .font_family(gui_theme::FONT);
        for &(start, end) in &lines {
            let line: String = chars[start..end].iter().collect();
            body = body.child(
                div()
                    .h(px(line_h))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .child(line),
            );
        }

        // 选区、输入法下划线与光标，画在文字上层。
        let selection = self.selection(idx);
        let ime = self.ime_marked;
        let blue = selection_blue();
        let accent: Hsla = gui_theme::color(p.accent).into();
        let text_color: Hsla = gui_theme::color(*color).into();
        let caret_wrap_end = self.caret_wrap_end;
        let overlay_lines = lines.clone();
        let overlay_chars = chars.clone();
        let overlay = canvas(
            |_, _, _| (),
            move |_bounds, _, window, _cx| {
                let mut quads = Vec::new();
                if let Some((sel_start, sel_end)) = selection {
                    for (li, &line) in overlay_lines.iter().enumerate() {
                        let start = sel_start.max(line.0);
                        let end = sel_end.min(line.1);
                        if start >= end {
                            continue;
                        }
                        let x0 =
                            EDITOR_PAD_X + x_in_line(&overlay_chars, line, start - line.0, font);
                        let x1 = EDITOR_PAD_X + x_in_line(&overlay_chars, line, end - line.0, font);
                        let y = EDITOR_PAD_Y + li as f32 * line_h;
                        quads.push((x0, y, (x1 - x0).max(1.0), line_h, blue.opacity(0.45)));
                    }
                }
                if selection.is_none()
                    && let Some((start, end)) = ime
                {
                    for (li, &line) in overlay_lines.iter().enumerate() {
                        let start = start.max(line.0);
                        let end = end.min(line.1);
                        if start >= end {
                            continue;
                        }
                        let x0 =
                            EDITOR_PAD_X + x_in_line(&overlay_chars, line, start - line.0, font);
                        let x1 = EDITOR_PAD_X + x_in_line(&overlay_chars, line, end - line.0, font);
                        let y = EDITOR_PAD_Y + li as f32 * line_h;
                        quads.push((x0, y + line_h - 2.0, (x1 - x0).max(1.0), 1.0, accent));
                    }
                }
                for (x, y, w, h, color) in quads {
                    window.paint_quad(PaintQuad {
                        bounds: Bounds::new(point(px(x), px(y)), size(px(w), px(h))),
                        corner_radii: gpui::Corners::default(),
                        background: color.into(),
                        border_widths: Edges::all(px(0.0)),
                        border_color: gpui::transparent_black(),
                        border_style: BorderStyle::Solid,
                    });
                }
            },
        )
        .absolute()
        .left_0()
        .top(px(-scroll))
        .w_full()
        .h(px(content_h));

        // 光标单独一层，画在文字上方。
        let caret = canvas(
            |_, _, _| (),
            move |_bounds, _, window, _cx| {
                let (li, col) = line_of_char_pref(&lines, cursor, caret_wrap_end);
                let line = lines[li];
                let x = EDITOR_PAD_X + x_in_line(&chars, line, col, font);
                let y = EDITOR_PAD_Y + li as f32 * line_h;
                window.paint_quad(PaintQuad {
                    bounds: Bounds::new(point(px(x), px(y + 1.0)), size(px(1.5), px(line_h - 2.0))),
                    corner_radii: gpui::Corners::default(),
                    background: text_color.into(),
                    border_widths: Edges::all(px(0.0)),
                    border_color: gpui::transparent_black(),
                    border_style: BorderStyle::Solid,
                });
            },
        )
        .absolute()
        .left_0()
        .top(px(-scroll))
        .w_full()
        .h(px(content_h));

        Some(
            div()
                .absolute()
                .left(px(at.0))
                .top(px(at.1))
                .w(px(box_w))
                .h(px(box_h))
                .cursor(CursorStyle::IBeam)
                .rounded(px(9.0))
                .bg(fill)
                .border_1()
                .border_color(gui_theme::accent_glass(0.7))
                .shadow(gui_theme::shadow_md())
                .overflow_hidden()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _window, cx| {
                        cx.stop_propagation();
                        let m = match this.editor_metrics() {
                            Some(m) => m,
                            None => return,
                        };
                        let chars: Vec<char> = match this.shapes.get(idx) {
                            Some(Shape::Text { text, .. }) => text.chars().collect(),
                            _ => return,
                        };
                        let local_y = f32::from(event.position.y) - m.at.1 + this.editor_scroll;
                        let li = ((local_y - EDITOR_PAD_Y) / m.line_h).floor().max(0.0) as usize;
                        let li = li.min(m.lines.len().saturating_sub(1));
                        let local_x = f32::from(event.position.x) - m.at.0;
                        let dx = local_x - EDITOR_PAD_X;
                        let cursor = char_at_line(&chars, m.lines[li], dx, m.font);
                        if event.modifiers.shift {
                            this.text_anchor.get_or_insert(this.text_cursor);
                        } else {
                            this.text_anchor = None;
                        }
                        let clicked_line = m.lines[li];
                        this.caret_wrap_end = cursor == clicked_line.1
                            && m.lines.get(li + 1).is_some_and(|next| next.0 == cursor);
                        this.text_cursor = cursor;
                        cx.notify();
                    }),
                )
                .on_scroll_wheel(cx.listener(
                    |this, event: &gpui::ScrollWheelEvent, _window, cx| {
                        cx.stop_propagation();
                        let delta = match event.delta {
                            ScrollDelta::Pixels(delta) => f32::from(delta.y),
                            ScrollDelta::Lines(delta) => delta.y * 20.0,
                        };
                        let max = this.editor_metrics().map(|m| m.max_scroll).unwrap_or(0.0);
                        this.editor_scroll = (this.editor_scroll + delta).clamp(0.0, max);
                        cx.notify();
                    },
                ))
                .child(overlay)
                .child(body)
                .child(caret)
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
            .px(px(8.0))
            .py(px(3.0))
            .rounded(px(8.0))
            .bg(gui_theme::overlay_tint())
            .border_1()
            .border_color(gui_theme::border())
            .shadow(gui_theme::shadow_sm())
            .text_size(px(12.0))
            .font_weight(FontWeight::MEDIUM)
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
                        .left(px(hx - 4.0))
                        .top(px(hy - 4.0))
                        .size(px(8.0))
                        .rounded_full()
                        .bg(gpui::white())
                        .border_1()
                        .border_color(blue)
                        .shadow(gui_theme::shadow_sm())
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
                        .px(px(14.0))
                        .py(px(6.0))
                        .rounded_full()
                        .bg(gui_theme::surface_strong())
                        .border_1()
                        .border_color(gui_theme::border())
                        .shadow(gui_theme::shadow_md())
                        .text_size(px(12.0))
                        .text_color(gui_theme::color(theme::palette().text))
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
        PAD_X * 2.0 + 2.0 + tools + dividers + widths + swatches + actions + (items - 1.0) * GAP
    }

    fn toolbar_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let sel = self.sel.filter(|_| matches!(self.drag, Drag::None))?;

        let toolbar_w = Self::toolbar_width();
        let above = self.toolbar_above;
        let mut y = if above {
            sel.y - TOOLBAR_GAP - TOOLBAR_H
        } else {
            sel.bottom() + TOOLBAR_GAP
        };
        y = y.max(4.0).min((self.win_h - TOOLBAR_H - 4.0).max(4.0));
        let x = (sel.center_x() - toolbar_w / 2.0)
            .max(8.0)
            .min((self.win_w - toolbar_w - 8.0).max(8.0));

        let toolbar = self.toolbar(cx);
        let backdrop = self.backdrop.clone();
        Some(
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .w(px(toolbar_w))
                .h(px(TOOLBAR_H))
                .rounded(px(10.0))
                .shadow(gui_theme::shadow_lg())
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(10.0))
                        .overflow_hidden()
                        .child(
                            img(backdrop)
                                .absolute()
                                .left(px(-x))
                                .top(px(-y))
                                .w(px(self.win_w))
                                .h(px(self.win_h))
                                .object_fit(ObjectFit::Fill),
                        )
                        .child(div().absolute().inset_0().bg(gui_theme::overlay_tint())),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(px(GAP))
                        .px(px(PAD_X))
                        .child(toolbar),
                )
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .rounded(px(10.0))
                        .border_1()
                        .border_color(gui_theme::border()),
                )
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
        row.child(action_button(
            tr(strings::UNDO),
            false,
            cx.listener(|this, _: &MouseDownEvent, _window, cx| {
                cx.stop_propagation();
                this.undo(cx);
            }),
        ))
        .child(action_button(
            tr(strings::COPY),
            true,
            cx.listener(|this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.export(Export::Copy, window, cx);
            }),
        ))
        .child(action_button(
            tr(strings::SAVE),
            false,
            cx.listener(|this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.export(Export::Save, window, cx);
            }),
        ))
        .child(action_button(
            tr(strings::CANCEL),
            false,
            cx.listener(|this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.close(window, cx);
            }),
        ))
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
            .when(active, |d| {
                d.bg(gui_theme::accent_fill())
                    .shadow(gui_theme::shadow_sm())
            })
            .hover(move |s| s.bg(gui_theme::surface_hover()))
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

    fn width_button(
        &self,
        label: &'static str,
        width: f32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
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
                d.bg(gui_theme::accent_glass(0.16))
                    .border_1()
                    .border_color(gui_theme::accent_glass(0.55))
                    .text_color(gui_theme::color(p.accent))
            })
            .when(!active, |d| {
                d.text_color(gui_theme::color(p.text_weak))
                    .hover(move |s| s.bg(gui_theme::surface_hover()))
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

    fn swatch(&self, index: usize, color: Hsla, cx: &mut Context<Self>) -> Stateful<Div> {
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
            .rounded(px(8.0))
            .cursor_pointer()
            .when(selected, |d| {
                d.bg(gui_theme::surface_hover())
                    .border_2()
                    .border_color(gui_theme::color(p.accent))
            })
            .hover(move |s| s.bg(gui_theme::surface_hover()))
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
    pub(super) fn start_capture(
        &mut self,
        direct_full: bool,
        overlay_full: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.busy.get() {
            return;
        }
        self.busy.set(true);

        if !self.hidden {
            self.restore_after_capture = true;
            self.hide_to_tray(window, cx);
        }

        let panel_hwnd = crate::platform::win::find_by_title(crate::app::panel_title());
        if let Some(hwnd) = panel_hwnd {
            crate::platform::win::cloak_hwnd(hwnd, true);
        }
        std::thread::sleep(Duration::from_millis(80));

        let monitor = capture::monitor_at_cursor();
        let hover_phys = if direct_full || overlay_full {
            None
        } else {
            capture::window_rect_at_cursor()
        };
        let frame = capture::capture(monitor);

        if direct_full {
            let restore = self.after_capture();
            if restore {
                window.activate_window();
            }
            match frame {
                Some(frame) => self.copy_full_frame(frame, cx),
                None => {
                    self.status = tr(strings::CAPTURE_FAILED_CANNOT_READ_THE_SCREEN).to_owned();
                    cx.notify();
                }
            }
            return;
        }

        let Some(frame) = frame else {
            let restore = self.after_capture();
            if restore {
                window.activate_window();
            }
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
            busy: self.busy.clone(),
            save_dir: self.save_dir.clone(),
            auto_save: self.auto_save,
            full_sel: overlay_full,
        };

        let opened = cx.open_window(options, move |window, cx| {
            let overlay = cx.new(|cx| Overlay::new(init, cx));
            let focus = overlay.read(cx).focus_handle.clone();
            window.focus(&focus);
            overlay
        });

        if opened.is_err() {
            crate::platform::util::log("gpui: failed to open the capture overlay window");
            let restore = self.after_capture();
            if restore {
                window.activate_window();
            }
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

    pub(super) fn capturing_done(&mut self) {
        self.busy.set(false);
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        self.busy.set(false);
    }
}

impl Focusable for Overlay {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

/// 让平台的 WM_CHAR 与输入法组合文本进入覆盖层文字工具。
impl EntityInputHandler for Overlay {
    fn text_for_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        adjusted_range: &mut Option<std::ops::Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let idx = self.text_idx?;
        let Shape::Text { text, .. } = self.shapes.get(idx)? else {
            return None;
        };
        let start = utf16_to_char(text, range_utf16.start);
        let end = utf16_to_char(text, range_utf16.end);
        *adjusted_range = Some(char_to_utf16(text, start)..char_to_utf16(text, end));
        Some(
            text.chars()
                .skip(start)
                .take(end.saturating_sub(start))
                .collect(),
        )
    }

    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let idx = self.text_idx?;
        let Shape::Text { text, .. } = self.shapes.get(idx)? else {
            return None;
        };
        let len = text.chars().count();
        let cursor = self.text_cursor.min(len);
        let anchor = self.text_anchor.unwrap_or(cursor).min(len);
        Some(UTF16Selection {
            range: char_to_utf16(text, anchor.min(cursor))..char_to_utf16(text, anchor.max(cursor)),
            reversed: cursor < anchor,
        })
    }

    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<std::ops::Range<usize>> {
        let (start, end) = self.ime_marked?;
        let idx = self.text_idx?;
        let Shape::Text { text, .. } = self.shapes.get(idx)? else {
            return None;
        };
        Some(char_to_utf16(text, start)..char_to_utf16(text, end))
    }

    fn unmark_text(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.ime_marked = None;
        cx.notify();
    }

    fn replace_text_in_range(
        &mut self,
        range_utf16: Option<std::ops::Range<usize>>,
        text: &str,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let filtered: String = text
            .chars()
            .filter(|ch| *ch == '\n' || !ch.is_control())
            .collect();
        self.replace_editing(range_utf16, &filtered, None, false);
        cx.notify();
    }

    fn replace_and_mark_text_in_range(
        &mut self,
        range_utf16: Option<std::ops::Range<usize>>,
        new_text: &str,
        new_selected_range: Option<std::ops::Range<usize>>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.replace_editing(range_utf16, new_text, new_selected_range, true);
        cx.notify();
    }

    fn bounds_for_range(
        &mut self,
        range_utf16: std::ops::Range<usize>,
        _element_bounds: Bounds<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<Pixels>> {
        let idx = self.text_idx?;
        let Shape::Text { text, .. } = self.shapes.get(idx)? else {
            return None;
        };
        let m = self.editor_metrics()?;
        let chars: Vec<char> = text.chars().collect();
        let start = utf16_to_char(text, range_utf16.start);
        let end = utf16_to_char(text, range_utf16.end);
        let (li, col) = line_of_char(&m.lines, start);
        let line = m.lines[li];
        let left = m.at.0 + EDITOR_PAD_X + x_in_line(&chars, line, col, m.font);
        let right =
            m.at.0 + EDITOR_PAD_X + x_in_line(&chars, line, line_of_char(&m.lines, end).1, m.font);
        let top = m.at.1 + EDITOR_PAD_Y + li as f32 * m.line_h - self.editor_scroll;
        Some(Bounds::from_corners(
            point(px(left), px(top)),
            point(px(right.max(left + 1.0)), px(top + m.line_h)),
        ))
    }

    fn character_index_for_point(
        &mut self,
        position: gpui::Point<Pixels>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let idx = self.text_idx?;
        let Shape::Text { text, .. } = self.shapes.get(idx)? else {
            return None;
        };
        let m = self.editor_metrics()?;
        let chars: Vec<char> = text.chars().collect();
        let local_y = f32::from(position.y) - m.at.1 + self.editor_scroll;
        let li = ((local_y - EDITOR_PAD_Y) / m.line_h).floor().max(0.0) as usize;
        let li = li.min(m.lines.len().saturating_sub(1));
        let dx = f32::from(position.x) - m.at.0 - EDITOR_PAD_X;
        Some(char_to_utf16(
            text,
            char_at_line(&chars, m.lines[li], dx, m.font),
        ))
    }
}

impl Render for Overlay {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::palette();

        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .cursor(self.cursor_style())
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
                    if this.text_idx.is_some() {
                        this.commit_text(cx);
                    } else {
                        this.close(window, cx);
                    }
                }),
            )
            .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, window, cx| {
                this.on_mouse_move(event, window, cx);
            }))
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
        if self.text_idx.is_some() {
            // 在 paint 阶段注册输入处理器，接收 WM_CHAR 与输入法组合文本。
            let entity = cx.entity();
            let focus = self.focus_handle.clone();
            root = root.child(
                canvas(
                    |_, _, _| (),
                    move |bounds, _, window, cx| {
                        window.handle_input(
                            &focus,
                            ElementInputHandler::new(bounds, entity.clone()),
                            cx,
                        );
                    },
                )
                .absolute()
                .left(px(0.0))
                .top(px(0.0))
                .w(px(1.0))
                .h(px(1.0)),
            );
        }
        root = root.children(self.dim_layer());
        root = root.children(self.preview_layer());
        root = root.children(self.selection_layer());
        root = root.children(self.hint());
        root = root.children(self.toolbar_layer(cx));
        root = root.children(self.text_editor(cx));
        root
    }
}

fn toolbar_divider() -> AnyElement {
    div()
        .w(px(DIVIDER_W))
        .h(px(22.0))
        .flex()
        .items_center()
        .justify_center()
        .child(div().w(px(1.0)).h(px(22.0)).bg(gui_theme::border()))
        .into_any_element()
}

fn action_button(
    label: &'static str,
    primary: bool,
    on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let p = theme::palette();
    let hover = gui_theme::surface_hover();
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
            d.bg(gui_theme::color(p.accent_fill))
                .text_color(gpui::white())
                .shadow(gui_theme::shadow_sm())
                .hover(|s| s.opacity(0.92))
        })
        .when(!primary, |d| {
            d.bg(gui_theme::surface_soft())
                .border_1()
                .border_color(gui_theme::border())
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

#[allow(clippy::too_many_arguments)]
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

fn fill_rect(window: &mut Window, x: f32, y: f32, w: f32, h: f32, radius: f32, color: Hsla) {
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

#[cfg(test)]
mod tests {
    use super::{
        byte_of_char, char_at_line, char_to_utf16, last_break, line_of_char, next_grapheme,
        prev_grapheme, text_len, utf16_to_char, vertical_target, wrap_lines_with, x_in_line,
    };
    use crate::capture::shapes::Shape;

    #[test]
    fn byte_offsets_are_character_based() {
        assert_eq!(byte_of_char("abc", 0), 0);
        assert_eq!(byte_of_char("abc", 2), 2);
        assert_eq!(byte_of_char("abc", 3), 3);
        assert_eq!(byte_of_char("abc", 99), 3);
        assert_eq!(byte_of_char("中文", 1), 3);
        assert_eq!(byte_of_char("中文", 2), 6);
    }

    #[test]
    fn text_len_counts_characters_not_bytes() {
        let shape = Shape::Text {
            pos: (0.0, 0.0),
            text: "a中b".to_owned(),
            color: crate::theme::Color32::from_rgb(0, 0, 0),
            size: 16.0,
        };
        assert_eq!(text_len(&shape), 3);
    }

    #[test]
    fn utf16_conversion_round_trips_bmp_and_surrogates() {
        assert_eq!(char_to_utf16("abc", 2), 2);
        assert_eq!(char_to_utf16("中文", 1), 1);
        assert_eq!(utf16_to_char("中文", 1), 1);
        // 😀 占两个 UTF-16 单元。
        let emoji = "a😀b";
        assert_eq!(char_to_utf16(emoji, 2), 3);
        assert_eq!(utf16_to_char(emoji, 3), 2);
        assert_eq!(utf16_to_char(emoji, 4), 3);
    }

    #[test]
    fn explicit_newlines_split_lines() {
        let chars: Vec<char> = "ab\ncd".chars().collect();
        let lines = wrap_lines_with(&chars, 100.0, |_| 1.0);
        assert_eq!(lines, vec![(0, 2), (3, 5)]);
    }

    #[test]
    fn wrapping_prefers_spaces_and_cjk_boundaries() {
        let chars: Vec<char> = "hello world".chars().collect();
        // 每字符 1px，宽 7px：应断在空格之后（"hello " / "world"）。
        let lines = wrap_lines_with(&chars, 7.0, |_| 1.0);
        assert_eq!(lines, vec![(0, 6), (6, 11)]);

        let cjk: Vec<char> = "中文测试".chars().collect();
        let lines = wrap_lines_with(&cjk, 2.0, |_| 1.0);
        assert_eq!(lines, vec![(0, 2), (2, 4)]);

        // 没有断点可用时按字符硬折。
        let word: Vec<char> = "abcdef".chars().collect();
        let lines = wrap_lines_with(&word, 2.0, |_| 1.0);
        assert_eq!(lines, vec![(0, 2), (2, 4), (4, 6)]);
    }

    #[test]
    fn last_break_finds_space_and_cjk() {
        let chars: Vec<char> = "hello world".chars().collect();
        assert_eq!(last_break(&chars, 0, 11), Some(6));
        let word: Vec<char> = "abcdef".chars().collect();
        assert_eq!(last_break(&word, 0, 6), None);
        let cjk: Vec<char> = "中文测试".chars().collect();
        assert_eq!(last_break(&cjk, 0, 3), Some(3));
    }

    #[test]
    fn line_of_char_handles_soft_wrap_and_newlines() {
        // 软折行：折点同时是下一行行首。
        let lines = vec![(0, 6), (6, 11)];
        assert_eq!(line_of_char(&lines, 5), (0, 5));
        assert_eq!(line_of_char(&lines, 6), (1, 0));
        assert_eq!(line_of_char(&lines, 11), (1, 5));

        // 显式换行：换行符本身归到上一行行尾。
        let lines = vec![(0, 2), (3, 5)];
        assert_eq!(line_of_char(&lines, 2), (0, 2));
        assert_eq!(line_of_char(&lines, 3), (1, 0));
        assert_eq!(line_of_char(&lines, 4), (1, 1));
    }

    #[test]
    fn x_and_click_round_trip_inside_a_line() {
        let chars: Vec<char> = "abcd".chars().collect();
        let line = (0, 4);
        assert_eq!(x_in_line(&chars, line, 0, 10.0), 0.0);
        let x1 = x_in_line(&chars, line, 1, 10.0);
        let x2 = x_in_line(&chars, line, 2, 10.0);
        assert!(x1 > 0.0 && x2 > x1);
        let mid = x1 * 0.5;
        assert_eq!(char_at_line(&chars, line, mid - 0.1, 10.0), 0);
        assert_eq!(char_at_line(&chars, line, mid + 0.1, 10.0), 1);
        assert_eq!(char_at_line(&chars, line, x2 + 0.1, 10.0), 2);
        assert_eq!(char_at_line(&chars, line, 100.0, 10.0), 4);
    }

    #[test]
    fn vertical_moves_keep_the_column_and_clamp_to_line_end() {
        // "abc\ndef\nghi" 的可视行（不含换行符）。
        let lines = vec![(0, 3), (4, 7), (8, 11)];
        // 第三行行尾上移 -> 第二行行尾，再上移 -> 第一行行尾。
        assert_eq!(vertical_target(&lines, 11, -1, false), 7);
        assert_eq!(vertical_target(&lines, 7, -1, false), 3);
        // 已在第一行时继续上移停在同一列。
        assert_eq!(vertical_target(&lines, 5, -1, false), 1);
        // 下移时短行贴到行尾："ab" / "cdef"。
        let short = vec![(0, 2), (3, 7)];
        assert_eq!(vertical_target(&short, 7, -1, false), 2);
        assert_eq!(vertical_target(&short, 2, 1, false), 5);
    }

    #[test]
    fn vertical_moves_respect_soft_wrap_affinity() {
        let lines = vec![(0, 6), (6, 11)];
        // 折点按光标亲和方向决定属于上一行还是下一行。
        assert_eq!(vertical_target(&lines, 6, -1, false), 0);
        // 按上一行行尾亲和时，第一行上方无处可去，光标留在行尾。
        assert_eq!(vertical_target(&lines, 6, -1, true), 6);
        assert_eq!(vertical_target(&lines, 5, 1, false), 11);
        assert_eq!(vertical_target(&lines, 6, 1, true), 11);
    }

    #[test]
    fn grapheme_steps_keep_surrogates_and_combining_marks_together() {
        // 😀 是一个字符、两个 UTF-16 单元；e + 组合重音是一个字素簇。
        let emoji = "a😀b";
        assert_eq!(next_grapheme(emoji, 1), 2);
        assert_eq!(prev_grapheme(emoji, 2), 1);

        let accented = "e\u{0301}x";
        assert_eq!(next_grapheme(accented, 0), 2);
        assert_eq!(prev_grapheme(accented, 2), 0);
        assert_eq!(next_grapheme(accented, 2), 3);
    }
}
