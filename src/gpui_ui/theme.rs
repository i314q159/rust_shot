use gpui::{BoxShadow, Hsla, Rgba, hsla, point, px, rgba};

pub fn color(c: crate::theme::Color32) -> Rgba {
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
/// 系统自带的图标字体，用于标题栏的最小化 / 最大化 / 关闭符号。
pub const ICON_FONT: &str = "Segoe MDL2 Assets";

pub fn dark() -> bool {
    crate::theme::is_dark()
}

// ── Windows 11 / Fluent 材质 ────────────────────────────────────────────────
//
// 系统 Mica 在 DirectComposition 下不稳定，这里直接绘制 Mica 的纯色底，
// 卡片使用接近不透明的实色填充和克制的 1px 边框，层次靠明度而不是投影。

/// Mica 底色，同时也是所有窗口内容的兜底背景。
pub fn window_bg() -> Hsla {
    if dark() {
        rgba(0x202020FF).into()
    } else {
        rgba(0xF3F3F3FF).into()
    }
}

/// 普通卡片：接近不透明的白色 / 深灰。
pub fn surface() -> Hsla {
    if dark() {
        rgba(0x2B2B2BFA).into()
    } else {
        rgba(0xFFFF_FFFA).into()
    }
}

/// 更实的表面（菜单、对话框、编辑框）。
pub fn surface_strong() -> Hsla {
    if dark() {
        rgba(0x2B2B2BFF).into()
    } else {
        rgba(0xFCFCFCFF).into()
    }
}

/// 更淡的填充（分组背景、提示条、工具栏底）。
pub fn surface_soft() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF14).into()
    } else {
        rgba(0x0000_000D).into()
    }
}

/// 悬停时的填充。
pub fn surface_hover() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF1F).into()
    } else {
        rgba(0x0000_0014).into()
    }
}

/// 卡片边缘的 1px 细线。
pub fn border() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF1A).into()
    } else {
        rgba(0x0000_0017).into()
    }
}

/// 悬停 / 选中时更明显的边框。
pub fn border_bright() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF33).into()
    } else {
        rgba(0x0000_002E).into()
    }
}

/// 覆盖层工具栏的亚克力染色。
pub fn overlay_tint() -> Hsla {
    if dark() {
        rgba(0x1F1F1FD9).into()
    } else {
        rgba(0xF9F9F9D9).into()
    }
}

pub fn shadow_sm() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(0.0, 0.0, 0.0, if dark() { 0.45 } else { 0.10 }),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(3.0),
        spread_radius: px(0.0),
    }]
}

pub fn shadow_md() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, if dark() { 0.50 } else { 0.12 }),
            offset: point(px(0.0), px(4.0)),
            blur_radius: px(16.0),
            spread_radius: px(-2.0),
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, if dark() { 0.30 } else { 0.06 }),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(2.0),
            spread_radius: px(0.0),
        },
    ]
}

pub fn shadow_lg() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, if dark() { 0.55 } else { 0.16 }),
            offset: point(px(0.0), px(12.0)),
            blur_radius: px(32.0),
            spread_radius: px(-6.0),
        },
        BoxShadow {
            color: hsla(0.0, 0.0, 0.0, if dark() { 0.35 } else { 0.08 }),
            offset: point(px(0.0), px(2.0)),
            blur_radius: px(8.0),
            spread_radius: px(0.0),
        },
    ]
}

/// 强调色的玻璃填充（选中项、描边）。
pub fn accent_glass(opacity: f32) -> Hsla {
    Hsla::from(color(crate::theme::palette().accent)).opacity(opacity)
}

/// 强调色填充，用于主按钮底色（暗色主题下保持白色文字可读）。
pub fn accent_fill() -> Hsla {
    color(crate::theme::palette().accent_fill).into()
}
