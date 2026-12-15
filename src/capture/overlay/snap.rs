use crate::capture::Frame;

/// 吸附阈值（逻辑像素），使用时乘上当前缩放比例。
pub(super) const SNAP_PX: f32 = 6.0;

/// 吸附候选边：全部可吸附窗口的左右边与上下边（帧内物理坐标）。
pub(super) struct Edges {
    pub(super) xs: Vec<f32>,
    pub(super) ys: Vec<f32>,
}

impl Edges {
    pub(super) fn build(frame: &Frame) -> Self {
        let mut xs = vec![0.0, frame.w as f32];
        let mut ys = vec![0.0, frame.h as f32];
        let origin = frame.origin;
        for r in crate::capture::top_level_rects() {
            let left = (r.x - origin.x) as f32;
            let top = (r.y - origin.y) as f32;
            xs.push(left);
            xs.push(left + r.w as f32);
            ys.push(top);
            ys.push(top + r.h as f32);
        }
        Self { xs, ys }
    }
}

/// 把 `v` 吸附到 `tol` 范围内最近的候选边；没命中就原样返回。
pub(super) fn snap_value(v: f32, cands: impl Iterator<Item = f32>, tol: f32) -> f32 {
    let mut best = v;
    let mut best_d = f32::INFINITY;
    for c in cands {
        let d = (c - v).abs();
        if d <= tol && d < best_d {
            best = c;
            best_d = d;
        }
    }
    best
}

/// 整体平移量：在 `edges` 两条边里挑位移最小的吸附；都没命中返回 0。
pub(super) fn snap_delta(edges: [f32; 2], cands: impl Iterator<Item = f32>, tol: f32) -> f32 {
    let cands: Vec<f32> = cands.collect();
    let mut best: Option<f32> = None;
    for v in edges {
        let delta = snap_value(v, cands.iter().copied(), tol) - v;
        if delta != 0.0 && best.is_none_or(|b: f32| delta.abs() < b.abs()) {
            best = Some(delta);
        }
    }
    best.unwrap_or(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edges() -> impl Iterator<Item = f32> {
        [100.0, 300.0].into_iter()
    }

    #[test]
    fn snaps_inside_tolerance() {
        assert_eq!(snap_value(103.0, edges(), 6.0), 100.0);
        assert_eq!(snap_value(296.0, edges(), 6.0), 300.0);
    }

    #[test]
    fn keeps_value_outside_tolerance() {
        assert_eq!(snap_value(120.0, edges(), 6.0), 120.0);
    }

    #[test]
    fn picks_nearest_edge() {
        assert_eq!(snap_value(102.0, [100.0, 104.0].into_iter(), 6.0), 100.0);
        assert_eq!(snap_value(103.5, [100.0, 104.0].into_iter(), 6.0), 104.0);
    }

    #[test]
    fn shift_uses_smallest_delta() {
        assert_eq!(snap_delta([98.0, 297.0], edges(), 6.0), 2.0);
        assert_eq!(snap_delta([50.0, 120.0], edges(), 6.0), 0.0);
    }
}
