use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use eframe::egui::{self, Color32, FontId, RichText, Rounding, ScrollArea, Ui};
use crate::data::{Account, CustomThemeColors, InventoryItem, ThemeMode};
use crate::i18n::Strings;
use crate::inventory::{
    auto_friend_alts_and_main, execute_consolidate_trade_chunked, fetch_account_trade_url,
    fetch_and_accept_gift_offers, fetch_detailed_inventory, get_cached_detailed_inventory,
    invalidate_inventory_cache, ConsolidateTradeResult, TradeOfferStatus,
};
use crate::trade_rules::{
    collect_duplicates_across_accounts, is_item_allowed_for_trade, is_item_locked,
    is_item_whitelisted, normalize_rule_key, summarize_badge_sets_and_gems, toggle_locked_name,
    toggle_whitelist_name,
};
use crate::ui::components::{muted_text, prism_filter_pill, prism_primary_button, prism_progress_bar};
use crate::ui::theme::ThemeEngine;

fn clean_usd(val: f64) -> f64 {
    if !val.is_finite() || val < 0.005 {
        0.0
    } else {
        val
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SubTab {
    Consolidate,
    Balance,
}

pub struct TradeBalanceView {
    sub_tab: SubTab,
    target_account_idx: usize,
    custom_trade_url: String,
    selected_sources: Vec<bool>,
    cards_only_filter: bool,
    selected_trade_assets: HashSet<String>,
    known_trade_assets: HashSet<String>,
    is_sending: Arc<AtomicBool>,
    is_refreshing: Arc<AtomicBool>,
    is_checking_gifts: Arc<AtomicBool>,
    gift_status_msg: Arc<Mutex<Option<String>>>,
    is_fetching_trade_url: Arc<AtomicBool>,
    fetched_trade_url: Arc<Mutex<Option<Result<String, String>>>>,
    auto_fetched_for_sid: Option<u64>,
    trade_url_status: Option<(bool, String)>,
    trade_results: Arc<Mutex<Vec<ConsolidateTradeResult>>>,
    sent_asset_ids: Arc<Mutex<Vec<String>>>,
    export_status_msg: Option<String>,
}

impl TradeBalanceView {
    pub fn new() -> Self {
        Self {
            sub_tab: SubTab::Consolidate,
            target_account_idx: 0,
            custom_trade_url: String::new(),
            selected_sources: Vec::new(),
            cards_only_filter: false,
            selected_trade_assets: HashSet::new(),
            known_trade_assets: HashSet::new(),
            is_sending: Arc::new(AtomicBool::new(false)),
            is_refreshing: Arc::new(AtomicBool::new(false)),
            is_checking_gifts: Arc::new(AtomicBool::new(false)),
            gift_status_msg: Arc::new(Mutex::new(None)),
            is_fetching_trade_url: Arc::new(AtomicBool::new(false)),
            fetched_trade_url: Arc::new(Mutex::new(None)),
            auto_fetched_for_sid: None,
            trade_url_status: None,
            trade_results: Arc::new(Mutex::new(Vec::new())),
            sent_asset_ids: Arc::new(Mutex::new(Vec::new())),
            export_status_msg: None,
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        accounts: &mut [Arc<Mutex<Account>>],
        settings: &mut crate::data::AppSettings,
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
        save_needed: &mut bool,
    ) {
        let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);
        let muted = muted_text(theme_mode);

        if self.selected_sources.len() != accounts.len() {
            self.selected_sources = vec![true; accounts.len()];
        }
        if !accounts.is_empty() && self.target_account_idx >= accounts.len() {
            self.target_account_idx = 0;
        }

        // ─── PRISM HEADER + FILTER PILLS ───
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(strings.tab_trade_balance).font(FontId::proportional(19.0)).strong());
                ui.label(
                    RichText::new(strings.pick(
                        "Consolidate alt items to main account & review per-account earnings",
                        "Alt hesaplardaki kartları ana hesaba topla ve hesap bilançosunu incele",
                        "Сбор карточек на основной аккаунт и баланс заработка",
                    ))
                    .font(FontId::proportional(11.5))
                    .color(muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if prism_filter_pill(
                    ui,
                    strings.pick("Account Balance", "Hesap Bilançosu", "Баланс аккаунтов"),
                    Some(accounts.len()),
                    self.sub_tab == SubTab::Balance,
                    accent,
                    theme_mode,
                )
                .clicked()
                {
                    self.sub_tab = SubTab::Balance;
                }
                if prism_filter_pill(
                    ui,
                    strings.pick("Consolidate", "Topla", "Собрать"),
                    None,
                    self.sub_tab == SubTab::Consolidate,
                    accent,
                    theme_mode,
                )
                .clicked()
                {
                    self.sub_tab = SubTab::Consolidate;
                }
            });
        });

        ui.add_space(10.0);

        if accounts.is_empty() {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    ui.label(RichText::new(strings.no_accounts).font(FontId::proportional(14.0)));
                    ui.label(RichText::new(strings.no_accounts_hint).font(FontId::proportional(12.0)).color(muted));
                    ui.add_space(20.0);
                });
            });
            return;
        }

        match self.sub_tab {
            SubTab::Consolidate => self.draw_consolidate(ui, accounts, settings, colors, theme_mode, strings, accent, muted, save_needed),
            SubTab::Balance => self.draw_balance(ui, accounts, colors, theme_mode, strings, accent, muted, save_needed),
        }
    }

    fn draw_consolidate(
        &mut self,
        ui: &mut Ui,
        accounts: &[Arc<Mutex<Account>>],
        settings: &mut crate::data::AppSettings,
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
        accent: Color32,
        muted: Color32,
        save_needed: &mut bool,
    ) {
        let (target_user, target_sid, target_token, target_proxy) = {
            let a = accounts[self.target_account_idx].lock().unwrap();
            (a.username.clone(), a.steam_id, a.refresh_token.clone(), a.proxy.clone())
        };

        if self.custom_trade_url.is_empty() && !settings.auto_send_main_trade_url.trim().is_empty() {
            self.custom_trade_url = settings.auto_send_main_trade_url.trim().to_string();
        }

        // Apply background Trade URL fetch result if available
        if let Ok(mut res_lock) = self.fetched_trade_url.lock() {
            if let Some(res) = res_lock.take() {
                match res {
                    Ok(url) => {
                        self.custom_trade_url = url.clone();
                        settings.auto_send_main_trade_url = url;
                        self.trade_url_status = Some((
                            true,
                            strings.pick("Auto-fetched Trade URL", "Trade URL otomatik alındı", "Trade URL получен").to_string(),
                        ));
                    }
                    Err(e) => {
                        self.trade_url_status = Some((false, e));
                    }
                }
            }
        }

        // Auto-fetch Trade URL once when target account has a token and field is empty
        if self.custom_trade_url.trim().is_empty()
            && target_sid != 0
            && self.auto_fetched_for_sid != Some(target_sid)
            && !self.is_fetching_trade_url.load(Ordering::SeqCst)
        {
            if let Some(tok) = target_token.clone().filter(|t| !t.trim().is_empty()) {
                self.auto_fetched_for_sid = Some(target_sid);
                self.is_fetching_trade_url.store(true, Ordering::SeqCst);
                let flag = self.is_fetching_trade_url.clone();
                let out_arc = self.fetched_trade_url.clone();
                let prx = target_proxy.clone();
                let ctx = ui.ctx().clone();
                crate::steam::get_runtime().spawn(async move {
                    let res = fetch_account_trade_url(tok, prx).await;
                    if let Ok(mut l) = out_arc.lock() {
                        *l = Some(res);
                    }
                    flag.store(false, Ordering::SeqCst);
                    ctx.request_repaint();
                });
            }
        }

        // Remove any assets that were already sent in completed background trades
        if let Ok(mut sent) = self.sent_asset_ids.lock() {
            if !sent.is_empty() {
                for id in sent.drain(..) {
                    self.selected_trade_assets.remove(&id);
                    self.known_trade_assets.remove(&id);
                }
            }
        }

        // Keep auto-send target synced with selected main account & trade URL
        if settings.auto_send_drops_to_main || settings.auto_send_all_items_to_main {
            settings.auto_send_main_steam_id = target_sid;
            settings.auto_send_main_trade_url = self.custom_trade_url.trim().to_string();
        }

        ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(strings.pick("Target Main Account:", "Hedef Ana Hesap:", "Целевой аккаунт:")).font(FontId::proportional(12.5)).strong());
                egui::ComboBox::from_id_salt("consolidate_target_combo")
                    .width(200.0)
                    .selected_text(format!("{} (ID: {})", target_user, target_sid))
                    .show_ui(ui, |ui| {
                        for (idx, arc) in accounts.iter().enumerate() {
                            let a = arc.lock().unwrap();
                            ui.selectable_value(&mut self.target_account_idx, idx, &a.username);
                        }
                    });

                ui.add_space(10.0);
                ui.label(RichText::new(strings.pick("Trade URL:", "Takas URL:", "Trade URL:")).font(FontId::proportional(11.5)).color(muted));
                ui.add(
                    egui::TextEdit::singleline(&mut self.custom_trade_url)
                        .hint_text("https://steamcommunity.com/tradeoffer/new/?partner=...&token=...")
                        .desired_width(240.0),
                );
                let fetching_url = self.is_fetching_trade_url.load(Ordering::SeqCst);
                if fetching_url {
                    ui.spinner();
                } else if ui
                    .button(strings.pick("🔗 Auto-Fetch", "🔗 Otomatik Çek", "🔗 Получить"))
                    .on_hover_text(strings.pick(
                        "Fetch Trade URL automatically from target account's Steam session",
                        "Hedef hesabın Steam oturumundan Trade URL'yi otomatik çek",
                        "Получить Trade URL из сессии целевого аккаунта",
                    ))
                    .clicked()
                {
                    if let Some(tok) = target_token.clone().filter(|t| !t.trim().is_empty()) {
                        self.is_fetching_trade_url.store(true, Ordering::SeqCst);
                        let flag = self.is_fetching_trade_url.clone();
                        let out_arc = self.fetched_trade_url.clone();
                        let prx = target_proxy.clone();
                        let ctx = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            let res = fetch_account_trade_url(tok, prx).await;
                            if let Ok(mut l) = out_arc.lock() {
                                *l = Some(res);
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx.request_repaint();
                        });
                    } else {
                        self.trade_url_status = Some((
                            false,
                            strings.pick(
                                "Target account has no QR/Steam token — paste Trade URL manually.",
                                "Hedef hesapta QR/oturum tokenı yok — Trade URL'yi elle yapıştırın.",
                                "Нет токена на целевом аккаунте — вставьте Trade URL вручную.",
                            ).to_string(),
                        ));
                    }
                }
            });
            if let Some((ok, ref msg)) = self.trade_url_status {
                let col = if ok { Color32::from_rgb(80, 225, 130) } else { Color32::from_rgb(255, 175, 65) };
                ui.label(RichText::new(msg).font(FontId::proportional(10.5)).color(col));
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.checkbox(
                    &mut self.cards_only_filter,
                    RichText::new(strings.pick("Trading Cards Only", "Yalnızca Koleksiyon Kartları", "Только карточки")).font(FontId::proportional(11.5)),
                );

                ui.add_space(10.0);
                if ui
                    .checkbox(
                        &mut settings.auto_send_drops_to_main,
                        RichText::new(strings.pick(
                            "Auto-send cards only",
                            "Sadece yeni kartları otomatik gönder",
                            "Авто-отправка только карт",
                        ))
                        .font(FontId::proportional(11.5)),
                    )
                    .changed()
                {
                    if settings.auto_send_drops_to_main {
                        settings.auto_send_all_items_to_main = false;
                    }
                    settings.auto_send_main_steam_id = target_sid;
                    settings.auto_send_main_trade_url = self.custom_trade_url.trim().to_string();
                }

                ui.add_space(10.0);
                if ui
                    .checkbox(
                        &mut settings.auto_send_all_items_to_main,
                        RichText::new(strings.pick(
                            "Auto-send all new items",
                            "Envantere yeni gelen tüm öğeleri otomatik gönder",
                            "Авто-отправка всех новых предметов",
                        ))
                        .font(FontId::proportional(11.5)),
                    )
                    .changed()
                {
                    if settings.auto_send_all_items_to_main {
                        settings.auto_send_drops_to_main = false;
                    }
                    settings.auto_send_main_steam_id = target_sid;
                    settings.auto_send_main_trade_url = self.custom_trade_url.trim().to_string();
                }

                ui.add_space(10.0);
                if ui
                    .checkbox(
                        &mut settings.auto_accept_incoming_gifts,
                        RichText::new(strings.pick(
                            "Auto-accept gift offers",
                            "Gelen boş/hediye tekliflerini otomatik kabul et",
                            "Авто-принятие входящих подарков",
                        ))
                        .font(FontId::proportional(11.5)),
                    )
                    .changed()
                {
                    *save_needed = true;
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_ref = self.is_refreshing.load(Ordering::SeqCst);
                    let ref_lbl = if is_ref {
                        strings.pick("⏳ Refreshing...", "⏳ Yenileniyor...", "⏳ Обновление...")
                    } else {
                        strings.pick("↻ Refresh Alt Inventories", "↻ Alt Envanterleri Yenile", "↻ Обновить инвентари")
                    };
                    if ui.button(ref_lbl).clicked() && !is_ref {
                        let ref_flag = self.is_refreshing.clone();
                        ref_flag.store(true, Ordering::SeqCst);
                        let targets: Vec<(u64, Option<String>)> = accounts
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != self.target_account_idx && *self.selected_sources.get(*i).unwrap_or(&false))
                            .filter_map(|(_, arc)| {
                                let a = arc.lock().unwrap();
                                if a.steam_id != 0 { Some((a.steam_id, a.proxy.clone())) } else { None }
                            })
                            .collect();
                        let ctx = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            for (sid, proxy) in targets {
                                let _ = fetch_detailed_inventory(sid, proxy).await;
                            }
                            ref_flag.store(false, Ordering::SeqCst);
                            ctx.request_repaint();
                        });
                    }

                    let is_gifts = self.is_checking_gifts.load(Ordering::SeqCst);
                    let gift_lbl = if is_gifts {
                        strings.pick("⏳ Accepting...", "⏳ Kontrol ediliyor...", "⏳ Принятие...")
                    } else {
                        strings.pick("📥 Accept Gift Offers", "📥 Hediye Tekliflerini Kabul Et", "📥 Принять подарки")
                    };
                    if ui
                        .button(gift_lbl)
                        .on_hover_text(strings.pick(
                            "Checks incoming trade offers across QR-authenticated accounts and safely accepts ONLY free gift offers (0 items given).",
                            "QR girişli hesaplardaki gelen teklifleri kontrol eder ve YALNIZCA bizden eşya istemeyen (0 çıkışlı) hediye takaslarını kabul eder.",
                            "Проверяет входящие обмены и безопасно принимает ТОЛЬКО подарки (0 предметов с нашей стороны).",
                        ))
                        .clicked()
                        && !is_gifts
                    {
                        let flag = self.is_checking_gifts.clone();
                        flag.store(true, Ordering::SeqCst);
                        let msg_arc = self.gift_status_msg.clone();
                        let ctx = ui.ctx().clone();
                        let api_k = if settings.steam_web_api_key.trim().is_empty() {
                            None
                        } else {
                            Some(settings.steam_web_api_key.clone())
                        };
                        let gift_accs: Vec<_> = accounts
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
                            let mut tot_acc = 0usize;
                            let mut tot_seen = 0usize;
                            for (uname, tok, prx) in gift_accs {
                                if let Ok((acc_n, seen_n)) = fetch_and_accept_gift_offers(&uname, tok, prx, api_k.clone()).await {
                                    tot_acc += acc_n;
                                    tot_seen += seen_n;
                                }
                            }
                            if let Ok(mut g) = msg_arc.lock() {
                                *g = Some(format!("📥 Checked {} incoming offer(s), auto-accepted {} gift(s).", tot_seen, tot_acc));
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx.request_repaint();
                        });
                    }

                    if ui
                        .button(strings.pick("🤝 Auto-Friend Alts <-> Main", "🤝 Altları Ana Hesaba Arkadaş Ekle", "🤝 Добавить в друзья"))
                        .on_hover_text(strings.pick(
                            "Sends friend requests from QR-authenticated alt accounts to the Main account and auto-accepts them on Main (prevents Steam Error 15).",
                            "QR girişli alt hesaplardan Ana hesaba arkadaşlık isteği yollar ve Ana hesapta otomatik kabul eder (Error 15'i önler).",
                            "Отправляет заявки в друзья с твинков на основу и автоматически принимает их.",
                        ))
                        .clicked()
                        && !is_gifts
                    {
                        let flag = self.is_checking_gifts.clone();
                        flag.store(true, Ordering::SeqCst);
                        let msg_arc = self.gift_status_msg.clone();
                        let ctx = ui.ctx().clone();
                        let m_user = target_user.clone();
                        let m_sid = target_sid;
                        let m_tok = target_token.clone();
                        let m_prx = target_proxy.clone();
                        let alts: Vec<_> = accounts
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != self.target_account_idx)
                            .filter_map(|(_, arc)| {
                                arc.lock().ok().map(|a| (a.username.clone(), a.steam_id, a.refresh_token.clone(), a.proxy.clone()))
                            })
                            .collect();
                        crate::steam::get_runtime().spawn(async move {
                            match auto_friend_alts_and_main(m_sid, m_user, m_tok, m_prx, alts).await {
                                Ok((conn, att)) => {
                                    if let Ok(mut g) = msg_arc.lock() {
                                        *g = Some(format!("🤝 Auto-Friend: Connected {}/{} alt account(s) with Main.", conn, att));
                                    }
                                }
                                Err(e) => {
                                    if let Ok(mut g) = msg_arc.lock() {
                                        *g = Some(format!("✖ Auto-Friend: {}", e));
                                    }
                                }
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx.request_repaint();
                        });
                    }
                });
            });
            if let Ok(g) = self.gift_status_msg.lock() {
                if let Some(ref msg) = *g {
                    ui.add_space(4.0);
                    ui.label(RichText::new(msg).font(FontId::proportional(11.0)).color(accent));
                }
            }
        });

        ui.add_space(8.0);

        // Collect tradable items from selected source accounts & auto-select allowed newly seen assets
        let mut all_batches: Vec<(String, Option<String>, Option<String>, Option<String>, Vec<InventoryItem>)> = Vec::new();
        let mut all_visible_asset_ids: Vec<String> = Vec::new();
        let mut blocked_by_rule_count: usize = 0;

        for (idx, arc) in accounts.iter().enumerate() {
            if idx == self.target_account_idx {
                continue;
            }
            let a = arc.lock().unwrap();
            let items: Vec<InventoryItem> = if a.steam_id != 0 {
                get_cached_detailed_inventory(a.steam_id)
                    .into_iter()
                    .filter(|it| it.tradable && (!self.cards_only_filter || it.app_id == 753))
                    .collect()
            } else {
                Vec::new()
            };
            if *self.selected_sources.get(idx).unwrap_or(&false) {
                for it in &items {
                    if is_item_allowed_for_trade(it, settings) {
                        all_visible_asset_ids.push(it.asset_id.clone());
                        if self.known_trade_assets.insert(it.asset_id.clone()) {
                            self.selected_trade_assets.insert(it.asset_id.clone());
                        }
                    } else {
                        blocked_by_rule_count += 1;
                        self.selected_trade_assets.remove(&it.asset_id);
                    }
                }
                all_batches.push((a.username.clone(), a.refresh_token.clone(), a.proxy.clone(), a.identity_secret.clone(), items));
            }
        }

        let alt_slices: Vec<&[InventoryItem]> = all_batches.iter().map(|b| b.4.as_slice()).collect();
        let dup_report = collect_duplicates_across_accounts(
            &alt_slices,
            settings,
            settings.trade_keep_min_copies.max(1) as usize,
        );

        let selected_count = all_visible_asset_ids
            .iter()
            .filter(|id| self.selected_trade_assets.contains(*id))
            .count();
        let chunk_max = settings.trade_chunk_size.clamp(1, 255) as usize;
        let planned_chunks = if selected_count == 0 { 0 } else { (selected_count + chunk_max - 1) / chunk_max };

        ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(strings.pick("Source Alt Accounts:", "Kaynak Alt Hesaplar:", "Исходные аккаунты:")).font(FontId::proportional(12.5)).strong());
                for (idx, arc) in accounts.iter().enumerate() {
                    if idx == self.target_account_idx {
                        continue;
                    }
                    let uname = arc.lock().unwrap().username.clone();
                    if let Some(flag) = self.selected_sources.get_mut(idx) {
                        ui.checkbox(flag, uname);
                    }
                }
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(strings.pick("Chunk Size:", "Parça Boyutu:", "Размер чанка:")).font(FontId::proportional(11.5)).color(muted));
                if ui.add(egui::DragValue::new(&mut settings.trade_chunk_size).range(1..=255).speed(1)).changed() {
                    *save_needed = true;
                }
                ui.add_space(8.0);
                ui.label(RichText::new(strings.pick("Keep Copies:", "Tutulacak Kopya:", "Оставлять копий:")).font(FontId::proportional(11.5)).color(muted));
                if ui.add(egui::DragValue::new(&mut settings.trade_keep_min_copies).range(1..=20).speed(1)).changed() {
                    *save_needed = true;
                }
                ui.add_space(8.0);
                let wl_lbl = format!(
                    "{} ({})",
                    strings.pick("Whitelist Only", "Yalnızca Whitelist", "Только Whitelist"),
                    settings.whitelist_market_hash_names.len()
                );
                if ui.checkbox(&mut settings.whitelist_enabled, RichText::new(wl_lbl).font(FontId::proportional(11.5))).changed() {
                    *save_needed = true;
                }
                ui.add_space(8.0);
                let lock_total = settings.locked_market_hash_names.len() + settings.locked_asset_ids.len();
                ui.label(
                    RichText::new(format!(
                        "🔒 {}: {} ({} {})",
                        strings.pick("Locked Rules", "Kilit Kuralları", "Блокировки"),
                        lock_total,
                        blocked_by_rule_count,
                        strings.pick("hidden/blocked", "dışlandı", "исключено")
                    ))
                    .font(FontId::proportional(11.0))
                    .color(if lock_total > 0 { Color32::from_rgb(250, 195, 75) } else { muted }),
                );
            });

            if !settings.locked_market_hash_names.is_empty() || !settings.whitelist_market_hash_names.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    let mut remove_locked: Option<String> = None;
                    for name in &settings.locked_market_hash_names {
                        if ui
                            .small_button(format!("🔒 {} ✕", name))
                            .on_hover_text(strings.pick("Click to unlock", "Kilidi kaldırmak için tıkla", "Нажмите для разблокировки"))
                            .clicked()
                        {
                            remove_locked = Some(name.clone());
                        }
                    }
                    if let Some(rm) = remove_locked {
                        settings.locked_market_hash_names.retain(|n| n != &rm);
                        *save_needed = true;
                    }

                    let mut remove_wl: Option<String> = None;
                    for name in &settings.whitelist_market_hash_names {
                        if ui
                            .small_button(format!("✅ {} ✕", name))
                            .on_hover_text(strings.pick("Remove from Whitelist", "Whitelist'ten çıkar", "Убрать из Whitelist"))
                            .clicked()
                        {
                            remove_wl = Some(name.clone());
                        }
                    }
                    if let Some(rm) = remove_wl {
                        settings.whitelist_market_hash_names.retain(|n| n != &rm);
                        *save_needed = true;
                    }
                });
            }

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(format!(
                        "{}: {} / {} {} (~{} {})",
                        strings.pick("Selected Items", "Seçili Öğeler", "Выбрано"),
                        selected_count,
                        all_visible_asset_ids.len(),
                        strings.pick("items", "öğe", "шт."),
                        planned_chunks,
                        strings.pick("chunk(s)", "parça", "чанк(а)")
                    ))
                    .font(FontId::proportional(12.0))
                    .color(accent),
                );

                ui.add_space(8.0);
                if ui.button(strings.pick("Select All", "Tümünü Seç", "Выбрать все")).clicked() {
                    for id in &all_visible_asset_ids {
                        self.selected_trade_assets.insert(id.clone());
                    }
                }
                if ui.button(strings.pick("Deselect All", "Seçimi Temizle", "Снять выбор")).clicked() {
                    for id in &all_visible_asset_ids {
                        self.selected_trade_assets.remove(id);
                    }
                }
                let dup_btn_lbl = format!(
                    "🃏 {} ({})",
                    strings.pick("Select Duplicates", "Kopyaları Seç", "Выбрать дубликаты"),
                    dup_report.duplicate_asset_ids.len()
                );
                if ui
                    .button(dup_btn_lbl)
                    .on_hover_text(strings.pick(
                        "Selects only excess duplicate copies while leaving locked items untouched and keeping minimum copies per account.",
                        "Kilitli eşyalara dokunmadan ve hesap başına en az belirtilen kopya sayısını bırakarak yalnızca fazlalık kopyaları seçer.",
                        "Выбирает только лишние дубликаты, не трогая заблокированные предметы и сохраняя минимум копий.",
                    ))
                    .clicked()
                {
                    self.selected_trade_assets.clear();
                    for id in &dup_report.duplicate_asset_ids {
                        self.selected_trade_assets.insert(id.clone());
                    }
                }

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let is_sending = self.is_sending.load(Ordering::SeqCst);
                    let send_lbl = if is_sending {
                        strings.pick("⏳ Sending Offers...", "⏳ Teklif Gönderiliyor...", "⏳ Отправка...")
                    } else {
                        strings.pick("📦 Create Trade Offer(s)", "📦 Takas Teklifi Oluştur", "📦 Отправить обмен")
                    };
                    if prism_primary_button(ui, send_lbl, accent).clicked() && !is_sending && selected_count > 0 {
                        let send_flag = self.is_sending.clone();
                        send_flag.store(true, Ordering::SeqCst);
                        let results_arc = self.trade_results.clone();
                        let sent_arc = self.sent_asset_ids.clone();
                        let t_user = target_user.clone();
                        let t_sid = target_sid;
                        let settings_snap = settings.clone();
                        let t_url = if self.custom_trade_url.trim().is_empty() {
                            None
                        } else {
                            Some(self.custom_trade_url.trim().to_string())
                        };
                        let batches: Vec<_> = all_batches
                            .iter()
                            .map(|(u, tok, prx, id_sec, items)| {
                                let chosen: Vec<InventoryItem> = items
                                    .iter()
                                    .filter(|it| {
                                        self.selected_trade_assets.contains(&it.asset_id)
                                            && is_item_allowed_for_trade(it, &settings_snap)
                                    })
                                    .cloned()
                                    .collect();
                                (u.clone(), tok.clone(), prx.clone(), id_sec.clone(), chosen)
                            })
                            .filter(|b| !b.4.is_empty())
                            .collect();
                        let ctx = ui.ctx().clone();
                        let cache_invalidate_sids: Vec<u64> = accounts
                            .iter()
                            .filter_map(|arc| arc.lock().ok().and_then(|a| if a.steam_id != 0 { Some(a.steam_id) } else { None }))
                            .collect();
                        crate::steam::get_runtime().spawn(async move {
                            let mut out = Vec::new();
                            let mut sent_ids = Vec::new();
                            for (src_user, tok, proxy, id_sec, items) in batches {
                                let chunked = execute_consolidate_trade_chunked(
                                    src_user,
                                    t_user.clone(),
                                    t_sid,
                                    t_url.clone(),
                                    items,
                                    tok,
                                    proxy,
                                    id_sec,
                                    settings_snap.trade_chunk_size,
                                    Some(&settings_snap),
                                )
                                .await;
                                for res in chunked.results {
                                    let st_label = match res.status {
                                        TradeOfferStatus::Sent => "Sent",
                                        TradeOfferStatus::PendingConfirmation => "Pending Confirmation",
                                        TradeOfferStatus::Error => "Error",
                                    };
                                    crate::data::record_trade_history(crate::data::TradeHistoryEntry {
                                        timestamp: chrono::Local::now().format("%Y-%m-%d %H:%M").to_string(),
                                        source_username: res.source_username.clone(),
                                        target_username: res.target_username.clone(),
                                        item_count: res.item_count,
                                        status: st_label.to_string(),
                                        message: res.message.clone(),
                                    });
                                    out.push(res);
                                }
                                sent_ids.extend(chunked.sent_asset_ids);
                            }
                            if !sent_ids.is_empty() {
                                if let Ok(mut s_lock) = sent_arc.lock() {
                                    s_lock.extend(sent_ids);
                                }
                            }
                            for sid in cache_invalidate_sids {
                                invalidate_inventory_cache(sid);
                            }
                            if let Ok(mut lock) = results_arc.lock() {
                                *lock = out;
                            }
                            send_flag.store(false, Ordering::SeqCst);
                            ctx.request_repaint();
                        });
                    }
                });
            });
        });

        ui.add_space(8.0);

        let results = self.trade_results.lock().unwrap().clone();
        let has_mobile_conf = results
            .iter()
            .any(|r| r.status == TradeOfferStatus::PendingConfirmation || r.status == TradeOfferStatus::Sent);

        // Show Mobile Confirmation info ONLY when trade actually succeeded (not during loading or error)
        if !self.is_sending.load(Ordering::SeqCst) && has_mobile_conf {
            egui::Frame::none()
                .fill(Color32::from_rgba_unmultiplied(20, 48, 34, 205))
                .rounding(Rounding::same(12.0))
                .stroke(eframe::egui::Stroke::NONE)
                .shadow(crate::ui::components::soft_subtle_shadow(Color32::from_rgba_unmultiplied(75, 225, 135, 70)))
                .inner_margin(eframe::egui::Margin::same(12.0))
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("📱").font(FontId::proportional(24.0)));
                        ui.add_space(6.0);
                        ui.vertical(|ui| {
                            ui.label(
                                RichText::new(strings.pick(
                                    "Steam Guard Mobile Confirmation Notification Sent!",
                                    "Telefonunuza Steam Mobil Onay Bildirimi Gönderildi!",
                                    "Уведомление подтверждения отправлено в Steam Mobile!",
                                ))
                                .font(FontId::proportional(13.5))
                                .color(Color32::from_rgb(95, 240, 155))
                                .strong(),
                            );
                            ui.label(
                                RichText::new(strings.pick(
                                    "Please open the Steam Mobile App -> Confirmations on your phone to approve the trade offer(s).",
                                    "Takas teklifini onaylamak için telefonunuzdaki Steam Mobil Uygulaması -> Onaylamalar bölümünü açın.",
                                    "Откройте приложение Steam -> Подтверждения на телефоне, чтобы принять обмен.",
                                ))
                                .font(FontId::proportional(11.5))
                                .color(Color32::from_rgb(220, 242, 228)),
                            );
                        });
                    });
                });
            ui.add_space(8.0);
        }

        if !results.is_empty() {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.label(RichText::new(strings.pick("Trade Offer Status", "Takas Teklifi Durumu", "Статус обменов")).font(FontId::proportional(13.0)).strong());
                ui.add_space(4.0);
                for r in &results {
                    let (badge_col, badge_txt) = match r.status {
                        TradeOfferStatus::Sent => (Color32::from_rgb(80, 225, 130), strings.pick("Sent", "Gönderildi", "Отправлено")),
                        TradeOfferStatus::PendingConfirmation => (Color32::from_rgb(255, 190, 50), strings.pick("Pending Confirmation", "Onay Bekliyor", "Ждёт подтверждения")),
                        TradeOfferStatus::Error => (Color32::from_rgb(255, 105, 105), strings.pick("Error", "Hata", "Ошибка")),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(format!("{} -> {} ({})", r.source_username, r.target_username, r.item_count)).strong());
                        ui.label(RichText::new(format!("[{}]", badge_txt)).color(badge_col).strong());
                        ui.label(RichText::new(&r.message).font(FontId::proportional(11.0)).color(muted));
                    });
                }
            });
            ui.add_space(8.0);
        }

        // Duplicate Catcher summary banner
        if dup_report.duplicate_asset_ids.len() > 0 {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "🃏 {}: {} {} ({} {}, min {} {})",
                            strings.pick("Duplicate Items Detected", "Fazlalık / Kopya Eşya Tespit Edildi", "Обнаружены дубликаты"),
                            dup_report.duplicate_asset_ids.len(),
                            strings.pick("extra copies", "fazla kopya", "лишних копий"),
                            dup_report.distinct_duplicate_names,
                            strings.pick("groups", "grup", "групп"),
                            settings.trade_keep_min_copies.max(1),
                            strings.pick("kept/account", "hesapta bırakılır", "остаётся/акк."),
                        ))
                        .font(FontId::proportional(11.5))
                        .color(accent),
                    );
                });
            });
            ui.add_space(6.0);
        }

        // Badge Set Readiness & Steam Gems Value Advisor Card
        let badge_summaries = summarize_badge_sets_and_gems(&alt_slices, 0.03);
        if !badge_summaries.is_empty() {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                let total_gem_cand: usize = badge_summaries.iter().map(|b| b.gem_candidates).sum();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "💎 {} ({} {} · {} {} <= $0.03)",
                            strings.pick("Badge Sets & Gems Advisor", "Rozet Seti & Cevher (Gem) Analizi", "Значки и самоцветы"),
                            badge_summaries.len(),
                            strings.pick("games", "oyun", "игр"),
                            total_gem_cand,
                            strings.pick("gem candidates", "gem adayı", "кандидатов")
                        ))
                        .font(FontId::proportional(12.5))
                        .strong(),
                    );
                });
                ui.add_space(4.0);
                ScrollArea::vertical().id_salt("badge_gem_advisor_scroll").max_height(84.0).show(ui, |ui| {
                    for b in badge_summaries.iter().take(15) {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&b.game_name).font(FontId::proportional(11.5)).strong());
                            ui.label(
                                RichText::new(format!(
                                    "{} {} ({} {} · {} {})",
                                    b.total_cards,
                                    strings.pick("cards", "kart", "карт"),
                                    b.unique_cards,
                                    strings.pick("unique", "tekil", "уник."),
                                    b.duplicate_cards,
                                    strings.pick("dup", "kopya", "дубл.")
                                ))
                                .font(FontId::proportional(11.0))
                                .color(muted),
                            );
                            if b.gem_candidates > 0 {
                                ui.label(
                                    RichText::new(format!("💎 {}", b.gem_candidates))
                                        .font(FontId::proportional(10.5))
                                        .color(accent),
                                );
                            }
                        });
                    }
                });
            });
            ui.add_space(6.0);
        }

        let history = crate::data::get_trade_history();
        if !history.is_empty() {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(strings.pick("📜 Trade History", "📜 Takas Geçmişi", "📜 История обменов"))
                            .font(FontId::proportional(13.0))
                            .strong(),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button(strings.pick("Clear", "Temizle", "Очистить")).clicked() {
                            crate::data::clear_trade_history();
                        }
                    });
                });
                ui.add_space(4.0);
                ScrollArea::vertical().id_salt("trade_history_scroll").max_height(110.0).show(ui, |ui| {
                    for entry in history.iter().rev().take(25) {
                        ui.horizontal_wrapped(|ui| {
                            let col = if entry.status == "Error" {
                                Color32::from_rgb(255, 105, 105)
                            } else if entry.status.contains("Pending") {
                                Color32::from_rgb(255, 190, 50)
                            } else {
                                Color32::from_rgb(80, 225, 130)
                            };
                            ui.label(RichText::new(&entry.timestamp).font(FontId::monospace(10.5)).color(muted));
                            ui.label(RichText::new(format!("{} -> {} ({})", entry.source_username, entry.target_username, entry.item_count)).font(FontId::proportional(11.5)).strong());
                            ui.label(RichText::new(format!("[{}]", entry.status)).font(FontId::proportional(11.0)).color(col));
                            ui.label(RichText::new(&entry.message).font(FontId::proportional(10.5)).color(muted));
                        });
                    }
                });
            });
            ui.add_space(8.0);
        }

        ScrollArea::vertical().id_salt("consolidate_preview_scroll").auto_shrink([false, false]).show(ui, |ui| {
            for (src_user, _, _, _, items) in &all_batches {
                if items.is_empty() {
                    continue;
                }
                ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("👤 {} ({} {})", src_user, items.len(), strings.pick("items", "öğe", "шт."))).strong());
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.small_button(strings.pick("Deselect", "Bırak", "Снять")).clicked() {
                                for it in items {
                                    self.selected_trade_assets.remove(&it.asset_id);
                                }
                            }
                            if ui.small_button(strings.pick("Select All", "Tümünü Seç", "Выбрать все")).clicked() {
                                for it in items {
                                    if is_item_allowed_for_trade(it, settings) {
                                        self.selected_trade_assets.insert(it.asset_id.clone());
                                    }
                                }
                            }
                        });
                    });
                    ui.add_space(4.0);
                    for it in items {
                        let locked = is_item_locked(it, settings);
                        let whitelisted = is_item_whitelisted(it, settings);
                        let allowed = is_item_allowed_for_trade(it, settings);
                        let mut checked = allowed && self.selected_trade_assets.contains(&it.asset_id);
                        let row_fill = if locked {
                            Color32::from_rgba_unmultiplied(120, 72, 22, 48)
                        } else if !allowed {
                            Color32::from_rgba_unmultiplied(80, 80, 90, 34)
                        } else {
                            Color32::TRANSPARENT
                        };
                        let row_resp = egui::Frame::none()
                            .fill(row_fill)
                            .rounding(Rounding::same(6.0))
                            .inner_margin(egui::Margin::symmetric(6.0, 2.0))
                            .show(ui, |ui| {
                                ui.horizontal(|ui| {
                                    let cb = ui.add_enabled(allowed, egui::Checkbox::without_text(&mut checked));
                                    if cb.clicked() && allowed {
                                        if checked {
                                            self.selected_trade_assets.insert(it.asset_id.clone());
                                        } else {
                                            self.selected_trade_assets.remove(&it.asset_id);
                                        }
                                    } else if !allowed {
                                        cb.on_hover_text(if locked {
                                            strings.pick("Locked (excluded from trade & auto-sell)", "Kilitli (takas ve otomatik satıştan hariç)", "Заблокировано (исключено)")
                                        } else {
                                            strings.pick("Excluded because Whitelist mode is active", "Whitelist aktif olduğu için hariç tutuldu", "Исключено фильтром Whitelist")
                                        });
                                    }
                                    if !it.icon_url.is_empty() {
                                        ui.add(egui::Image::new(&it.icon_url).fit_to_exact_size(eframe::egui::Vec2::splat(24.0)).rounding(Rounding::same(4.0)));
                                    }
                                    let lock_icon = if locked { "🔒 " } else if whitelisted { "✅ " } else { "" };
                                    let name_col = if locked {
                                        Color32::from_rgb(245, 190, 95)
                                    } else if !allowed {
                                        muted
                                    } else {
                                        ui.visuals().text_color()
                                    };
                                    ui.label(RichText::new(format!("{}{}", lock_icon, it.name)).font(FontId::proportional(12.0)).color(name_col));
                                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                        let lock_btn_txt = if locked { "🔓" } else { "🔒" };
                                        if ui
                                            .small_button(lock_btn_txt)
                                            .on_hover_text(strings.pick("Lock / Unlock item (Blacklist)", "Eşyayı Kilitle / Kilidi Aç (Blacklist)", "Заблокировать / Разблокировать"))
                                            .clicked()
                                        {
                                            let raw_name = if it.market_hash_name.trim().is_empty() { &it.name } else { &it.market_hash_name };
                                            let key = normalize_rule_key(raw_name);
                                            if !key.is_empty() {
                                                let now_locked = toggle_locked_name(settings, &key);
                                                if now_locked {
                                                    self.selected_trade_assets.remove(&it.asset_id);
                                                }
                                            } else if settings.locked_asset_ids.contains(&it.asset_id) {
                                                settings.locked_asset_ids.retain(|id| id != &it.asset_id);
                                            } else {
                                                settings.locked_asset_ids.push(it.asset_id.clone());
                                                self.selected_trade_assets.remove(&it.asset_id);
                                            }
                                            *save_needed = true;
                                        }
                                        if let Some(raw_p) = it.market_price {
                                            let p = clean_usd(raw_p);
                                            ui.label(RichText::new(settings.display_currency.format_usd(p)).font(FontId::proportional(11.5)).color(Color32::from_rgb(80, 225, 130)));
                                        } else {
                                            ui.label(RichText::new("⏳ --").font(FontId::proportional(11.0)).color(muted));
                                        }
                                        ui.label(RichText::new(&it.game_name).font(FontId::proportional(11.0)).color(muted));
                                    });
                                });
                            });
                        row_resp.response.context_menu(|ui| {
                            let raw_name = if it.market_hash_name.trim().is_empty() { &it.name } else { &it.market_hash_name };
                            let key = normalize_rule_key(raw_name);
                            let name_locked = settings.locked_market_hash_names.iter().any(|n| n.eq_ignore_ascii_case(&key));
                            if !key.is_empty() {
                                let lbl = if name_locked {
                                    strings.pick("🔓 Unlock Item Name", "🔓 Eşya Adı Kilidini Aç", "🔓 Разблокировать название")
                                } else {
                                    strings.pick("🔒 Lock Item Name (Never Trade/Sell)", "🔒 Eşya Adını Kilitle (Asla Gönderme/Satma)", "🔒 Заблокировать название")
                                };
                                if ui.button(lbl).clicked() {
                                    let now_locked = toggle_locked_name(settings, &key);
                                    if now_locked {
                                        self.selected_trade_assets.remove(&it.asset_id);
                                    }
                                    *save_needed = true;
                                    ui.close_menu();
                                }
                                let wl_lbl = if is_item_whitelisted(it, settings) {
                                    strings.pick("✕ Remove from Whitelist", "✕ Whitelist'ten Çıkar", "✕ Убрать из Whitelist")
                                } else {
                                    strings.pick("✅ Add to Whitelist", "✅ Whitelist'e Ekle", "✅ Добавить в Whitelist")
                                };
                                if ui.button(wl_lbl).clicked() {
                                    toggle_whitelist_name(settings, &key);
                                    *save_needed = true;
                                    ui.close_menu();
                                }
                            }
                            let asset_locked = settings.locked_asset_ids.contains(&it.asset_id);
                            let asset_lbl = if asset_locked {
                                strings.pick("🔓 Unlock This Asset ID", "🔓 Bu Asset ID Kilidini Aç", "🔓 Разблокировать Asset ID")
                            } else {
                                strings.pick("🔒 Lock Only This Copy (Asset ID)", "🔒 Yalnızca Bu Kopyayı Kilitle (Asset ID)", "🔒 Заблокировать этот экземпляр")
                            };
                            if ui.button(asset_lbl).clicked() {
                                if asset_locked {
                                    settings.locked_asset_ids.retain(|id| id != &it.asset_id);
                                } else {
                                    settings.locked_asset_ids.push(it.asset_id.clone());
                                    self.selected_trade_assets.remove(&it.asset_id);
                                }
                                *save_needed = true;
                                ui.close_menu();
                            }
                        });
                    }
                });
                ui.add_space(4.0);
            }
        });
    }

    fn draw_balance(
        &mut self,
        ui: &mut Ui,
        accounts: &mut [Arc<Mutex<Account>>],
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
        accent: Color32,
        muted: Color32,
        save_needed: &mut bool,
    ) {
        let mut total_cards = 0u64;
        let mut total_sold = 0u64;
        let mut total_gross = 0.0_f64;
        let mut total_net = 0.0_f64;
        let mut total_hours = 0.0_f64;
        let mut total_inv_value = 0.0_f64;
        let mut total_inv_cards = 0usize;

        for arc in accounts.iter() {
            if let Ok(a) = arc.lock() {
                total_cards += a.total_cards_earned;
                total_sold += a.total_items_sold;
                total_gross += a.total_gross_earned;
                total_net += a.total_net_earned;
                total_hours += a.hours_boosted;
                if a.steam_id != 0 {
                    let inv = get_cached_detailed_inventory(a.steam_id);
                    for it in &inv {
                        if it.app_id == 753 {
                            total_inv_cards += 1;
                        }
                        if it.marketable {
                            total_inv_value += it.market_price.unwrap_or(0.0);
                        }
                    }
                }
            }
        }

        total_inv_value = clean_usd(total_inv_value);
        total_net = clean_usd(total_net);
        total_gross = clean_usd(total_gross);

        // Top 4 balance summary cards
        ui.columns(4, |cols| {
            ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[0], |ui| {
                ui.label(RichText::new(strings.pick("Inventory Value", "Envanter Değeri", "Стоимость инвентаря")).font(FontId::proportional(11.0)).color(muted));
                ui.label(RichText::new(format!("${:.2}", total_inv_value)).font(FontId::proportional(20.0)).color(Color32::from_rgb(80, 225, 130)).strong());
                ui.label(RichText::new(format!("{} {}", total_inv_cards, strings.pick("cards in inv", "kart envanterde", "карт в инв."))).font(FontId::proportional(10.5)).color(muted));
            });
            ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[1], |ui| {
                ui.label(RichText::new(strings.pick("Cards Earned", "Kazanılan Kart", "Получено карт")).font(FontId::proportional(11.0)).color(muted));
                ui.label(RichText::new(format!("{}", total_cards.max(total_inv_cards as u64))).font(FontId::proportional(20.0)).color(Color32::from_rgb(255, 190, 60)).strong());
            });
            ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[2], |ui| {
                ui.label(RichText::new(strings.pick("Sold Net / Gross", "Satılan Net / Brüt", "Продано Нетто/Брутто")).font(FontId::proportional(11.0)).color(muted));
                ui.label(RichText::new(format!("${:.2} ({})", total_net, total_sold)).font(FontId::proportional(18.0)).color(accent).strong());
                ui.label(RichText::new(format!("Gross: ${:.2}", total_gross)).font(FontId::proportional(10.5)).color(muted));
            });
            ThemeEngine::card_frame(theme_mode, colors).show(&mut cols[3], |ui| {
                ui.label(RichText::new(strings.pick("Total Hours Boosted", "Toplam Kasılan Saat", "Всего часов")).font(FontId::proportional(11.0)).color(muted));
                ui.label(RichText::new(format!("{:.1}h", total_hours)).font(FontId::proportional(20.0)).color(Color32::from_rgb(160, 145, 255)).strong());
            });
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            ui.label(RichText::new(strings.pick("Per-Account Balance", "Hesap Bazlı Bilanço", "Баланс по аккаунтам")).font(FontId::proportional(14.0)).strong());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let is_ref = self.is_refreshing.load(Ordering::SeqCst);
                let ref_lbl = if is_ref {
                    strings.pick("⏳ Refreshing...", "⏳ Yenileniyor...", "⏳ Обновление...")
                } else {
                    strings.pick("↻ Refresh All Values", "↻ Tüm Değerleri Yenile", "↻ Обновить все")
                };
                if ui.button(ref_lbl).clicked() && !is_ref {
                    let ref_flag = self.is_refreshing.clone();
                    ref_flag.store(true, Ordering::SeqCst);
                    let targets: Vec<(u64, Option<String>)> = accounts
                        .iter()
                        .filter_map(|arc| {
                            let a = arc.lock().unwrap();
                            if a.steam_id != 0 { Some((a.steam_id, a.proxy.clone())) } else { None }
                        })
                        .collect();
                    let ctx = ui.ctx().clone();
                    crate::steam::get_runtime().spawn(async move {
                        for (sid, proxy) in targets {
                            let _ = fetch_detailed_inventory(sid, proxy).await;
                        }
                        ref_flag.store(false, Ordering::SeqCst);
                        ctx.request_repaint();
                    });
                }
                if ui.button(strings.pick("Reset Stats", "İstatistikleri Sıfırla", "Сбросить")).clicked() {
                    for arc in accounts.iter() {
                        if let Ok(mut a) = arc.lock() {
                            a.total_cards_earned = 0;
                            a.total_gross_earned = 0.0;
                            a.total_net_earned = 0.0;
                            a.total_items_sold = 0;
                        }
                    }
                    *save_needed = true;
                }
                if ui.button(strings.pick("Export CSV", "CSV Dışa Aktar", "Экспорт CSV")).clicked() {
                    let mut csv = String::from("username,inv_value_usd,inv_cards,cards_earned,items_sold,gross_usd,net_usd,hours_boosted\n");
                    for arc in accounts.iter() {
                        if let Ok(a) = arc.lock() {
                            let inv = if a.steam_id != 0 { get_cached_detailed_inventory(a.steam_id) } else { Vec::new() };
                            let iv: f64 = clean_usd(inv.iter().filter(|i| i.marketable).map(|i| i.market_price.unwrap_or(0.0)).sum());
                            let ic = inv.iter().filter(|i| i.app_id == 753).count();
                            csv.push_str(&format!(
                                "{},{:.2},{},{},{},{:.2},{:.2},{:.2}\n",
                                a.username, iv, ic, a.total_cards_earned, a.total_items_sold, clean_usd(a.total_gross_earned), clean_usd(a.total_net_earned), a.hours_boosted
                            ));
                        }
                    }
                    ui.ctx().copy_text(csv.clone());
                    if let Some(save_path) = crate::file_dialog::pick_save_file(
                        strings.pick("Export Account Balance CSV", "Hesap Bilançosunu CSV Kaydet", "Экспорт баланса CSV"),
                        "SupBooster_Balance.csv",
                        "CSV Files",
                        "csv",
                    ) {
                        match std::fs::write(&save_path, &csv) {
                            Ok(_) => {
                                let msg = format!("✅ Exported CSV -> {} (+ Copied)", save_path.display());
                                crate::logger::log_success(&msg);
                                self.export_status_msg = Some(msg);
                            }
                            Err(e) => {
                                let msg = format!("⚠️ Clipboard copied; file write failed: {}", e);
                                crate::logger::log_warn(&msg);
                                self.export_status_msg = Some(msg);
                            }
                        }
                    }
                }
            });
        });

        if let Some(ref msg) = self.export_status_msg {
            ui.add_space(4.0);
            ui.label(RichText::new(msg).font(FontId::proportional(11.5)).color(Color32::from_rgb(80, 225, 130)));
        }

        ui.add_space(6.0);

        ScrollArea::vertical().id_salt("balance_accounts_scroll").auto_shrink([false, false]).show(ui, |ui| {
            let max_hours = total_hours.max(1.0);
            for arc in accounts.iter() {
                let a = arc.lock().unwrap().clone();
                let inv = if a.steam_id != 0 { get_cached_detailed_inventory(a.steam_id) } else { Vec::new() };
                let acc_inv_val: f64 = clean_usd(inv.iter().filter(|i| i.marketable).map(|i| i.market_price.unwrap_or(0.0)).sum());
                let acc_inv_cards = inv.iter().filter(|i| i.app_id == 753).count();
                let acc_sold_net = clean_usd(a.total_net_earned);

                ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&a.username).font(FontId::proportional(13.5)).strong());
                            ui.label(
                                RichText::new(format!("{} {} · ID: {}", a.games.len(), strings.games_count_unit, a.steam_id))
                                    .font(FontId::proportional(10.5))
                                    .color(muted),
                            );
                        });

                        ui.add_space(16.0);
                        ui.label(RichText::new(format!("Inv: ${:.2} ({} cards)", acc_inv_val, acc_inv_cards)).font(FontId::proportional(12.5)).color(Color32::from_rgb(80, 225, 130)).strong());
                        ui.add_space(12.0);
                        ui.label(RichText::new(format!("Sold: ${:.2} ({})", acc_sold_net, a.total_items_sold)).font(FontId::proportional(11.5)).color(muted));

                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            ui.label(RichText::new(format!("{:.1}h", a.hours_boosted)).font(FontId::proportional(13.0)).strong());
                            ui.add_space(8.0);
                            prism_progress_bar(ui, (a.hours_boosted / max_hours) as f32, 90.0, 5.0, accent);
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });
    }
}
