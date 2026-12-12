
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod export;
mod fluent;
mod history;
#[cfg(target_os = "linux")]
mod linux_desktop;
mod memory;
mod models;
mod search;
mod ui;

use eframe::egui;
use models::{MIN_HEIGHT, MIN_WIDTH};

const APP_ID: &str = "find-text-in-files-rust";
const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");
#[cfg(target_os = "linux")]
const APP_ICON_SVG: &[u8] = include_bytes!("../assets/icon.svg");

fn load_app_icon() -> Option<egui::IconData> {
    eframe::icon_data::from_png_bytes(APP_ICON_PNG).ok()
}

fn main() -> eframe::Result<()> {
    #[cfg(target_os = "linux")]
    linux_desktop::ensure_desktop_integration(APP_ID, APP_ICON_PNG, APP_ICON_SVG);

    let (history_path, history_fallback_path) = history::history_paths();
    let history = history::load_history(&history_path, history_fallback_path.as_deref());
    let initial_size = history.sanitized_window_size();

    let title = format!(
        "Find Text In Files - {} (build {}) - {} - Germano Helmute Schreiber",
        env!("CARGO_PKG_VERSION"),
        env!("APP_BUILD_NUMBER"),
        env!("APP_BUILD_DATE"),
    );

    let mut viewport = egui::ViewportBuilder::default()
        .with_app_id(APP_ID)
        .with_inner_size(fluent::initial_size(initial_size)) // FLUENT_SIZE=LxA só para conferir a tela
        .with_min_inner_size([MIN_WIDTH, MIN_HEIGHT])
        .with_title(title);

    if let Some(icon) = load_app_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        APP_ID,
        options,
        Box::new(move |cc| {
            Ok(Box::new(ui::FindTextApp::new(
                cc,
                history,
                history_path,
                history_fallback_path,
            )))
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_app_icon_loads_valid_rgba() {
        let icon = load_app_icon().expect("Ícone embutido deve ser um PNG válido");
        assert_eq!(icon.width, 256);
        assert_eq!(icon.height, 256);
        assert_eq!(icon.rgba.len(), 256 * 256 * 4);

        let (pixels, _) = icon.rgba.as_chunks::<4>();
        let has_transparency = pixels.iter().any(|px| px[3] < 255);
        let has_opaque = pixels.iter().any(|px| px[3] == 255);
        assert!(has_transparency, "Ícone deve ter cantos transparentes");
        assert!(has_opaque, "Ícone deve ter conteúdo visível opaco");
    }
}
