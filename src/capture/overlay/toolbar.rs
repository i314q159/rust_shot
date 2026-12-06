use super::*;

const TOOL_SIZE: egui::Vec2 = egui::vec2(30.0, 28.0);
const WIDTH_SIZE: egui::Vec2 = egui::vec2(26.0, 28.0);
const SWATCH: f32 = 18.0;

fn arrow_head(
    painter: &egui::Painter,
    tip: egui::Pos2,
    dir: egui::Vec2,
    size: f32,
    stroke: egui::Stroke,
) {
    let back = tip - dir * size;
    let normal = egui::vec2(-dir.y, dir.x) * (size * 0.6);
    painter.line_segment([tip, back + normal], stroke);
    painter.line_segment([tip, back - normal], stroke);
}

fn draw_tool_icon(painter: &egui::Painter, rect: egui::Rect, tool: Tool, color: egui::Color32) {
    let c = rect.center();
    let stroke = egui::Stroke::new(1.6, color);
    let half = 7.0;

    match tool {
        Tool::Select => {
            let (l, r) = (c.x - half, c.x + half);
            let (t, b) = (c.y - half, c.y + half);
            painter.line_segment([egui::pos2(l, c.y), egui::pos2(r, c.y)], stroke);
            painter.line_segment([egui::pos2(c.x, t), egui::pos2(c.x, b)], stroke);
            arrow_head(
                painter,
                egui::pos2(l, c.y),
                egui::vec2(-1.0, 0.0),
                4.0,
                stroke,
            );
            arrow_head(
                painter,
                egui::pos2(r, c.y),
                egui::vec2(1.0, 0.0),
                4.0,
                stroke,
            );
            arrow_head(
                painter,
                egui::pos2(c.x, t),
                egui::vec2(0.0, -1.0),
                4.0,
                stroke,
            );
            arrow_head(
                painter,
                egui::pos2(c.x, b),
                egui::vec2(0.0, 1.0),
                4.0,
                stroke,
            );
        }
        Tool::Rect => {
            painter.rect_stroke(
                egui::Rect::from_center_size(c, egui::vec2(14.0, 11.0)),
                1.5,
                stroke,
                egui::StrokeKind::Inside,
            );
        }
        Tool::Arrow => {
            let start = c + egui::vec2(-6.0, 6.0);
            let tip = c + egui::vec2(6.0, -6.0);
            painter.line_segment([start, tip], stroke);
            arrow_head(painter, tip, (tip - start).normalized(), 5.5, stroke);
        }
        Tool::Pen => {
            let tip = c + egui::vec2(-6.0, 6.0);
            let top = c + egui::vec2(5.0, -5.0);
            let dir = (top - tip).normalized();
            let normal = egui::vec2(-dir.y, dir.x);
            let base = tip + dir * 4.5;
            painter.add(egui::Shape::convex_polygon(
                vec![tip, base + normal * 1.6, base - normal * 1.6],
                color,
                egui::Stroke::NONE,
            ));
            painter.line_segment([base, top], egui::Stroke::new(2.4, color));
        }
        Tool::Text => {
            painter.text(
                c + egui::vec2(0.0, 0.5),
                egui::Align2::CENTER_CENTER,
                "T",
                egui::FontId::proportional(15.0),
                color,
            );
        }
        Tool::Mosaic => {
            let cell = 4.2;
            let gap = 0.9;
            let total = 3.0 * cell + 2.0 * gap;
            let origin = c - egui::vec2(total * 0.5, total * 0.5);
            for gy in 0..3 {
                for gx in 0..3 {
                    if (gx + gy) % 2 != 0 {
                        continue;
                    }
                    let r = egui::Rect::from_min_size(
                        origin + egui::vec2(gx as f32 * (cell + gap), gy as f32 * (cell + gap)),
                        egui::vec2(cell, cell),
                    );
                    painter.rect_filled(r, 0.5, color);
                }
            }
        }
        Tool::Number => {
            painter.circle_stroke(c, 7.0, stroke);
            painter.text(
                c + egui::vec2(0.0, 0.3),
                egui::Align2::CENTER_CENTER,
                "1",
                egui::FontId::proportional(10.5),
                color,
            );
        }
    }
}

fn icon_button(ui: &mut egui::Ui, tool: Tool, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(TOOL_SIZE, egui::Sense::click());
    let fill = if active {
        crate::theme::accent()
    } else if resp.hovered() {
        crate::theme::palette().widget_hover
    } else {
        egui::Color32::TRANSPARENT
    };
    if fill != egui::Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    let color = if active {
        egui::Color32::WHITE
    } else if resp.hovered() {
        crate::theme::text()
    } else {
        crate::theme::text_weak()
    };
    draw_tool_icon(ui.painter(), rect, tool, color);
    resp
}

fn width_button(ui: &mut egui::Ui, label: &str, active: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(WIDTH_SIZE, egui::Sense::click());
    let fill = if active {
        crate::theme::palette().accent_soft
    } else if resp.hovered() {
        crate::theme::palette().widget_hover
    } else {
        egui::Color32::TRANSPARENT
    };
    if fill != egui::Color32::TRANSPARENT {
        ui.painter().rect_filled(rect, 6.0, fill);
    }
    if active {
        ui.painter().rect_stroke(
            rect.shrink(0.5),
            5.5,
            egui::Stroke::new(1.0, crate::theme::accent()),
            egui::StrokeKind::Inside,
        );
    }
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(12.0),
        if active {
            crate::theme::accent()
        } else {
            crate::theme::text_weak()
        },
    );
    resp
}

fn divider(ui: &mut egui::Ui) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(9.0, 22.0), egui::Sense::hover());
    let x = rect.center().x;
    ui.painter().line_segment(
        [egui::pos2(x, rect.top()), egui::pos2(x, rect.bottom())],
        egui::Stroke::new(1.0, crate::theme::line()),
    );
}

fn action_button(ui: &mut egui::Ui, label: &str, primary: bool) -> egui::Response {
    let text = egui::RichText::new(label).size(12.5);
    let text = if primary {
        text.color(egui::Color32::WHITE)
    } else {
        text
    };
    let button = egui::Button::new(text)
        .min_size(egui::vec2(0.0, 28.0))
        .corner_radius(6.0);
    let button = if primary {
        button
            .fill(crate::theme::accent())
            .stroke(egui::Stroke::NONE)
    } else {
        button
    };
    ui.add(button)
}

impl Session {
    pub(crate) fn show_toolbar(
        &mut self,
        ctx: &egui::Context,
        screen: egui::Rect,
        sel_pts: Option<egui::Rect>,
    ) -> Vec<egui::Rect> {
        let Some(sel) = sel_pts else {
            return Vec::new();
        };

        let h = self.toolbar_h.max(40.0);
        let gap = 10.0;
        let y = if self.toolbar_above {
            (sel.top() - gap - h).max(screen.top() + 8.0)
        } else {
            (sel.bottom() + gap).min((screen.bottom() - h - 8.0).max(screen.top() + 8.0))
        };
        let anchor = egui::pos2(sel.center().x, y);

        let mut export: Option<Export> = None;
        let mut cancel = false;
        let mut undo = false;

        let area = egui::Area::new(egui::Id::unique("rustshot_toolbar"))
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_TOP)
            .constrain_to(screen)
            .fixed_pos(anchor)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(crate::theme::card())
                    .stroke(egui::Stroke::new(1.0, crate::theme::line()))
                    .corner_radius(9.0)
                    .inner_margin(egui::Margin::symmetric(8, 6))
                    .shadow(egui::epaint::Shadow {
                        offset: [0, 4],
                        blur: 14,
                        spread: 0,
                        color: egui::Color32::from_black_alpha(40),
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 4.0);
                        ui.spacing_mut().button_padding = egui::vec2(9.0, 4.0);
                        ui.horizontal(|ui| {
                            for (index, tool) in Tool::all().iter().enumerate() {
                                let resp = icon_button(ui, *tool, self.tool == *tool);
                                if resp.clicked() {
                                    self.tool = *tool;
                                }
                                resp.on_hover_text(format!("{} · {}", tool.label(), index + 1));
                            }
                            divider(ui);
                            for w in WIDTHS {
                                let label = if w < 3.0 {
                                    tr(strings::S)
                                } else if w < 6.0 {
                                    tr(strings::M)
                                } else {
                                    tr(strings::L)
                                };
                                if width_button(ui, label, (self.width - w).abs() < 0.01).clicked()
                                {
                                    self.width = w;
                                }
                            }
                            divider(ui);
                            for c in PALETTE {
                                let (rect, resp) = ui.allocate_exact_size(
                                    egui::vec2(SWATCH, SWATCH),
                                    egui::Sense::click(),
                                );
                                ui.painter().rect_filled(rect, 5.0, c);
                                ui.painter().rect_stroke(
                                    rect,
                                    5.0,
                                    egui::Stroke::new(1.0, egui::Color32::from_black_alpha(28)),
                                    egui::StrokeKind::Inside,
                                );
                                if self.color == c {
                                    ui.painter().rect_stroke(
                                        rect.expand(2.0),
                                        7.0,
                                        egui::Stroke::new(2.0, crate::theme::accent()),
                                        egui::StrokeKind::Outside,
                                    );
                                } else if resp.hovered() {
                                    ui.painter().rect_stroke(
                                        rect.expand(1.0),
                                        6.0,
                                        egui::Stroke::new(1.0, crate::theme::text_faint()),
                                        egui::StrokeKind::Outside,
                                    );
                                }
                                if resp.clicked() {
                                    self.color = c;
                                }
                            }
                            divider(ui);
                            if action_button(ui, tr(strings::UNDO), false).clicked() {
                                undo = true;
                            }
                            if action_button(ui, tr(strings::COPY), true).clicked() {
                                export = Some(Export::Copy);
                            }
                            if action_button(ui, tr(strings::SAVE), false).clicked() {
                                export = Some(Export::Save);
                            }
                            if action_button(ui, tr(strings::CANCEL), false).clicked() {
                                cancel = true;
                            }
                        });
                    });
            });

        if undo {
            self.undo();
        }
        if let Some(a) = export {
            self.export(a);
        }
        if cancel {
            self.cancelled = true;
        }

        self.toolbar_h = area.response.rect.height();
        vec![area.response.rect.expand(4.0)]
    }
}
