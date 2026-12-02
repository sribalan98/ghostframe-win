#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod icons;
mod theme;

use eframe::egui;
use ghostframe_core::init_window_style;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};

use app::GhostFrameApp;

fn load_app_icon() -> Option<egui::IconData> {
    let png_bytes = include_bytes!("../../resources/ghostframe.png");
    let img = image::load_from_memory(png_bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width,
        height,
    })
}

fn configure_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();

    if let Ok(segoe_bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
        fonts.font_data.insert(
            "segoe_ui".to_owned(),
            egui::FontData::from_owned(segoe_bytes),
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.insert(0, "segoe_ui".to_owned());
        }
    }

    // Add Windows symbol & emoji fallbacks so Unicode window titles never render tofu boxes
    for (name, path) in [
        ("segoe_sym", "C:\\Windows\\Fonts\\seguisym.ttf"),
        ("segoe_emj", "C:\\Windows\\Fonts\\seguiemj.ttf"),
    ] {
        if let Ok(bytes) = std::fs::read(path) {
            fonts
                .font_data
                .insert(name.to_owned(), egui::FontData::from_owned(bytes));
            if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                family.push(name.to_owned());
            }
        }
    }

    let fa_bytes: &[u8] = include_bytes!("../../resources/fonts/fa-solid-900.ttf");
    fonts.font_data.insert(
        "fa_solid".to_owned(),
        egui::FontData::from_static(fa_bytes),
    );
    if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
        family.push("fa_solid".to_owned());
    }

    ctx.set_fonts(fonts);
}

fn extract_win32_hwnd(cc: &eframe::CreationContext<'_>) -> u64 {
    if let Ok(handle) = cc.window_handle() {
        if let RawWindowHandle::Win32(win32) = handle.as_raw() {
            return win32.hwnd.get() as u64;
        }
    }
    0
}

fn main() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("GhostFrame - Stream Capture Cloaker")
        .with_inner_size([1260.0, 820.0])
        .with_min_inner_size([720.0, 520.0]);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }

    let options = eframe::NativeOptions {
        viewport,
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        "GhostFrame",
        options,
        Box::new(|cc| {
            configure_fonts(&cc.egui_ctx);
            theme::apply_theme(&cc.egui_ctx);
            let hwnd = extract_win32_hwnd(cc);
            init_window_style(hwnd);
            Ok(Box::new(GhostFrameApp::new(hwnd)))
        }),
    )
}
