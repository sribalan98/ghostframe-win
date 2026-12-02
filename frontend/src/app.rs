use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Layout, RichText, Stroke, Vec2};
use egui_extras::{Column, TableBuilder};
use ghostframe_core::{
    GhostFrameEngine, ScreenshotManager, TaskbarOverlayManager, WindowInfo, WindowManager,
};

use crate::icons;
use crate::theme;

#[derive(PartialEq, Eq, Clone, Copy)]
enum Tab {
    ActiveWindows,
    FocusMode,
    AutoHideRules,
    StreamingGuide,
}

#[derive(PartialEq, Eq, Clone, Copy)]
enum FilterMode {
    All,
    Cloaked,
    Streaming,
}

pub struct GhostFrameApp {
    engine: GhostFrameEngine,
    windows: Vec<WindowInfo>,
    search_filter: String,
    new_rule_input: String,
    current_tab: Tab,
    filter_mode: FilterMode,
    auto_refresh: bool,
    compact_rows: bool,
    last_refresh: Instant,
    status_notice: String,
}

impl GhostFrameApp {
    pub fn new(main_hwnd: u64) -> Self {
        let engine = GhostFrameEngine::new(main_hwnd);
        let windows = engine.active_windows();
        Self {
            engine,
            windows,
            search_filter: String::new(),
            new_rule_input: String::new(),
            current_tab: Tab::ActiveWindows,
            filter_mode: FilterMode::All,
            auto_refresh: true,
            compact_rows: false,
            last_refresh: Instant::now(),
            status_notice: "Ready - Live Hardware DWM Cloaking Active".to_string(),
        }
    }

    fn refresh_windows(&mut self) {
        self.engine.apply_auto_rules();
        self.windows = self.engine.active_windows();
        self.last_refresh = Instant::now();
    }
}

impl eframe::App for GhostFrameApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.engine.tick();

        if let Some(notice) = self.engine.poll_hotkey_notice() {
            self.status_notice = notice;
        }

        if self.auto_refresh && self.last_refresh.elapsed() >= Duration::from_secs(2) {
            self.refresh_windows();
        }

        ctx.request_repaint_after(Duration::from_millis(250));

        let viewport_width = ctx.screen_rect().width();
        let is_compact = viewport_width < 920.0;
        let sidebar_width = if is_compact { 68.0 } else { 228.0 };

        // Bottom Status Footer
        egui::TopBottomPanel::bottom("status_footer")
            .exact_height(30.0)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(14.0, 5.0)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Status: {}", self.status_notice))
                            .size(12.5)
                            .color(theme::TEXT_SECONDARY),
                    );
                    if viewport_width >= 760.0 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new("100% Pure Rust • Hardware DWM Core (x64)")
                                    .size(12.0)
                                    .color(theme::TEXT_MUTED),
                            );
                        });
                    }
                });
            });

        // Left Sidebar
        egui::SidePanel::left("sidebar")
            .exact_width(sidebar_width)
            .resizable(false)
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_SIDEBAR)
                    .stroke(Stroke::new(1.0_f32, theme::BORDER_SUBTLE))
                    .inner_margin(egui::Margin::symmetric(10.0, 14.0)),
            )
            .show(ctx, |ui| {
                self.render_sidebar(ui, is_compact);
            });

        // Main Content Viewport
        egui::CentralPanel::default()
            .frame(
                egui::Frame::none()
                    .fill(theme::BG_CANVAS)
                    .inner_margin(egui::Margin::same(14.0)),
            )
            .show(ctx, |ui| match self.current_tab {
                Tab::ActiveWindows => self.render_active_windows_tab(ui),
                Tab::FocusMode => self.render_focus_mode_tab(ui),
                Tab::AutoHideRules => self.render_auto_hide_rules_tab(ui),
                Tab::StreamingGuide => self.render_streaming_guide_tab(ui),
            });
    }
}

impl GhostFrameApp {
    fn render_sidebar(&mut self, ui: &mut egui::Ui, is_compact: bool) {
        if is_compact {
            ui.vertical_centered(|ui| {
                let resp = theme::pill_button(
                    ui,
                    "GF",
                    theme::BG_CARD,
                    theme::ACCENT_GREEN,
                    Vec2::new(44.0, 34.0),
                );
                resp.on_hover_text("GhostFrame Stream Cloaker v1.0");
            });
        } else {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("GHOSTFRAME")
                        .size(19.0)
                        .strong()
                        .color(theme::ACCENT_GREEN),
                );
                egui::Frame::none()
                    .fill(theme::BG_CARD_HOVER)
                    .rounding(egui::Rounding::same(10.0))
                    .inner_margin(egui::Margin::symmetric(7.0, 2.0))
                    .show(ui, |ui| {
                        ui.label(
                            RichText::new("v1.0")
                                .size(11.0)
                                .color(theme::TEXT_SECONDARY),
                        );
                    });
            });
            ui.label(
                RichText::new("Stream Capture Cloaker")
                    .size(12.0)
                    .color(theme::TEXT_MUTED),
            );
        }

        ui.add_space(10.0);
        ui.separator();
        ui.add_space(10.0);

        let win_count = self.windows.len();
        let focus_active = self.engine.affinity_ctrl.is_focus_mode_active();
        let rules_count = self.engine.config_mgr.get_auto_exclude_list().len();

        self.render_nav_button(
            ui,
            is_compact,
            Tab::ActiveWindows,
            icons::DESKTOP,
            "Active Windows",
            Some(win_count),
        );
        self.render_nav_button(
            ui,
            is_compact,
            Tab::FocusMode,
            icons::BULLSEYE,
            "Focus Mode",
            Some(if focus_active { 1 } else { 0 }),
        );
        self.render_nav_button(
            ui,
            is_compact,
            Tab::AutoHideRules,
            icons::SHIELD_HALVED,
            "Auto-Hide Rules",
            Some(rules_count),
        );
        self.render_nav_button(
            ui,
            is_compact,
            Tab::StreamingGuide,
            icons::BOOK_OPEN,
            "Streaming Guide",
            None,
        );

        let avail_h = ui.available_height();
        let card_h = if is_compact { 48.0 } else { 118.0 };
        if avail_h > card_h + 8.0 {
            ui.add_space(avail_h - card_h - 4.0);
        }

        let mut is_self_hidden = WindowManager::is_excluded(self.engine.main_hwnd);
        if is_compact {
            ui.vertical_centered(|ui| {
                let icon = if is_self_hidden {
                    icons::EYE_SLASH
                } else {
                    icons::EYE
                };
                let fill = if is_self_hidden {
                    theme::ACCENT_ROSE_BG
                } else {
                    theme::BG_CARD_HOVER
                };
                let fg = if is_self_hidden {
                    theme::ACCENT_ROSE_TEXT
                } else {
                    theme::ACCENT_GREEN
                };
                let resp = theme::pill_button(ui, icon, fill, fg, Vec2::new(44.0, 38.0));
                if resp.clicked() {
                    self.engine
                        .affinity_ctrl
                        .set_window_excluded(self.engine.main_hwnd, !is_self_hidden);
                    self.windows = self.engine.active_windows();
                    self.status_notice = if !is_self_hidden {
                        "GhostFrame is now HIDDEN from screen capture!".to_string()
                    } else {
                        "GhostFrame is now visible to screen capture.".to_string()
                    };
                }
                resp.on_hover_text(format!(
                    "App Stream Cloaking: {}",
                    if is_self_hidden { "CLOAKED" } else { "VISIBLE" }
                ));
            });
        } else {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new("App Stream Cloaking")
                        .size(13.0)
                        .strong()
                        .color(theme::TEXT_PRIMARY),
                );
                ui.add_space(6.0);
                if theme::toggle_switch(ui, &mut is_self_hidden, "Ghost This App") {
                    self.engine
                        .affinity_ctrl
                        .set_window_excluded(self.engine.main_hwnd, is_self_hidden);
                    self.windows = self.engine.active_windows();
                    self.status_notice = if is_self_hidden {
                        "GhostFrame is now HIDDEN from screen capture!".to_string()
                    } else {
                        "GhostFrame is now visible to screen capture.".to_string()
                    };
                }
                ui.add_space(6.0);
                let (status_txt, status_col) = if is_self_hidden {
                    (
                        format!("{}  Cloaked from Stream", icons::EYE_SLASH),
                        theme::ACCENT_ROSE_TEXT,
                    )
                } else {
                    (
                        format!("{}  Visible in Stream", icons::EYE),
                        theme::ACCENT_GREEN,
                    )
                };
                ui.label(RichText::new(status_txt).size(12.5).color(status_col));
                ui.label(
                    RichText::new("DWM Hardware Excluded")
                        .size(11.0)
                        .color(theme::TEXT_MUTED),
                );
            });
        }
    }

    fn render_nav_button(
        &mut self,
        ui: &mut egui::Ui,
        is_compact: bool,
        tab: Tab,
        icon: &str,
        label: &str,
        badge: Option<usize>,
    ) {
        let selected = self.current_tab == tab;
        let btn_w = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(btn_w, 38.0), egui::Sense::click());

        let fill = if selected {
            theme::BG_CARD_HOVER
        } else if resp.hovered() {
            theme::BG_CARD
        } else {
            egui::Color32::TRANSPARENT
        };
        let fg = if selected {
            theme::ACCENT_GREEN
        } else if resp.hovered() {
            theme::TEXT_PRIMARY
        } else {
            theme::TEXT_SECONDARY
        };

        if fill != egui::Color32::TRANSPARENT {
            ui.painter()
                .rect_filled(rect, egui::Rounding::same(8.0), fill);
        }
        if selected {
            ui.painter().rect_stroke(
                rect,
                egui::Rounding::same(8.0),
                Stroke::new(1.0_f32, theme::BORDER_SUBTLE),
            );
            ui.painter().rect_filled(
                egui::Rect::from_min_size(
                    egui::pos2(rect.left() + 2.0, rect.top() + 8.0),
                    Vec2::new(3.0, rect.height() - 16.0),
                ),
                egui::Rounding::same(2.0),
                theme::ACCENT_GREEN,
            );
        }

        if is_compact {
            ui.painter().text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                icon,
                egui::FontId::proportional(14.5),
                fg,
            );
        } else {
            ui.painter().text(
                egui::pos2(rect.left() + 14.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                icon,
                egui::FontId::proportional(14.0),
                fg,
            );
            ui.painter().text(
                egui::pos2(rect.left() + 38.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                label,
                egui::FontId::proportional(13.5),
                fg,
            );
            if let Some(b) = badge {
                let badge_col = if selected {
                    theme::ACCENT_GREEN
                } else {
                    theme::TEXT_MUTED
                };
                ui.painter().text(
                    egui::pos2(rect.right() - 12.0, rect.center().y),
                    egui::Align2::RIGHT_CENTER,
                    format!("{b}"),
                    egui::FontId::proportional(12.0),
                    badge_col,
                );
            }
        }

        if resp.clicked() {
            self.current_tab = tab;
        }
        if is_compact {
            let tip = match badge {
                Some(b) => format!("{label} ({b})"),
                None => label.to_string(),
            };
            resp.on_hover_text(tip);
        }
        ui.add_space(2.0);
    }

    fn render_active_windows_tab(&mut self, ui: &mut egui::Ui) {
        if self.engine.affinity_ctrl.is_focus_mode_active() {
            let focused_proc = self.engine.affinity_ctrl.focused_process_name();
            egui::Frame::none()
                .fill(theme::ACCENT_GREEN_BG)
                .stroke(Stroke::new(1.0_f32, theme::ACCENT_GREEN))
                .rounding(egui::Rounding::same(10.0))
                .inner_margin(egui::Margin::symmetric(14.0, 10.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{} FOCUS MODE ACTIVE:", icons::STAR))
                                .strong()
                                .color(theme::ACCENT_GREEN),
                        );
                        ui.label(
                            RichText::new(format!(
                                "Only '{focused_proc}' is streaming. All other windows are cloaked."
                            ))
                            .color(theme::TEXT_PRIMARY),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if theme::pill_button(
                                ui,
                                &format!("{} Exit Focus Mode", icons::WINDOW_RESTORE),
                                theme::ACCENT_GREEN,
                                egui::Color32::BLACK,
                                Vec2::new(150.0, 30.0),
                            )
                            .clicked()
                            {
                                self.engine.affinity_ctrl.exit_focus_mode();
                                self.windows = self.engine.active_windows();
                                self.status_notice =
                                    "Exited Focus Mode. All windows restored.".to_string();
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }

        // Top Command & Filter Bar (Ctrl+K focuses search)
        let focus_search = ctx_shortcut_search(ui.ctx());
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let search_w = (ui.available_width() * 0.24).clamp(150.0, 240.0);
                let search_resp = ui.add_sized(
                    Vec2::new(search_w, 30.0),
                    egui::TextEdit::singleline(&mut self.search_filter)
                        .vertical_align(Align::Center)
                        .hint_text(format!(
                            "{} Search apps... (Ctrl+K)",
                            icons::MAGNIFYING_GLASS
                        )),
                );
                if focus_search {
                    search_resp.request_focus();
                }

                ui.add_space(4.0);
                self.render_filter_chip(
                    ui,
                    FilterMode::All,
                    &format!("{} All", icons::TABLE_CELLS_LARGE),
                    theme::ACCENT_BLUE,
                );
                self.render_filter_chip(
                    ui,
                    FilterMode::Cloaked,
                    &format!("{} Cloaked", icons::EYE_SLASH),
                    theme::ACCENT_ROSE,
                );
                self.render_filter_chip(
                    ui,
                    FilterMode::Streaming,
                    &format!("{} Streaming", icons::EYE),
                    theme::ACCENT_GREEN,
                );

                ui.add_space(6.0);
                theme::toggle_switch(ui, &mut self.auto_refresh, "Auto");

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::pill_button(
                        ui,
                        &format!("{} Refresh", icons::ARROWS_ROTATE),
                        theme::BG_INPUT,
                        theme::TEXT_PRIMARY,
                        Vec2::new(90.0, 30.0),
                    )
                    .clicked()
                    {
                        self.refresh_windows();
                        self.status_notice = "Refreshed active windows list.".to_string();
                    }
                    if theme::pill_button(
                        ui,
                        &format!("{} Restore All", icons::ROTATE_RIGHT),
                        theme::BG_INPUT,
                        theme::TEXT_PRIMARY,
                        Vec2::new(108.0, 30.0),
                    )
                    .on_hover_text("Restore all tracked windows so stream can see them")
                    .clicked()
                    {
                        self.engine.affinity_ctrl.restore_all_windows();
                        self.windows = self.engine.active_windows();
                        self.status_notice =
                            "All windows restored to normal visibility.".to_string();
                    }
                    if theme::pill_button(
                        ui,
                        icons::CROP,
                        theme::BG_INPUT,
                        theme::ACCENT_GREEN,
                        Vec2::new(32.0, 30.0),
                    )
                    .on_hover_text("Stream-Safe Region Snip (F10)")
                    .clicked()
                    {
                        ScreenshotManager::start_interactive_snip(&self.engine.affinity_ctrl);
                        self.status_notice = "Stream-safe interactive snip started.".to_string();
                    }
                    if theme::pill_button(
                        ui,
                        icons::CAMERA,
                        theme::BG_INPUT,
                        theme::TEXT_PRIMARY,
                        Vec2::new(32.0, 30.0),
                    )
                    .on_hover_text("Zero-Leak Full Capture (F9)")
                    .clicked()
                    {
                        let (_, notice) =
                            ScreenshotManager::capture_screen(&self.engine.affinity_ctrl);
                        self.status_notice = notice;
                    }
                    let density_lbl = if self.compact_rows { "Compact" } else { "Comfy" };
                    if theme::pill_button(
                        ui,
                        density_lbl,
                        theme::BG_INPUT,
                        theme::TEXT_SECONDARY,
                        Vec2::new(68.0, 30.0),
                    )
                    .on_hover_text("Toggle table row density")
                    .clicked()
                    {
                        self.compact_rows = !self.compact_rows;
                    }
                });
            });
        });

        ui.add_space(8.0);

        // Dock & Privacy Control Bar
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("DOCK & PRIVACY:")
                        .size(12.5)
                        .strong()
                        .color(theme::ACCENT_GREEN),
                );
                ui.add_space(6.0);

                let mut dock_enabled = self.engine.affinity_ctrl.is_taskbar_icon_cloaking_enabled();
                if theme::toggle_switch(ui, &mut dock_enabled, "Floating Dock") {
                    self.engine
                        .affinity_ctrl
                        .set_taskbar_icon_cloaking_enabled(dock_enabled);
                    self.status_notice = if dock_enabled {
                        "Floating Dock ACTIVE: Cloaked apps float in frosted glass, hidden on stream!".to_string()
                    } else {
                        "Floating Dock disabled.".to_string()
                    };
                }

                ui.add_space(10.0);
                let mut full_tb = self.engine.affinity_ctrl.is_full_taskbar_cloaked();
                if theme::toggle_switch(ui, &mut full_tb, "Cloak Real Taskbar") {
                    self.engine.affinity_ctrl.set_full_taskbar_cloaked(full_tb);
                    self.status_notice = if full_tb {
                        "Entire Windows Taskbar is now CLOAKED from screen capture!".to_string()
                    } else {
                        "Windows Taskbar restored to stream capture.".to_string()
                    };
                }

                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::pill_button(
                        ui,
                        &format!("{} Reset Dock", icons::EXPAND),
                        theme::BG_INPUT,
                        theme::TEXT_SECONDARY,
                        Vec2::new(105.0, 28.0),
                    )
                    .clicked()
                    {
                        TaskbarOverlayManager::reset_dock_position();
                        self.status_notice = "Dock position reset to default top-right.".to_string();
                    }

                    let is_collapsed = TaskbarOverlayManager::is_collapsed();
                    let collapse_lbl = if is_collapsed {
                        format!("{} Expand Hub", icons::EXPAND)
                    } else {
                        format!("{} Collapse Hub", icons::COMPRESS)
                    };
                    if theme::pill_button(
                        ui,
                        &collapse_lbl,
                        theme::BG_INPUT,
                        theme::TEXT_SECONDARY,
                        Vec2::new(118.0, 28.0),
                    )
                    .clicked()
                    {
                        TaskbarOverlayManager::set_collapsed(!is_collapsed);
                        self.status_notice = if is_collapsed {
                            "Floating dock expanded to shelf.".to_string()
                        } else {
                            "Floating dock collapsed into compact bubble.".to_string()
                        };
                    }
                });
            });
        });

        ui.add_space(8.0);

        // Hero Stat Cards (Equal-width columns, properly stacked vertically)
        let total = self.windows.len();
        let cloaked = self.windows.iter().filter(|w| w.is_excluded_from_capture).count();
        let streaming = total.saturating_sub(cloaked);
        let focus_active = self.engine.affinity_ctrl.is_focus_mode_active();
        let avail_w = ui.available_width();

        if avail_w < 680.0 {
            ui.columns(2, |cols| {
                theme::stat_card(&mut cols[0], "Total Windows", &total.to_string(), theme::TEXT_PRIMARY);
                theme::stat_card(&mut cols[1], "Streaming", &streaming.to_string(), theme::ACCENT_GREEN);
            });
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                theme::stat_card(
                    &mut cols[0],
                    "Cloaked",
                    &cloaked.to_string(),
                    if cloaked > 0 { theme::ACCENT_ROSE_TEXT } else { theme::TEXT_MUTED },
                );
                theme::stat_card(
                    &mut cols[1],
                    "Stream Mode",
                    if focus_active { "Focus / Solo" } else { "Standard" },
                    if focus_active { theme::ACCENT_GOLD_TEXT } else { theme::ACCENT_GREEN },
                );
            });
        } else {
            ui.columns(4, |cols| {
                theme::stat_card(&mut cols[0], "Total Windows", &total.to_string(), theme::TEXT_PRIMARY);
                theme::stat_card(&mut cols[1], "Streaming", &streaming.to_string(), theme::ACCENT_GREEN);
                theme::stat_card(
                    &mut cols[2],
                    "Cloaked",
                    &cloaked.to_string(),
                    if cloaked > 0 { theme::ACCENT_ROSE_TEXT } else { theme::TEXT_MUTED },
                );
                theme::stat_card(
                    &mut cols[3],
                    "Stream Mode",
                    if focus_active { "Focus / Solo" } else { "Standard" },
                    if focus_active { theme::ACCENT_GOLD_TEXT } else { theme::ACCENT_GREEN },
                );
            });
        }

        ui.add_space(8.0);

        let query = self.search_filter.trim().to_lowercase();
        let my_pid = self.engine.current_pid();
        let focused_pid = self.engine.affinity_ctrl.focused_pid();

        let filtered: Vec<WindowInfo> = self
            .windows
            .iter()
            .filter(|w| match self.filter_mode {
                FilterMode::All => true,
                FilterMode::Cloaked => w.is_excluded_from_capture,
                FilterMode::Streaming => !w.is_excluded_from_capture,
            })
            .filter(|w| {
                if query.is_empty() {
                    true
                } else {
                    w.process_name.to_lowercase().contains(&query)
                        || w.window_title.to_lowercase().contains(&query)
                }
            })
            .cloned()
            .collect();

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let table_h = ui.available_height().max(180.0);
            TableBuilder::new(ui)
                .striped(true)
                .resizable(true)
                .auto_shrink([false, false])
                .cell_layout(Layout::left_to_right(Align::Center))
                .min_scrolled_height(0.0)
                .max_scroll_height(table_h)
                .column(Column::initial(118.0).at_least(105.0))
                .column(Column::initial(175.0).at_least(130.0))
                .column(Column::remainder().at_least(180.0))
                .column(Column::exact(242.0))
                .column(Column::exact(110.0))
                .header(28.0, |mut header| {
                    for title in [
                        "Status",
                        "Application",
                        "Window Title & Details",
                        "Stream Actions",
                        "Auto-Rule",
                    ] {
                        header.col(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .size(12.5)
                                    .strong()
                                    .color(theme::TEXT_SECONDARY),
                            );
                        });
                    }
                })
                .body(|mut body| {
                    let row_h = if self.compact_rows { 36.0 } else { 46.0 };
                    for win in &filtered {
                        let is_solo = focus_active && focused_pid == win.process_id;
                        let is_self = win.process_id == my_pid;
                        body.row(row_h, |mut row| {
                            row.col(|ui| {
                                theme::status_badge(ui, win.is_excluded_from_capture, is_solo);
                            });

                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    ui.horizontal(|ui| {
                                        let name_col = if is_self {
                                            theme::ACCENT_GREEN
                                        } else {
                                            theme::TEXT_PRIMARY
                                        };
                                        ui.label(
                                            RichText::new(&win.process_name)
                                                .size(13.0)
                                                .strong()
                                                .color(name_col),
                                        );
                                        if is_self {
                                            ui.label(
                                                RichText::new("[THIS APP]")
                                                    .size(10.5)
                                                    .color(theme::TEXT_MUTED),
                                            );
                                        }
                                    });
                                    ui.label(
                                        RichText::new(format!("PID: {}", win.process_id))
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                            });

                            row.col(|ui| {
                                ui.vertical(|ui| {
                                    let title_resp = ui.add(
                                        egui::Label::new(
                                            RichText::new(&win.window_title)
                                                .size(13.0)
                                                .color(theme::TEXT_PRIMARY),
                                        )
                                        .truncate(),
                                    );
                                    title_resp.on_hover_text(format!(
                                        "Title: {}\nProcess: {}\nPID: {}\nHWND: 0x{:X}\nExe: {}",
                                        win.window_title,
                                        win.process_name,
                                        win.process_id,
                                        win.hwnd,
                                        win.executable_path
                                    ));
                                    ui.label(
                                        RichText::new(format!("HWND: 0x{:X}", win.hwnd))
                                            .size(11.0)
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                            });

                            row.col(|ui| {
                                ui.horizontal(|ui| {
                                    if win.is_excluded_from_capture {
                                        if theme::pill_button(
                                            ui,
                                            &format!("{} Show", icons::EYE),
                                            theme::ACCENT_GREEN,
                                            egui::Color32::BLACK,
                                            Vec2::new(92.0, 28.0),
                                        )
                                        .on_hover_text("Make this window visible on stream")
                                        .clicked()
                                        {
                                            if self
                                                .engine
                                                .affinity_ctrl
                                                .set_window_excluded(win.hwnd, false)
                                            {
                                                self.status_notice = format!(
                                                    "Restored {} to stream capture.",
                                                    win.process_name
                                                );
                                                self.windows = self.engine.active_windows();
                                            }
                                        }
                                    } else if theme::pill_button(
                                        ui,
                                        &format!("{} Cloak", icons::EYE_SLASH),
                                        theme::ACCENT_ROSE,
                                        theme::TEXT_PRIMARY,
                                        Vec2::new(92.0, 28.0),
                                    )
                                    .on_hover_text("Make this window invisible to stream/recording")
                                    .clicked()
                                    {
                                        if self
                                            .engine
                                            .affinity_ctrl
                                            .set_window_excluded(win.hwnd, true)
                                        {
                                            self.status_notice = format!(
                                                "Cloaked {} from screen capture!",
                                                win.process_name
                                            );
                                            self.windows = self.engine.active_windows();
                                        }
                                    }

                                    if is_solo {
                                        if theme::pill_button(
                                            ui,
                                            &format!("{} Solo", icons::STAR),
                                            theme::ACCENT_GOLD,
                                            egui::Color32::BLACK,
                                            Vec2::new(90.0, 28.0),
                                        )
                                        .clicked()
                                        {
                                            self.engine.affinity_ctrl.exit_focus_mode();
                                            self.windows = self.engine.active_windows();
                                            self.status_notice =
                                                "Exited Solo Mode. All windows restored."
                                                    .to_string();
                                        }
                                    } else if theme::pill_button(
                                        ui,
                                        &format!("{} Solo", icons::CROSSHAIRS),
                                        theme::BG_CARD_HOVER,
                                        theme::TEXT_PRIMARY,
                                        Vec2::new(90.0, 28.0),
                                    )
                                    .on_hover_text(
                                        "Show ONLY this app on stream and cloak all others",
                                    )
                                    .clicked()
                                    {
                                        self.engine.affinity_ctrl.enter_focus_mode(
                                            win.process_id,
                                            &win.process_name,
                                            &self.windows,
                                        );
                                        self.windows = self.engine.active_windows();
                                        self.status_notice = format!(
                                            "Solo Mode engaged: Only {} is streaming!",
                                            win.process_name
                                        );
                                    }

                                    if theme::pill_button(
                                        ui,
                                        icons::CAMERA,
                                        theme::BG_INPUT,
                                        theme::TEXT_PRIMARY,
                                        Vec2::new(34.0, 28.0),
                                    )
                                    .on_hover_text(
                                        "Capture instant screenshot of this window to Clipboard & Disk",
                                    )
                                    .clicked()
                                    {
                                        let (_, notice) = ScreenshotManager::capture_window(
                                            win.hwnd,
                                            &self.engine.affinity_ctrl,
                                        );
                                        self.status_notice =
                                            format!("{notice} ({})", win.process_name);
                                    }
                                });
                            });

                            row.col(|ui| {
                                let mut is_auto =
                                    self.engine.config_mgr.should_auto_exclude(&win.process_name);
                                if ui
                                    .checkbox(&mut is_auto, "Always Hide")
                                    .on_hover_text(
                                        "Automatically cloak this application whenever it launches",
                                    )
                                    .changed()
                                {
                                    if is_auto {
                                        self.engine
                                            .config_mgr
                                            .add_auto_exclude(&win.process_name);
                                        self.status_notice = format!(
                                            "Added auto-hide rule for {}",
                                            win.process_name
                                        );
                                    } else {
                                        self.engine
                                            .config_mgr
                                            .remove_auto_exclude(&win.process_name);
                                        self.status_notice = format!(
                                            "Removed auto-hide rule for {}",
                                            win.process_name
                                        );
                                    }
                                }
                            });
                        });
                    }
                });
        });
    }

    fn render_filter_chip(
        &mut self,
        ui: &mut egui::Ui,
        mode: FilterMode,
        label: &str,
        active_col: egui::Color32,
    ) {
        let active = self.filter_mode == mode;
        let fill = if active { active_col } else { theme::BG_INPUT };
        let fg = if active {
            egui::Color32::WHITE
        } else {
            theme::TEXT_SECONDARY
        };
        if ui
            .add(
                egui::Button::new(RichText::new(label).size(12.5).color(fg))
                    .fill(fill)
                    .rounding(egui::Rounding::same(12.0)),
            )
            .clicked()
        {
            self.filter_mode = mode;
        }
    }

    fn render_focus_mode_tab(&mut self, ui: &mut egui::Ui) {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!("{} FOCUS MODE / SOLO STREAMING", icons::BULLSEYE))
                    .size(15.0)
                    .strong()
                    .color(theme::ACCENT_GREEN),
            );
            ui.add_space(6.0);
            ui.label(
                RichText::new(
                    "Focus Mode is the inverse of hiding apps. Instead of manually picking windows to cloak, \
                     select ONE application that you want to share (e.g. Visual Studio, Game, or Chrome), \
                     and GhostFrame automatically cloaks ALL other desktop windows in real-time.",
                )
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if self.engine.affinity_ctrl.is_focus_mode_active() {
                    let proc_name = self.engine.affinity_ctrl.focused_process_name();
                    let pid = self.engine.affinity_ctrl.focused_pid();
                    ui.label(
                        RichText::new(format!(
                            "Current Status: ACTIVE (Focused on: {proc_name}, PID: {pid})"
                        ))
                        .strong()
                        .color(theme::ACCENT_GREEN),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::pill_button(
                            ui,
                            &format!("{} Exit Focus", icons::WINDOW_RESTORE),
                            theme::ACCENT_ROSE,
                            theme::TEXT_PRIMARY,
                            Vec2::new(140.0, 32.0),
                        )
                        .clicked()
                        {
                            self.engine.affinity_ctrl.exit_focus_mode();
                            self.windows = self.engine.active_windows();
                            self.status_notice = "Exited Focus Mode.".to_string();
                        }
                    });
                } else {
                    ui.label(
                        RichText::new("Current Status: Inactive (Normal streaming mode)")
                            .color(theme::TEXT_MUTED),
                    );
                }
            });
        });

        ui.add_space(12.0);
        ui.label(
            RichText::new("Quick Launch Focus Mode (Click an app below to isolate it on stream):")
                .size(13.5)
                .strong()
                .color(theme::TEXT_PRIMARY),
        );
        ui.add_space(6.0);

        let my_pid = self.engine.current_pid();
        let mut unique_apps: Vec<(String, u32)> = Vec::new();
        for w in &self.windows {
            if w.process_id == my_pid {
                continue;
            }
            if !unique_apps.iter().any(|(_, p)| *p == w.process_id) {
                unique_apps.push((w.process_name.clone(), w.process_id));
            }
        }

        let focus_active = self.engine.affinity_ctrl.is_focus_mode_active();
        let focused_pid = self.engine.affinity_ctrl.focused_pid();

        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            let table_h = ui.available_height().max(160.0);
            TableBuilder::new(ui)
                .striped(true)
                .auto_shrink([false, false])
                .cell_layout(Layout::left_to_right(Align::Center))
                .max_scroll_height(table_h)
                .column(Column::remainder())
                .column(Column::exact(100.0))
                .column(Column::exact(140.0))
                .header(28.0, |mut header| {
                    for title in ["Process Name", "PID", "Action"] {
                        header.col(|ui| {
                            ui.label(
                                RichText::new(title)
                                    .size(12.5)
                                    .strong()
                                    .color(theme::TEXT_SECONDARY),
                            );
                        });
                    }
                })
                .body(|mut body| {
                    for (name, pid) in &unique_apps {
                        let is_solo = focus_active && focused_pid == *pid;
                        body.row(38.0, |mut row| {
                            row.col(|ui| {
                                ui.label(RichText::new(name).color(theme::TEXT_PRIMARY));
                            });
                            row.col(|ui| {
                                ui.label(RichText::new(pid.to_string()).color(theme::TEXT_MUTED));
                            });
                            row.col(|ui| {
                                if is_solo {
                                    if theme::pill_button(
                                        ui,
                                        &format!("{} Solo Active", icons::STAR),
                                        theme::ACCENT_GOLD,
                                        egui::Color32::BLACK,
                                        Vec2::new(122.0, 28.0),
                                    )
                                    .clicked()
                                    {
                                        self.engine.affinity_ctrl.exit_focus_mode();
                                        self.windows = self.engine.active_windows();
                                        self.status_notice = "Exited Focus Mode.".to_string();
                                    }
                                } else if theme::pill_button(
                                    ui,
                                    &format!("{} Solo App", icons::CROSSHAIRS),
                                    theme::ACCENT_GREEN,
                                    egui::Color32::BLACK,
                                    Vec2::new(122.0, 28.0),
                                )
                                .clicked()
                                {
                                    self.engine.affinity_ctrl.enter_focus_mode(
                                        *pid,
                                        name,
                                        &self.windows,
                                    );
                                    self.windows = self.engine.active_windows();
                                    self.status_notice =
                                        format!("Solo Mode engaged: Only {name} is streaming!");
                                }
                            });
                        });
                    }
                });
        });
    }

    fn render_auto_hide_rules_tab(&mut self, ui: &mut egui::Ui) {
        theme::card_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(format!(
                    "{} ALWAYS HIDE RULES (Automated Streamer Cloak)",
                    icons::SHIELD_HALVED
                ))
                .size(15.0)
                .strong()
                .color(theme::ACCENT_GREEN),
            );
            ui.add_space(4.0);
            ui.label(
                RichText::new(
                    "Any application matching these names will be instantly cloaked the moment it opens.",
                )
                .color(theme::TEXT_SECONDARY),
            );
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Quick Presets:").strong().color(theme::TEXT_PRIMARY));
                let presets = [
                    ("Discord", "discord.exe"),
                    ("WhatsApp", "whatsapp.exe"),
                    ("Telegram", "telegram.exe"),
                    ("Chrome", "chrome.exe"),
                    ("Spotify", "spotify.exe"),
                    ("Notepad", "notepad.exe"),
                ];
                for (label, proc_name) in presets {
                    if ui.button(format!("{} {label}", icons::PLUS)).clicked() {
                        self.engine.config_mgr.add_auto_exclude(proc_name);
                        self.status_notice = format!("Added preset rule: {proc_name}");
                    }
                }
            });
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            let input_w = (ui.available_width() - 170.0).clamp(160.0, 360.0);
            let edit_resp = ui.add_sized(
                Vec2::new(input_w, 32.0),
                egui::TextEdit::singleline(&mut self.new_rule_input)
                    .hint_text("Enter process name (e.g. slack.exe)..."),
            );
            let enter_pressed =
                edit_resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));

            let add_clicked = theme::pill_button(
                ui,
                &format!("{} Add Rule", icons::PLUS),
                theme::ACCENT_GREEN,
                egui::Color32::BLACK,
                Vec2::new(145.0, 32.0),
            )
            .clicked();

            if (add_clicked || enter_pressed) && !self.new_rule_input.trim().is_empty() {
                let proc_name = self.new_rule_input.trim().to_string();
                self.engine.config_mgr.add_auto_exclude(&proc_name);
                self.new_rule_input.clear();
                self.status_notice = format!("Added custom rule: {proc_name}");
            }
        });

        ui.add_space(10.0);

        let rules = self.engine.config_mgr.get_auto_exclude_list();
        if rules.is_empty() {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(
                        "No auto-hide rules configured yet. Click a quick preset above or type a process name.",
                    )
                    .color(theme::TEXT_MUTED),
                );
            });
        } else {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                let table_h = ui.available_height().max(160.0);
                TableBuilder::new(ui)
                    .striped(true)
                    .auto_shrink([false, false])
                    .cell_layout(Layout::left_to_right(Align::Center))
                    .max_scroll_height(table_h)
                    .column(Column::exact(60.0))
                    .column(Column::remainder())
                    .column(Column::exact(120.0))
                    .header(28.0, |mut header| {
                        for title in ["No.", "Process Name", "Manage"] {
                            header.col(|ui| {
                                ui.label(
                                    RichText::new(title)
                                        .size(12.5)
                                        .strong()
                                        .color(theme::TEXT_SECONDARY),
                                );
                            });
                        }
                    })
                    .body(|mut body| {
                        for (idx, rule) in rules.iter().enumerate() {
                            body.row(36.0, |mut row| {
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(format!("{}", idx + 1))
                                            .color(theme::TEXT_MUTED),
                                    );
                                });
                                row.col(|ui| {
                                    ui.label(
                                        RichText::new(format!("•  {rule}"))
                                            .color(theme::TEXT_PRIMARY),
                                    );
                                });
                                row.col(|ui| {
                                    if theme::pill_button(
                                        ui,
                                        &format!("{} Remove", icons::TRASH_CAN),
                                        theme::ACCENT_ROSE,
                                        theme::TEXT_PRIMARY,
                                        Vec2::new(102.0, 26.0),
                                    )
                                    .clicked()
                                    {
                                        self.engine.config_mgr.remove_auto_exclude(rule);
                                        self.status_notice = format!("Removed rule for {rule}");
                                    }
                                });
                            });
                        }
                    });
            });
        }
    }

    fn render_streaming_guide_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "{} 1. HOW HARDWARE CLOAKING WORKS IN OBS & DISCORD",
                        icons::SHIELD_HALVED
                    ))
                    .size(14.5)
                    .strong()
                    .color(theme::ACCENT_GREEN),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "GhostFrame operates directly at the Windows Desktop Window Manager (DWM) hardware compositor layer. \
                         When you cloak a window, Windows instructs the GPU compositor to exclude that window surface whenever \
                         screen capture frames are assembled. Because this is an OS-level exclusion, OBS Studio Display Capture, \
                         Discord Live Screen Share, Zoom, Teams, and screenshot tools CANNOT see the window. \
                         Meanwhile, Windows continues rendering the window to your physical monitor so you can use it normally!",
                    )
                    .color(theme::TEXT_SECONDARY),
                );
            });

            ui.add_space(10.0);

            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!(
                        "{} 2. ZERO-LEAK SCREENSHOTS & STREAM-SAFE SNIP TOOL",
                        icons::DESKTOP
                    ))
                    .size(14.5)
                    .strong()
                    .color(theme::ACCENT_GREEN),
                );
                ui.add_space(6.0);
                for line in [
                    "• PrtScn or F9: Instant full screenshot (composites cloaked windows directly offscreen; OBS never sees them!).",
                    "• Win + Shift + S or F10: Stream-Safe Interactive Snip Tool. Drag to crop, release to copy to clipboard.",
                    "• OBS Invisibility: The snip overlay itself has hardware capture exclusion, so your stream stays 100% clean!",
                    "• Auto-Save: Every screenshot and snip is placed on your Clipboard and saved to Pictures\\GhostFrame\\.",
                ] {
                    ui.label(RichText::new(line).color(theme::TEXT_SECONDARY));
                }
                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    let mut include_cloaked = ScreenshotManager::is_include_cloaked();
                    if theme::toggle_switch(
                        ui,
                        &mut include_cloaked,
                        "Include Cloaked Windows in Screenshots",
                    ) {
                        ScreenshotManager::set_include_cloaked(include_cloaked);
                        self.status_notice = if include_cloaked {
                            "Screenshots will include cloaked windows (Zero-Leak mode).".to_string()
                        } else {
                            "Screenshots will capture pure Stream View (cloaked apps omitted).".to_string()
                        };
                    }

                    ui.add_space(12.0);
                    if theme::pill_button(
                        ui,
                        &format!("{} Full Capture (F9)", icons::CAMERA),
                        theme::ACCENT_GREEN,
                        egui::Color32::BLACK,
                        Vec2::new(150.0, 30.0),
                    )
                    .clicked()
                    {
                        let (_, notice) =
                            ScreenshotManager::capture_screen(&self.engine.affinity_ctrl);
                        self.status_notice = notice;
                    }

                    if theme::pill_button(
                        ui,
                        &format!("{} Region Snip (F10)", icons::CROP),
                        theme::BG_INPUT,
                        theme::TEXT_PRIMARY,
                        Vec2::new(150.0, 30.0),
                    )
                    .clicked()
                    {
                        ScreenshotManager::start_interactive_snip(&self.engine.affinity_ctrl);
                        self.status_notice = "Stream-safe interactive snip started.".to_string();
                    }
                });
            });

            ui.add_space(10.0);

            theme::card_frame().show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(
                    RichText::new(format!("{} 3. PRIVACY & SAFETY GUARANTEE", icons::LOCK))
                        .size(14.5)
                        .strong()
                        .color(theme::ACCENT_GREEN),
                );
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "• Clicking [ Restore All ] or closing GhostFrame safely restores all windows to normal visibility.",
                    )
                    .color(theme::TEXT_SECONDARY),
                );
                ui.label(
                    RichText::new(
                        "• Process-wide cloaking automatically covers all child popups, dialogs, and context menus.",
                    )
                    .color(theme::TEXT_SECONDARY),
                );
            });
        });
    }
}

fn ctx_shortcut_search(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::K))
}
