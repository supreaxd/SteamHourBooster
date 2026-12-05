use eframe::egui::{self, Color32, FontId, RichText, Rounding, ScrollArea, Stroke, Ui};
use crate::data::AppSettings;
use crate::i18n::Strings;
use crate::ui::theme::ThemeEngine;

pub struct BotView {
    pub test_message_sent: bool,
    pub test_status_text: Option<String>,
}

impl BotView {
    pub fn new() -> Self {
        Self {
            test_message_sent: false,
            test_status_text: None,
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        settings: &mut AppSettings,
        strings: &Strings,
    ) {
        let colors = settings.custom_colors.clone();
        let theme_mode = settings.theme_mode;
        let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);

        ThemeEngine::card_frame(theme_mode, &colors).show(ui, |ui| {
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(strings.pick(
                            "🤖 Telegram Bot Integration",
                            "🤖 Telegram Bot Entegrasyonu",
                            "🤖 Интеграция Telegram-бота",
                        ))
                        .font(FontId::proportional(15.0))
                        .strong(),
                    );

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let (status_text, border_color, text_color) = if settings.telegram_enabled && !settings.telegram_bot_token.trim().is_empty() {
                            (
                                strings.pick("🟢 Service Active", "🟢 Servis Aktif", "🟢 Активен"),
                                Color32::from_rgb(46, 204, 113),
                                Color32::from_rgb(80, 240, 140),
                            )
                        } else {
                            (
                                strings.pick("⚪ Disabled", "⚪ Devre Dışı", "⚪ Отключён"),
                                Color32::from_rgb(130, 145, 165),
                                Color32::from_rgb(170, 185, 205),
                            )
                        };

                        egui::Frame::none()
                            .fill(Color32::from_rgba_unmultiplied(16, 24, 20, 220))
                            .rounding(Rounding::same(12.0))
                            .stroke(Stroke::NONE)
                            .shadow(crate::ui::components::soft_subtle_shadow(Color32::from_rgba_unmultiplied(border_color.r(), border_color.g(), border_color.b(), 60)))
                            .inner_margin(egui::Margin::symmetric(10.0, 3.5))
                            .show(ui, |ui| {
                                ui.label(RichText::new(status_text).font(FontId::proportional(11.5)).color(text_color).strong());
                            });
                    });
                });

                ui.add_space(4.0);
                ui.label(
                    RichText::new(strings.pick(
                        "Receive instant notifications on your mobile device whenever Steam trading cards drop.",
                        "Steam koleksiyon kartı düştüğünde mobil cihazınıza anlık bildirim alın.",
                        "Получайте мгновенные уведомления при выпадении карточек Steam.",
                    ))
                    .font(FontId::proportional(11.5))
                    .color(Color32::from_rgb(120, 140, 165)),
                );

                ui.add_space(10.0);
                ui.separator();
                ui.add_space(8.0);

                // Enable toggle
                ui.checkbox(
                    &mut settings.telegram_enabled,
                    RichText::new(strings.pick(
                        "Enable Telegram Bot Notifications",
                        "Telegram Bot Bildirimlerini Etkinleştir",
                        "Включить уведомления Telegram-бота",
                    ))
                    .font(FontId::proportional(13.0))
                    .strong(),
                );

                ui.add_space(10.0);

                // Credentials
                ui.label(
                    RichText::new(strings.pick(
                        "Bot Token (obtained from @BotFather):",
                        "Bot Token (@BotFather üzerinden alınır):",
                        "Токен бота (от @BotFather):",
                    ))
                    .font(FontId::proportional(12.0)),
                );
                ui.add(egui::TextEdit::singleline(&mut settings.telegram_bot_token).password(true).desired_width(f32::INFINITY).hint_text("123456789:ABCdefGhIJKlmNoPQRsTUVwxyZ"));

                ui.add_space(6.0);

                ui.label(
                    RichText::new(strings.pick(
                        "Chat ID (Authorized user or group ID):",
                        "Chat ID (Yetkili kullanıcı veya grup ID):",
                        "Chat ID (ID пользователя или группы):",
                    ))
                    .font(FontId::proportional(12.0)),
                );
                ui.add(egui::TextEdit::singleline(&mut settings.telegram_chat_id).desired_width(f32::INFINITY).hint_text("e.g. 987654321"));

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // Notification preferences: strictly card drops as requested
                ui.label(
                    RichText::new(strings.pick(
                        "📢 Notification Management",
                        "📢 Bildirim Yönetimi",
                        "📢 Управление уведомлениями",
                    ))
                    .font(FontId::proportional(13.5))
                    .strong(),
                );
                ui.add_space(4.0);

                ui.checkbox(
                    &mut settings.telegram_notify_cards,
                    RichText::new(strings.pick(
                        "🃏 Trading Card Drop Notifications",
                        "🃏 Kart Düşüşü Bildirimleri",
                        "🃏 Уведомления о выпадении карт",
                    ))
                    .font(FontId::proportional(12.5)),
                );
                ui.label(
                    RichText::new(strings.pick(
                        "When a new trading card drops on your Steam account, sends an alert with the game name, card name, and market price.",
                        "Steam hesabınıza yeni bir koleksiyon kartı düştüğünde oyun adı, kart adı ve pazar fiyatıyla bildirim gönderir.",
                        "При выпадении новой коллекционной карты отправляет уведомление с игрой, названием карты и ценой.",
                    ))
                    .font(FontId::proportional(11.0))
                    .color(Color32::from_rgb(110, 130, 150)),
                );

                ui.add_space(14.0);

                // --- Discord Webhook ---
                ui.label(RichText::new("📢 Discord Webhook").font(FontId::proportional(13.5)).strong());
                ui.add_space(4.0);
                ui.label(
                    RichText::new(strings.pick(
                        "Enter the webhook URL to send notifications to your Discord server.",
                        "Discord sunucunuza bildirim göndermek için webhook URL'sini girin.",
                        "Введите URL вебхука для отправки уведомлений в Discord.",
                    ))
                    .font(FontId::proportional(11.0))
                    .color(Color32::from_rgb(110, 130, 150)),
                );
                ui.add_space(4.0);
                ui.add(egui::TextEdit::singleline(&mut settings.discord_webhook_url).hint_text("https://discord.com/api/webhooks/..."));
                ui.add_space(4.0);
                ui.checkbox(
                    &mut settings.discord_notify_cards,
                    RichText::new(strings.pick("🃏 Card Drop Notifications", "🃏 Kart Düşüşü Bildirimi", "🃏 Выпадение карт"))
                        .font(FontId::proportional(12.5)),
                );
                ui.checkbox(
                    &mut settings.discord_notify_errors,
                    RichText::new(strings.pick("❌ Error Notifications", "❌ Hata Bildirimleri", "❌ Уведомления об ошибках"))
                        .font(FontId::proportional(12.5)),
                );
                ui.checkbox(
                    &mut settings.discord_notify_status,
                    RichText::new(strings.pick("📊 Status Changes", "📊 Durum Değişiklikleri", "📊 Изменения статуса"))
                        .font(FontId::proportional(12.5)),
                );

                ui.add_space(12.0);
                ui.separator();
                ui.add_space(8.0);

                // --- Custom Notification Templates ---
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(strings.pick(
                            "🎨 Custom Notification Templates",
                            "🎨 Kişiselleştirilebilir Bildirim Şablonları",
                            "🎨 Шаблоны уведомлений",
                        ))
                        .font(FontId::proportional(13.5))
                        .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(strings.pick("↺ Reset Defaults", "↺ Varsayılana Dön", "↺ Сбросить")).clicked() {
                            settings.telegram_card_template = "🃏 Card Drop!\nAccount: {account}\nGame: {game}\nCard: {card}\nPrice: {price}\nTotal Profit: {total_profit}".to_string();
                            settings.discord_card_template = "🃏 **{account}** dropped **{card}** in *{game}* ({price}) · Profit: {total_profit}".to_string();
                        }
                    });
                });
                ui.label(
                    RichText::new(strings.pick(
                        "Placeholders: {account}, {game}, {card}, {price}, {total_profit}",
                        "Etiketler: {account}, {game}, {card}, {price}, {total_profit}",
                        "Теги: {account}, {game}, {card}, {price}, {total_profit}",
                    ))
                    .font(FontId::proportional(10.5))
                    .color(Color32::from_rgb(120, 150, 185)),
                );
                ui.add_space(4.0);
                ui.label(RichText::new(strings.pick("Telegram Template:", "Telegram Şablonu:", "Шаблон Telegram:")).font(FontId::proportional(11.5)));
                ui.add(egui::TextEdit::multiline(&mut settings.telegram_card_template).desired_rows(3).desired_width(f32::INFINITY));
                ui.add_space(4.0);
                ui.label(RichText::new(strings.pick("Discord Template:", "Discord Şablonu:", "Шаблон Discord:")).font(FontId::proportional(11.5)));
                ui.add(egui::TextEdit::singleline(&mut settings.discord_card_template).desired_width(f32::INFINITY));

                ui.add_space(14.0);

                // Test connection button
                ui.horizontal(|ui| {
                    if ui
                        .button(
                            RichText::new(strings.pick(
                                "📲 Send Test Message",
                                "📲 Test Mesajı Gönder",
                                "📲 Отправить тест",
                            ))
                            .font(FontId::proportional(12.5))
                            .color(accent),
                        )
                        .clicked()
                    {
                        if settings.telegram_bot_token.trim().is_empty() || settings.telegram_chat_id.trim().is_empty() {
                            self.test_status_text = Some(
                                strings
                                    .pick(
                                        "❌ Please enter a valid Bot Token and Chat ID.",
                                        "❌ Lütfen geçerli bir Bot Token ve Chat ID girin.",
                                        "❌ Введите корректный токен бота и Chat ID.",
                                    )
                                    .to_string(),
                            );
                        } else {
                            crate::telegram::send_telegram_alert("🚀 *SupBooster Notification:*\nTelegram bot integration connected successfully!");
                            self.test_status_text = Some(
                                strings
                                    .pick(
                                        "✓ Test message sent to Telegram!",
                                        "✓ Test mesajı Telegram'a gönderildi!",
                                        "✓ Тестовое сообщение отправлено в Telegram!",
                                    )
                                    .to_string(),
                            );
                        }
                    }

                    if let Some(ref status_msg) = self.test_status_text {
                        let color = if status_msg.starts_with('✓') {
                            Color32::from_rgb(90, 215, 120)
                        } else {
                            Color32::from_rgb(255, 100, 100)
                        };
                        ui.label(RichText::new(status_msg).font(FontId::proportional(11.5)).color(color));
                    }
                });
            });
        });
    }
}
