use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use eframe::egui::{self, CollapsingHeader, Color32, FontId, Pos2, RichText, Rounding, ScrollArea, Stroke, Ui, Vec2};
use crate::data::{Account, AppSettings, CustomThemeColors, InventoryItem, SellStrategy, ThemeMode};
use crate::i18n::Strings;
use crate::inventory::{
    auto_reprice_undercut_listings, calculate_seller_receives, cancel_market_listing,
    fetch_detailed_inventory, fetch_my_market_listings, find_auto_sell_candidates,
    get_cached_detailed_inventory, get_listing_price_progress, get_price_history_stats,
    get_price_refresh_progress, market_rate_limit_minutes_remaining,
    run_smart_auto_sell_for_account, ActiveMarketListing,
};
use crate::ui::components::{muted_text, prism_filter_pill, prism_primary_button};
use crate::ui::theme::ThemeEngine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InvFilter {
    All,
    Marketable,
    Cards,
    Selected,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InvTab {
    Items,
    MyListings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InvSort {
    GameAsc,
    PriceDesc,
    PriceAsc,
    NameAsc,
    AmountDesc,
}

pub struct InventoryView {
    pub selected_account_index: usize,
    pub search_query: String,
    pub marketable_only: bool,
    pub is_refreshing: Arc<AtomicBool>,
    pub is_auto_selling: Arc<AtomicBool>,
    pub is_loading_listings: Arc<AtomicBool>,
    pub active_listings: Arc<Mutex<Vec<ActiveMarketListing>>>,
    pub listings_status: Arc<Mutex<Option<String>>>,
    pub auto_sell_status: Arc<Mutex<Option<String>>>,
    pub selected_asset_ids: HashSet<String>,
    pub sell_strategy: SellStrategy,
    sub_tab: InvTab,
    filter: InvFilter,
    sort_by: InvSort,
    pub game_filter: Option<String>,
}

impl InventoryView {
    pub fn new() -> Self {
        Self {
            selected_account_index: 0,
            search_query: String::new(),
            marketable_only: true,
            is_refreshing: Arc::new(AtomicBool::new(false)),
            is_auto_selling: Arc::new(AtomicBool::new(false)),
            is_loading_listings: Arc::new(AtomicBool::new(false)),
            active_listings: Arc::new(Mutex::new(Vec::new())),
            listings_status: Arc::new(Mutex::new(None)),
            auto_sell_status: Arc::new(Mutex::new(None)),
            selected_asset_ids: HashSet::new(),
            sell_strategy: SellStrategy::Undercut,
            sub_tab: InvTab::Items,
            filter: InvFilter::Marketable,
            sort_by: InvSort::GameAsc,
            game_filter: None,
        }
    }

    pub fn draw(
        &mut self,
        ui: &mut Ui,
        accounts: &[Arc<Mutex<Account>>],
        global_search: &str,
        settings: &mut AppSettings,
        colors: &CustomThemeColors,
        theme_mode: ThemeMode,
        strings: &Strings,
        open_sell_modal: &mut bool,
        modal_selected_items: &mut Vec<InventoryItem>,
    ) {
        let accent = Color32::from_rgb(colors.accent[0], colors.accent[1], colors.accent[2]);
        let muted = muted_text(theme_mode);

        if accounts.is_empty() {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(20.0);
                    ui.label(RichText::new("⚠️ No registered Steam accounts found.").font(FontId::proportional(14.0)).color(Color32::from_rgb(255, 180, 60)));
                    ui.label(RichText::new("Add an account in the Accounts tab first to view its Steam Community inventory.").font(FontId::proportional(12.0)).color(Color32::from_rgb(120, 140, 160)));
                    ui.add_space(20.0);
                });
            });
            return;
        }

        if self.selected_account_index >= accounts.len() {
            self.selected_account_index = 0;
        }

        let (current_username, current_steam_id, current_proxy, current_token, current_id_sec) = {
            let a = accounts[self.selected_account_index].lock().unwrap();
            (
                a.username.clone(),
                a.steam_id,
                a.proxy.clone(),
                a.refresh_token.clone(),
                a.identity_secret.clone(),
            )
        };

        let price_progress = get_price_refresh_progress();
        let is_ref = self.is_refreshing.load(Ordering::SeqCst) || price_progress.is_some();
        let cached_all = get_cached_detailed_inventory(current_steam_id);
        let marketable_cnt = cached_all.iter().filter(|i| i.marketable).count();
        let cards_cnt = cached_all.iter().filter(|i| i.app_id == 753).count();
        let selected_cnt = self.selected_asset_ids.len();

        // ─── PRISM HEADER + FILTER PILLS ───
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(strings.inventory_title).font(FontId::proportional(19.0)).strong());
                ui.label(
                    RichText::new(format!(
                        "{} {} · {} {}",
                        cached_all.len(),
                        strings.pick("items", "öğe", "предм."),
                        marketable_cnt,
                        strings.pick("marketable", "satılabilir", "продаваемых")
                    ))
                    .font(FontId::proportional(11.5))
                    .color(muted),
                );
            });

            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if prism_filter_pill(ui, strings.pick("🏷 My Listings", "🏷 Listelerim", "🏷 Мои лоты"), None, self.sub_tab == InvTab::MyListings, accent, theme_mode).clicked() {
                    self.sub_tab = InvTab::MyListings;
                }
                if prism_filter_pill(ui, strings.pick("Selected", "Seçili", "Выбрано"), Some(selected_cnt), self.sub_tab == InvTab::Items && self.filter == InvFilter::Selected, accent, theme_mode).clicked() {
                    self.sub_tab = InvTab::Items;
                    self.filter = InvFilter::Selected;
                }
                if prism_filter_pill(ui, strings.pick("Cards", "Kartlar", "Карты"), Some(cards_cnt), self.sub_tab == InvTab::Items && self.filter == InvFilter::Cards, accent, theme_mode).clicked() {
                    self.sub_tab = InvTab::Items;
                    self.filter = InvFilter::Cards;
                }
                if prism_filter_pill(ui, strings.pick("Marketable", "Satılabilir", "Продаваемые"), Some(marketable_cnt), self.sub_tab == InvTab::Items && self.filter == InvFilter::Marketable, accent, theme_mode).clicked() {
                    self.sub_tab = InvTab::Items;
                    self.filter = InvFilter::Marketable;
                    self.marketable_only = true;
                }
                if prism_filter_pill(ui, strings.pick("All", "Tümü", "Все"), Some(cached_all.len()), self.sub_tab == InvTab::Items && self.filter == InvFilter::All, accent, theme_mode).clicked() {
                    self.sub_tab = InvTab::Items;
                    self.filter = InvFilter::All;
                    self.marketable_only = false;
                }
            });
        });

        ui.add_space(8.0);

        // ─── TOP CONTROL BAR ───
        ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Account selector
                ui.label(RichText::new(format!("👤 {}:", strings.col_account)).font(FontId::proportional(12.5)).strong());
                egui::ComboBox::from_id_salt("inventory_acc_combo")
                    .width(170.0)
                    .selected_text(format!("{} (ID: {})", current_username, current_steam_id))
                    .show_ui(ui, |ui| {
                        for (idx, arc) in accounts.iter().enumerate() {
                            let a = arc.lock().unwrap();
                            if ui.selectable_value(&mut self.selected_account_index, idx, &a.username).clicked() {
                                self.selected_asset_ids.clear();
                            }
                        }
                    });

                ui.add_space(8.0);

                ui.checkbox(&mut self.marketable_only, RichText::new(strings.filter_marketable_only).font(FontId::proportional(11.5)));

                ui.add_space(8.0);

                // Game filter dropdown (alphabetically sorted & stable across frames)
                let mut all_games: Vec<String> = cached_all
                    .iter()
                    .map(|i| i.game_name.trim().to_string())
                    .filter(|g| !g.is_empty())
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect();
                all_games.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));
                ui.label(RichText::new(strings.pick("Game:", "Oyun:", "Игра:")).font(FontId::proportional(11.5)));
                egui::ComboBox::from_id_salt("inventory_game_filter")
                    .width(175.0)
                    .selected_text(self.game_filter.as_deref().unwrap_or(strings.pick("All Games", "Tüm Oyunlar", "Все игры")))
                    .show_ui(ui, |ui| {
                        if ui.selectable_value(&mut self.game_filter, None, strings.pick("All Games", "Tüm Oyunlar", "Все игры")).clicked() {
                            self.selected_asset_ids.clear();
                        }
                        for game in &all_games {
                            if ui.selectable_value(&mut self.game_filter, Some(game.clone()), game).clicked() {
                                self.selected_asset_ids.clear();
                            }
                        }
                    });

                ui.add_space(6.0);
                let sort_lbl = |s: InvSort| -> &str {
                    match s {
                        InvSort::GameAsc => strings.pick("Game (A-Z)", "Oyun (A-Z)", "Игра (А-Я)"),
                        InvSort::PriceDesc => strings.pick("Price (High-Low)", "Fiyat (Yüksek-Düşük)", "Цена (убыв.)"),
                        InvSort::PriceAsc => strings.pick("Price (Low-High)", "Fiyat (Düşük-Yüksek)", "Цена (возр.)"),
                        InvSort::NameAsc => strings.pick("Name (A-Z)", "İsim (A-Z)", "Название (А-Я)"),
                        InvSort::AmountDesc => strings.pick("Amount", "Miktar", "Количество"),
                    }
                };
                egui::ComboBox::from_id_salt("inventory_sort_combo")
                    .width(135.0)
                    .selected_text(sort_lbl(self.sort_by))
                    .show_ui(ui, |ui| {
                        for opt in [InvSort::GameAsc, InvSort::PriceDesc, InvSort::PriceAsc, InvSort::NameAsc, InvSort::AmountDesc] {
                            ui.selectable_value(&mut self.sort_by, opt, sort_lbl(opt));
                        }
                    });

                ui.add_space(6.0);
                egui::ComboBox::from_id_salt("inventory_currency_combo")
                    .width(72.0)
                    .selected_text(settings.display_currency.code())
                    .show_ui(ui, |ui| {
                        use crate::data::DisplayCurrency;
                        for cur in [DisplayCurrency::Usd, DisplayCurrency::Try, DisplayCurrency::Eur, DisplayCurrency::Rub, DisplayCurrency::Gbp] {
                            ui.selectable_value(&mut settings.display_currency, cur, cur.code());
                        }
                    });
            });

            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                    let refresh_label = if let Some((done, total)) = price_progress {
                        format!(
                            "⏳ {} {}/{}",
                            strings.pick("Loading prices", "Fiyatlar yükleniyor", "Загрузка цен"),
                            done,
                            total
                        )
                    } else if is_ref {
                        strings.pick("⏳ Fetching...", "⏳ Yükleniyor...", "⏳ Загрузка...").to_string()
                    } else {
                        strings.btn_refresh_inventory.to_string()
                    };
                    if ui.button(RichText::new(refresh_label).font(FontId::proportional(12.0))).clicked() && !is_ref {
                        let ref_arc = self.is_refreshing.clone();
                        ref_arc.store(true, Ordering::SeqCst);
                        let sid = current_steam_id;
                        let proxy = current_proxy.clone();
                        let ctx_clone = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            let _ = fetch_detailed_inventory(sid, proxy).await;

                            // fetch_detailed_inventory starts the paced price
                            // fetcher right after parsing. Wait for it so the
                            // first refresh actually loads prices instead of
                            // leaving them blank.
                            if get_price_refresh_progress().is_some() {
                                let deadline = tokio::time::Instant::now()
                                    + std::time::Duration::from_secs(600);
                                while get_price_refresh_progress().is_some() {
                                    ctx_clone.request_repaint();
                                    if tokio::time::Instant::now() >= deadline {
                                        break;
                                    }
                                    tokio::time::sleep(std::time::Duration::from_millis(250)).await;
                                }
                            }

                            ref_arc.store(false, Ordering::SeqCst);
                            ctx_clone.request_repaint();
                        });
                    }

                    let candidates_cnt = find_auto_sell_candidates(current_steam_id, settings).len();
                    let selling_now = self.is_auto_selling.load(Ordering::SeqCst);
                    let autosell_lbl = if selling_now {
                        strings.pick("⏳ Auto-Selling...", "⏳ Otomatik Satılıyor...", "⏳ Автопродажа...")
                            .to_string()
                    } else {
                        format!(
                            "🤖 {} ({})",
                            strings.pick("Smart Auto-Sell", "Akıllı Auto-Sell", "Умная автопродажа"),
                            candidates_cnt
                        )
                    };
                    if ui
                        .button(RichText::new(autosell_lbl).font(FontId::proportional(11.5)))
                        .on_hover_text(strings.pick(
                            "Sell matching items using Smart Auto-Sell filters & threshold from Settings",
                            "Ayarlar'daki Akıllı Auto-Sell filtreleri ve fiyat eşiğine uyan öğeleri sat",
                            "Продать подходящие предметы по правилам автопродажи из Настроек",
                        ))
                        .clicked()
                        && !selling_now
                        && candidates_cnt > 0
                    {
                        let flag = self.is_auto_selling.clone();
                        flag.store(true, Ordering::SeqCst);
                        let status_arc = self.auto_sell_status.clone();
                        let s_clone = settings.clone();
                        let tok = current_token.clone();
                        let prx = current_proxy.clone();
                        let id_sec = current_id_sec.clone();
                        let ctx_c = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            let res = run_smart_auto_sell_for_account(tok, current_steam_id, prx, id_sec, &s_clone).await;
                            let summary = if res.total_sold > 0 {
                                format!("✓ Auto-Sold {} item(s) (${:.2} net)", res.total_sold, res.total_net)
                            } else {
                                res.error_message.unwrap_or_else(|| "No items sold".to_string())
                            };
                            if let Ok(mut g) = status_arc.lock() {
                                *g = Some(summary);
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx_c.request_repaint();
                        });
                    }
                });
            if let Ok(g) = self.auto_sell_status.lock() {
                if let Some(ref st) = *g {
                    ui.add_space(4.0);
                    ui.label(RichText::new(st).font(FontId::proportional(11.0)).color(accent));
                }
            }
        });

        ui.add_space(6.0);

        if self.sub_tab == InvTab::MyListings {
            let loading = self.is_loading_listings.load(Ordering::SeqCst);
            let listing_progress = get_listing_price_progress();
            let rate_limit_mins = market_rate_limit_minutes_remaining();
            if loading {
                // Keep repainting so the per-item price progress is visible
                // while the background listings fetch runs.
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(400));
            }
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        RichText::new(strings.pick("🏷 Active Steam Market Listings", "🏷 Aktif Steam Pazar Listelemeleri", "🏷 Активные лоты Steam"))
                            .font(FontId::proportional(14.0))
                            .strong(),
                    );
                    ui.add_space(10.0);
                    let ref_lbl = if let Some((done, total)) = listing_progress {
                        format!(
                            "⏳ {} {}/{}",
                            strings.pick("Loading prices", "Fiyatlar yükleniyor", "Загрузка цен"),
                            done,
                            total
                        )
                    } else if loading {
                        strings.pick("⏳ Loading...", "⏳ Yükleniyor...", "⏳ Загрузка...").to_string()
                    } else {
                        strings.pick("↻ Refresh My Listings", "↻ Listelemelerimi Çek", "↻ Обновить лоты").to_string()
                    };
                    if ui.button(ref_lbl).clicked() && !loading {
                        let flag = self.is_loading_listings.clone();
                        flag.store(true, Ordering::SeqCst);
                        let list_arc = self.active_listings.clone();
                        let st_arc = self.listings_status.clone();
                        let tok = current_token.clone();
                        let prx = current_proxy.clone();
                        let ctx_c = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            match fetch_my_market_listings(tok, prx).await {
                                Ok(v) => {
                                    let cnt = v.len();
                                    if let Ok(mut g) = list_arc.lock() { *g = v; }
                                    if let Ok(mut s) = st_arc.lock() { *s = Some(format!("✓ Loaded {} active listing(s).", cnt)); }
                                }
                                Err(e) => {
                                    if let Ok(mut s) = st_arc.lock() { *s = Some(format!("✖ {}", e)); }
                                }
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx_c.request_repaint();
                        });
                    }

                    if prism_primary_button(
                        ui,
                        strings.pick("⚡ Auto-Reprice Undercut", "⚡ Fiyat Kırılanları Yeniden Listele", "⚡ Обновить цены лотов"),
                        accent,
                    )
                    .on_hover_text(strings.pick(
                        "Cancels listings above live Steam lowest price and re-lists them at (lowest - $0.01).",
                        "Canlı en düşük fiyatın üstünde kalan listelemeleri iptal edip yeniden en düşük fiyata göre listeler.",
                        "Отменяет завышенные лоты и выставляет по новой минимальной цене.",
                    ))
                    .clicked()
                        && !loading
                    {
                        let flag = self.is_loading_listings.clone();
                        flag.store(true, Ordering::SeqCst);
                        let list_arc = self.active_listings.clone();
                        let st_arc = self.listings_status.clone();
                        let tok = current_token.clone();
                        let prx = current_proxy.clone();
                        let s_clone = settings.clone();
                        let ctx_c = ui.ctx().clone();
                        crate::steam::get_runtime().spawn(async move {
                            match auto_reprice_undercut_listings(tok.clone(), current_steam_id, prx.clone(), &s_clone).await {
                                Ok((re, sc)) => {
                                    if let Ok(mut s) = st_arc.lock() {
                                        *s = Some(format!("⚡ Auto-Reprice complete: {}/{} listing(s) updated.", re, sc));
                                    }
                                    if let Ok(v) = fetch_my_market_listings(tok, prx).await {
                                        if let Ok(mut g) = list_arc.lock() { *g = v; }
                                    }
                                }
                                Err(e) => {
                                    if let Ok(mut s) = st_arc.lock() { *s = Some(format!("✖ {}", e)); }
                                }
                            }
                            flag.store(false, Ordering::SeqCst);
                            ctx_c.request_repaint();
                        });
                    }
                });
                if let Ok(s) = self.listings_status.lock() {
                    if let Some(ref msg) = *s {
                        ui.add_space(4.0);
                        ui.label(RichText::new(msg).font(FontId::proportional(11.5)).color(accent));
                    }
                }
                if let Some((done, total)) = listing_progress {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "💲 {} {}/{} · {}",
                            strings.pick("Listed prices loading", "Liste fiyatları yükleniyor", "Загрузка цен лотов"),
                            done,
                            total,
                            strings.pick("one by one, ~3.5s each", "tek tek, ~3,5 sn aralıkla", "по одной, ~3,5 с")
                        ))
                        .font(FontId::proportional(11.0))
                        .color(muted),
                    );
                }
                if let Some(mins) = rate_limit_mins {
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(format!(
                            "⏳ {} ~{} min",
                            strings.pick(
                                "Steam rate limit active — market requests paused for",
                                "Steam fiyat limiti aktif — pazar istekleri duraklatıldı:",
                                "Лимит Steam активен — запросы приостановлены на"
                            ),
                            mins
                        ))
                        .font(FontId::proportional(11.0))
                        .color(Color32::from_rgb(255, 185, 65)),
                    );
                }
            });
            ui.add_space(6.0);

            let listings = self.active_listings.lock().unwrap().clone();
            ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
                if listings.is_empty() {
                    ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                        ui.label(
                            RichText::new(strings.pick(
                                "No active listings loaded. Click 'Refresh My Listings' above.",
                                "Aktif listeleme yok. Yukarıdan 'Listelemelerimi Çek' butonuna tıklayın.",
                                "Активные лоты не загружены. Нажмите «Обновить лоты».",
                            ))
                            .font(FontId::proportional(12.0))
                            .color(muted),
                        );
                    });
                } else {
                    for l in listings {
                        ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&l.name).font(FontId::proportional(13.0)).strong());
                                    let market_txt = match l.market_lowest_usd {
                                        Some(low) if l.listed_price_usd > low + 0.015 => {
                                            format!(
                                                "{}: {} | Market Low: {} ⚠ Undercut!",
                                                strings.pick("Listed", "Listelenen", "Выставлено"),
                                                settings.display_currency.format_usd(l.listed_price_usd),
                                                settings.display_currency.format_usd(low)
                                            )
                                        }
                                        Some(low) => {
                                            format!(
                                                "{}: {} | Market Low: {} ✔",
                                                strings.pick("Listed", "Listelenen", "Выставлено"),
                                                settings.display_currency.format_usd(l.listed_price_usd),
                                                settings.display_currency.format_usd(low)
                                            )
                                        }
                                        None => {
                                            format!(
                                                "{}: {}",
                                                strings.pick("Listed", "Listelenen", "Выставлено"),
                                                settings.display_currency.format_usd(l.listed_price_usd)
                                            )
                                        }
                                    };
                                    let is_undercut = l.market_lowest_usd.map(|low| l.listed_price_usd > low + 0.015).unwrap_or(false);
                                    ui.label(
                                        RichText::new(market_txt)
                                            .font(FontId::proportional(11.5))
                                            .color(if is_undercut { Color32::from_rgb(255, 185, 65) } else { Color32::from_rgb(90, 215, 120) }),
                                    );
                                });
                                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                    if ui.button(strings.pick("✕ Cancel", "✕ İptal Et", "✕ Снять")).clicked() && !loading {
                                        let lid = l.listing_id.clone();
                                        let list_arc = self.active_listings.clone();
                                        let st_arc = self.listings_status.clone();
                                        let tok = current_token.clone();
                                        let prx = current_proxy.clone();
                                        let ctx_c = ui.ctx().clone();
                                        crate::steam::get_runtime().spawn(async move {
                                            match cancel_market_listing(&lid, tok, prx).await {
                                                Ok(()) => {
                                                    if let Ok(mut g) = list_arc.lock() {
                                                        g.retain(|x| x.listing_id != lid);
                                                    }
                                                    if let Ok(mut s) = st_arc.lock() {
                                                        *s = Some(format!("🗑 Cancelled listing #{}", lid));
                                                    }
                                                }
                                                Err(e) => {
                                                    if let Ok(mut s) = st_arc.lock() {
                                                        *s = Some(format!("✖ {}", e));
                                                    }
                                                }
                                            }
                                            ctx_c.request_repaint();
                                        });
                                    }
                                });
                            });
                        });
                    }
                }
            });
            return;
        }

        // ─── ITEMS LIST GROUPED BY GAME ───
        let cached_items = get_cached_detailed_inventory(current_steam_id);

        let effective_q = if !global_search.trim().is_empty() {
            global_search.trim().to_lowercase()
        } else {
            self.search_query.trim().to_lowercase()
        };

        let filtered_items: Vec<&InventoryItem> = cached_items
            .iter()
            .filter(|item| {
                if self.marketable_only && !item.marketable {
                    return false;
                }
                if let Some(ref game) = self.game_filter {
                    if item.game_name != *game {
                        return false;
                    }
                }
                match self.filter {
                    InvFilter::Marketable if !item.marketable => return false,
                    InvFilter::Cards if item.app_id != 753 => return false,
                    InvFilter::Selected if !self.selected_asset_ids.contains(&item.asset_id) => return false,
                    _ => {}
                }
                if effective_q.is_empty() {
                    true
                } else {
                    item.name.to_lowercase().contains(&effective_q) || item.game_name.to_lowercase().contains(&effective_q)
                }
            })
            .collect();

        if filtered_items.is_empty() {
            ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(24.0);
                    if is_ref {
                        ui.label(RichText::new("⏳ Fetching inventory items from Steam Community...").font(FontId::proportional(14.0)).color(Color32::from_rgb(140, 180, 240)));
                        ui.spinner();
                    } else if cached_items.is_empty() {
                        ui.label(RichText::new("🎒 No inventory data loaded for this account yet.").font(FontId::proportional(14.0)).color(Color32::from_rgb(140, 160, 180)));
                        ui.label(RichText::new("Click '🔄 Refresh Inventory' above to fetch items directly from Steam.").font(FontId::proportional(12.0)).color(Color32::from_rgb(110, 130, 150)));
                    } else {
                        ui.label(RichText::new("No items match the current search or filters.").font(FontId::proportional(13.0)).color(Color32::from_rgb(130, 150, 175)));
                    }
                    ui.add_space(24.0);
                });
            });
            return;
        }

        // Group by Game Name (alphabetical A-Z)
        let mut groups: HashMap<String, Vec<&InventoryItem>> = HashMap::new();
        for item in &filtered_items {
            groups.entry(item.game_name.clone()).or_default().push(item);
        }

        let mut group_keys: Vec<String> = groups.keys().cloned().collect();
        group_keys.sort_by(|a, b| a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| a.cmp(b)));

        for list in groups.values_mut() {
            match self.sort_by {
                InvSort::GameAsc | InvSort::NameAsc => {
                    list.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
                }
                InvSort::PriceDesc => {
                    list.sort_by(|a, b| {
                        b.market_price
                            .unwrap_or(-1.0)
                            .partial_cmp(&a.market_price.unwrap_or(-1.0))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                }
                InvSort::PriceAsc => {
                    list.sort_by(|a, b| {
                        a.market_price
                            .unwrap_or(f64::MAX)
                            .partial_cmp(&b.market_price.unwrap_or(f64::MAX))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    });
                }
                InvSort::AmountDesc => {
                    list.sort_by(|a, b| b.amount.cmp(&a.amount));
                }
            }
        }

        // Global quick selection row across all visible games
        let selectable_visible_ids: Vec<String> = filtered_items
            .iter()
            .filter(|i| i.marketable && !crate::trade_rules::is_item_locked(i, settings))
            .map(|i| i.asset_id.clone())
            .collect();
        let all_visible_selected = !selectable_visible_ids.is_empty()
            && selectable_visible_ids.iter().all(|id| self.selected_asset_ids.contains(id));

        ui.horizontal(|ui| {
            let mut global_sel = all_visible_selected;
            if ui
                .checkbox(
                    &mut global_sel,
                    RichText::new(format!(
                        "{} ({})",
                        strings.pick("Select All Filtered Items", "Filtrelenen Tüm Eşyaları Seç", "Выбрать все отфильтрованные"),
                        selectable_visible_ids.len()
                    ))
                    .font(FontId::proportional(12.0))
                    .strong(),
                )
                .clicked()
            {
                if global_sel {
                    for id in &selectable_visible_ids {
                        self.selected_asset_ids.insert(id.clone());
                    }
                } else {
                    for id in &selectable_visible_ids {
                        self.selected_asset_ids.remove(id);
                    }
                }
            }

            if !self.selected_asset_ids.is_empty() {
                ui.add_space(6.0);
                if ui
                    .button(RichText::new(strings.pick("Deselect All", "Seçimi Temizle", "Снять выбор")).font(FontId::proportional(11.5)))
                    .clicked()
                {
                    self.selected_asset_ids.clear();
                }
            }
        });
        ui.add_space(4.0);

        let available_height = if !self.selected_asset_ids.is_empty() {
            ui.available_height() - 70.0 // Leave room for floating bar
        } else {
            ui.available_height()
        };

        ScrollArea::vertical().max_height(available_height).auto_shrink([false, false]).show(ui, |ui| {
            for game_name in &group_keys {
                let items_in_game = &groups[game_name];
                let count = items_in_game.len();
                let est_game_value: f64 = items_in_game.iter().filter_map(|i| i.market_price).sum();

                let selectable_in_game: Vec<&InventoryItem> = items_in_game
                    .iter()
                    .copied()
                    .filter(|i| i.marketable && !crate::trade_rules::is_item_locked(i, settings))
                    .collect();
                let all_in_game_selected = !selectable_in_game.is_empty()
                    && selectable_in_game.iter().all(|i| self.selected_asset_ids.contains(&i.asset_id));

                ThemeEngine::card_frame(theme_mode, colors).show(ui, |ui| {
                    let header_id = ui.make_persistent_id(format!("game_group_{}", game_name));
                    CollapsingHeader::new(
                        RichText::new(format!("🎮 {}  ({} items • ~{})", game_name, count, settings.display_currency.format_usd(est_game_value)))
                            .font(FontId::proportional(13.5))
                            .strong(),
                    )
                    .id_salt(header_id)
                    .default_open(true)
                    .show(ui, |ui| {
                        // "Select all in this game" checkbox
                        ui.horizontal(|ui| {
                            let mut select_all_toggle = all_in_game_selected;
                            if ui.checkbox(&mut select_all_toggle, RichText::new(strings.btn_select_all_game).font(FontId::proportional(11.5))).clicked() {
                                if select_all_toggle {
                                    for item in items_in_game {
                                        if item.marketable && !crate::trade_rules::is_item_locked(item, settings) {
                                            self.selected_asset_ids.insert(item.asset_id.clone());
                                        }
                                    }
                                } else {
                                    for item in items_in_game {
                                        self.selected_asset_ids.remove(&item.asset_id);
                                    }
                                }
                            }
                        });

                        ui.separator();

                        // Item rows
                        for item in items_in_game {
                            let locked = crate::trade_rules::is_item_locked(item, settings);
                            let whitelisted = crate::trade_rules::is_item_whitelisted(item, settings);
                            if locked {
                                self.selected_asset_ids.remove(&item.asset_id);
                            }
                            let mut is_selected = !locked && self.selected_asset_ids.contains(&item.asset_id);

                            let row_fill = if locked {
                                Color32::from_rgba_unmultiplied(120, 72, 22, 48)
                            } else {
                                Color32::TRANSPARENT
                            };
                            let row_resp = egui::Frame::none()
                                .fill(row_fill)
                                .rounding(Rounding::same(6.0))
                                .inner_margin(egui::Margin::symmetric(4.0, 2.0))
                                .show(ui, |ui| {
                                    ui.horizontal(|ui| {
                                        // Selection checkbox (disabled when item is locked)
                                        if item.marketable {
                                            let cb = ui.add_enabled(!locked, egui::Checkbox::without_text(&mut is_selected));
                                            if cb.clicked() && !locked {
                                                if is_selected {
                                                    self.selected_asset_ids.insert(item.asset_id.clone());
                                                } else {
                                                    self.selected_asset_ids.remove(&item.asset_id);
                                                }
                                            } else if locked {
                                                cb.on_hover_text(strings.pick("Locked item (protected from selling & trading)", "Kilitli eşya (satış ve takastan korumalı)", "Заблокированный предмет"));
                                            }
                                        } else {
                                            ui.add_space(20.0);
                                        }

                                        // Item Icon
                                        if !item.icon_url.is_empty() {
                                            ui.add(
                                                egui::Image::new(&item.icon_url)
                                                    .fit_to_exact_size(Vec2::new(36.0, 36.0))
                                                    .rounding(Rounding::same(4.0)),
                                            );
                                        } else {
                                            // Elegant placeholder
                                            let (rect, _) = ui.allocate_exact_size(Vec2::new(36.0, 36.0), egui::Sense::hover());
                                            ui.painter().rect_filled(rect, Rounding::same(4.0), Color32::from_rgb(35, 45, 60));
                                            ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, "🃏", FontId::proportional(16.0), Color32::WHITE);
                                        }

                                        ui.add_space(4.0);

                                        // Title and Type
                                        ui.vertical(|ui| {
                                            let prefix = if locked { "🔒 " } else if whitelisted { "✅ " } else { "" };
                                            let title_col = if locked { Color32::from_rgb(245, 190, 95) } else { ui.visuals().text_color() };
                                            ui.label(RichText::new(format!("{}{}", prefix, item.name)).font(FontId::proportional(12.5)).color(title_col).strong());
                                            ui.label(
                                                RichText::new(format!("{} • x{}", item.item_type, item.amount))
                                                    .font(FontId::proportional(10.5))
                                                    .color(Color32::from_rgb(130, 150, 175)),
                                            );
                                        });

                                        // Price info + 1-click lock button on the right
                                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                                            let lock_btn = if locked { "🔓" } else { "🔒" };
                                            if ui
                                                .small_button(lock_btn)
                                                .on_hover_text(strings.pick("Lock / Unlock item (Blacklist)", "Eşyayı Kilitle / Kilidi Aç (Blacklist)", "Заблокировать / Разблокировать"))
                                                .clicked()
                                            {
                                                let raw_name = if item.market_hash_name.trim().is_empty() { &item.name } else { &item.market_hash_name };
                                                let key = crate::trade_rules::normalize_rule_key(raw_name);
                                                if !key.is_empty() {
                                                    let now_locked = crate::trade_rules::toggle_locked_name(settings, &key);
                                                    if now_locked {
                                                        self.selected_asset_ids.remove(&item.asset_id);
                                                    }
                                                } else if settings.locked_asset_ids.contains(&item.asset_id) {
                                                    settings.locked_asset_ids.retain(|id| id != &item.asset_id);
                                                } else {
                                                    settings.locked_asset_ids.push(item.asset_id.clone());
                                                    self.selected_asset_ids.remove(&item.asset_id);
                                                }
                                            }
                                            if item.marketable {
                                                if let Some(base) = item.market_price {
                                                    let gross = self.sell_strategy.compute_price(base, settings.sell_custom_offset);
                                                    let net = calculate_seller_receives(gross);

                                                    ui.horizontal(|ui| {
                                                        ui.label(
                                                            RichText::new(format!("{}: {}", strings.pick("Price", "Fiyat", "Цена"), settings.display_currency.format_usd(gross)))
                                                                .font(FontId::proportional(12.0))
                                                                .color(Color32::from_rgb(90, 215, 120))
                                                                .strong(),
                                                        );
                                                        ui.label(
                                                            RichText::new(format!("{}: {}", strings.pick("Net", "Net", "Нетто"), settings.display_currency.format_usd(net)))
                                                                .font(FontId::proportional(10.5))
                                                                .color(muted),
                                                        );
                                                    });
                                                } else {
                                                    // No price yet - show nothing (no estimated, no Pending)
                                                }

                                        // Mini Price History Sparkline + % trend badge
                                        if settings.price_history_enabled {
                                            if let Some((pts, pct_opt)) = get_price_history_stats(&item.market_hash_name) {
                                                if let Some(pct) = pct_opt {
                                                    let pct_col = if pct > 0.5 {
                                                        Color32::from_rgb(80, 225, 130)
                                                    } else if pct < -0.5 {
                                                        Color32::from_rgb(255, 105, 105)
                                                    } else {
                                                        muted
                                                    };
                                                    ui.label(
                                                        RichText::new(format!("{:+.1}%", pct))
                                                            .font(FontId::proportional(10.5))
                                                            .color(pct_col)
                                                            .strong(),
                                                    );
                                                }
                                                if pts.len() >= 2 {
                                                    let (sp_rect, _) = ui.allocate_exact_size(Vec2::new(46.0, 18.0), egui::Sense::hover());
                                                    let min_p = pts.iter().copied().fold(f64::INFINITY, f64::min);
                                                    let max_p = pts.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                                                    let span = (max_p - min_p).max(0.001);
                                                    let n = (pts.len() - 1).max(1) as f32;
                                                    let line_col = if pts.last() >= pts.first() {
                                                        Color32::from_rgb(80, 225, 130)
                                                    } else {
                                                        Color32::from_rgb(255, 110, 110)
                                                    };
                                                    let painter = ui.painter();
                                                    let mut prev_pos: Option<Pos2> = None;
                                                    for (idx, p) in pts.iter().enumerate() {
                                                        let tx = idx as f32 / n;
                                                        let ty = ((*p - min_p) / span) as f32;
                                                        let pos = Pos2::new(
                                                            sp_rect.left() + 2.0 + tx * (sp_rect.width() - 4.0),
                                                            sp_rect.bottom() - 2.0 - ty * (sp_rect.height() - 4.0),
                                                        );
                                                        if let Some(prev) = prev_pos {
                                                            painter.line_segment([prev, pos], Stroke::new(1.4_f32, line_col));
                                                        }
                                                        prev_pos = Some(pos);
                                                    }
                                                }
                                            }
                                        }
                                    } else {
                                        ui.label(RichText::new(strings.pick("Not Marketable", "Satılamaz", "Нельзя продать")).font(FontId::proportional(11.0)).color(muted));
                                    }
                                });
                                    });
                                });

                            row_resp.response.context_menu(|ui| {
                                let raw_name = if item.market_hash_name.trim().is_empty() { &item.name } else { &item.market_hash_name };
                                let key = crate::trade_rules::normalize_rule_key(raw_name);
                                if !key.is_empty() {
                                    let name_locked = settings.locked_market_hash_names.iter().any(|n| n.eq_ignore_ascii_case(&key));
                                    let lbl = if name_locked {
                                        strings.pick("🔓 Unlock Item Name", "🔓 Eşya Adı Kilidini Aç", "🔓 Разблокировать название")
                                    } else {
                                        strings.pick("🔒 Lock Item Name (Never Trade/Sell)", "🔒 Eşya Adını Kilitle (Asla Gönderme/Satma)", "🔒 Заблокировать название")
                                    };
                                    if ui.button(lbl).clicked() {
                                        if crate::trade_rules::toggle_locked_name(settings, &key) {
                                            self.selected_asset_ids.remove(&item.asset_id);
                                        }
                                        ui.close_menu();
                                    }
                                    let wl_lbl = if crate::trade_rules::is_item_whitelisted(item, settings) {
                                        strings.pick("✕ Remove from Whitelist", "✕ Whitelist'ten Çıkar", "✕ Убрать из Whitelist")
                                    } else {
                                        strings.pick("✅ Add to Whitelist", "✅ Whitelist'e Ekle", "✅ Добавить в Whitelist")
                                    };
                                    if ui.button(wl_lbl).clicked() {
                                        crate::trade_rules::toggle_whitelist_name(settings, &key);
                                        ui.close_menu();
                                    }
                                }
                                let asset_locked = settings.locked_asset_ids.contains(&item.asset_id);
                                let asset_lbl = if asset_locked {
                                    strings.pick("🔓 Unlock This Asset ID", "🔓 Bu Asset ID Kilidini Aç", "🔓 Разблокировать Asset ID")
                                } else {
                                    strings.pick("🔒 Lock Only This Copy (Asset ID)", "🔒 Yalnızca Bu Kopyayı Kilitle (Asset ID)", "🔒 Заблокировать этот экземпляр")
                                };
                                if ui.button(asset_lbl).clicked() {
                                    if asset_locked {
                                        settings.locked_asset_ids.retain(|id| id != &item.asset_id);
                                    } else {
                                        settings.locked_asset_ids.push(item.asset_id.clone());
                                        self.selected_asset_ids.remove(&item.asset_id);
                                    }
                                    ui.close_menu();
                                }
                            });

                            ui.add_space(2.0);
                        }
                    });
                });
                ui.add_space(3.0);
            }
        });

        // ─── STICKY / FLOATING BOTTOM ACTION BAR ───
        if !self.selected_asset_ids.is_empty() {
            let selected_items: Vec<InventoryItem> = cached_items
                .into_iter()
                .filter(|i| self.selected_asset_ids.contains(&i.asset_id))
                .collect();

            let total_count = selected_items.len();
            let total_gross: f64 = selected_items
                .iter()
                .filter_map(|i| i.market_price.map(|p| self.sell_strategy.compute_price(p, settings.sell_custom_offset)))
                .sum();
            let total_net: f64 = selected_items
                .iter()
                .filter_map(|i| i.market_price.map(|p| calculate_seller_receives(self.sell_strategy.compute_price(p, settings.sell_custom_offset))))
                .sum();

            ui.add_space(4.0);

            ThemeEngine::floating_bar_frame(theme_mode, colors).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{} {}", total_count, strings.pick("selected", "seçili", "выбрано")))
                            .font(FontId::proportional(13.5))
                            .strong(),
                    );
                    ui.label(
                        RichText::new(format!("({} · Net: {})", settings.display_currency.format_usd(total_gross), settings.display_currency.format_usd(total_net)))
                            .font(FontId::proportional(12.0))
                            .color(Color32::from_rgb(90, 215, 120)),
                    );

                    ui.add_space(8.0);

                    // Strategy selector (All 5 modes including Highest Buy Order)
                    egui::ComboBox::from_id_salt("bulk_sell_strategy_combo")
                        .width(225.0)
                        .selected_text(match self.sell_strategy {
                            SellStrategy::Undercut => strings.strategy_undercut,
                            SellStrategy::QuickSell => strings.strategy_quick_sell,
                            SellStrategy::MarketPrice => strings.strategy_market_price,
                            SellStrategy::CustomOffset => strings.strategy_custom_offset,
                            SellStrategy::HighestBuyOrder => strings.strategy_highest_buy_order,
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.sell_strategy, SellStrategy::Undercut, strings.strategy_undercut);
                            ui.selectable_value(&mut self.sell_strategy, SellStrategy::HighestBuyOrder, strings.strategy_highest_buy_order);
                            ui.selectable_value(&mut self.sell_strategy, SellStrategy::QuickSell, strings.strategy_quick_sell);
                            ui.selectable_value(&mut self.sell_strategy, SellStrategy::MarketPrice, strings.strategy_market_price);
                            ui.selectable_value(&mut self.sell_strategy, SellStrategy::CustomOffset, strings.strategy_custom_offset);
                        });

                    if self.sell_strategy == SellStrategy::CustomOffset {
                        ui.add(
                            egui::DragValue::new(&mut settings.sell_custom_offset)
                                .speed(0.01)
                                .range(-10.0..=50.0)
                                .prefix("$"),
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if prism_primary_button(ui, strings.btn_sell_selected, accent).clicked() {
                            *modal_selected_items = selected_items;
                            *open_sell_modal = true;
                        }

                        if ui.button(RichText::new(strings.pick("Clear", "Temizle", "Сброс")).font(FontId::proportional(11.5))).clicked() {
                            self.selected_asset_ids.clear();
                        }
                    });
                });
            });
        }
    }
}
