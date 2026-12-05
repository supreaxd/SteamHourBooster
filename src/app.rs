use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use eframe::egui::{self, Color32, FontId, RichText, Vec2};

use crate::data::{Account, AccountStatus, AppConfig, InventoryItem, ThemeMode};
use crate::i18n::{get_strings, Strings};
use crate::inventory::get_cached_active_drops;
use crate::logger;
use crate::steam;
use crate::ui::accounts::AccountsView;
use crate::ui::active_drops::ActiveDropsView;
use crate::ui::backdrop::DesktopBackdrop;
use crate::ui::dashboard::DashboardView;
use crate::ui::inventory::InventoryView;
use crate::ui::logs::LogsView;
use crate::ui::mobile::MobileView;
use crate::ui::modals::ModalManager;
use crate::ui::settings::SettingsView;
use crate::ui::sidebar::{NavTab, Sidebar, SidebarAction};
use crate::ui::statusbar::StatusBar;
use crate::ui::telegram::BotView;
use crate::ui::theme::{apply_platform_vibrancy, ThemeEngine};
use crate::ui::topbar::{TopBar, TopBarAction};
use crate::ui::trade_balance::TradeBalanceView;

pub struct SteamBoosterApp {
    config: AppConfig,
    active_tab: NavTab,

    // Runtime accounts & identifier
    runtime_accounts: Vec<Arc<Mutex<Account>>>,
    next_id: u64,

    // QR Code Login
    qr_auth: crate::qr_auth::QrAuthManager,
    show_qr_modal: bool,

    // Modals
    show_changelogs_modal: bool,
    show_sell_modal: bool,
    modal_selected_items: Vec<InventoryItem>,
    modal_mgr: ModalManager,

    // View Components
    dashboard_view: DashboardView,
    active_drops_view: ActiveDropsView,
    inventory_view: InventoryView,
    trade_balance_view: TradeBalanceView,
    accounts_view: AccountsView,
    telegram_view: BotView,
    mobile_view: MobileView,
    settings_view: SettingsView,
    global_search: String,

    // System Tray
    tray_mgr: Option<crate::tray::TrayManager>,

    // Updater
    updater: crate::updater::UpdateManager,

    // Smooth Liquid Glass Backdrop
    backdrop: DesktopBackdrop,

    // State Tracking
    last_theme_mode: Option<ThemeMode>,
    theme_transition_alpha: f32,
    theme_transition_start: Instant,
    last_hg_params: [u8; 6],
    last_surface_rgb: [u8; 3],
    last_text_rgb: [u8; 3],
    last_accent_rgb: [u8; 3],
    resize_hook_installed: bool,
    last_auto_switch_check: Instant,
    last_ram_cleanup: Instant,
    last_sched_check: Instant,
    last_sched_consolidate_day: Option<String>,
    last_sched_autosell_day: Option<String>,
    was_minimized: bool,
    start_minimized_countdown: u8,
    sidebar_accounts_expanded: bool,
    window_shown: bool,
}

impl SteamBoosterApp {
    pub fn new(cc: &eframe::CreationContext<'_>, start_minimized: bool) -> Self {
        let config = AppConfig::load();
        // Phone -> PC remote server: start immediately if it was left enabled.
        crate::remote_host::apply_settings(&config.settings);
        // Önceki oturum çökmüş/zorla kapatılmışsa gece modunun değiştirdiği
        // Windows güç planını geri yükle.
        crate::system_priority::recover_power_scheme_on_startup();
        let next_id = config.accounts.iter().map(|a| a.id).max().unwrap_or(0) + 1;
        let runtime_accounts: Vec<Arc<Mutex<Account>>> = config
            .accounts
            .iter()
            .cloned()
            .map(|a| Arc::new(Mutex::new(a)))
            .collect();

        // Register accounts for Telegram Bot and start service + Steam CM Ping Monitor
        crate::telegram::register_accounts_for_bot(runtime_accounts.clone());
        crate::telegram::init_telegram_bot();
        crate::ping::init_ping_monitor();

        // Initialize Discord webhook notifier
        let settings = &config.settings;
        crate::discord::init_discord_notifier(
            settings.discord_webhook_url.clone(),
            settings.discord_notify_cards,
            settings.discord_notify_errors,
            settings.discord_notify_status,
        );

        // Load cached inventory from disk so app opens with items immediately
        crate::inventory::init_inventory_cache_from_disk();

        // Register Win32 HWND immediately so tray restore works even when started hidden
        #[cfg(target_os = "windows")]
        {
            use raw_window_handle::HasWindowHandle;
            if let Ok(h) = cc.window_handle() {
                if let raw_window_handle::RawWindowHandle::Win32(w) = h.as_raw() {
                    crate::tray::register_window_hwnd(w.hwnd.get() as isize);
                }
            }
        }

        // Initialize System Tray
        let mut tray_mgr = crate::tray::TrayManager::new(&cc.egui_ctx);
        if let Some(tray) = &mut tray_mgr {
            tray.update_status(&runtime_accounts);
        }

        // Apply platform vibrancy if supported
        #[cfg(target_os = "windows")]
        apply_platform_vibrancy(cc, config.settings.theme_mode, &config.settings.custom_colors);

        // Auto-start boost on launch if enabled
        if config.settings.auto_start_boost_on_launch {
            for acc in &runtime_accounts {
                steam::start_boost(acc.clone());
            }
            logger::log_info("Auto-start: All accounts started boosting automatically on launch.");
        }

        logger::log_info(&format!("SupBooster v0.4 started. {} accounts loaded.", config.accounts.len()));

        // Cleanup old executables from previous updates
        crate::updater::cleanup_old_executable();

        // Check for updates via GitHub releases on startup
        let updater = crate::updater::UpdateManager::new();
        crate::updater::check_for_updates(updater.state.clone(), config.settings.github_repo.clone());

        // Fetch live currency conversion rates once on startup
        crate::steam::get_runtime().spawn(async move {
            crate::inventory::refresh_exchange_rates_async().await;
        });

        // Startup Auto-Sync: After 30s (configurable), refresh every account's inventory with a 5s stagger between accounts
        if config.settings.auto_refresh_inventories_on_launch {
            let sync_accounts = runtime_accounts.clone();
            let sync_settings = config.settings.clone();
            let sync_ctx = cc.egui_ctx.clone();
            crate::steam::get_runtime().spawn(async move {
                let initial_delay = sync_settings.startup_inventory_delay_secs.max(1);
                let stagger_secs = sync_settings.startup_inventory_stagger_secs.max(10);
                tokio::time::sleep(Duration::from_secs(initial_delay)).await;

                let mut targets = Vec::new();
                for arc in &sync_accounts {
                    if let Ok(a) = arc.lock() {
                        if a.steam_id != 0 {
                            let eff_proxy = crate::inventory::pick_effective_proxy(
                                a.proxy.as_deref(),
                                a.backup_proxy.as_deref(),
                                &sync_settings,
                            );
                            targets.push((
                                a.username.clone(),
                                a.steam_id,
                                eff_proxy,
                                a.refresh_token.clone(),
                            ));
                        }
                    }
                }

                if targets.is_empty() {
                    return;
                }
                let total = targets.len();
                logger::log_info(&format!(
                    "🔄 [Startup Auto-Sync] Refreshing {} account inventories ({}s delay elapsed, {}s gap between accounts)...",
                    total, initial_delay, stagger_secs
                ));

                for (idx, (uname, sid, proxy, tok)) in targets.into_iter().enumerate() {
                    logger::log_info(&format!(
                        "🔄 [Startup Auto-Sync {}/{}] Fetching inventory for {} (SteamID {})...",
                        idx + 1,
                        total,
                        uname,
                        sid
                    ));
                    let _ = crate::inventory::fetch_detailed_inventory(sid, proxy.clone()).await;
                    let drops = crate::inventory::fetch_active_drops(sid, proxy.clone()).await;
                    if !drops.is_empty() {
                        crate::inventory::set_cached_active_drops(sid, drops);
                    }
                    let latest_cfg = crate::data::get_global_settings();
                    if latest_cfg.auto_accept_incoming_gifts && tok.is_some() {
                        let api_k = if latest_cfg.steam_web_api_key.trim().is_empty() {
                            None
                        } else {
                            Some(latest_cfg.steam_web_api_key.clone())
                        };
                        let _ = crate::inventory::fetch_and_accept_gift_offers(&uname, tok, proxy.clone(), api_k).await;
                    }
                    sync_ctx.request_repaint();
                    if idx + 1 < total {
                        tokio::time::sleep(Duration::from_secs(stagger_secs)).await;
                    }
                }
                logger::log_success(&format!(
                    "✅ [Startup Auto-Sync] Completed staggered inventory refresh for {} account(s).",
                    total
                ));
            });
        }

        Self {
            config,
            active_tab: NavTab::Dashboard,
            runtime_accounts,
            next_id,
            qr_auth: crate::qr_auth::QrAuthManager::new(),
            show_qr_modal: false,
            show_changelogs_modal: false,
            show_sell_modal: false,
            modal_selected_items: Vec::new(),
            modal_mgr: ModalManager::new(),
            dashboard_view: DashboardView::new(),
            active_drops_view: ActiveDropsView::new(),
            inventory_view: InventoryView::new(),
            trade_balance_view: TradeBalanceView::new(),
            accounts_view: AccountsView::new(),
            telegram_view: BotView::new(),
            mobile_view: MobileView::new(cc.egui_ctx.clone()),
            settings_view: SettingsView::new(),
            global_search: String::new(),
            tray_mgr,
            updater,
            backdrop: DesktopBackdrop::new(),
            last_theme_mode: None,
            theme_transition_alpha: 1.0,
            theme_transition_start: Instant::now(),
            last_hg_params: [0; 6],
            last_surface_rgb: [0, 0, 0],
            last_text_rgb: [0, 0, 0],
            last_accent_rgb: [0, 0, 0],
            resize_hook_installed: false,
            last_auto_switch_check: Instant::now(),
            last_ram_cleanup: Instant::now(),
            last_sched_check: Instant::now(),
            last_sched_consolidate_day: None,
            last_sched_autosell_day: None,
            was_minimized: false,
            start_minimized_countdown: if start_minimized { 2 } else { 0 },
            sidebar_accounts_expanded: true,
            window_shown: false,
        }
    }

    /// Syncs state changes from background runtime threads back into persistent config
    fn sync_from_runtime(&mut self) {
        let mut save_needed = false;
        for arc in &self.runtime_accounts {
            let rt = arc.lock().unwrap();
            if let Some(acc) = self.config.accounts.iter_mut().find(|a| a.id == rt.id) {
                acc.status = rt.status.clone();
                acc.hours_boosted = rt.hours_boosted;
                if acc.games.len() != rt.games.len() {
                    acc.games = rt.games.clone();
                    save_needed = true;
                } else {
                    for (cg, rg) in acc.games.iter_mut().zip(rt.games.iter()) {
                        if (cg.boosted_hours - rg.boosted_hours).abs() >= 0.05 {
                            cg.boosted_hours = rg.boosted_hours;
                            save_needed = true;
                        }
                    }
                }
                if acc.steam_id != rt.steam_id && rt.steam_id != 0 {
                    acc.steam_id = rt.steam_id;
                    save_needed = true;
                }
                if acc.refresh_token != rt.refresh_token {
                    acc.refresh_token = rt.refresh_token.clone();
                    save_needed = true;
                }
                if acc.persona_state != rt.persona_state {
                    acc.persona_state = rt.persona_state;
                    save_needed = true;
                }
            }
        }
        if save_needed {
            self.config.save();
        }
    }

    /// Auto-Switch feature: when a game's remaining card drops hit 0, automatically switch to the next eligible game
    fn check_auto_switch_drops(&mut self) {
        if !self.config.settings.auto_switch_drops {
            return;
        }

        if self.last_auto_switch_check.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.last_auto_switch_check = Instant::now();

        for arc in &self.runtime_accounts {
            let (is_boosting, steam_id, username, mut games) = {
                let a = arc.lock().unwrap();
                (
                    matches!(a.status, AccountStatus::Boosting),
                    a.steam_id,
                    a.username.clone(),
                    a.games.clone(),
                )
            };

            if is_boosting && steam_id != 0 && !games.is_empty() {
                let cached_drops = get_cached_active_drops(steam_id);
                if cached_drops.is_empty() {
                    continue;
                }

                let mut modified = false;

                // Check if any game currently being boosted has remaining_cards == 0
                for i in (0..games.len()).rev() {
                    let g_appid = games[i].app_id;
                    if let Some(drop_info) = cached_drops.iter().find(|d| d.app_id == g_appid) {
                        if drop_info.remaining_cards == 0 {
                            logger::log_info(&format!(
                                "[Auto-Switch] [{}] '{}' has 0 card drops remaining. Finding next game...",
                                username, games[i].name
                            ));
                            games.remove(i);
                            modified = true;
                        }
                    }
                }

                // Smart Drop Scheduler: prefer games with fewest remaining card drops (>= 1) to finish badges fastest
                if modified {
                    let mut eligible_drops: Vec<_> = cached_drops
                        .iter()
                        .filter(|d| d.remaining_cards > 0 && !games.iter().any(|g| g.app_id == d.app_id))
                        .collect();
                    eligible_drops.sort_by_key(|d| d.remaining_cards);
                    if let Some(drop) = eligible_drops.first() {
                        logger::log_success(&format!(
                            "[Smart Auto-Switch] [{}] Switched to '{}' (AppID: {}, {} cards left)",
                            username, drop.name, drop.app_id, drop.remaining_cards
                        ));
                        games.push(crate::data::GameEntry::new(drop.app_id, drop.name.clone()));
                    }

                    let (acc_id, title, persona, afk) = {
                        let mut a = arc.lock().unwrap();
                        a.games = games.clone();
                        (a.id, a.custom_title.clone(), a.persona_state, a.afk_reply_custom.clone())
                    };

                    // Hot-reload presence for the running task
                    steam::update_presence(acc_id, games, title, persona, afk);
                }
            }
        }
    }

    /// Gece düşük performans penceresini uygular. Pencere içindeyken süreç
    /// Idle/background moda alınır; pencere bitince veya ayar kapatılınca
    /// kaydedilmiş normal öncelik geri yüklenir.
    fn apply_night_low_perf_schedule(&mut self) {
        let should_be_active = if self.config.settings.low_perf_night_enabled {
            let now = chrono::Local::now();
            let now_min = chrono::Timelike::hour(&now) * 60 + chrono::Timelike::minute(&now);
            crate::system_priority::is_within_time_window(
                self.config.settings.low_perf_start_min,
                self.config.settings.low_perf_end_min,
                now_min,
            )
        } else {
            false
        };

        if should_be_active != crate::system_priority::is_low_performance_active() {
            crate::system_priority::set_low_performance_mode(should_be_active);
            if !should_be_active {
                crate::system_priority::set_process_priority(&self.config.settings.process_priority);
            }
        }
    }

    /// Runs scheduled daily consolidation / smart auto-sell tasks when their configured hour hits.
    fn check_scheduled_automation(&mut self) {
        if self.last_sched_check.elapsed() < Duration::from_secs(45) {
            return;
        }
        self.last_sched_check = Instant::now();

        let now = chrono::Local::now();
        let today = now.format("%Y-%m-%d").to_string();
        let hour = chrono::Timelike::hour(&now) as u8;

        let settings = self.config.settings.clone();
        if settings.scheduled_consolidate_enabled
            && hour == settings.scheduled_consolidate_hour
            && settings.auto_send_main_steam_id != 0
            && self.last_sched_consolidate_day.as_deref() != Some(&today)
        {
            self.last_sched_consolidate_day = Some(today.clone());
            let target_sid = settings.auto_send_main_steam_id;
            let trade_url = if settings.auto_send_main_trade_url.trim().is_empty() {
                None
            } else {
                Some(settings.auto_send_main_trade_url.trim().to_string())
            };
            let rt_accs: Vec<_> = self
                .runtime_accounts
                .iter()
                .filter_map(|arc| {
                    arc.lock().ok().and_then(|a| {
                        if a.steam_id != 0 && a.steam_id != target_sid && a.refresh_token.is_some() {
                            Some((
                                a.username.clone(),
                                a.steam_id,
                                a.refresh_token.clone(),
                                crate::inventory::pick_effective_proxy(a.proxy.as_deref(), a.backup_proxy.as_deref(), &settings),
                                a.identity_secret.clone(),
                            ))
                        } else {
                            None
                        }
                    })
                })
                .collect();

            if !rt_accs.is_empty() {
                logger::log_info(&format!(
                    "⏰ [Scheduled Automation] Running scheduled consolidation ({}:00) for {} alt account(s)...",
                    hour,
                    rt_accs.len()
                ));
                let sched_settings = settings.clone();
                crate::steam::get_runtime().spawn(async move {
                    for (uname, sid, tok, prx, id_sec) in rt_accs {
                        let inv = crate::inventory::fetch_detailed_inventory(sid, prx.clone()).await;
                        let items: Vec<_> = inv
                            .into_iter()
                            .filter(|it| crate::trade_rules::is_item_allowed_for_trade(it, &sched_settings))
                            .collect();
                        if !items.is_empty() {
                            let _ = crate::inventory::execute_consolidate_trade_chunked(
                                uname,
                                format!("Main ({})", target_sid),
                                target_sid,
                                trade_url.clone(),
                                items,
                                tok,
                                prx,
                                id_sec,
                                sched_settings.trade_chunk_size,
                                Some(&sched_settings),
                            )
                            .await;
                        }
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    }
                });
            }
        }

        if settings.scheduled_autosell_enabled
            && hour == settings.scheduled_autosell_hour
            && self.last_sched_autosell_day.as_deref() != Some(&today)
        {
            self.last_sched_autosell_day = Some(today);
            let sell_accs: Vec<_> = self
                .runtime_accounts
                .iter()
                .filter_map(|arc| {
                    arc.lock().ok().and_then(|a| {
                        if a.steam_id != 0 && a.refresh_token.is_some() {
                            Some((
                                a.refresh_token.clone(),
                                a.steam_id,
                                crate::inventory::pick_effective_proxy(a.proxy.as_deref(), a.backup_proxy.as_deref(), &settings),
                                a.identity_secret.clone(),
                            ))
                        } else {
                            None
                        }
                    })
                })
                .collect();

            if !sell_accs.is_empty() {
                logger::log_info(&format!(
                    "⏰ [Scheduled Automation] Running scheduled Smart Auto-Sell ({}:00)...",
                    hour
                ));
                crate::steam::get_runtime().spawn(async move {
                    for (tok, sid, prx, id_sec) in sell_accs {
                        let _ = crate::inventory::run_smart_auto_sell_for_account(tok, sid, prx, id_sec, &settings).await;
                        tokio::time::sleep(Duration::from_secs(3)).await;
                    }
                });
            }
        }
    }

    /// Draws Steam QR Code Authentication Modal
    fn draw_qr_modal(&mut self, ctx: &egui::Context, s: &Strings) {
        if !self.show_qr_modal {
            return;
        }

        let mut close_requested = false;
        let mut success_account: Option<(String, String)> = None;

        let status = {
            let st = self.qr_auth.status.lock().unwrap();
            st.clone()
        };

        if matches!(status, crate::qr_auth::QrAuthStatus::Idle) {
            self.qr_auth.start();
        }

        if let crate::qr_auth::QrAuthStatus::Success { ref account_name, ref refresh_token } = status {
            success_account = Some((account_name.clone(), refresh_token.clone()));
        }

        egui::Window::new(format!("📱 {}", s.qr_modal_title))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .fixed_size(egui::vec2(340.0, 440.0))
            .show(ctx, |ui| {
                ui.vertical_centered(|ui| {
                    ui.add_space(8.0);
                    match &status {
                        crate::qr_auth::QrAuthStatus::Idle | crate::qr_auth::QrAuthStatus::Loading => {
                            ui.add_space(70.0);
                            ui.spinner();
                            ui.add_space(16.0);
                            ui.label(RichText::new(s.qr_loading).size(14.0).color(Color32::from_gray(180)));
                        }
                        crate::qr_auth::QrAuthStatus::WaitingForScan { modules, width, .. } => {
                            ui.label(RichText::new(s.qr_scan_title).font(FontId::proportional(16.0)).color(Color32::WHITE));
                            ui.add_space(4.0);
                            ui.label(RichText::new(s.qr_scan_sub).size(12.0).color(Color32::from_gray(150)));
                            ui.add_space(12.0);

                            // Draw vector QR code
                            let qr_box_size = 220.0_f32;
                            let (rect, _) = ui.allocate_exact_size(Vec2::splat(qr_box_size), egui::Sense::hover());
                            let painter = ui.painter();
                            painter.rect_filled(rect, 8.0, Color32::WHITE);

                            let cell_size = (qr_box_size - 16.0) / (*width as f32);
                            let offset_x = rect.min.x + 8.0;
                            let offset_y = rect.min.y + 8.0;

                            for y in 0..*width {
                                for x in 0..*width {
                                    let idx = y * width + x;
                                    if let Some(color) = modules.get(idx) {
                                        if *color == qrcode::Color::Dark {
                                            let cell_rect = egui::Rect::from_min_size(
                                                egui::pos2(offset_x + (x as f32) * cell_size, offset_y + (y as f32) * cell_size),
                                                Vec2::splat(cell_size.ceil()),
                                            );
                                            painter.rect_filled(cell_rect, 0.0, Color32::BLACK);
                                        }
                                    }
                                }
                            }

                            ui.add_space(14.0);
                            ui.label(RichText::new(s.qr_waiting).size(12.0).color(Color32::from_rgb(255, 180, 50)));
                        }
                        crate::qr_auth::QrAuthStatus::Success { account_name, .. } => {
                            ui.add_space(50.0);
                            ui.label(RichText::new(s.qr_success).font(FontId::proportional(18.0)).color(Color32::from_rgb(80, 200, 80)));
                            ui.add_space(8.0);
                            ui.label(RichText::new(format!("{}: {}", s.qr_welcome, account_name)).size(14.0).color(Color32::WHITE));
                            ui.add_space(20.0);
                            if ui.button(RichText::new(s.qr_close).size(13.0)).clicked() {
                                close_requested = true;
                            }
                        }
                        crate::qr_auth::QrAuthStatus::Error(e) => {
                            ui.add_space(60.0);
                            ui.label(RichText::new(format!("Hata: {}", e)).size(13.0).color(Color32::from_rgb(220, 80, 80)));
                            ui.add_space(16.0);
                            if ui.button(RichText::new(s.qr_retry).size(13.0)).clicked() {
                                self.qr_auth.start();
                            }
                        }
                    }

                    if !matches!(&status, crate::qr_auth::QrAuthStatus::Success { .. }) {
                        ui.add_space(16.0);
                        if ui.button(RichText::new(s.qr_close).size(12.0)).clicked() {
                            close_requested = true;
                        }
                    }
                });
            });

        if let Some((account_name, refresh_token)) = success_account {
            let existing = self.config.accounts.iter_mut().find(|a| a.username.to_lowercase() == account_name.to_lowercase());
            if let Some(acc) = existing {
                acc.refresh_token = Some(refresh_token);
                logger::log_success(&format!("Token refreshed via QR for account '{}'.", account_name));
            } else {
                let mut new_acc = Account::new(self.next_id);
                self.next_id += 1;
                new_acc.username = account_name.clone();
                new_acc.refresh_token = Some(refresh_token);
                self.config.accounts.push(new_acc.clone());
                let arc = Arc::new(Mutex::new(new_acc));
                self.runtime_accounts.push(arc.clone());
                crate::telegram::update_accounts_for_bot(&self.runtime_accounts);
                logger::log_success(&format!("New account '{}' added via QR code login.", account_name));
            }
            self.config.save();
            close_requested = true;
        }

        if close_requested {
            self.qr_auth.stop();
            self.show_qr_modal = false;
        }
    }
}

impl eframe::App for SteamBoosterApp {
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        // HyperGlass/LiquidGlass needs transparent clear_color so the D3D11
        // DirectComposition glass host window behind shows through. Other modes
        // stay opaque to avoid desktop wallpaper leaking at the border.
        match self.config.settings.theme_mode {
            ThemeMode::HyperGlass => [0.0, 0.0, 0.0, 0.0],
            _ => {
                let s = self.config.settings.custom_colors.surface;
                [s[0] as f32 / 255.0, s[1] as f32 / 255.0, s[2] as f32 / 255.0, 1.0]
            }
        }
    }

    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        #[cfg(target_os = "windows")]
        let hwnd_opt = {
            use raw_window_handle::HasWindowHandle;
            frame.window_handle().ok().and_then(|h| match h.as_raw() {
                raw_window_handle::RawWindowHandle::Win32(w) => Some(w.hwnd.get() as isize),
                _ => None,
            })
        };
        #[cfg(not(target_os = "windows"))]
        let hwnd_opt: Option<isize> = None;

        #[cfg(target_os = "windows")]
        if let Some(hwnd) = hwnd_opt {
            crate::tray::register_window_hwnd(hwnd);
        }

        #[cfg(target_os = "windows")]
        if !self.resize_hook_installed {
            if let Some(hwnd) = hwnd_opt {
                crate::ui::theme::install_borderless_resize_subclass(hwnd);
                self.resize_hook_installed = true;
            }
        }

        // Handle startup minimized after eframe's frame-0 post_rendering() forced show,
        // or ensure window is visible/focused on normal launch.
        if self.start_minimized_countdown == 2 {
            self.start_minimized_countdown = 1;
            self.window_shown = true;
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            ctx.request_repaint();
        } else if self.start_minimized_countdown == 1 {
            self.start_minimized_countdown = 0;
            if self.config.settings.minimize_to_tray {
                crate::tray::hide_app_window_to_tray();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                crate::tray::minimize_app_window();
                ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
            }
            if self.config.settings.auto_ram_cleanup {
                let _ = crate::memory::optimize_memory_now();
                self.last_ram_cleanup = Instant::now();
            }
        } else if !self.window_shown {
            crate::tray::restore_and_focus_app_window();
            ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            self.window_shown = true;
        }

        // Always-on-top: her karede SetWindowPos uygula.
        // Açıkken HWND_TOPMOST, kapalıyken HWND_NOTOPMOST (aksi halde
        // ayarı kapattığında pencere üstte kalmaya devam eder).
        #[cfg(target_os = "windows")]
        if let Some(hwnd) = hwnd_opt {
            use std::ffi::c_void;
            const HWND_TOPMOST: isize = -1;
            const HWND_NOTOPMOST: isize = -2;
            const SWP_NOMOVE: u32 = 0x0002;
            const SWP_NOSIZE: u32 = 0x0001;
            const SWP_SHOWWINDOW: u32 = 0x0040;
            extern "system" {
                fn LoadLibraryA(lp_lib_file_name: *const u8) -> *mut c_void;
                fn GetProcAddress(h_module: *mut c_void, lp_proc_name: *const u8) -> *mut c_void;
            }
            unsafe {
                let user32 = LoadLibraryA(b"user32.dll\0".as_ptr());
                if !user32.is_null() {
                    let p_swp = GetProcAddress(user32, b"SetWindowPos\0".as_ptr());
                    if !p_swp.is_null() {
                        let set_pos: unsafe extern "system" fn(isize, isize, i32, i32, i32, i32, u32) -> i32 =
                            std::mem::transmute(p_swp);
                        let insert_after = if self.config.settings.always_on_top {
                            HWND_TOPMOST
                        } else {
                            HWND_NOTOPMOST
                        };
                        let _ = set_pos(hwnd, insert_after, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW);
                    }
                }
            }
        }

        // Klavye kısayolları
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::S)) {
            self.config.save();
            logger::log_info("Ayarlar kaydedildi (Ctrl+S).");
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::Q)) {
            if self.config.settings.minimize_to_tray {
                crate::tray::hide_app_window_to_tray();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
            } else {
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F1)) {
            logger::log_info("Klavye kısayolları: Ctrl+S = Ayarları Kaydet, Ctrl+Q = Tray'e Küçült/Kapat, F1 = Bu İleti");
        }
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(egui::Key::R)) {
            logger::log_info("Manuel yenileme tetiklendi (Ctrl+R).");
            ctx.request_repaint();
        }

        // Sekme geçiş kısayolları (Ctrl+1..Ctrl+9)
        if self.config.settings.keyboard_shortcuts_enabled {
            let tab_keys = [
                (egui::Key::Num1, NavTab::Dashboard, "1"),
                (egui::Key::Num2, NavTab::ActiveDrops, "2"),
                (egui::Key::Num3, NavTab::Inventory, "3"),
                (egui::Key::Num4, NavTab::TradeBalance, "4"),
                (egui::Key::Num5, NavTab::Accounts, "5"),
                (egui::Key::Num6, NavTab::Settings, "6"),
                (egui::Key::Num7, NavTab::Bot, "7"),
                (egui::Key::Num8, NavTab::Logs, "8"),
                (egui::Key::Num9, NavTab::Mobile, "9"),
            ];
            for (key, tab, key_name) in tab_keys {
                if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(key)) {
                    self.active_tab = tab;
                    logger::log_info(&format!("Sekme değiştirildi: {:?} (Ctrl+{})", tab, key_name));
                    break;
                }
            }
        }

        let c = &self.config.settings.custom_colors;
        let hg_params = [
            c.hg_frost,
            c.hg_tint,
            c.hg_refraction,
            c.hg_saturation,
            c.hg_surface,
            c.hg_freeze_behind as u8,
        ];
        let theme_changed = self.last_theme_mode != Some(self.config.settings.theme_mode)
            || self.last_hg_params != hg_params
            || self.last_surface_rgb != c.surface
            || self.last_text_rgb != c.text
            || self.last_accent_rgb != c.accent;

        if theme_changed {
            self.theme_transition_alpha = 0.0;
            self.theme_transition_start = Instant::now();
        }

        // Fade animation: interpolate over 350ms
        if self.theme_transition_alpha < 1.0 {
            let elapsed = self.theme_transition_start.elapsed().as_secs_f32();
            self.theme_transition_alpha = (elapsed / 0.35).clamp(0.0, 1.0);
            if self.theme_transition_alpha < 1.0 {
                ctx.request_repaint();
            }
        }

        if theme_changed || self.theme_transition_alpha < 1.0 {
            ThemeEngine::apply_theme(ctx, self.config.settings.theme_mode, &self.config.settings.custom_colors);
            self.last_theme_mode = Some(self.config.settings.theme_mode);
            self.last_hg_params = hg_params;
            self.last_surface_rgb = self.config.settings.custom_colors.surface;
            self.last_text_rgb = self.config.settings.custom_colors.text;
            self.last_accent_rgb = self.config.settings.custom_colors.accent;
            #[cfg(target_os = "windows")]
            apply_platform_vibrancy(frame, self.config.settings.theme_mode, &self.config.settings.custom_colors);
        }

        // Apply UI scale factor
        ctx.set_pixels_per_point(self.config.settings.ui_scale.clamp(0.8, 2.0));

        let is_minimized = ctx.input(|i| i.viewport().minimized.unwrap_or(false));

        // Drive the real DirectComposition / D3D11 HyperGlass engine behind the transparent UI
        if self.config.settings.theme_mode == ThemeMode::HyperGlass && self.window_shown && !is_minimized {
            self.backdrop.draw(ctx, hwnd_opt, &self.config.settings.custom_colors);
        } else {
            self.backdrop.release();
        }

        if is_minimized && !self.was_minimized {
            self.was_minimized = true;
            if self.config.settings.auto_ram_cleanup {
                let _ = crate::memory::optimize_memory_now();
                self.last_ram_cleanup = Instant::now();
            }
        } else if !is_minimized {
            self.was_minimized = false;
        }

        if self.config.settings.auto_ram_cleanup && self.last_ram_cleanup.elapsed() >= Duration::from_secs(300) {
            let _ = crate::memory::optimize_memory_now();
            self.last_ram_cleanup = Instant::now();
        }

        // Fallback 8-direction resize edges (non-Windows or backup); skip TopBar button area
        let is_maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
        if !is_maximized {
            let sr = ctx.screen_rect();
            if let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) {
                let in_win_btns = pos.y >= sr.top() + 8.0 && pos.y <= sr.top() + 40.0 && pos.x >= sr.right() - 110.0 && pos.x <= sr.right() - 8.0;
                if !in_win_btns {
                    let m = 7.0;
                    let c = 14.0;
                    let left = pos.x <= sr.left() + m;
                    let right = pos.x >= sr.right() - m;
                    let top = pos.y <= sr.top() + m;
                    let bottom = pos.y >= sr.bottom() - m;
                    let dir_opt = if (left && pos.y <= sr.top() + c) || (top && pos.x <= sr.left() + c) {
                        Some((egui::ResizeDirection::NorthWest, egui::CursorIcon::ResizeNwSe))
                    } else if (right && pos.y <= sr.top() + c) || (top && pos.x >= sr.right() - c) {
                        Some((egui::ResizeDirection::NorthEast, egui::CursorIcon::ResizeNeSw))
                    } else if (left && pos.y >= sr.bottom() - c) || (bottom && pos.x <= sr.left() + c) {
                        Some((egui::ResizeDirection::SouthWest, egui::CursorIcon::ResizeNeSw))
                    } else if (right && pos.y >= sr.bottom() - c) || (bottom && pos.x >= sr.right() - c) {
                        Some((egui::ResizeDirection::SouthEast, egui::CursorIcon::ResizeNwSe))
                    } else if left {
                        Some((egui::ResizeDirection::West, egui::CursorIcon::ResizeHorizontal))
                    } else if right {
                        Some((egui::ResizeDirection::East, egui::CursorIcon::ResizeHorizontal))
                    } else if top {
                        Some((egui::ResizeDirection::North, egui::CursorIcon::ResizeVertical))
                    } else if bottom {
                        Some((egui::ResizeDirection::South, egui::CursorIcon::ResizeVertical))
                    } else {
                        None
                    };
                    if let Some((dir, cursor)) = dir_opt {
                        ctx.set_cursor_icon(cursor);
                        if ctx.input(|i| i.pointer.primary_pressed()) {
                            ctx.send_viewport_cmd(egui::ViewportCommand::BeginResize(dir));
                        }
                    }
                }
            }
        }

        let strings = get_strings(self.config.settings.language);

        // Periodic state synchronization, smart drop switch, and scheduled automation
        self.sync_from_runtime();
        self.check_auto_switch_drops();
        self.check_scheduled_automation();
        self.apply_night_low_perf_schedule();

        let low_perf_active = crate::system_priority::is_low_performance_active();
        if is_minimized {
            ctx.request_repaint_after(Duration::from_millis(if low_perf_active { 5000 } else { 1500 }));
        } else if low_perf_active {
            // Gece modunda arayüzü saniyede 1 kareye düşürerek GPU/CPU
            // kullanımını minimumda tut.
            ctx.request_repaint_after(Duration::from_millis(1000));
        } else {
            ctx.request_repaint_after(Duration::from_millis(500));
        }

        // Poll System Tray actions
        if let Some(tray) = &mut self.tray_mgr {
            tray.update_status(&self.runtime_accounts);
            while let Some(action) = tray.poll_events() {
                match action {
                    crate::tray::TrayAction::OpenWindow => {
                        self.start_minimized_countdown = 0;
                        self.window_shown = true;
                        crate::tray::restore_and_focus_app_window();
                        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    }
                    crate::tray::TrayAction::StartAll => {
                        for acc in &self.runtime_accounts {
                            steam::start_boost(acc.clone());
                        }
                    }
                    crate::tray::TrayAction::StopAll => {
                        for acc in &self.runtime_accounts {
                            let id = arc_id(acc);
                            steam::stop_boost(id, acc.clone());
                        }
                    }
                    crate::tray::TrayAction::Quit => {
                        // on_exit çağrılmadan çıkıyoruz; gece modu ayarlarını
                        // yine de açıkça geri al.
                        crate::system_priority::set_low_performance_mode(false);
                        crate::system_priority::set_process_priority(&self.config.settings.process_priority);
                        std::process::exit(0);
                    }
                }
            }
        }

        // X tuşu davranışı
        if ctx.input(|i| i.viewport().close_requested()) {
            if self.config.settings.minimize_to_tray {
                // Tray'e küçült: UI ve cam arkaplanı gizlensin, uygulama arkaplanda devam etsin
                // Glass host window'u yok etme, sadece gizle (tekrar açıldığında geri gelir)
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                crate::tray::hide_app_window_to_tray();
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                if self.config.settings.auto_ram_cleanup {
                    let _ = crate::memory::optimize_memory_now();
                    self.last_ram_cleanup = Instant::now();
                }
            } else {
                // Tamamen kapat: glass host window'u yok et, ekranda border bırakma
                self.backdrop.release();
                #[cfg(target_os = "windows")]
                self.backdrop.destroy_glass_host();
            }
        }

        // ─── 1. TOP TOOLBAR (~53px incl. +5px outer frame clearance) ───
        let prev_settings_json = serde_json::to_string(&self.config.settings).ok();

        let compact = self.config.settings.compact_mode;
        let top_height = if compact { 40.0 } else { 54.0 };
        let bottom_height = if compact { 26.0 } else { 34.0 };
        let sidebar_width = if compact { 180.0 } else { 241.0 };
        let central_margin_left = if compact { 4.0 } else { 6.0 };
        let central_margin_right = if compact { 8.0 } else { 11.0 };

        let mut top_frame = ThemeEngine::panel_frame(self.config.settings.theme_mode, &self.config.settings.custom_colors, true);
        top_frame.inner_margin = egui::Margin { left: 8.0, right: 8.0, top: 6.0, bottom: 3.0 };
        let _top_resp = egui::TopBottomPanel::top("top_toolbar")
            .exact_height(top_height)
            .show_separator_line(false)
            .frame(top_frame)
            .show(ctx, |ui| {
                match TopBar::draw(
                    ui,
                    &self.config.settings.custom_colors,
                    self.config.settings.theme_mode,
                    is_maximized,
                    &strings,
                ) {
                    TopBarAction::QuickAdd => {
                        self.accounts_view.editing_account = Some(Account::new(self.next_id));
                        self.accounts_view.is_adding_new = true;
                        self.active_tab = NavTab::Accounts;
                    }
                    TopBarAction::StartAll => {
                        for acc in &self.runtime_accounts {
                            steam::start_boost(acc.clone());
                        }
                    }
                    TopBarAction::StopAll => {
                        for acc in &self.runtime_accounts {
                            let id = arc_id(acc);
                            steam::stop_boost(id, acc.clone());
                        }
                    }
                    TopBarAction::RestartAll => {
                        for acc in &self.runtime_accounts {
                            let id = arc_id(acc);
                            steam::restart_boost(id, acc.clone());
                        }
                    }
                    TopBarAction::QrLogin => {
                        self.qr_auth.start();
                        self.show_qr_modal = true;
                    }
                    TopBarAction::Minimize => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(true));
                    }
                    TopBarAction::ToggleMaximize => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(!is_maximized));
                    }
                    TopBarAction::CloseWindow => {
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    TopBarAction::None => {}
                }
            });

        // ─── 1b. BOTTOM STATUS BAR (~34px incl. +5px outer frame clearance) ───
        let mut bottom_frame = ThemeEngine::panel_frame(self.config.settings.theme_mode, &self.config.settings.custom_colors, true);
        bottom_frame.inner_margin = egui::Margin { left: 8.0, right: 8.0, top: 4.0, bottom: 4.0 };
        let _bottom_resp = egui::TopBottomPanel::bottom("bottom_status_bar")
            .exact_height(bottom_height)
            .show_separator_line(false)
            .frame(bottom_frame)
            .show(ctx, |ui| {
                StatusBar::draw(
                    ui,
                    &self.runtime_accounts,
                    &self.config.settings.custom_colors,
                    self.config.settings.theme_mode,
                    self.config.settings.telegram_enabled,
                    &strings,
                );
            });

        // ─── 2. LEFT SIDEBAR (~241px width incl. +5px left clearance) ───
        let mut sidebar_frame = ThemeEngine::panel_frame(self.config.settings.theme_mode, &self.config.settings.custom_colors, true);
        sidebar_frame.inner_margin = egui::Margin { left: 8.0, right: 6.0, top: 4.0, bottom: 4.0 };
        let _sidebar_resp = egui::SidePanel::left("left_sidebar")
            .exact_width(sidebar_width)
            .resizable(false)
            .show_separator_line(false)
            .frame(sidebar_frame)
            .show(ctx, |ui| {
                let selected_id = self.accounts_view.editing_account.as_ref().map(|a| a.id);
                match Sidebar::draw(
                    ui,
                    &mut self.active_tab,
                    &mut self.sidebar_accounts_expanded,
                    selected_id,
                    &self.runtime_accounts,
                    &self.config.settings.custom_colors,
                    &mut self.config.settings.theme_mode,
                    &strings,
                    &self.updater,
                    &mut self.show_changelogs_modal,
                ) {
                    SidebarAction::OpenAllAccounts => {
                        self.accounts_view.editing_account = None;
                        self.accounts_view.is_adding_new = false;
                        self.active_tab = NavTab::Accounts;
                    }
                    SidebarAction::SelectAccount(acc_id) => {
                        if let Some(arc) = self.runtime_accounts.iter().find(|a| a.lock().map(|g| g.id == acc_id).unwrap_or(false)) {
                            if let Ok(acc_clone) = arc.lock().map(|g| g.clone()) {
                                self.accounts_view.editing_account = Some(acc_clone);
                                self.accounts_view.is_adding_new = false;
                                self.active_tab = NavTab::Accounts;
                            }
                        }
                    }
                    SidebarAction::AddAccount => {
                        self.accounts_view.editing_account = Some(Account::new(self.next_id));
                        self.accounts_view.is_adding_new = true;
                        self.active_tab = NavTab::Accounts;
                    }
                    SidebarAction::ThemeToggled => {
                        let c = &self.config.settings.custom_colors;
                        self.last_theme_mode = Some(self.config.settings.theme_mode);
                        self.last_hg_params = [
                            c.hg_frost,
                            c.hg_tint,
                            c.hg_refraction,
                            c.hg_saturation,
                            c.hg_surface,
                            c.hg_freeze_behind as u8,
                        ];
                        self.last_surface_rgb = c.surface;
                        #[cfg(target_os = "windows")]
                        apply_platform_vibrancy(frame, self.config.settings.theme_mode, &self.config.settings.custom_colors);
                    }
                    SidebarAction::None => {}
                }
            });

        // ─── 3. CENTRAL PANEL (Active Tab Router) ───
        let mut trade_save_needed = false;

        let mut central_frame = ThemeEngine::panel_frame(self.config.settings.theme_mode, &self.config.settings.custom_colors, false);
        central_frame.inner_margin = egui::Margin { left: central_margin_left, right: central_margin_right, top: 4.0, bottom: 4.0 };
        egui::CentralPanel::default()
            .frame(central_frame)
            .show(ctx, |ui| {
            match self.active_tab {
                NavTab::Dashboard => {
                    if let Some(edit_id) = self.dashboard_view.draw(
                        ui,
                        &self.runtime_accounts,
                        &self.global_search,
                        &self.config.settings.custom_colors,
                        self.config.settings.theme_mode,
                        &strings,
                    ) {
                        if let Some(arc) = self.runtime_accounts.iter().find(|a| a.lock().map(|g| g.id == edit_id).unwrap_or(false)) {
                            if let Ok(acc_clone) = arc.lock().map(|g| g.clone()) {
                                self.accounts_view.editing_account = Some(acc_clone);
                                self.accounts_view.is_adding_new = false;
                                self.active_tab = NavTab::Accounts;
                            }
                        }
                    }
                }
                NavTab::ActiveDrops => {
                    self.active_drops_view.draw(
                        ui,
                        &self.runtime_accounts,
                        &self.global_search,
                        &self.config.settings.custom_colors,
                        self.config.settings.theme_mode,
                        &strings,
                        &mut self.config.settings.auto_switch_drops,
                    );
                }
                NavTab::Inventory => {
                    let colors_copy = self.config.settings.custom_colors.clone();
                    let tm_copy = self.config.settings.theme_mode;
                    self.inventory_view.draw(
                        ui,
                        &self.runtime_accounts,
                        &self.global_search,
                        &mut self.config.settings,
                        &colors_copy,
                        tm_copy,
                        &strings,
                        &mut self.show_sell_modal,
                        &mut self.modal_selected_items,
                    );
                }
                NavTab::TradeBalance => {
                    let colors_copy = self.config.settings.custom_colors.clone();
                    let tm_copy = self.config.settings.theme_mode;
                    self.trade_balance_view.draw(
                        ui,
                        &mut self.runtime_accounts,
                        &mut self.config.settings,
                        &colors_copy,
                        tm_copy,
                        &strings,
                        &mut trade_save_needed,
                    );
                }
                NavTab::Accounts => {
                    let save_needed = self.accounts_view.draw(
                        ui,
                        &mut self.config.accounts,
                        &mut self.runtime_accounts,
                        &self.config.settings.custom_colors,
                        self.config.settings.theme_mode,
                        &strings,
                        &mut self.next_id,
                        &mut self.show_qr_modal,
                    );
                    if save_needed {
                        self.config.save();
                    }
                }
                NavTab::Bot => {
                    self.telegram_view.draw(
                        ui,
                        &mut self.config.settings,
                        &strings,
                    );
                }
                NavTab::Mobile => {
                    self.mobile_view.draw(
                        ui,
                        &self.runtime_accounts,
                        &self.config.settings.custom_colors,
                        self.config.settings.theme_mode,
                        &strings,
                    );
                }
                NavTab::Logs => {
                    LogsView::draw(
                        ui,
                        &self.config.settings.custom_colors,
                        self.config.settings.theme_mode,
                        &strings,
                    );
                }
                NavTab::Settings => {
                    self.settings_view.draw(
                        ui,
                        &mut self.config.settings,
                        &self.updater,
                        &strings,
                    );
                }
            }
        });

        if trade_save_needed {
            self.sync_from_runtime();
            self.config.save();
        }

        // Immediately save whenever any setting changes
        if serde_json::to_string(&self.config.settings).ok() != prev_settings_json {
            self.config.save();
        }

        // ─── 4. MODALS ───
        // Bulk Sell Confirmation Modal
        let (active_token, active_steam_id, active_proxy, active_identity_secret) = {
            let idx = self.inventory_view.selected_account_index;
            if let Some(acc_arc) = self.runtime_accounts.get(idx) {
                let a = acc_arc.lock().unwrap();
                (a.refresh_token.clone(), a.steam_id, a.proxy.clone(), a.identity_secret.clone())
            } else if let Some(acc) = self.config.accounts.get(idx) {
                (acc.refresh_token.clone(), acc.steam_id, acc.proxy.clone(), acc.identity_secret.clone())
            } else {
                (None, 0, None, None)
            }
        };

        let mut sold_sync = false;
        if let Ok(lock) = self.modal_mgr.sell_result.lock() {
            if let Some(ref res) = *lock {
                if !res.sold_asset_ids.is_empty() {
                    for sold_id in &res.sold_asset_ids {
                        self.inventory_view.selected_asset_ids.remove(sold_id);
                    }
                }
                if res.total_sold > 0 && !self.modal_mgr.balance_credited {
                    if let Some(acc_arc) = self.runtime_accounts.get(self.inventory_view.selected_account_index) {
                        if let Ok(mut a) = acc_arc.lock() {
                            a.total_items_sold += res.total_sold as u64;
                            a.total_gross_earned += res.total_gross;
                            a.total_net_earned += res.total_net;
                        }
                    }
                    self.modal_mgr.balance_credited = true;
                    sold_sync = true;
                }
            }
        }
        if sold_sync {
            self.sync_from_runtime();
            self.config.save();
        }

        self.modal_mgr.draw_sell_modal(
            ctx,
            &mut self.show_sell_modal,
            &self.modal_selected_items,
            self.inventory_view.sell_strategy,
            self.config.settings.sell_custom_offset,
            active_token,
            active_steam_id,
            active_proxy,
            active_identity_secret,
            &self.config.settings.custom_colors,
            &strings,
        );

        // Changelogs & Quota Warning Modal
        self.modal_mgr.draw_changelogs_modal(
            ctx,
            &mut self.show_changelogs_modal,
            &self.updater,
            &self.config.settings.custom_colors,
            &strings,
        );

        // Steam QR Auth Modal
        self.draw_qr_modal(ctx, &strings);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        // Gece modu açıksa sistem ayarlarını açıkça geri al.
        crate::system_priority::set_low_performance_mode(false);
        crate::system_priority::set_process_priority(&self.config.settings.process_priority);
        self.backdrop.release();
        #[cfg(target_os = "windows")]
        self.backdrop.destroy_glass_host();
        for arc in &self.runtime_accounts {
            let id = arc_id(arc);
            steam::stop_boost(id, arc.clone());
        }
        self.config.save();
    }
}

fn arc_id(arc: &Arc<Mutex<Account>>) -> u64 {
    arc.lock().unwrap().id
}
