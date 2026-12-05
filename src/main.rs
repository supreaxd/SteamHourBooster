#![windows_subsystem = "windows"]

mod app;
mod autostart;
mod crypto;
mod data;
mod debug_log;
mod file_dialog;
mod free_games;
#[cfg(target_os = "windows")]
mod glass;
mod http_client;
mod i18n;
mod inventory;
mod logger;
mod memory;
mod notifications;
mod ping;
mod system_monitor;
mod system_priority;
mod discord;
mod account_health;
mod qr_auth;
mod remote;
mod remote_host;
mod steam;
mod telegram;
mod trade_rules;
mod tray;
mod ui;
mod updater;

use eframe::egui;

const APP_ICON_PNG: &[u8] = include_bytes!("../assets/icon.png");

fn main() -> eframe::Result<()> {
    crate::updater::cleanup_old_executable();
    let args: Vec<String> = std::env::args().collect();
    let config = crate::data::AppConfig::load();

    // Keep the Windows autostart entry pointing at this executable and remove
    // any legacy duplicate registration before the UI starts.
    crate::autostart::sync_autostart_on_startup(config.settings.start_minimized);

    let start_minimized = args.iter().any(|arg| arg == "--minimized" || arg == "--tray" || arg == "--background")
        || config.settings.start_minimized;

    let mut viewport = egui::ViewportBuilder::default()
        .with_title("SupBooster")
        .with_inner_size([1250.0, 770.0])
        .with_min_inner_size([890.0, 550.0])
        .with_decorations(false)
        .with_transparent(true);

    if let Ok(icon) = eframe::icon_data::from_png_bytes(APP_ICON_PNG) {
        viewport = viewport.with_icon(icon);
    }

    if start_minimized {
        viewport = viewport.with_visible(false);
    }

    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };

    eframe::run_native(
        "SupBooster",
        options,
        Box::new(|cc| {
            // Steam eşya ve profil simgeleri için egui_extras image loaders kurulumu
            egui_extras::install_image_loaders(&cc.egui_ctx);

            // Windows Segoe UI Emoji & Segoe UI font desteği (buton & etiket metinleri dikeyde tam ortalı)
            let mut fonts = egui::FontDefinitions::default();
            if let Ok(emoji_bytes) = std::fs::read("C:\\Windows\\Fonts\\seguiemj.ttf") {
                let mut emoji_font = egui::FontData::from_owned(emoji_bytes);
                emoji_font.tweak.y_offset_factor = -0.04;
                fonts.font_data.insert("segoe_emoji".to_owned(), emoji_font);
                fonts.families.entry(egui::FontFamily::Proportional).or_default().push("segoe_emoji".to_owned());
                fonts.families.entry(egui::FontFamily::Monospace).or_default().push("segoe_emoji".to_owned());
            }
            if let Ok(segoe_bytes) = std::fs::read("C:\\Windows\\Fonts\\segoeui.ttf") {
                let mut ui_font = egui::FontData::from_owned(segoe_bytes);
                ui_font.tweak.y_offset_factor = -0.07;
                fonts.font_data.insert("segoe_ui".to_owned(), ui_font);
                fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "segoe_ui".to_owned());
            }
            cc.egui_ctx.set_fonts(fonts);
            cc.egui_ctx.tessellation_options_mut(|opts| {
                opts.feathering = true;
                opts.feathering_size_in_pixels = 1.0;
                opts.round_text_to_pixels = true;
            });

            Ok(Box::new(app::SteamBoosterApp::new(cc, start_minimized)))
        }),
    )
}
