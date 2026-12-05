use std::cell::RefCell;
use std::sync::Arc;

use gpui::{BoxShadow, Hsla, RenderImage, Rgba, hsla, point, px, rgba};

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

pub fn dark() -> bool {
    crate::theme::is_dark()
}

// ── Apple 风格玻璃材质 ──────────────────────────────────────────────────────
//
// 面板不使用系统亚克力（DirectComposition 下不稳定），而是在窗口内绘制一张
// 预模糊的「极光」壁纸，再叠加半透明白/黑玻璃。壁纸本身足够柔和，玻璃层透出
// 颜色后就有毛玻璃的观感，且在任意 Windows 版本上都一致。

/// 极光壁纸的底色，同时也是壁纸生成失败时的兜底。
pub fn window_bg() -> Hsla {
    if dark() {
        rgba(0x0B0C13FF).into()
    } else {
        rgba(0xF7F6FAFF).into()
    }
}

/// 普通玻璃卡片：大面积、低饱和，透出壁纸颜色。
pub fn surface() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF16).into()
    } else {
        rgba(0xFFFF_FF9E).into()
    }
}

/// 更实的玻璃（菜单、对话框、编辑框）。
pub fn surface_strong() -> Hsla {
    if dark() {
        rgba(0x1E2029F2).into()
    } else {
        rgba(0xFFFF_FFEE).into()
    }
}

/// 更淡的玻璃（分组背景、提示条、工具栏底）。
pub fn surface_soft() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF0D).into()
    } else {
        rgba(0xFFFF_FF78).into()
    }
}

/// 悬停时的玻璃提亮。
pub fn surface_hover() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF1C).into()
    } else {
        rgba(0xFFFF_FFE0).into()
    }
}

/// 玻璃边缘的细线。
pub fn border() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF24).into()
    } else {
        rgba(0x0B12201C).into()
    }
}

/// 玻璃顶部高光边。
pub fn border_bright() -> Hsla {
    if dark() {
        rgba(0xFFFF_FF52).into()
    } else {
        rgba(0xFFFF_FFFF).into()
    }
}

/// 覆盖层工具栏的模糊底上的染色。
pub fn overlay_tint() -> Hsla {
    if dark() {
        rgba(0x14161AB8).into()
    } else {
        rgba(0xF4F6FAAA).into()
    }
}

pub fn shadow_sm() -> Vec<BoxShadow> {
    vec![BoxShadow {
        color: hsla(220.0 / 360.0, 0.25, 0.08, if dark() { 0.40 } else { 0.08 }),
        offset: point(px(0.0), px(1.0)),
        blur_radius: px(3.0),
        spread_radius: px(0.0),
    }]
}

pub fn shadow_md() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(220.0 / 360.0, 0.30, 0.05, if dark() { 0.50 } else { 0.14 }),
            offset: point(px(0.0), px(8.0)),
            blur_radius: px(22.0),
            spread_radius: px(-2.0),
        },
        BoxShadow {
            color: hsla(220.0 / 360.0, 0.25, 0.08, if dark() { 0.35 } else { 0.06 }),
            offset: point(px(0.0), px(1.0)),
            blur_radius: px(2.0),
            spread_radius: px(0.0),
        },
    ]
}

pub fn shadow_lg() -> Vec<BoxShadow> {
    vec![
        BoxShadow {
            color: hsla(220.0 / 360.0, 0.35, 0.03, if dark() { 0.58 } else { 0.18 }),
            offset: point(px(0.0), px(18.0)),
            blur_radius: px(44.0),
            spread_radius: px(-6.0),
        },
        BoxShadow {
            color: hsla(220.0 / 360.0, 0.25, 0.06, if dark() { 0.40 } else { 0.08 }),
            offset: point(px(0.0), px(3.0)),
            blur_radius: px(10.0),
            spread_radius: px(0.0),
        },
    ]
}

/// 强调色的玻璃填充。
pub fn accent_glass(opacity: f32) -> Hsla {
    Hsla::from(color(crate::theme::palette().accent)).opacity(opacity)
}

pub fn accent() -> Hsla {
    color(crate::theme::palette().accent).into()
}

// ── 极光壁纸 ───────────────────────────────────────────────────────────────

struct Blob {
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    color: [f32; 3],
    strength: f32,
}

const LIGHT_BLOBS: &[Blob] = &[
    Blob { x: 0.06, y: -0.05, rx: 0.58, ry: 0.62, color: [146.0, 168.0, 255.0], strength: 0.92 },
    Blob { x: 1.02, y: 0.10, rx: 0.52, ry: 0.60, color: [150.0, 219.0, 255.0], strength: 0.82 },
    Blob { x: -0.04, y: 1.04, rx: 0.52, ry: 0.54, color: [255.0, 179.0, 214.0], strength: 0.78 },
    Blob { x: 1.00, y: 0.96, rx: 0.58, ry: 0.58, color: [193.0, 165.0, 255.0], strength: 0.72 },
    Blob { x: 0.48, y: 0.46, rx: 0.46, ry: 0.42, color: [255.0, 233.0, 198.0], strength: 0.42 },
];

const DARK_BLOBS: &[Blob] = &[
    Blob { x: 0.04, y: -0.08, rx: 0.62, ry: 0.68, color: [48.0, 79.0, 214.0], strength: 0.62 },
    Blob { x: 1.04, y: 0.06, rx: 0.58, ry: 0.64, color: [124.0, 55.0, 214.0], strength: 0.56 },
    Blob { x: -0.02, y: 1.02, rx: 0.56, ry: 0.58, color: [172.0, 44.0, 112.0], strength: 0.48 },
    Blob { x: 0.96, y: 1.02, rx: 0.60, ry: 0.60, color: [28.0, 96.0, 172.0], strength: 0.50 },
];

fn aurora(dark: bool) -> image::RgbaImage {
    const N: u32 = 420;
    let (base, blobs) = if dark {
        ([11.0, 12.0, 19.0], DARK_BLOBS)
    } else {
        ([247.0, 246.0, 250.0], LIGHT_BLOBS)
    };

    let mut img = image::RgbaImage::new(N, N);
    for y in 0..N {
        let fy = y as f32 / (N - 1) as f32;
        for x in 0..N {
            let fx = x as f32 / (N - 1) as f32;
            let mut c = base;
            for b in blobs {
                let dx = (fx - b.x) / b.rx;
                let dy = (fy - b.y) / b.ry;
                let a = (b.strength * (-(dx * dx + dy * dy) * 1.5).exp()).clamp(0.0, 1.0);
                if a > 0.001 {
                    for i in 0..3 {
                        c[i] = c[i] * (1.0 - a) + b.color[i] * a;
                    }
                }
            }

            // 顶部轻微提亮，底部轻微压暗，形成柔和纵深。
            let shade = if dark {
                1.0 - 0.10 * fy
            } else {
                1.0 + 0.035 * (1.0 - fy) - 0.045 * fy
            };
            img.put_pixel(
                x,
                y,
                image::Rgba([
                    (c[0] * shade).clamp(0.0, 255.0) as u8,
                    (c[1] * shade).clamp(0.0, 255.0) as u8,
                    (c[2] * shade).clamp(0.0, 255.0) as u8,
                    255,
                ]),
            );
        }
    }
    img
}

fn to_render_image(mut rgba: image::RgbaImage) -> Arc<RenderImage> {
    // GPUI 的图像后端使用 BGRA。
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Arc::new(RenderImage::new(vec![image::Frame::new(rgba)]))
}

thread_local! {
    static WALLPAPER: RefCell<Option<(bool, Arc<RenderImage>)>> = const { RefCell::new(None) };
}

/// 面板背景的极光壁纸（按明暗主题缓存）。
pub fn wallpaper() -> Arc<RenderImage> {
    let dark = dark();
    WALLPAPER.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some((cached_dark, image)) = slot.as_ref()
            && *cached_dark == dark
        {
            return image.clone();
        }
        let image = to_render_image(aurora(dark));
        *slot = Some((dark, image.clone()));
        image
    })
}
