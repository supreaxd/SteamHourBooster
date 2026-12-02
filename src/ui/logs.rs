use std::sync::{Mutex, OnceLock};
use eframe::egui::{self, Color32, FontId, RichText, ScrollArea, Ui, Vec2};
use crate::data::{CustomThemeColors, ThemeMode};
use crate::i18n::Strings;
use crate::logger::{clear_logs, export_logs_csv, export_logs_txt, get_logs, import_logs_file, LogLevel};
use crate::ui::components::prism_filter_pill;
use crate::ui::theme::ThemeEngine;

#[derive(Default)]
struct LogFilterState {
    level: Option<LogLevel>,
    query: String,
}

fn log_filter_state() -> &'static Mutex<LogFilterState> {
    static STATE: OnceLock<Mutex<LogFilterState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(LogFilterState::default()))
}

pub struct LogsView;

impl LogsView {
    pub fn draw(
        ui: &mut Ui,
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
    ) {
        ui.add_space(4.0);
        ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("📋 {}", strings.logs_title)).font(FontId::proportional(16.0)).strong());
                ui.add_space(12.0);

                let btn_min = Vec2::new(88.0, 30.0);

                if ui
                    .add(egui::Button::new(RichText::new(strings.pick("📥 Import", "📥 İçe Aktar", "📥 Импорт")).font(FontId::proportional(12.0))).min_size(btn_min))
                    .clicked()
                {
                    if let Some(path) = crate::file_dialog::pick_open_file(
                        strings.pick("Import Logs", "Log İçe Aktar", "Импорт логов"),
                        "Log / Text / CSV / JSON",
                        "log;txt;csv;json",
                    ) {
                        match import_logs_file(&path) {
                            Ok(n) => {
                                crate::logger::log_info(&format!("Log içe aktarıldı ({} kayıt): {}", n, path.display()));
                                crate::notifications::show_toast(
                                    "SupBooster",
                                    &format!("{} ({})", strings.pick("Logs imported!", "Loglar içe aktarıldı!", "Логи импортированы!"), n),
                                );
                            }
                            Err(e) => {
                                crate::logger::log_error(&e);
                                crate::notifications::show_toast("SupBooster", &e);
                            }
                        }
                    }
                }

                if ui
                    .add(egui::Button::new(RichText::new(strings.pick("📄 Export CSV", "📄 CSV Dışa Aktar", "📄 Экспорт CSV")).font(FontId::proportional(12.0))).min_size(btn_min))
                    .clicked()
                {
                    if let Some(path) = crate::file_dialog::pick_save_file(
                        strings.pick("Export Logs CSV", "Logları CSV Olarak Kaydet", "Экспорт логов CSV"),
                        "steambooster_logs.csv",
                        "CSV Files",
                        "csv",
                    ) {
                        match export_logs_csv(&path) {
                            Ok(()) => {
                                crate::logger::log_info(&format!("Loglar CSV'ye aktarıldı: {}", path.display()));
                                crate::notifications::show_toast(
                                    "SupBooster",
                                    strings.pick("Logs exported to CSV!", "Loglar CSV'ye aktarıldı!", "Логи экспортированы в CSV!"),
                                );
                            }
                            Err(e) => {
                                crate::logger::log_error(&e);
                                crate::notifications::show_toast("SupBooster", &e);
                            }
                        }
                    }
                }

                if ui
                    .add(egui::Button::new(RichText::new(strings.pick("📝 Export TXT", "📝 TXT Dışa Aktar", "📝 Экспорт TXT")).font(FontId::proportional(12.0))).min_size(btn_min))
                    .clicked()
                {
                    if let Some(path) = crate::file_dialog::pick_save_file(
                        strings.pick("Export Logs TXT", "Logları TXT Olarak Kaydet", "Экспорт логов TXT"),
                        "steambooster_logs.txt",
                        "Text Files",
                        "txt",
                    ) {
                        match export_logs_txt(&path) {
                            Ok(()) => {
                                crate::logger::log_info(&format!("Loglar TXT'ye aktarıldı: {}", path.display()));
                                crate::notifications::show_toast(
                                    "SupBooster",
                                    strings.pick("Logs exported to TXT!", "Loglar TXT'ye aktarıldı!", "Логи экспортированы в TXT!"),
                                );
                            }
                            Err(e) => {
                                crate::logger::log_error(&e);
                                crate::notifications::show_toast("SupBooster", &e);
                            }
                        }
                    }
                }

                if ui
                    .add(egui::Button::new(RichText::new(strings.btn_copy_logs).font(FontId::proportional(12.0))).min_size(btn_min))
                    .clicked()
                {
                    let logs = get_logs();
                    let all_text = logs
                        .iter()
                        .map(|e| format!("[{}] {}", e.timestamp, e.message))
                        .collect::<Vec<_>>()
                        .join("\n");
                    ui.ctx().copy_text(all_text);
                }

                if ui
                    .add(egui::Button::new(RichText::new(strings.btn_clear_logs).font(FontId::proportional(12.0)).color(Color32::from_rgb(255, 130, 130))).min_size(btn_min))
                    .clicked()
                {
                    clear_logs();
                }
            });

            ui.add_space(6.0);
            let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);
            let mut st = log_filter_state().lock().unwrap();
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut st.query)
                        .hint_text(strings.pick("Search logs or account...", "Log veya hesap ara...", "Поиск по логам или аккаунту..."))
                        .desired_width(210.0),
                );
                if !st.query.is_empty() && ui.small_button("✕").clicked() {
                    st.query.clear();
                }
                ui.add_space(6.0);
                if prism_filter_pill(ui, strings.pick("All", "Tümü", "Все"), None, st.level.is_none(), accent, theme_mode).clicked() {
                    st.level = None;
                }
                if prism_filter_pill(ui, "Info", None, st.level == Some(LogLevel::Info), accent, theme_mode).clicked() {
                    st.level = Some(LogLevel::Info);
                }
                if prism_filter_pill(ui, strings.pick("Success", "Başarılı", "Успех"), None, st.level == Some(LogLevel::Success), accent, theme_mode).clicked() {
                    st.level = Some(LogLevel::Success);
                }
                if prism_filter_pill(ui, strings.pick("Warn", "Uyarı", "Пред."), None, st.level == Some(LogLevel::Warn), accent, theme_mode).clicked() {
                    st.level = Some(LogLevel::Warn);
                }
                if prism_filter_pill(ui, strings.pick("Error", "Hata", "Ошибка"), None, st.level == Some(LogLevel::Error), accent, theme_mode).clicked() {
                    st.level = Some(LogLevel::Error);
                }
            });
        });
        ui.add_space(6.0);

        let (filter_lvl, filter_q) = {
            let st = log_filter_state().lock().unwrap();
            (st.level, st.query.trim().to_lowercase())
        };

        ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
            let available_h = (ui.available_height() - 12.0).max(200.0);
            ScrollArea::vertical()
                .id_salt("live_logs_tab_scroll")
                .max_height(available_h)
                .auto_shrink([false, false])
                .stick_to_bottom(true)
                .show(ui, |ui| {
                    let logs = get_logs();
                    let filtered: Vec<_> = logs
                        .iter()
                        .filter(|e| {
                            if let Some(lvl) = filter_lvl {
                                if e.level != lvl {
                                    return false;
                                }
                            }
                            if !filter_q.is_empty() && !e.message.to_lowercase().contains(&filter_q) {
                                return false;
                            }
                            true
                        })
                        .collect();

                    if filtered.is_empty() {
                        ui.label(
                            RichText::new(strings.pick(
                                "No matching system activity.",
                                "Eşleşen sistem kaydı yok.",
                                "Нет подходящих записей.",
                            ))
                            .font(FontId::proportional(12.0))
                            .color(Color32::from_rgb(110, 130, 150)),
                        );
                    } else {
                        for entry in filtered {
                            ui.horizontal_wrapped(|ui| {
                                let (color, prefix) = match entry.level {
                                    LogLevel::Success => (Color32::from_rgb(90, 215, 120), "✔"),
                                    LogLevel::Error => (Color32::from_rgb(255, 100, 100), "✖"),
                                    LogLevel::Warn => (Color32::from_rgb(255, 185, 60), "⚠"),
                                    LogLevel::Info => (Color32::from_rgb(140, 170, 205), "ℹ"),
                                };

                                ui.label(
                                    RichText::new(&entry.timestamp)
                                        .font(FontId::monospace(11.0))
                                        .color(Color32::from_rgb(90, 110, 130)),
                                );
                                ui.label(
                                    RichText::new(prefix)
                                        .font(FontId::monospace(11.5))
                                        .color(color),
                                );
                                ui.label(
                                    RichText::new(&entry.message)
                                        .font(FontId::proportional(12.0))
                                        .color(color),
                                );
                            });
                        }
                    }
                });
        });
    }
}
