use eframe::egui::{self, Color32, Margin, Rounding, Shadow, Stroke, Vec2};

// Linear / Raycast / Obsidian Layered Surface Hierarchy (No pitch black)
pub const BG_CANVAS: Color32 = Color32::from_rgb(9, 11, 16);
pub const BG_SIDEBAR: Color32 = Color32::from_rgb(13, 16, 23);
pub const BG_CARD: Color32 = Color32::from_rgb(19, 23, 34);
pub const BG_CARD_HOVER: Color32 = Color32::from_rgb(28, 34, 50);
pub const BG_INPUT: Color32 = Color32::from_rgb(14, 18, 27);
pub const BG_ROW_ALT: Color32 = Color32::from_rgb(15, 19, 28);

pub const BORDER_SUBTLE: Color32 = Color32::from_rgb(35, 42, 62);
pub const BORDER_GLASS: Color32 = Color32::from_rgba_premultiplied(255, 255, 255, 18);

pub const TEXT_PRIMARY: Color32 = Color32::from_rgb(241, 245, 249);
pub const TEXT_SECONDARY: Color32 = Color32::from_rgb(148, 163, 184);
pub const TEXT_MUTED: Color32 = Color32::from_rgb(100, 116, 139);

pub const ACCENT_GREEN: Color32 = Color32::from_rgb(34, 211, 102);
pub const ACCENT_GREEN_BG: Color32 = Color32::from_rgba_premultiplied(16, 60, 38, 175);

pub const ACCENT_ROSE: Color32 = Color32::from_rgb(225, 49, 86);
pub const ACCENT_ROSE_TEXT: Color32 = Color32::from_rgb(253, 132, 156);
pub const ACCENT_ROSE_BG: Color32 = Color32::from_rgba_premultiplied(72, 18, 34, 185);

pub const ACCENT_GOLD: Color32 = Color32::from_rgb(234, 162, 24);
pub const ACCENT_GOLD_TEXT: Color32 = Color32::from_rgb(252, 211, 77);
pub const ACCENT_GOLD_BG: Color32 = Color32::from_rgba_premultiplied(70, 48, 12, 185);

pub const ACCENT_BLUE: Color32 = Color32::from_rgb(59, 130, 246);

pub fn apply_theme(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::dark();

    style.visuals.window_fill = BG_CANVAS;
    style.visuals.panel_fill = BG_CANVAS;
    style.visuals.extreme_bg_color = BG_INPUT;
    style.visuals.faint_bg_color = BG_ROW_ALT;
    style.visuals.code_bg_color = BG_CARD;

    style.visuals.widgets.noninteractive.bg_fill = BG_CARD;
    style.visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0_f32, TEXT_SECONDARY);
    style.visuals.widgets.noninteractive.rounding = Rounding::same(8.0);

    style.visuals.widgets.inactive.bg_fill = BG_INPUT;
    style.visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, BORDER_SUBTLE);
    style.visuals.widgets.inactive.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.inactive.rounding = Rounding::same(8.0);

    style.visuals.widgets.hovered.bg_fill = BG_CARD_HOVER;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT_GREEN);
    style.visuals.widgets.hovered.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.hovered.rounding = Rounding::same(8.0);

    style.visuals.widgets.active.bg_fill = BG_CARD_HOVER;
    style.visuals.widgets.active.bg_stroke = Stroke::new(1.0_f32, ACCENT_GREEN);
    style.visuals.widgets.active.fg_stroke = Stroke::new(1.0_f32, TEXT_PRIMARY);
    style.visuals.widgets.active.rounding = Rounding::same(8.0);

    style.visuals.selection.bg_fill = Color32::from_rgba_premultiplied(34, 211, 102, 55);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT_GREEN);
    style.visuals.popup_shadow = Shadow::NONE;
    style.visuals.window_shadow = Shadow::NONE;

    style.spacing.item_spacing = Vec2::new(8.0, 8.0);
    style.spacing.button_padding = Vec2::new(12.0, 6.0);
    style.spacing.window_margin = Margin::same(12.0);

    ctx.set_style(style);
}

pub fn card_frame() -> egui::Frame {
    egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 12.0))
}

pub fn toggle_switch(ui: &mut egui::Ui, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let desired_size = Vec2::new(36.0, 20.0);
        let (rect, mut response) = ui.allocate_exact_size(desired_size, egui::Sense::click());
        if response.clicked() {
            *on = !*on;
            changed = true;
            response.mark_changed();
        }

        if ui.is_rect_visible(rect) {
            let how_on = ui.ctx().animate_bool_responsive(response.id, *on);
            let bg_color = if *on {
                ACCENT_GREEN
            } else {
                Color32::from_rgb(51, 61, 82)
            };
            let radius = rect.height() * 0.5;
            ui.painter()
                .rect_filled(rect, Rounding::same(radius), bg_color);

            let circle_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
            let center = egui::pos2(circle_x, rect.center().y);
            ui.painter()
                .circle_filled(center, radius - 2.5, Color32::WHITE);
        }

        if !label.is_empty() {
            let lbl_resp = ui.add(
                egui::Label::new(egui::RichText::new(label).color(TEXT_PRIMARY).size(13.0))
                    .sense(egui::Sense::click()),
            );
            if lbl_resp.clicked() {
                *on = !*on;
                changed = true;
            }
        }
    });
    changed
}

/// Accessible status pill with a 6px solid indicator dot + tinted surface + border
pub fn status_badge(ui: &mut egui::Ui, is_excluded: bool, is_solo_target: bool) {
    let (bg, fg, border, dot, text) = if is_solo_target {
        (
            ACCENT_GOLD_BG,
            ACCENT_GOLD_TEXT,
            ACCENT_GOLD,
            ACCENT_GOLD_TEXT,
            "SOLO TARGET",
        )
    } else if is_excluded {
        (
            ACCENT_ROSE_BG,
            ACCENT_ROSE_TEXT,
            ACCENT_ROSE,
            ACCENT_ROSE_TEXT,
            "CLOAKED",
        )
    } else {
        (
            ACCENT_GREEN_BG,
            ACCENT_GREEN,
            ACCENT_GREEN,
            ACCENT_GREEN,
            "STREAMING",
        )
    };

    egui::Frame::none()
        .fill(bg)
        .stroke(Stroke::new(1.0_f32, border))
        .rounding(Rounding::same(12.0))
        .inner_margin(Margin::symmetric(9.0, 3.0))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                let (dot_rect, _) = ui.allocate_exact_size(Vec2::splat(6.0), egui::Sense::hover());
                ui.painter().circle_filled(dot_rect.center(), 3.0, dot);
                ui.label(
                    egui::RichText::new(text)
                        .size(11.0)
                        .strong()
                        .color(fg),
                );
            });
        });
}

pub fn stat_card(ui: &mut egui::Ui, title: &str, value: &str, accent: Color32) {
    let resp = egui::Frame::none()
        .fill(BG_CARD)
        .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
        .rounding(Rounding::same(10.0))
        .inner_margin(Margin::symmetric(14.0, 10.0))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (dot_rect, _) =
                        ui.allocate_exact_size(Vec2::splat(6.0), egui::Sense::hover());
                    ui.painter().circle_filled(dot_rect.center(), 3.0, accent);
                    ui.label(egui::RichText::new(title).size(12.0).color(TEXT_MUTED));
                });
                ui.label(
                    egui::RichText::new(value)
                        .size(22.0)
                        .strong()
                        .color(accent),
                );
            });
        });
    let rect = resp.response.rect;
    ui.painter().line_segment(
        [
            egui::pos2(rect.left() + 10.0, rect.top() + 1.0),
            egui::pos2(rect.right() - 10.0, rect.top() + 1.0),
        ],
        Stroke::new(1.0_f32, BORDER_GLASS),
    );
}

pub fn pill_button(
    ui: &mut egui::Ui,
    text: &str,
    fill: Color32,
    text_color: Color32,
    size: Vec2,
) -> egui::Response {
    ui.add_sized(
        size,
        egui::Button::new(egui::RichText::new(text).color(text_color).size(12.5))
            .fill(fill)
            .rounding(Rounding::same(8.0)),
    )
}
