//! Patina: prototype browser shell.
//!
//! Layout:
//!   engine/   – `Engine` trait + backends (Null placeholder, CEF skeleton)
//!   tabs.rs   – tab model + suspension candidates
//!   omnibox.rs– URL vs. search detection
//!   settings.rs – persisted settings, themes, per-site permissions
//!   plugins.rs  – plugin/hook system (keybindings, command palette, request
//!                 blocking, script automation)
//!   perf.rs   – maps settings to Chromium command-line switches
//!   app.rs    – egui UI (chrome) that ties everything together

mod app;
mod engine;
mod omnibox;
mod perf;
mod plugins;
mod settings;
mod tabs;

fn main() -> eframe::Result<()> {
    let opts = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([640.0, 400.0])
            .with_title("Patina")
            // Keep the native title bar visible. With a child WKWebView in this
            // window, hidden title-bar modes can cover egui's tab strip and toolbar.
            .with_fullsize_content_view(false),
        ..Default::default()
    };
    eframe::run_native(
        "Patina",
        opts,
        Box::new(|cc| Ok(Box::new(app::BrowserApp::new(cc)))),
    )
}
