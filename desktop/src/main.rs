#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod camera;
mod clipboard;
mod decode;
mod qr;
mod storage;
mod theme;
mod views;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1080.0, 760.0])
            .with_min_inner_size([900.0, 640.0])
            .with_drag_and_drop(true)
            .with_title("二维码闪显 · 桌面版")
            .with_icon(std::sync::Arc::new(theme::icon())),
        ..Default::default()
    };
    eframe::run_native(
        "QrFlash Desktop",
        options,
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
