use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use eframe::egui::{self, Color32, FontId, RichText, Rounding, ScrollArea, Stroke, Ui, Vec2};
use crate::data::{Account, AccountStatus, CustomThemeColors, ThemeMode};
use crate::i18n::Strings;
use crate::inventory::{get_account_inventory, get_cached_active_drops};
use crate::ui::components::{muted_text, prism_filter_pill, prism_progress_bar};
use crate::ui::theme::ThemeEngine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum DashFilter {
    All,
    Boosting,
    Stopped,
}

pub struct DashboardView {
    filter: DashFilter,
    game_search: String,
    expanded_accounts: HashSet<u64>,
    is_claiming_free: Arc<AtomicBool>,
    free_claim_msg: Arc<Mutex<Option<String>>>,
}

impl DashboardView {
    pub fn new() -> Self {
        Self {
            filter: DashFilter::All,
            game_search: String::new(),
            expanded_accounts: HashSet::new(),
            is_claiming_free: Arc::new(AtomicBool::new(false)),
            free_claim_msg: Arc::new(Mutex::new(None)),
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        accounts: &[Arc<Mutex<Account>>],
        global_search: &str,
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
    ) -> Option<u64> {
        let mut edit_account_id: Option<u64> = None;
        let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);
        let muted = muted_text(theme_mode);

        let mut active_accounts = 0usize;
        let mut stopped_accounts = 0usize;
        let mut total_boosting_games = 0usize;
        let mut total_cards_left: u32 = 0;
        let mut total_items = 0usize;
        let mut total_hours = 0.0_f64;

        for arc in accounts {
            let a = arc.lock().unwrap();
            total_hours += a.hours_boosted;
            if matches!(a.status, AccountStatus::Boosting) {
                active_accounts += 1;
                total_boosting_games += a.games.len();
            } else {
                stopped_accounts += 1;
            }
            if a.steam_id != 0 {
                for d in get_cached_active_drops(a.steam_id) {
                    total_cards_left += d.remaining_cards;
                }
                if let Some(inv) = get_account_inventory(a.steam_id) {
                    total_items += inv.total_items;
                }
            }
        }

        // ─── PRISM HEADER + STATUS FILTER PILLS ───
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(strings.tab_dashboard).font(FontId::proportional(19.0)).strong());
                ui.label(
                    RichText::new(format!(
                        "{} {} · {} {} · {:.1}h · {} 🃏",
                        accounts.len(),
                        strings.pick("accounts", "hesap", "аккаунтов"),
                        total_boosting_games,
                        strings.games_count_unit,
                        total_hours,
                        total_cards_left
                    ))
                    .font(FontId::proportional(11.5))
                    .color(muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if prism_filter_pill(ui, strings.status_idle, Some(stopped_accounts), self.filter == DashFilter::Stopped, accent, theme_mode).clicked() {
                    self.filter = DashFilter::Stopped;
                }
                if prism_filter_pill(ui, strings.status_boosting, Some(active_accounts), self.filter == DashFilter::Boosting, accent, theme_mode).clicked() {
                    self.filter = DashFilter::Boosting;
                }
                if prism_filter_pill(ui, strings.pick("All", "Tümü", "Все"), Some(accounts.len()), self.filter == DashFilter::All, accent, theme_mode).clicked() {
                    self.filter = DashFilter::All;
                }

                let claiming = self.is_claiming_free.load(Ordering::SeqCst);
                let free_lbl = if claiming {
                    strings.pick("⏳ Checking Free...", "⏳ Ücretsiz Aranıyor...", "⏳ Поиск...")
                } else {
                    strings.pick("🎁 Claim Free Games", "🎁 Ücretsiz Oyun Al", "🎁 Забрать бесплатные")
                };
                if ui.button(free_lbl).on_hover_text(strings.pick(
                    "Claim verified +1 free library games & scan Steam Store for temporary 100%-off promotions",
                    "Hesaba +1 eklenen ücretsiz oyunları ve geçici süreli %100 indirimli oyunları denetleyip al",
                    "Забрать бесплатные игры +1 и временные раздачи 100% в Steam",
                )).clicked() && !claiming {
                    let flag = self.is_claiming_free.clone();
                    flag.store(true, Ordering::SeqCst);
                    let msg_arc = self.free_claim_msg.clone();
                    let ctx = ui.ctx().clone();
                    let none_active_txt = strings.pick(
                        "Found {} promo & {} +1 free game(s) — start boosting accounts first to claim.",
                        "{} geçici ücretsiz, {} adet +1 oyun bulundu — almak için önce hesapları başlatın.",
                        "Найдено {} промо и {} игр +1 — запустите аккаунты для получения.",
                    ).to_string();
                    let claimed_txt = strings.pick(
                        "Checked & requested {} temporary free promo(s) + {} +1 game(s) across {} active account(s)!",
                        "{} geçici ücretsiz promosyon + {} adet +1 oyun {} aktif hesap için kontrol edildi & talep edildi!",
                        "Проверено и запрошено {} промо + {} игр +1 для {} активных аккаунтов!",
                    ).to_string();
                    crate::steam::get_runtime().spawn(async move {
                        let scan = crate::free_games::find_all_claimable_free_games().await;
                        let promo_cnt = scan.promo_free.len();
                        let plus_one_cnt = scan.plus_one_free.len();
                        let promo_names: Vec<String> = scan.promo_free.iter().take(3).map(|(_, n)| n.clone()).collect();
                        let ids = scan.all_appids();
                        let active = crate::steam::claim_free_games_all_active(ids);
                        let base = if active == 0 {
                            none_active_txt
                                .replacen("{}", &promo_cnt.to_string(), 1)
                                .replacen("{}", &plus_one_cnt.to_string(), 1)
                        } else {
                            claimed_txt
                                .replacen("{}", &promo_cnt.to_string(), 1)
                                .replacen("{}", &plus_one_cnt.to_string(), 1)
                                .replacen("{}", &active.to_string(), 1)
                        };
                        let msg = if promo_names.is_empty() {
                            base
                        } else {
                            format!("{} [{}]", base, promo_names.join(", "))
                        };
                        if let Ok(mut l) = msg_arc.lock() {
                            *l = Some(msg);
                        }
                        flag.store(false, Ordering::SeqCst);
                        ctx.request_repaint();
                    });
                }

                if ui
                    .button(strings.pick("🧭 Discovery Queue", "🧭 Keşif Kuyruğu", "🧭 Очередь"))
                    .on_hover_text(strings.pick(
                        "Auto-complete Steam Discovery Queue across all QR-authenticated accounts (useful during Steam Sales for event cards)",
                        "QR girişi yapılmış tüm hesaplarda Steam Keşif Kuyruğunu otomatik tamamlar (İndirim etkinlik kartları için)",
                        "Автоматически пройти список рекомендаций Steam на всех аккаунтах с токеном",
                    ))
                    .clicked()
                    && !claiming
                {
                    let flag = self.is_claiming_free.clone();
                    flag.store(true, Ordering::SeqCst);
                    let msg_arc = self.free_claim_msg.clone();
                    let ctx = ui.ctx().clone();
                    let accs: Vec<_> = accounts
                        .iter()
                        .filter_map(|arc| {
                            arc.lock().ok().and_then(|a| {
                                if a.refresh_token.as_deref().map(|t| !t.trim().is_empty()).unwrap_or(false) {
                                    Some((a.username.clone(), a.refresh_token.clone(), a.proxy.clone()))
                                } else {
                                    None
                                }
                            })
                        })
                        .collect();
                    crate::steam::get_runtime().spawn(async move {
                        let mut done_acc = 0usize;
                        let mut apps_tot = 0usize;
                        for (uname, tok, prx) in accs {
                            if let Ok(n) = crate::free_games::complete_discovery_queue(&uname, tok.as_deref(), prx.as_deref()).await {
                                done_acc += 1;
                                apps_tot += n;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
                        }
                        if let Ok(mut l) = msg_arc.lock() {
                            *l = Some(format!(
                                "Discovery Queue finished across {} account(s) ({} apps cleared).",
                                done_acc, apps_tot
                            ));
                        }
                        flag.store(false, Ordering::SeqCst);
                        ctx.request_repaint();
                    });
                }
            });
        });

        if let Some(ref free_msg) = self.free_claim_msg.lock().unwrap().clone() {
            ui.add_space(4.0);
            ui.label(RichText::new(format!("🎁 {}", free_msg)).font(FontId::proportional(11.5)).color(accent));
        }

        ui.add_space(10.0);

        ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            // ─── TOP 4 COMPACT STAT CARDS ───
            ui.columns(4, |cols| {
                ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[0], |ui| {
                    ui.label(RichText::new(strings.pick("👤 Active Accounts", "👤 Aktif Hesaplar", "👤 Активные")).font(FontId::proportional(11.0)).color(muted));
                    ui.label(RichText::new(format!("{}", active_accounts)).font(FontId::proportional(20.0)).color(Color32::from_rgb(80, 225, 130)).strong());
                });
                ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[1], |ui| {
                    ui.label(RichText::new(strings.pick("🎮 Parallel Games", "🎮 Paralel Oyunlar", "🎮 Параллельно игр")).font(FontId::proportional(11.0)).color(muted));
                    ui.label(RichText::new(format!("{}", total_boosting_games)).font(FontId::proportional(20.0)).color(accent).strong());
                });
                ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[2], |ui| {
                    ui.label(RichText::new(strings.pick("🃏 Remaining Drops", "🃏 Kalan Kart Hakkı", "🃏 Осталось дропов")).font(FontId::proportional(11.0)).color(muted));
                    ui.label(RichText::new(format!("{}", total_cards_left)).font(FontId::proportional(20.0)).color(Color32::from_rgb(255, 185, 60)).strong());
                });
                ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[3], |ui| {
                    ui.label(RichText::new(strings.pick("🎒 Inventory Items", "🎒 Envanter Eşyası", "🎒 Инвентарь")).font(FontId::proportional(11.0)).color(muted));
                    ui.label(RichText::new(format!("{}", total_items)).font(FontId::proportional(20.0)).color(Color32::from_rgb(180, 140, 240)).strong());
                });
            });

            // ─── ACCOUNT STATS CARD ───
            let clean_usd = |v: f64| -> f64 {
                if !v.is_finite() || v < 0.005 { 0.0 } else { v }
            };
            let total_gross: f64 = clean_usd(accounts.iter().filter_map(|a| a.lock().ok().map(|acc| acc.total_gross_earned)).sum());
            let total_net: f64 = clean_usd(accounts.iter().filter_map(|a| a.lock().ok().map(|acc| acc.total_net_earned)).sum());
            let total_items_sold: u64 = accounts.iter().filter_map(|a| a.lock().ok().map(|acc| acc.total_items_sold)).sum();
            let top_game = accounts
                .iter()
                .filter_map(|a| a.lock().ok())
                .flat_map(|acc| {
                    let games = acc.games.clone();
                    games.into_iter().map(move |g| (g.boosted_hours, g.name))
                })
                .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal))
                .map(|(_, name)| name)
                .unwrap_or_else(|| "–".to_string());

            let cur = crate::data::get_global_settings().display_currency;
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.label(RichText::new(strings.pick("📊 Account Statistics & Profit Overview", "📊 Hesap İstatistikleri & Kazanç Özeti", "📊 Статистика аккаунтов и прибыль")).font(FontId::proportional(13.0)).strong());
                ui.add_space(6.0);
                ui.columns(4, |cols| {
                    cols[0].vertical(|ui| {
                        ui.label(RichText::new(strings.pick("Total Boost Hours", "Toplam Boost Saati", "Всего часов буста")).font(FontId::proportional(10.0)).color(muted));
                        ui.label(RichText::new(format!("{:.1}h", total_hours)).font(FontId::proportional(16.0)).strong().color(accent));
                    });
                    cols[1].vertical(|ui| {
                        ui.label(RichText::new(strings.pick("Total Items Sold", "Toplam Satılan Eşya", "Всего продано")).font(FontId::proportional(10.0)).color(muted));
                        ui.label(RichText::new(format!("{}", total_items_sold)).font(FontId::proportional(16.0)).strong().color(Color32::from_rgb(80, 225, 130)));
                    });
                    cols[2].vertical(|ui| {
                        ui.label(RichText::new(strings.pick("Gross Earned", "Brüt Kazanç", "Валовый заработок")).font(FontId::proportional(10.0)).color(muted));
                        ui.label(RichText::new(cur.format_usd(total_gross)).font(FontId::proportional(16.0)).strong().color(Color32::from_rgb(255, 185, 60)));
                    });
                    cols[3].vertical(|ui| {
                        ui.label(RichText::new(strings.pick("Net Earned", "Net Kazanç", "Чистый заработок")).font(FontId::proportional(10.0)).color(muted));
                        ui.label(RichText::new(cur.format_usd(total_net)).font(FontId::proportional(16.0)).strong().color(Color32::from_rgb(90, 215, 120)));
                    });
                });
                ui.add_space(6.0);
                let trade_hist = crate::data::get_trade_history();
                let trade_ok = trade_hist.iter().filter(|h| h.status != "Error").map(|h| h.item_count).sum::<usize>();
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(strings.pick("Top Boosted Game:", "En Çok Boostlenen Oyun:", "Топ игра:")).font(FontId::proportional(10.5)).color(muted));
                    ui.label(RichText::new(top_game).font(FontId::proportional(12.0)).strong());
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new(format!(
                            "📦 {}: {} ({} {})",
                            strings.pick("Recent Trade Batches", "Son Takas Toplamları", "Недавние обмены"),
                            trade_hist.len(),
                            trade_ok,
                            strings.pick("items transferred", "öğe aktarıldı", "предм. передано")
                        ))
                        .font(FontId::proportional(10.5))
                        .color(muted),
                    );
                });
            });

            // ─── MULTI-ACCOUNT BOOST GRAPH ───
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.label(RichText::new(strings.pick("📈 Multi-Account Boost Graph", "📈 Çoklu Hesap Boost Grafiği", "📈 График буста аккаунтов")).font(FontId::proportional(13.0)).strong());
                ui.add_space(6.0);

                // Snapshot account status before drawing so no Mutex lock is ever nested or held across UI calls
                let snapshots: Vec<(String, bool, f64)> = accounts
                    .iter()
                    .filter_map(|arc| {
                        arc.lock()
                            .ok()
                            .map(|a| (a.username.clone(), matches!(a.status, AccountStatus::Boosting), a.hours_boosted))
                    })
                    .collect();

                let available_width = ui.available_width();
                let count = snapshots.len().max(1);
                let bar_width = ((available_width - ((count - 1) as f32 * 8.0)) / count as f32).clamp(40.0, 140.0);
                let graph_height = 84.0;
                let max_bar_h = snapshots.iter().map(|(_, _, h)| *h).fold(1.0_f64, f64::max);

                ui.horizontal(|ui| {
                    for (idx, (uname, is_boosting, hours_boosted)) in snapshots.iter().enumerate() {
                        let bar_fill = if *is_boosting {
                            (*hours_boosted / max_bar_h).clamp(0.25, 1.0) as f32
                        } else {
                            0.18
                        };
                        let bar_color = if *is_boosting {
                            Color32::from_rgb(80, 225, 130)
                        } else {
                            Color32::from_rgb(220, 90, 90)
                        };

                        ui.vertical(|ui| {
                            let ppp = ui.ctx().pixels_per_point();
                            let (raw_rect, _) = ui.allocate_exact_size(Vec2::new(bar_width, graph_height), egui::Sense::hover());
                            let rect = crate::ui::components::snap_rect_to_pixels(raw_rect, ppp);
                            ui.painter().rect_filled(rect, Rounding::same(6.0), Color32::from_rgba_unmultiplied(255, 255, 255, 10));
                            let fill_rect = crate::ui::components::snap_rect_to_pixels(
                                egui::Rect::from_min_max(
                                    egui::pos2(rect.min.x, rect.max.y - (graph_height * bar_fill)),
                                    rect.max,
                                ),
                                ppp,
                            );
                            ui.painter().rect_filled(fill_rect, Rounding::same(6.0), bar_color);
                            ui.add_space(4.0);
                            ui.label(RichText::new(uname).font(FontId::proportional(10.0)).strong());
                            ui.label(RichText::new(format!("{:.1}h", hours_boosted)).font(FontId::proportional(9.0)).color(muted));
                        });
                        if idx + 1 < snapshots.len() {
                            ui.add_space(6.0);
                        }
                    }
                });

                ui.add_space(4.0);
                ui.label(RichText::new(strings.pick("Green = Boosting, Red = Stopped", "Yeşil = Boosting, Kırmızı = Durdu", "Зеленый = Буст, Красный = Стоп")).font(FontId::proportional(9.0)).color(muted));
            });

            ui.add_space(12.0);

            // ─── PRISM HORIZONTAL ACCOUNT / PARALLEL BOOST LIST ───
            ui.horizontal(|ui| {
                ui.label(RichText::new(strings.pick("🎮 Quick Game Filter:", "🎮 Hızlı Oyun Filtresi:", "🎮 Фильтр игр:")).font(FontId::proportional(11.5)).color(muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.game_search)
                        .hint_text(strings.pick("Filter by game name or AppID...", "Oyun adı veya AppID ile filtrele...", "Название игры или AppID..."))
                        .desired_width(220.0),
                );
                if !self.game_search.is_empty() && ui.small_button("✕").clicked() {
                    self.game_search.clear();
                }
            });
            ui.add_space(6.0);

            let q = global_search.trim().to_lowercase();
            let gq = self.game_search.trim().to_lowercase();
            let mut shown = 0usize;

            for arc in accounts {
                let (username, id, status, hours, custom_title, games, steam_id, proxy_opt) = {
                    let a = arc.lock().unwrap();
                    (
                        a.username.clone(),
                        a.id,
                        a.status.clone(),
                        a.hours_boosted,
                        a.custom_title.clone(),
                        a.games.clone(),
                        a.steam_id,
                        a.proxy.clone(),
                    )
                };

                let is_boosting = matches!(status, AccountStatus::Boosting);
                match self.filter {
                    DashFilter::Boosting if !is_boosting => continue,
                    DashFilter::Stopped if is_boosting => continue,
                    _ => {}
                }

                if !q.is_empty()
                    && !username.to_lowercase().contains(&q)
                    && !games.iter().any(|g| g.name.to_lowercase().contains(&q) || g.app_id.to_string().contains(&q))
                {
                    continue;
                }

                if !gq.is_empty()
                    && !games.iter().any(|g| g.name.to_lowercase().contains(&gq) || g.app_id.to_string().contains(&gq))
                {
                    continue;
                }

                shown += 1;
                let drops_left: u32 = if steam_id != 0 {
                    get_cached_active_drops(steam_id).iter().map(|d| d.remaining_cards).sum()
                } else {
                    0
                };

                let is_expanded = self.expanded_accounts.contains(&id);

                let _card_resp = ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    ui.set_min_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (st_col, st_txt) = match &status {
                            AccountStatus::Boosting => (Color32::from_rgb(80, 225, 130), strings.status_boosting.to_string()),
                            AccountStatus::PausedForGame { app_name, .. } => (
                                Color32::from_rgb(255, 145, 35),
                                format!("{} ({})", strings.status_paused_game, app_name),
                            ),
                            AccountStatus::Reconnecting { attempt, retry_in_secs } => (
                                Color32::from_rgb(255, 200, 60),
                                format!("{} (#{} · {}s)", strings.status_reconnecting, attempt, retry_in_secs),
                            ),
                            AccountStatus::Connecting => (Color32::from_rgb(255, 200, 60), strings.status_connecting.to_string()),
                            AccountStatus::AwaitingSteamGuard { .. } => (Color32::from_rgb(255, 115, 50), strings.status_guard_needed.to_string()),
                            AccountStatus::Error(_) => (Color32::from_rgb(255, 85, 85), strings.status_error.to_string()),
                            AccountStatus::Idle => (muted, strings.status_idle.to_string()),
                        };

                        ui.vertical(|ui| {
                            ui.horizontal(|ui| {
                                let arrow = if is_expanded { "▾" } else { "▸" };
                                if ui
                                    .link(
                                        RichText::new(format!("{} 👤 {}", arrow, username))
                                            .font(FontId::proportional(13.5))
                                            .strong(),
                                    )
                                    .on_hover_text(strings.pick(
                                        "Click to show/hide boosted games",
                                        "Kasılan oyunları görmek için tıklayın",
                                        "Нажмите, чтобы показать игры",
                                    ))
                                    .clicked()
                                {
                                    if is_expanded {
                                        self.expanded_accounts.remove(&id);
                                    } else {
                                        self.expanded_accounts.insert(id);
                                    }
                                }
                                ui.label(RichText::new(format!("● {}", st_txt)).font(FontId::proportional(11.5)).color(st_col));
                            });
                            ui.label(
                                RichText::new(format!(
                                    "{} {} · \"{}\" · {} {}",
                                    games.len(),
                                    strings.games_count_unit,
                                    custom_title,
                                    drops_left,
                                    strings.pick("drops", "kart", "дроп.")
                                ))
                                .font(FontId::proportional(11.0))
                                .color(muted),
                            );
                        });

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.menu_button("⋯", |ui| {
                                if ui.button(strings.edit_title_edit).clicked() {
                                    edit_account_id = Some(id);
                                    ui.close_menu();
                                }
                                if is_boosting {
                                    if ui.button(strings.btn_stop).clicked() {
                                        crate::steam::stop_boost(id, arc.clone());
                                        ui.close_menu();
                                    }
                                    if ui.button(strings.btn_restart).clicked() {
                                        crate::steam::restart_boost(id, arc.clone());
                                        ui.close_menu();
                                    }
                                } else if ui.button(strings.btn_start).clicked() {
                                    crate::steam::start_boost(arc.clone());
                                    ui.close_menu();
                                }
                            });

                            if steam_id != 0 {
                                if ui
                                    .small_button("🃏")
                                    .on_hover_text(strings.pick("Scan Card Drops", "Kartları Tara", "Сканировать дропы"))
                                    .clicked()
                                {
                                    let prx = proxy_opt.clone();
                                    let u = username.clone();
                                    let ctx_c = ui.ctx().clone();
                                    crate::steam::get_runtime().spawn(async move {
                                        let drops = crate::inventory::fetch_active_drops(steam_id, prx).await;
                                        crate::inventory::set_cached_active_drops(steam_id, drops.clone());
                                        crate::logger::log_info(&format!("[{}] 🃏 Quick Drop Scan: {} game(s) with drops", u, drops.len()));
                                        ctx_c.request_repaint();
                                    });
                                }
                                if ui
                                    .small_button("🔄")
                                    .on_hover_text(strings.pick("Refresh Inventory", "Envanteri Yenile", "Обновить инвентарь"))
                                    .clicked()
                                {
                                    let prx = proxy_opt.clone();
                                    let u = username.clone();
                                    let ctx_c = ui.ctx().clone();
                                    crate::steam::get_runtime().spawn(async move {
                                        let items = crate::inventory::fetch_detailed_inventory(steam_id, prx).await;
                                        crate::logger::log_info(&format!("[{}] 🔄 Quick Inventory Sync: {} items", u, items.len()));
                                        ctx_c.request_repaint();
                                    });
                                }
                            }

                            ui.add_space(6.0);
                            ui.label(RichText::new(format!("{:.1}h", hours)).font(FontId::proportional(12.5)).strong());
                            ui.add_space(6.0);
                            prism_progress_bar(ui, if is_boosting { 1.0 } else { 0.0 }, 72.0, 5.0, st_col);
                        });
                    });

                    // Show boosted games when user clicks this account row
                    if is_expanded && !games.is_empty() {
                        ui.add_space(6.0);
                        for g in &games {
                            egui::Frame::none()
                                .fill(Color32::from_rgba_unmultiplied(255, 255, 255, 8))
                                .rounding(Rounding::same(6.0))
                                .inner_margin(egui::Margin::symmetric(8.0, 4.0))
                                .stroke(Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(255, 255, 255, 18)))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        let img_url = format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{}/capsule_sm_120.jpg", g.app_id);
                                        ui.add(egui::Image::new(img_url).fit_to_exact_size(Vec2::new(38.0, 18.0)).rounding(Rounding::same(3.0)));
                                        ui.label(RichText::new(&g.name).font(FontId::proportional(12.0)));
                                        ui.label(RichText::new(format!("AppID: {}", g.app_id)).font(FontId::proportional(10.5)).color(muted));
                                        if let Some(t) = g.target_hours {
                                            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                                ui.label(RichText::new(format!("🎯 {:.1}h / {:.1}h", g.boosted_hours, t)).font(FontId::proportional(10.5)).color(accent));
                                            });
                                        }
                                    });
                                });
                            ui.add_space(2.0);
                        }
                    }
                });
                ui.add_space(4.0);
            }

            if shown == 0 {
                ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.add_space(16.0);
                        ui.label(RichText::new(strings.no_accounts).font(FontId::proportional(13.5)).color(muted));
                        ui.label(RichText::new(strings.no_accounts_hint).font(FontId::proportional(11.5)).color(muted));
                        ui.add_space(16.0);
                    });
                });
            }
        });

        edit_account_id
    }
}
