use super::*;

const TOOL_SIZE: egui::Vec2 = egui::vec2(30.0, 28.0);
const WIDTH_SIZE: egui::Vec2 = egui::vec2(26.0, 28.0);
const SWATCH: f32 = 18.0;

fn icon_button(ui: &mut egui::Ui, icon: &str, active: bool) -> egui::Response {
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
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        icon,
        egui::FontId::proportional(15.0),
        color,
    );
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
                                let resp = icon_button(ui, tool.icon(), self.tool == *tool);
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
