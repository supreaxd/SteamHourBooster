use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use eframe::egui::{self, Color32, FontId, RichText, ScrollArea, Ui};
use crate::autostart;
use crate::data::{AppSettings, CustomThemeColors, DisplayCurrency, ThemeMode};
use crate::i18n::{Language, Strings};
use crate::ui::components::muted_text;
use crate::ui::theme::ThemeEngine;

pub struct SettingsView {
    pub autostart_reg: bool,
    pub autostart_minimized: bool,
    pub autostart_task_service: bool,
    pub pending_ui_scale: Option<f32>,
    pub surface_hsva: egui::ecolor::Hsva,
    pub text_hsva: egui::ecolor::Hsva,
    pub accent_hsva: egui::ecolor::Hsva,
    pub synced_rgb: Option<([u8; 3], [u8; 3], [u8; 3])>,
    pub ram_status_msg: Option<String>,
    pub new_proxy_input: String,
    pub is_testing_proxies: Arc<AtomicBool>,
    pub proxy_test_results: Arc<Mutex<Vec<(String, Result<(u128, String), String>)>>>,
}

fn rgb_u8_to_hsva(rgb: [u8; 3]) -> egui::ecolor::Hsva {
    egui::ecolor::Hsva::from_rgb([rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0])
}

fn hsva_to_rgb_u8(hsva: egui::ecolor::Hsva) -> [u8; 3] {
    let rgb = hsva.to_rgb();
    [
        (rgb[0].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[1].clamp(0.0, 1.0) * 255.0).round() as u8,
        (rgb[2].clamp(0.0, 1.0) * 255.0).round() as u8,
    ]
}

impl SettingsView {
    pub fn new() -> Self {
        let def = CustomThemeColors::dark_default();
        Self {
            autostart_reg: autostart::is_registry_autostart_enabled(),
            autostart_minimized: false,
            autostart_task_service: autostart::is_task_scheduler_enabled(),
            pending_ui_scale: None,
            surface_hsva: rgb_u8_to_hsva(def.surface),
            text_hsva: rgb_u8_to_hsva(def.text),
            accent_hsva: rgb_u8_to_hsva(def.accent),
            synced_rgb: None,
            ram_status_msg: None,
            new_proxy_input: String::new(),
            is_testing_proxies: Arc::new(AtomicBool::new(false)),
            proxy_test_results: Arc::new(Mutex::new(Vec::new())),
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        settings: &mut AppSettings,
        updater: &crate::updater::UpdateManager,
        strings: &Strings,
    ) {
        let colors = settings.custom_colors.clone();
        let theme_mode = settings.theme_mode;
        let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);

        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // ─── 1. APPEARANCE & THEME ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                ui.label(RichText::new(strings.sec_appearance_theme).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);

                // Theme Mode Selector
                ui.label(RichText::new(strings.pick("Theme Mode:", "Tema Modu:", "Режим темы:")).font(FontId::proportional(12.0)));
                ui.horizontal_wrapped(|ui| {
                    if ui.selectable_label(settings.theme_mode == ThemeMode::Dark, strings.theme_dark).clicked() {
                        settings.theme_mode = ThemeMode::Dark;
                        let lum = (settings.custom_colors.text[0] as u32 * 299 + settings.custom_colors.text[1] as u32 * 587 + settings.custom_colors.text[2] as u32 * 114) / 1000;
                        if lum < 70 {
                            settings.custom_colors.text = [198, 212, 223];
                            settings.custom_colors.surface = [22, 26, 36];
                        }
                    }
                    if ui.selectable_label(settings.theme_mode == ThemeMode::Light, strings.theme_light).clicked() {
                        settings.theme_mode = ThemeMode::Light;
                        settings.custom_colors.text = [16, 20, 26];
                        let lum = (settings.custom_colors.surface[0] as u32 * 299 + settings.custom_colors.surface[1] as u32 * 587 + settings.custom_colors.surface[2] as u32 * 114) / 1000;
                        if lum < 160 {
                            settings.custom_colors.surface = [245, 247, 250];
                        }
                    }
                    if ui.selectable_label(settings.theme_mode == ThemeMode::System, strings.theme_system).clicked() {
                        settings.theme_mode = ThemeMode::System;
                    }

                    if ui.selectable_label(settings.theme_mode == ThemeMode::HyperGlass, strings.theme_hyperglass).clicked() {
                        settings.theme_mode = ThemeMode::HyperGlass;
                        let lum = (settings.custom_colors.text[0] as u32 * 299 + settings.custom_colors.text[1] as u32 * 587 + settings.custom_colors.text[2] as u32 * 114) / 1000;
                        if lum < 70 {
                            settings.custom_colors.text = [225, 235, 245];
                            settings.custom_colors.surface = [18, 22, 32];
                        }
                    }
                });

                // Tema ön ayarları
                ui.add_space(4.0);
                ui.label(RichText::new(strings.pick("Theme Presets:", "Tema Ön Ayarları:", "Предустановки темы:")).font(FontId::proportional(11.5)).strong());
                ui.horizontal_wrapped(|ui| {
                    if ui.button(RichText::new("Nord").font(FontId::proportional(10.5))).clicked() {
                        settings.custom_colors = CustomThemeColors { surface: [46, 52, 64], text: [216, 222, 233], accent: [136, 192, 208], ..settings.custom_colors.clone() };
                        settings.theme_mode = ThemeMode::HyperGlass;
                    }
                    if ui.button(RichText::new("Dracula").font(FontId::proportional(10.5))).clicked() {
                        settings.custom_colors = CustomThemeColors { surface: [40, 42, 54], text: [248, 248, 242], accent: [189, 147, 249], ..settings.custom_colors.clone() };
                        settings.theme_mode = ThemeMode::HyperGlass;
                    }
                    if ui.button(RichText::new("Solarized Dark").font(FontId::proportional(10.5))).clicked() {
                        settings.custom_colors = CustomThemeColors { surface: [7, 54, 66], text: [238, 232, 213], accent: [42, 161, 152], ..settings.custom_colors.clone() };
                        settings.theme_mode = ThemeMode::HyperGlass;
                    }
                    if ui.button(RichText::new(strings.pick("Default", "Varsayılan", "По умолчанию")).font(FontId::proportional(10.5))).clicked() {
                        settings.custom_colors = CustomThemeColors::dark_default();
                        settings.theme_mode = ThemeMode::Dark;
                    }
                });

                if settings.theme_mode == ThemeMode::HyperGlass {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(strings.pick(
                            "✨ HyperGlass renders live frosted acrylic glass with adjustable frost, tint, refraction, saturation and surface wash.",
                            "✨ HyperGlass; bulanıklık, ton, kenar kırılması, doygunluk ve yüzey örtüsü ayarlarıyla canlı buzlu cam sunar.",
                            "✨ HyperGlass отображает живое матовое стекло с настройкой размытия, оттенка, преломления, насыщенности и покрытия.",
                        ))
                            .font(FontId::proportional(11.0))
                            .color(Color32::from_rgb(100, 190, 240)),
                    );
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                // Color Customization (Lossless persistent HSVA pickers — zero premultiplied decay or hue snap)
                ui.label(RichText::new(strings.pick("🎨 Color Customization:", "🎨 Renk Özelleştirme:", "🎨 Настройка цветов:")).font(FontId::proportional(13.0)).strong());
                ui.add_space(4.0);

                let current_triplet = (
                    settings.custom_colors.surface,
                    settings.custom_colors.text,
                    settings.custom_colors.accent,
                );
                if self.synced_rgb != Some(current_triplet) {
                    self.surface_hsva = rgb_u8_to_hsva(settings.custom_colors.surface);
                    self.text_hsva = rgb_u8_to_hsva(settings.custom_colors.text);
                    self.accent_hsva = rgb_u8_to_hsva(settings.custom_colors.accent);
                    self.synced_rgb = Some(current_triplet);
                }

                ui.columns(3, |cols| {
                    // Window Surface / Tint Color
                    cols[0].vertical(|ui| {
                        ui.label(RichText::new(strings.label_surface_color).font(FontId::proportional(11.5)));
                        if egui::color_picker::color_edit_button_hsva(
                            ui,
                            &mut self.surface_hsva,
                            egui::color_picker::Alpha::Opaque,
                        )
                        .changed()
                        {
                            settings.custom_colors.surface = hsva_to_rgb_u8(self.surface_hsva);
                            self.synced_rgb = Some((
                                settings.custom_colors.surface,
                                settings.custom_colors.text,
                                settings.custom_colors.accent,
                            ));
                        }
                    });

                    // Text Color
                    cols[1].vertical(|ui| {
                        ui.label(RichText::new(strings.label_text_color).font(FontId::proportional(11.5)));
                        if egui::color_picker::color_edit_button_hsva(
                            ui,
                            &mut self.text_hsva,
                            egui::color_picker::Alpha::Opaque,
                        )
                        .changed()
                        {
                            settings.custom_colors.text = hsva_to_rgb_u8(self.text_hsva);
                            self.synced_rgb = Some((
                                settings.custom_colors.surface,
                                settings.custom_colors.text,
                                settings.custom_colors.accent,
                            ));
                        }
                    });

                    // Accent Color
                    cols[2].vertical(|ui| {
                        ui.label(RichText::new(strings.label_accent_color).font(FontId::proportional(11.5)));
                        if egui::color_picker::color_edit_button_hsva(
                            ui,
                            &mut self.accent_hsva,
                            egui::color_picker::Alpha::Opaque,
                        )
                        .changed()
                        {
                            settings.custom_colors.accent = hsva_to_rgb_u8(self.accent_hsva);
                            self.synced_rgb = Some((
                                settings.custom_colors.surface,
                                settings.custom_colors.text,
                                settings.custom_colors.accent,
                            ));
                        }
                    });
                });

                ui.add_space(6.0);
                if ui.button(RichText::new(strings.btn_reset_theme_colors).font(FontId::proportional(11.5))).clicked() {
                    settings.custom_colors = if settings.theme_mode == ThemeMode::Light {
                        CustomThemeColors::light_default()
                    } else {
                        CustomThemeColors::dark_default()
                    };
                }

                if settings.theme_mode == ThemeMode::HyperGlass {
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(strings.pick(
                                "✨ HyperGlass Optical Controls",
                                "✨ HyperGlass Optik Ayarları",
                                "✨ Настройки HyperGlass",
                            ))
                            .font(FontId::proportional(12.5))
                            .strong(),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .button(
                                    RichText::new(strings.pick(
                                        "Reset to defaults",
                                        "Varsayılana dön",
                                        "Сбросить",
                                    ))
                                    .font(FontId::proportional(11.0)),
                                )
                                .clicked()
                            {
                                settings.custom_colors.reset_hyperglass();
                            }
                        });
                    });
                    ui.add_space(4.0);

                    let hg_rows: [(&str, &str, &str, &str, &str, &str, &mut u8); 5] = [
                        (
                            "Frost", "Bulanıklık", "Размытие",
                            "Backdrop blur radius (0 = clear glass, 100 = deep frost)",
                            "Arka plan bulanıklık yarıçapı (0 = berrak cam, 100 = yoğun buz)",
                            "Радиус размытия фона (0 = чистое стекло, 100 = сильное)",
                            &mut settings.custom_colors.hg_frost,
                        ),
                        (
                            "Tint", "Ton", "Оттенок",
                            "Surface color tint and contrast balance over wallpaper",
                            "Arka plan üzerindeki renk tonu ve kontrast dengesi",
                            "Баланс тонировки и контрастности поверх фона",
                            &mut settings.custom_colors.hg_tint,
                        ),
                        (
                            "Refraction", "Kenar Kırılması", "Преломление",
                            "Optical glass edge refraction depth around window & cards",
                            "Pencere ve kart kenarlarındaki optik ışık kırılma derinliği",
                            "Глубина оптического преломления по краям окна и карточек",
                            &mut settings.custom_colors.hg_refraction,
                        ),
                        (
                            "Saturation", "Renk Doygunluğu", "Насыщенность",
                            "Color vibrance of the frosted backdrop behind the window",
                            "Pencere arkasındaki buzlu arka planın renk canlılığı",
                            "Насыщенность цветов размытого фона за окном",
                            &mut settings.custom_colors.hg_saturation,
                        ),
                        (
                            "Surface Wash", "Yüzey Örtüsü", "Покрытие",
                            "Opacity of panels, cards and sidebar glass wash over backdrop",
                            "Panel, kart ve kenar çubuğu cam katmanının opaklık yoğunluğu",
                            "Плотность матового слоя панелей, карточек и боковой панели",
                            &mut settings.custom_colors.hg_surface,
                        ),
                    ];

                    for (en_t, tr_t, ru_t, en_d, tr_d, ru_d, val) in hg_rows {
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(strings.pick(en_t, tr_t, ru_t))
                                    .font(FontId::proportional(11.5))
                                    .strong(),
                            );
                            let mut v = (*val).min(100);
                            if ui.add(egui::Slider::new(&mut v, 0..=100)).changed() {
                                *val = v;
                            }
                        });
                        let desc_color = ui.visuals().weak_text_color();
                        ui.label(
                            RichText::new(strings.pick(en_d, tr_d, ru_d))
                                .font(FontId::proportional(10.5))
                                .color(desc_color),
                        );
                        ui.add_space(3.0);
                    }

                    ui.add_space(4.0);
                    ui.checkbox(
                        &mut settings.custom_colors.hg_freeze_behind,
                        strings.pick(
                            "Freeze glass when window is unfocused (saves CPU)",
                            "Pencere odakta değilken camı dondur (CPU tasarrufu)",
                            "Замораживать стекло без фокуса (экономия CPU)",
                        ),
                    );

                    #[cfg(target_os = "windows")]
                    {
                        let mode_label = match crate::glass::capture_mode() {
                            crate::glass::CaptureMode::Session => strings.pick(
                                "Engine: DirectComposition + D3D11 (WGC Session Exclusion)",
                                "Motor: DirectComposition + D3D11 (WGC Oturum Hariç Tutma)",
                                "Движок: DirectComposition + D3D11 (WGC Session)",
                            ),
                            crate::glass::CaptureMode::Affinity => strings.pick(
                                "Engine: DirectComposition + D3D11 (DXGI Display Affinity)",
                                "Motor: DirectComposition + D3D11 (DXGI Ekran Hariç Tutma)",
                                "Движок: DirectComposition + D3D11 (DXGI Affinity)",
                            ),
                            crate::glass::CaptureMode::Off => strings.pick(
                                "Engine: Starting DirectComposition + D3D11...",
                                "Motor: DirectComposition + D3D11 başlatılıyor...",
                                "Движок: Запуск DirectComposition + D3D11...",
                            ),
                        };
                        ui.add_space(2.0);
                        ui.label(
                            RichText::new(mode_label)
                                .font(FontId::proportional(10.5))
                                .color(ui.visuals().weak_text_color()),
                        );
                    }
                }

                ui.add_space(6.0);

                // Language selection
                ui.label(RichText::new(strings.sec_language).font(FontId::proportional(12.5)).strong());
                ui.horizontal(|ui| {
                    ui.selectable_value(&mut settings.language, Language::English, "EN English");
                    ui.selectable_value(&mut settings.language, Language::Turkish, "🇹🇷 Türkçe");
                    ui.selectable_value(&mut settings.language, Language::Russian, "🇷🇺 Русский");
                });

                ui.add_space(6.0);

                // UI Zoom / Scale slider (committed only on release to avoid coordinate oscillation while dragging)
                ui.label(RichText::new(strings.label_ui_scale).font(FontId::proportional(12.0)));
                let mut draft_scale = self.pending_ui_scale.unwrap_or(settings.ui_scale);
                ui.horizontal(|ui| {
                    let slider_resp = ui.add(egui::Slider::new(&mut draft_scale, 0.8..=1.5).step_by(0.05).text("x"));
                    if slider_resp.dragged() {
                        self.pending_ui_scale = Some(draft_scale);
                    } else if self.pending_ui_scale.is_some() || slider_resp.changed() {
                        settings.ui_scale = draft_scale;
                        self.pending_ui_scale = None;
                    }
                    if ui.button(strings.zoom_reset_btn).clicked() {
                        settings.ui_scale = 1.0;
                        self.pending_ui_scale = None;
                    }
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // --- Yeni Özellikler: Compact Mode, Always On Top, Kısayollar ---
                ui.label(RichText::new(strings.pick("🪟 Window & UI", "🪟 Pencere & Arayüz", "🪟 Окно и интерфейс")).font(FontId::proportional(12.0)).strong());
                ui.add_space(4.0);
                ui.checkbox(&mut settings.compact_mode, strings.pick("Compact Mode", "Sıkışık Mod (Compact)", "Компактный режим"));
                ui.checkbox(&mut settings.always_on_top, strings.pick("Always On Top", "Her Zaman Üstte", "Поверх всех окон"));
                ui.checkbox(&mut settings.keyboard_shortcuts_enabled, strings.pick("Enable Keyboard Shortcuts", "Klavye Kısayollarını Etkinleştir", "Включить горячие клавиши"));
                ui.checkbox(&mut settings.export_logs_on_exit, strings.pick("Export Logs on Exit", "Çıkışta Logları Kaydet", "Экспорт логов при выходе"));

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

                // --- Sistem Özellikleri ---
                ui.label(RichText::new(strings.pick("🖥️ System Features", "🖥️ Sistem Özellikleri", "🖥️ Системные функции")).font(FontId::proportional(12.0)).strong());
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new(strings.pick("Process Priority:", "İşlem Önceliği:", "Приоритет процесса:")).font(FontId::proportional(11.0)));
                    egui::ComboBox::from_id_salt("process_priority")
                        .selected_text(&settings.process_priority)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut settings.process_priority, "Normal".to_string(), strings.pick("Normal", "Normal", "Нормальный"));
                            ui.selectable_value(&mut settings.process_priority, "BelowNormal".to_string(), strings.pick("Below Normal", "Aşağı Normal", "Ниже нормального"));
                            ui.selectable_value(&mut settings.process_priority, "Idle".to_string(), strings.pick("Idle", "Boşta", "Простой"));
                        });
                });
                ui.checkbox(&mut settings.prevent_sleep, strings.pick("Prevent Sleep During Boost", "Uykuyu Engelle (Boost sırasında)", "Запрет сна во время буста"));

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(4.0);

            });

            ui.add_space(8.0);

            // ─── 2. STARTUP & SYSTEM TRAY ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                ui.label(RichText::new(strings.sec_startup).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);

                // Windows registry autostart
                let mut reg_auto = self.autostart_reg;
                if ui.checkbox(&mut reg_auto, strings.opt_autostart).changed() {
                    self.autostart_reg = reg_auto;
                    let _ = autostart::set_registry_autostart(reg_auto, settings.start_minimized);
                }

                // Start minimized
                if ui.checkbox(&mut settings.start_minimized, strings.opt_start_minimized).changed() {
                    if self.autostart_reg {
                        let _ = autostart::set_registry_autostart(true, settings.start_minimized);
                    }
                    if self.autostart_task_service {
                        let _ = autostart::register_task_scheduler(settings.start_minimized);
                    }
                }

                // Minimize to tray on close
                ui.checkbox(&mut settings.minimize_to_tray, strings.opt_minimize_to_tray);

                // Auto-start boost on launch
                ui.checkbox(&mut settings.auto_start_boost_on_launch, strings.opt_auto_start_boost);

                ui.add_space(8.0);

                // Windows Task Scheduler Service
                ui.horizontal(|ui| {
                    if self.autostart_task_service {
                        if ui.button(RichText::new(format!("🗑️ {}", strings.btn_unregister_task)).color(Color32::from_rgb(255, 120, 120))).clicked() {
                            let _ = autostart::unregister_task_scheduler();
                            self.autostart_task_service = autostart::is_task_scheduler_enabled();
                        }
                        ui.label(RichText::new(strings.service_active).color(Color32::from_rgb(90, 215, 120)));
                    } else {
                        if ui.button(RichText::new(strings.opt_task_scheduler).color(accent)).clicked() {
                            let _ = autostart::register_task_scheduler(settings.start_minimized);
                            self.autostart_task_service = autostart::is_task_scheduler_enabled();
                        }
                        ui.label(RichText::new(strings.service_inactive).color(Color32::from_rgb(130, 145, 165)));
                    }
                });
            });

            ui.add_space(8.0);

            // ─── 3. MISC (Smart Detection & Card Tracking) ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                ui.label(RichText::new(strings.sec_security).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);

                ui.checkbox(&mut settings.auto_pause_game, strings.opt_autopause_game);
                ui.add_space(4.0);

                ui.checkbox(&mut settings.card_drop_tracking, strings.opt_card_drop_tracking);
                ui.add_space(4.0);

                ui.checkbox(
                    &mut settings.auto_claim_free_games,
                    strings.pick(
                        "Automatically check & claim +1 / temporary 100%-off Steam games",
                        "Ücretsiz +1 / geçici süreli %100 indirimli Steam oyunlarını otomatik al",
                        "Автоматически забирать бесплатные игры +1 и раздачи в Steam",
                    ),
                );
                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                // Background Performance & RAM Optimization
                ui.checkbox(
                    &mut settings.auto_ram_cleanup,
                    strings.pick(
                        "Auto-optimize RAM in background & when minimized",
                        "Arka planda ve küçültüldüğünde RAM'i otomatik temizle",
                        "Авто-оптимизация RAM в фоне и при сворачивании",
                    ),
                );
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    let ram_mb = crate::memory::get_process_memory_mb();
                    ui.label(
                        RichText::new(format!("RAM: {:.1} MB", ram_mb))
                            .font(FontId::proportional(11.5))
                            .color(accent),
                    );
                    if ui
                        .button(strings.pick("🧹 Clean RAM Now", "🧹 RAM'i Şimdi Temizle", "🧹 Очистить RAM"))
                        .clicked()
                    {
                        let (before, after) = crate::memory::optimize_memory_now();
                        crate::logger::log_info(&format!("🧹 [RAM Optimizer] {:.1} MB -> {:.1} MB", before, after));
                        self.ram_status_msg = Some(format!("{:.1} MB -> {:.1} MB", before, after));
                    }
                    if let Some(ref msg) = self.ram_status_msg {
                        ui.label(RichText::new(msg).font(FontId::proportional(11.0)).color(Color32::from_rgb(90, 220, 130)));
                    }
                });
            });

            ui.add_space(8.0);

            // ─── 3b. OTOMATİK SATIŞ & FİYAT GEÇMİŞİ ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                let muted = muted_text(theme_mode);
                ui.label(
                    RichText::new(strings.pick(
                        "💰 Auto-Sell & Price History",
                        "💰 Otomatik Satış & Fiyat Geçmişi",
                        "💰 Автопродажа и история цен",
                    ))
                    .font(FontId::proportional(14.5))
                    .strong(),
                );
                ui.add_space(6.0);

                ui.checkbox(
                    &mut settings.auto_sell_enabled,
                    RichText::new(strings.pick("Enable Auto-Sell", "Otomatik Satışı Etkinleştir", "Включить автопродажу"))
                        .font(FontId::proportional(12.0)),
                );
                if settings.auto_sell_enabled {
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(strings.pick("Price Threshold (USD):", "Fiyat Eşiği (USD):", "Порог цены (USD):"))
                                .font(FontId::proportional(11.5)),
                        );
                        let mut threshold = settings.auto_sell_threshold;
                        if ui.add(egui::DragValue::new(&mut threshold).speed(0.01).range(0.01..=10.0)).changed() {
                            settings.auto_sell_threshold = threshold;
                        }
                        ui.label(
                            RichText::new(strings.pick(
                                "Items below this price are auto-sold",
                                "Bu fiyatın altındaki öğeler otomatik satılır",
                                "Предметы ниже этой цены продаются автоматически",
                            ))
                            .font(FontId::proportional(10.0))
                            .color(muted),
                        );
                    });

                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(
                            &mut settings.auto_sell_cards_only,
                            strings.pick("Trading Cards Only", "Yalnızca Kartlar", "Только карточки"),
                        );
                        ui.checkbox(
                            &mut settings.auto_sell_duplicates_only,
                            strings.pick("Duplicates Only (Keep 1)", "Yalnızca Tekrar Edenler (1 Bırak)", "Только дубликаты (оставить 1)"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(strings.pick("Game / AppID Filter:", "Oyun / AppID Filtresi:", "Фильтр игр / AppID:"))
                                .font(FontId::proportional(11.5)),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut settings.auto_sell_game_filter)
                                .hint_text(strings.pick("Empty = All (e.g. CS2, 730, Portal)", "Boş = Tümü (ör. CS2, 730, Portal)", "Пусто = все (напр. CS2, 730)"))
                                .desired_width(220.0),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(strings.pick("Daily Sell Limit (0 = Unlimited):", "Günlük Satış Limiti (0 = Sınırsız):", "Дневной лимит (0 = безлимит):"))
                                .font(FontId::proportional(11.5)),
                        );
                        ui.add(egui::DragValue::new(&mut settings.auto_sell_daily_limit).range(0..=5000));
                    });
                }

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                ui.checkbox(
                    &mut settings.price_history_enabled,
                    RichText::new(strings.pick("Save Price History", "Fiyat Geçmişini Kaydet", "Сохранять историю цен"))
                        .font(FontId::proportional(12.0)),
                );
                if settings.price_history_enabled {
                    ui.label(
                        RichText::new(strings.pick(
                            "Item price changes over time are recorded.",
                            "Öğe fiyatlarındaki zaman içi değişimler kaydedilir.",
                            "Изменения цен предметов записываются со временем.",
                        ))
                        .font(FontId::proportional(10.0))
                        .color(muted),
                    );
                }
            });

            ui.add_space(8.0);

            // ─── 4. AFK AUTO-REPLY & SCHEDULER ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                ui.label(RichText::new(strings.sec_afk).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);

                ui.checkbox(&mut settings.afk_auto_reply, strings.opt_afk_auto_reply);
                if settings.afk_auto_reply {
                    ui.add_space(4.0);
                    ui.label(RichText::new(strings.label_afk_message).font(FontId::proportional(11.5)));
                    ui.add(egui::TextEdit::singleline(&mut settings.afk_reply_message).desired_width(f32::INFINITY));

                    ui.horizontal(|ui| {
                        ui.label(RichText::new(strings.label_afk_cooldown).font(FontId::proportional(11.5)));
                        ui.add(egui::Slider::new(&mut settings.afk_cooldown_mins, 5..=120).suffix(" min"));
                    });
                }

                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);

                ui.checkbox(&mut settings.enable_scheduler, strings.opt_enable_scheduler);
                if settings.enable_scheduler {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(strings.scheduler_start_hour).font(FontId::proportional(11.5)));
                        ui.add(egui::Slider::new(&mut settings.scheduler_start_hour, 0..=23));

                        ui.add_space(10.0);

                        ui.label(RichText::new(strings.scheduler_end_hour).font(FontId::proportional(11.5)));
                        ui.add(egui::Slider::new(&mut settings.scheduler_end_hour, 0..=23));
                    });
                }
            });

            ui.add_space(8.0);

            // ─── 5. UPDATES & REPOSITORY ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                ui.label(RichText::new(strings.sec_updater).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);

                let current_ver = env!("CARGO_PKG_VERSION");
                ui.label(RichText::new(format!("{}: v{}", strings.pick("Current Version", "Mevcut Sürüm", "Текущая версия"), current_ver)).font(FontId::proportional(12.0)));
                ui.add_space(4.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("GitHub Repository:").font(FontId::proportional(12.0)));
                    ui.add(egui::TextEdit::singleline(&mut settings.github_repo).desired_width(220.0));
                });
                ui.add_space(4.0);

                ui.checkbox(&mut settings.auto_check_updates, strings.opt_auto_check_updates);
                ui.add_space(6.0);

                let update_state = updater.state.lock().unwrap().clone();
                ui.horizontal(|ui| {
                    let check_btn = ui.button(RichText::new(strings.btn_check_updates).font(FontId::proportional(12.0)).strong());
                    if check_btn.clicked() {
                        crate::updater::check_for_updates(updater.state.clone(), settings.github_repo.clone());
                    }

                    match &update_state {
                        crate::updater::UpdateState::Checking => {
                            ui.spinner();
                            ui.label(RichText::new(strings.update_checking).font(FontId::proportional(11.5)).color(Color32::from_rgb(100, 180, 255)));
                        }
                        crate::updater::UpdateState::UpToDate { checked_at } => {
                            ui.label(RichText::new(format!("{} ({})", strings.update_up_to_date, checked_at)).font(FontId::proportional(11.5)).color(Color32::from_rgb(90, 220, 130)));
                        }
                        crate::updater::UpdateState::UpdateAvailable { version, .. } => {
                            ui.label(RichText::new(format!("{} (v{})", strings.update_available_title, version)).font(FontId::proportional(12.0)).strong().color(Color32::from_rgb(255, 175, 50)));
                        }
                        crate::updater::UpdateState::Downloading { progress, .. } => {
                            ui.label(RichText::new(format!("{} {:.0}%", strings.pick("Downloading:", "İndiriliyor:", "Загрузка:"), progress * 100.0)).font(FontId::proportional(11.5)).color(Color32::from_rgb(100, 195, 255)));
                        }
                        crate::updater::UpdateState::ReadyToRestart => {
                            ui.label(RichText::new(strings.pick("🔄 Restarting to apply update...", "🔄 Güncelleme için yeniden başlatılıyor...", "🔄 Перезапуск для обновления...")).font(FontId::proportional(11.5)).color(Color32::from_rgb(90, 230, 140)));
                        }
                        crate::updater::UpdateState::Error(err) => {
                            ui.label(RichText::new(format!("⚠️ {}", err)).font(FontId::proportional(11.0)).color(Color32::from_rgb(255, 120, 100)));
                        }
                        _ => {}
                    }
                });

                if settings.dev_debug_mode {
                    ui.add_space(6.0);
                    ui.separator();
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("🧪 Dev Test:").font(FontId::proportional(11.5)).color(Color32::from_rgb(180, 150, 230)));
                        if ui.button(RichText::new("Simulate Update Notification (v1.0.1)").font(FontId::proportional(11.0))).clicked() {
                            let mut s = updater.state.lock().unwrap();
                            *s = crate::updater::UpdateState::UpdateAvailable {
                                version: "1.0.1".to_string(),
                                tag_name: "v1.0.1".to_string(),
                                release_title: "SupBooster v1.0.1".to_string(),
                                release_notes: "Simulated release notes for testing".to_string(),
                                published_at: chrono::Local::now().to_rfc3339(),
                                download_url: format!("https://github.com/{}/releases/download/v1.0.1/SupBoost.exe", settings.github_repo),
                                asset_name: "SupBoost.exe".to_string(),
                                asset_size: 14_365_696,
                            };
                        }
                        if ui.button(RichText::new("Reset to Up To Date").font(FontId::proportional(11.0))).clicked() {
                            let mut s = updater.state.lock().unwrap();
                            *s = crate::updater::UpdateState::UpToDate { checked_at: chrono::Local::now().format("%H:%M:%S").to_string() };
                        }
                    });
                }
            });

            ui.add_space(8.0);

            // ─── 6. YAPILLANDIRMA YEDEKLEME ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                let muted = muted_text(theme_mode);
                ui.label(RichText::new(strings.pick("Config Backup", "Yapılandırma Yedeği", "Резервное копирование")).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(strings.pick(
                    "Protect your settings by backing up, importing, and exporting.",
                    "Yedekle, içe aktar ve dışa aktararak ayarlarınızı koruyun.",
                    "Резервное копирование, импорт и экспорт настроек.",
                )).font(FontId::proportional(11.0)).color(muted));
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    if ui.button(RichText::new(strings.pick("💾 Backup Now", "💾 Yedek Oluştur", "💾 Создать бэкап")).font(FontId::proportional(12.0))).clicked() {
                        let config = crate::data::AppConfig::load();
                        config.save();
                        crate::logger::log_info("Yapılandırma yedeği oluşturuldu (.bak)");
                        crate::notifications::show_toast(
                            "SupBooster",
                            strings.pick("Config backup created!", "Yapılandırma yedeği oluşturuldu!", "Резервная копия создана!"),
                        );
                    }
                    if ui.button(RichText::new(strings.pick("📥 Import", "📥 İçe Aktar", "📥 Импорт")).font(FontId::proportional(12.0))).clicked() {
                        if let Some(path) = crate::file_dialog::pick_open_file(
                            strings.pick("Import Config JSON", "Yapılandırma JSON İçe Aktar", "Импорт настроек JSON"),
                            "JSON Config",
                            "json",
                        ) {
                            match crate::data::AppConfig::import_config(&path) {
                                Ok(()) => {
                                    crate::logger::log_info(&format!("Yapılandırma içe aktarıldı: {}", path.display()));
                                    crate::notifications::show_toast(
                                        "SupBooster",
                                        strings.pick("Config imported! Restart app.", "Yapılandırma içe aktarıldı! Uygulamayı yeniden başlatın.", "Настройки импортированы! Перезапустите."),
                                    );
                                }
                                Err(e) => {
                                    crate::logger::log_error(&format!("Import error: {}", e));
                                    crate::notifications::show_toast("SupBooster", &e);
                                }
                            }
                        }
                    }
                    if ui.button(RichText::new(strings.pick("📤 Export", "📤 Dışa Aktar", "📤 Экспорт")).font(FontId::proportional(12.0))).clicked() {
                        if let Some(path) = crate::file_dialog::pick_save_file(
                            strings.pick("Export Config JSON", "Yapılandırma JSON Dışa Aktar", "Экспорт настроек JSON"),
                            "steambooster_backup.json",
                            "JSON Config",
                            "json",
                        ) {
                            match crate::data::AppConfig::export_config(&path) {
                                Ok(()) => {
                                    crate::logger::log_info(&format!("Yapılandırma dışa aktarıldı: {}", path.display()));
                                    crate::notifications::show_toast(
                                        "SupBooster",
                                        strings.pick("Config exported!", "Yapılandırma dışa aktarıldı!", "Настройки экспортированы!"),
                                    );
                                }
                                Err(e) => {
                                    crate::logger::log_error(&format!("Export error: {}", e));
                                    crate::notifications::show_toast("SupBooster", &e);
                                }
                            }
                        }
                    }
                });

                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(RichText::new(strings.pick("🔄 Restore Backup", "🔄 Yedeği Geri Yükle", "🔄 Восстановить")).font(FontId::proportional(12.0))).clicked() {
                        match crate::data::AppConfig::restore_backup() {
                            Ok(()) => {
                                crate::logger::log_info("Yedekten geri yüklendi, uygulama yeniden başlatılmalı");
                                crate::notifications::show_toast(
                                    "SupBooster",
                                    strings.pick("Backup restored! Please restart the app.", "Yedek geri yüklendi! Uygulamayı yeniden başlatın.", "Бэкап восстановлен! Перезапустите приложение."),
                                );
                            }
                            Err(e) => crate::logger::log_error(&format!("Geri yükleme hatası: {}", e)),
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // ─── 7. VERİ DIŞA AKTARIMI ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                let muted = muted_text(theme_mode);
                ui.label(RichText::new(strings.pick("📤 Data Export", "📤 Veri Dışa Aktarımı", "📤 Экспорт данных")).font(FontId::proportional(14.5)).strong());
                ui.add_space(6.0);
                ui.label(RichText::new(strings.pick(
                    "Export card drop history and accounts to CSV (log import/export is in the Logs tab).",
                    "Kart düşüş geçmişini ve hesapları CSV olarak dışa aktarabilirsiniz (log içe/dışa aktarma Loglar sekmesindedir).",
                    "Экспорт истории выпадения карт и аккаунтов в CSV (импорт/экспорт логов на вкладке Логов).",
                )).font(FontId::proportional(11.0)).color(muted));
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    if ui.button(RichText::new(strings.pick("🃏 Export Card Drops CSV", "🃏 Kart Düşüş CSV", "🃏 Экспорт карт CSV")).font(FontId::proportional(12.0))).clicked() {
                        if let Some(path) = crate::file_dialog::pick_save_file(
                            strings.pick("Export Card Drops CSV", "Kart Düşüşlerini CSV Olarak Kaydet", "Экспорт дропов карт CSV"),
                            "steambooster_card_drops.csv",
                            "CSV Files",
                            "csv",
                        ) {
                            match crate::inventory::export_card_drops_csv(&path) {
                                Ok(()) => {
                                    crate::logger::log_info(&format!("Kart düşüşleri CSV'ye aktarıldı: {}", path.display()));
                                    crate::notifications::show_toast(
                                        "SupBooster",
                                        strings.pick("Card drops exported to CSV!", "Kart düşüşleri CSV'ye aktarıldı!", "Дропы карт экспортированы в CSV!"),
                                    );
                                }
                                Err(e) => crate::logger::log_error(&format!("Kart düşüş CSV hatası: {}", e)),
                            }
                        }
                    }
                    if ui.button(RichText::new(strings.pick("👥 Export Accounts CSV", "👥 Hesaplar CSV", "👥 Экспорт аккаунтов CSV")).font(FontId::proportional(12.0))).clicked() {
                        if let Some(path) = crate::file_dialog::pick_save_file(
                            strings.pick("Export Accounts CSV", "Hesapları CSV Olarak Kaydet", "Экспорт аккаунтов CSV"),
                            "steambooster_accounts.csv",
                            "CSV Files",
                            "csv",
                        ) {
                            match crate::data::export_accounts_csv(&path) {
                                Ok(()) => {
                                    crate::logger::log_info(&format!("Hesaplar CSV'ye aktarıldı: {}", path.display()));
                                    crate::notifications::show_toast(
                                        "SupBooster",
                                        strings.pick("Accounts exported to CSV!", "Hesaplar CSV'ye aktarıldı!", "Аккаунты экспортированы в CSV!"),
                                    );
                                }
                                Err(e) => crate::logger::log_error(&format!("Hesaplar CSV hatası: {}", e)),
                            }
                        }
                    }
                });
            });

            ui.add_space(8.0);

            // ─── 8. OTOMASYON, PARA BİRİMİ, BAŞLANGIÇ SENKRONİZASYONU & PROXY HAVUZU ───
            ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
                let muted = muted_text(theme_mode);
                ui.label(
                    RichText::new(strings.pick(
                        "⚙ Automation, Currency, Sync & Proxy Pool",
                        "⚙ Otomasyon, Para Birimi, Envanter Senkronizasyonu & Proxy Havuzu",
                        "⚙ Автоматизация, валюта, синхронизация и прокси-пул",
                    ))
                    .font(FontId::proportional(14.5))
                    .strong(),
                );
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(strings.pick("Display Currency:", "Gösterim Para Birimi:", "Валюта:")).font(FontId::proportional(12.0)));
                    egui::ComboBox::from_id_salt("settings_currency_combo")
                        .width(90.0)
                        .selected_text(settings.display_currency.code())
                        .show_ui(ui, |ui| {
                            for cur in [DisplayCurrency::Usd, DisplayCurrency::Try, DisplayCurrency::Eur, DisplayCurrency::Rub, DisplayCurrency::Gbp] {
                                ui.selectable_value(&mut settings.display_currency, cur, cur.code());
                            }
                        });
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                ui.checkbox(
                    &mut settings.auto_refresh_inventories_on_launch,
                    strings.pick(
                        "Auto-refresh all account inventories after launch (staggered)",
                        "Uygulama açıldığında tüm hesap envanterlerini otomatik yenile (sıralı)",
                        "Авто-обновление инвентаря всех аккаунтов после запуска",
                    ),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(strings.pick("Initial delay (sec):", "İlk bekleme (sn):", "Задержка (сек):")).font(FontId::proportional(11.5)).color(muted));
                    ui.add(egui::DragValue::new(&mut settings.startup_inventory_delay_secs).range(5..=300));
                    ui.add_space(10.0);
                    ui.label(RichText::new(strings.pick("Between accounts (sec):", "Hesaplar arası (sn):", "Интервал (сек):")).font(FontId::proportional(11.5)).color(muted));
                    ui.add(egui::DragValue::new(&mut settings.startup_inventory_stagger_secs).range(1..=60));
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    ui.checkbox(
                        &mut settings.scheduled_consolidate_enabled,
                        strings.pick("Scheduled Auto-Consolidate (hour):", "Zamanlı Oto-Toplama (saat):", "Авто-сбор по расписанию (час):"),
                    );
                    ui.add(egui::DragValue::new(&mut settings.scheduled_consolidate_hour).range(0..=23).suffix(":00"));
                    ui.add_space(12.0);
                    ui.checkbox(
                        &mut settings.scheduled_autosell_enabled,
                        strings.pick("Scheduled Auto-Sell (hour):", "Zamanlı Oto-Satış (saat):", "Авто-продажа по расписанию (час):"),
                    );
                    ui.add(egui::DragValue::new(&mut settings.scheduled_autosell_hour).range(0..=23).suffix(":00"));
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(strings.pick("Steam Web API Key (optional, for Ban Check & IEcon):", "Steam Web API Anahtarı (opsiyonel, Ban Kontrolü & Teklifler):", "Steam Web API Key (опционально):")).font(FontId::proportional(11.5)));
                    ui.add(egui::TextEdit::singleline(&mut settings.steam_web_api_key).password(true).desired_width(240.0));
                });

                ui.add_space(6.0);
                ui.separator();
                ui.add_space(6.0);

                ui.checkbox(
                    &mut settings.proxy_failover_enabled,
                    strings.pick("Enable automatic Proxy Pool failover on timeout / 429", "Zaman aşımı / 429'da otomatik Proxy Havuzu geçişi aktif", "Авто-переключение прокси при сбое / 429"),
                );
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.new_proxy_input)
                            .hint_text("http://user:pass@ip:port or socks5://ip:port")
                            .desired_width(280.0),
                    );
                    if ui.button(strings.pick("+ Add Proxy", "+ Proxy Ekle", "+ Добавить")).clicked() {
                        let p = self.new_proxy_input.trim().to_string();
                        if !p.is_empty() && !settings.proxy_pool.contains(&p) {
                            settings.proxy_pool.push(p);
                            self.new_proxy_input.clear();
                        }
                    }
                    let testing = self.is_testing_proxies.load(Ordering::SeqCst);
                    let test_lbl = if testing {
                        strings.pick("⏳ Testing Pool...", "⏳ Havuz Test Ediliyor...", "⏳ Тест прокси...")
                    } else {
                        strings.pick("⚡ Test Proxy Pool", "⚡ Proxy Havuzunu Test Et", "⚡ Проверить пул")
                    };
                    if ui.button(test_lbl).clicked() && !testing && !settings.proxy_pool.is_empty() {
                        let flag = self.is_testing_proxies.clone();
                        flag.store(true, Ordering::SeqCst);
                        let res_arc = self.proxy_test_results.clone();
                        let pool = settings.proxy_pool.clone();
                        let ctx = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            let res = crate::inventory::test_proxy_pool(pool).await;
                            if let Ok(mut g) = res_arc.lock() {
                                *g = res;
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx.request_repaint();
                        });
                    }
                });

                let mut rm_proxy: Option<usize> = None;
                for (idx, p) in settings.proxy_pool.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(p).font(FontId::monospace(11.0)));
                        if ui.small_button("✕").clicked() {
                            rm_proxy = Some(idx);
                        }
                    });
                }
                if let Some(idx) = rm_proxy {
                    settings.proxy_pool.remove(idx);
                }

                if let Ok(results) = self.proxy_test_results.lock() {
                    for (prx, res) in results.iter() {
                        let (txt, col) = match res {
                            Ok((ms, ip)) => (format!("✔ {} — {} ms ({})", prx, ms, ip), Color32::from_rgb(80, 225, 130)),
                            Err(e) => (format!("✖ {} — {}", prx, e), Color32::from_rgb(255, 105, 105)),
                        };
                        ui.label(RichText::new(txt).font(FontId::proportional(10.5)).color(col));
                    }
                }
            });

            ui.add_space(12.0);
        });
    }
}
