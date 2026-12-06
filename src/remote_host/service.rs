//! Adapts the desktop app's existing global state (account registry, settings,
//! inventory caches, logger) to the remote protocol. The phone UI never touches
//! Steam directly: every call lands in the same worker the desktop UI uses.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};

use crate::data::{AccountStatus, AppConfig, AppSettings, GameEntry, PersonaState};

// ─────────────────────────────────────────────────────────────────────────────
// Account registry helpers
// ─────────────────────────────────────────────────────────────────────────────

fn status_key(status: &AccountStatus) -> &'static str {
    match status {
        AccountStatus::Idle => "idle",
        AccountStatus::Connecting => "connecting",
        AccountStatus::AwaitingSteamGuard { .. } => "guard",
        AccountStatus::Boosting => "boosting",
        AccountStatus::PausedForGame { .. } => "paused",
        AccountStatus::Reconnecting { .. } => "reconnecting",
        AccountStatus::Error(_) => "error",
    }
}

fn status_text(status: &AccountStatus) -> String {
    match status {
        AccountStatus::Error(message) => format!("error: {message}"),
        other => status_key(other).to_string(),
    }
}

#[derive(Clone)]
struct AccountView {
    id: u64,
    username: String,
    steam_id: u64,
    status: String,
    hours_boosted: f64,
    custom_title: String,
    persona_state: PersonaState,
    persona_name: Option<String>,
    avatar_url: Option<String>,
    vac_banned: bool,
    trade_banned: bool,
    limited_account: bool,
    has_2fa: bool,
    has_identity_secret: bool,
    has_refresh_token: bool,
    afk_reply_custom: Option<String>,
    proxy: Option<String>,
    backup_proxy: Option<String>,
    preset_enabled: bool,
    preset_games: Vec<GameEntry>,
    preset_start_hour: u8,
    preset_end_hour: u8,
    games: Vec<GameEntry>,
    owned_games: Vec<GameEntry>,
    total_cards_earned: u64,
    total_items_sold: u64,
    total_gross_earned: f64,
    total_net_earned: f64,
    health_last_checked: Option<String>,
}

fn views() -> Vec<AccountView> {
    let mut out = Vec::new();
    for arc in crate::telegram::get_runtime_accounts() {
        let Ok(account) = arc.lock() else {
            continue;
        };
        out.push(AccountView {
            id: account.id,
            username: account.username.clone(),
            steam_id: account.steam_id,
            status: status_text(&account.status),
            hours_boosted: account.hours_boosted,
            custom_title: account.custom_title.clone(),
            persona_state: account.persona_state,
            persona_name: account.persona_name.clone(),
            avatar_url: account.avatar_url.clone(),
            vac_banned: account.vac_banned,
            trade_banned: account.trade_banned,
            limited_account: account.limited_account,
            has_2fa: account.shared_secret.is_some(),
            has_identity_secret: account.identity_secret.is_some(),
            has_refresh_token: account.refresh_token.is_some(),
            afk_reply_custom: account.afk_reply_custom.clone(),
            proxy: account.proxy.clone(),
            backup_proxy: account.backup_proxy.clone(),
            preset_enabled: account.game_preset_enabled,
            preset_games: account.preset_games.clone(),
            preset_start_hour: account.preset_start_hour,
            preset_end_hour: account.preset_end_hour,
            games: account.games.clone(),
            owned_games: account.owned_games.clone(),
            total_cards_earned: account.total_cards_earned,
            total_items_sold: account.total_items_sold,
            total_gross_earned: account.total_gross_earned,
            total_net_earned: account.total_net_earned,
            health_last_checked: account.health_last_checked.clone(),
        });
    }
    out
}

fn games_json(games: &[GameEntry]) -> Vec<Value> {
    games
        .iter()
        .map(|game| json!({"app_id": game.app_id, "name": game.name}))
        .collect()
}

fn inventory_counts(steam_id: u64) -> (usize, usize, usize, usize) {
    if steam_id == 0 {
        return (0, 0, 0, 0);
    }
    let items = crate::inventory::get_cached_detailed_inventory(steam_id);
    let cards = items.iter().filter(|item| item.app_id == 753).count();
    let cs2 = items.iter().filter(|item| item.app_id == 730).count();
    let tf2 = items.iter().filter(|item| item.app_id == 440).count();
    (items.len(), cards, cs2, tf2)
}

pub fn accounts_brief() -> Vec<Value> {
    views()
        .into_iter()
        .map(|view| {
            let (total, cards, cs2, tf2) = inventory_counts(view.steam_id);
            json!({
                "id": view.id,
                "username": view.username,
                "steam_id": view.steam_id,
                "status": view.status,
                "hours_boosted": view.hours_boosted,
                "items": {"total": total, "cards": cards, "cs2": cs2, "tf2": tf2},
                "persona_name": view.persona_name,
                "avatar_url": view.avatar_url,
                "vac_banned": view.vac_banned,
                "trade_banned": view.trade_banned,
                "limited": view.limited_account,
                "has_2fa": view.has_2fa,
                "has_identity_secret": view.has_identity_secret,
                "total_cards_earned": view.total_cards_earned,
                "total_items_sold": view.total_items_sold,
                "total_gross_earned": view.total_gross_earned,
                "total_net_earned": view.total_net_earned,
            })
        })
        .collect()
}

/// Full account data for a phone transfer (explicit user action).
///
/// Passwords are never exported. The phone logs in with the saved Steam
/// session token, which is also what QR logins produce, so imported accounts
/// keep working without the password being known.
pub fn accounts_transfer(id: Option<u64>) -> Value {
    let mut accounts = Vec::new();
    let mut transferable = 0u64;
    let mut skipped = 0u64;
    for arc in crate::telegram::get_runtime_accounts() {
        let Ok(account) = arc.lock() else {
            continue;
        };
        if let Some(want) = id {
            if account.id != want {
                continue;
            }
        }
        let token = account
            .refresh_token
            .clone()
            .filter(|token| !token.trim().is_empty());
        let has_token = token.is_some();
        if has_token {
            transferable += 1;
        } else {
            skipped += 1;
        }
        accounts.push(json!({
            "id": account.id,
            "username": account.username.clone(),
            "custom_title": account.custom_title.clone(),
            "steam_id": account.steam_id,
            "persona_name": account.persona_name.clone(),
            "avatar_url": account.avatar_url.clone(),
            "refresh_token": token,
            "shared_secret": account.shared_secret.clone(),
            "identity_secret": account.identity_secret.clone(),
            "proxy": account.proxy.clone(),
            "backup_proxy": account.backup_proxy.clone(),
            "transferable": has_token,
            "games": account.games.iter().map(|game| json!({
                "app_id": game.app_id,
                "name": game.name,
                "target_hours": game.target_hours,
                "boosted_hours": game.boosted_hours,
            })).collect::<Vec<_>>(),
        }));
    }
    json!({"accounts": accounts, "transferable": transferable, "skipped": skipped})
}

pub fn account_detail(id: u64) -> Option<Value> {
    let view = views().into_iter().find(|view| view.id == id)?;
    let (_, cards, cs2, tf2) = inventory_counts(view.steam_id);
    Some(json!({
        "id": view.id,
        "steam_id": view.steam_id,
        "username": view.username,
        "status": view.status,
        "hours_boosted": view.hours_boosted,
        "custom_title": view.custom_title,
        "persona_state": format!("{:?}", view.persona_state),
        "games": games_json(&view.games),
        "owned_games": games_json(&view.owned_games),
        "proxy": view.proxy,
        "backup_proxy": view.backup_proxy,
        "preset_enabled": view.preset_enabled,
        "preset_games": games_json(&view.preset_games),
        "preset_start_hour": view.preset_start_hour,
        "preset_end_hour": view.preset_end_hour,
        "vac_banned": view.vac_banned,
        "trade_banned": view.trade_banned,
        "limited": view.limited_account,
        "health_last_checked": view.health_last_checked,
        "has_2fa": view.has_2fa || view.has_refresh_token,
        "has_identity_secret": view.has_identity_secret,
        "afk_reply_custom": view.afk_reply_custom,
        "persona_name": view.persona_name,
        "avatar_url": view.avatar_url,
        "inventory": {"cards": cards, "cs2": cs2, "tf2": tf2},
        "total_cards_earned": view.total_cards_earned,
        "total_items_sold": view.total_items_sold,
        "total_gross_earned": view.total_gross_earned,
        "total_net_earned": view.total_net_earned,
    }))
}

pub fn status() -> Value {
    let views = views();
    let mut counts = std::collections::BTreeMap::<&'static str, u64>::new();
    for view in &views {
        *counts
            .entry(status_key_from_text(&view.status))
            .or_insert(0) += 1;
    }
    let total = views.len() as u64;
    json!({
        "running": crate::remote_host::state::is_enabled(),
        "status_text": if counts.get("boosting").copied().unwrap_or(0) > 0 {
            "boosting"
        } else {
            "idle"
        },
        "boosting": counts.get("boosting").copied().unwrap_or(0),
        "total": total,
        "connecting": counts.get("connecting").copied().unwrap_or(0),
        "guard": counts.get("guard").copied().unwrap_or(0),
        "reconnecting": counts.get("reconnecting").copied().unwrap_or(0),
        "paused": counts.get("paused").copied().unwrap_or(0),
        "errors": counts.get("error").copied().unwrap_or(0),
        "idle": counts.get("idle").copied().unwrap_or(0),
        "settings_rev": crate::remote_host::settings_rev(),
        "uptime_secs": crate::remote_host::state::uptime_secs(),
        "accounts": accounts_brief(),
    })
}

fn status_key_from_text(status: &str) -> &'static str {
    if status.starts_with("error") {
        "error"
    } else if status.contains("guard") {
        "guard"
    } else if status.contains("boosting") {
        "boosting"
    } else if status.contains("paused") {
        "paused"
    } else if status.contains("reconnect") {
        "reconnecting"
    } else if status.contains("connect") {
        "connecting"
    } else {
        "idle"
    }
}

fn find_arc(id: u64) -> Option<std::sync::Arc<Mutex<crate::data::Account>>> {
    crate::telegram::get_runtime_accounts()
        .into_iter()
        .find(|arc| arc.lock().map(|account| account.id == id).unwrap_or(false))
}

pub fn start_account(id: u64) -> Result<(), String> {
    let arc = find_arc(id).ok_or_else(|| "Account not found".to_string())?;
    crate::steam::start_boost(arc);
    Ok(())
}

pub fn stop_account(id: u64) -> Result<(), String> {
    let arc = find_arc(id).ok_or_else(|| "Account not found".to_string())?;
    crate::steam::stop_boost(id, arc);
    Ok(())
}

pub fn restart_account(id: u64) -> Result<(), String> {
    let arc = find_arc(id).ok_or_else(|| "Account not found".to_string())?;
    crate::steam::restart_boost(id, arc);
    Ok(())
}

pub fn submit_guard(id: u64, code: &str) -> Result<(), String> {
    if code.trim().is_empty() {
        return Err("Guard code is empty".to_string());
    }
    crate::steam::submit_guard_code(id, code.trim());
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Add / update / delete
// ─────────────────────────────────────────────────────────────────────────────

fn parse_games(value: Option<&Value>) -> Vec<GameEntry> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            if let Some(object) = item.as_object() {
                let app_id = object.get("app_id").and_then(Value::as_u64).unwrap_or(0) as u32;
                if app_id == 0 {
                    return None;
                }
                let name = object
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                Some(GameEntry::new(app_id, name))
            } else {
                item.as_u64()
                    .filter(|app_id| *app_id > 0)
                    .map(|app_id| GameEntry::new(app_id as u32, String::new()))
            }
        })
        .collect()
}

fn parse_persona(value: &str) -> PersonaState {
    match value.to_ascii_lowercase().as_str() {
        "invisible" => PersonaState::Invisible,
        "away" => PersonaState::Away,
        "busy" => PersonaState::Busy,
        _ => PersonaState::Online,
    }
}

pub fn add_account(entry: &Value) -> Result<u64, String> {
    let username = entry
        .get("username")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim()
        .to_string();
    if username.is_empty() {
        return Err("missing username".to_string());
    }
    let password = entry.get("password").and_then(Value::as_str).unwrap_or("");
    let shared_secret = entry
        .get("shared_secret")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty());
    let custom_title = entry
        .get("custom_title")
        .and_then(Value::as_str)
        .filter(|value| !value.trim().is_empty());

    let id = crate::telegram::add_account_remote(&username, password, custom_title, shared_secret)?;
    // Apply the richer fields (games, proxies, presets) on top of the defaults.
    update_account(id, entry)?;
    Ok(id)
}

fn set_option_string(value: &Value, key: &str) -> Option<Option<String>> {
    value.get(key).and_then(Value::as_str).map(|text| {
        let trimmed = text.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

pub fn update_account(id: u64, patch: &Value) -> Result<(), String> {
    let mut config = AppConfig::load();
    let index = config
        .accounts
        .iter()
        .position(|account| account.id == id)
        .ok_or_else(|| "Account not found".to_string())?;

    {
        let account = &mut config.accounts[index];
        if let Some(title) = patch.get("custom_title").and_then(Value::as_str) {
            account.custom_title = title.to_string();
        }
        if let Some(persona) = patch.get("persona_state").and_then(Value::as_str) {
            account.persona_state = parse_persona(persona);
        }
        if patch.get("games").is_some() {
            account.games = parse_games(patch.get("games"));
        }
        if let Some(proxy) = set_option_string(patch, "proxy") {
            account.proxy = proxy;
        }
        if let Some(proxy) = set_option_string(patch, "backup_proxy") {
            account.backup_proxy = proxy;
        }
        if let Some(enabled) = patch.get("preset_enabled").and_then(Value::as_bool) {
            account.game_preset_enabled = enabled;
        }
        if patch.get("preset_games").is_some() {
            account.preset_games = parse_games(patch.get("preset_games"));
        }
        if let Some(hour) = patch.get("preset_start_hour").and_then(Value::as_u64) {
            account.preset_start_hour = (hour as u8).min(23);
        }
        if let Some(hour) = patch.get("preset_end_hour").and_then(Value::as_u64) {
            account.preset_end_hour = (hour as u8).min(23);
        }
        if let Some(afk) = patch.get("afk_reply_custom").and_then(Value::as_str) {
            account.afk_reply_custom = if afk.trim().is_empty() {
                None
            } else {
                Some(afk.to_string())
            };
        }
        // Phone transfers carry Steam session tokens instead of passwords.
        if let Some(token) = patch.get("refresh_token").and_then(Value::as_str) {
            let token = token.trim();
            if !token.is_empty() && token != "********" {
                account.refresh_token = Some(token.to_string());
            }
        }
        for key in ["shared_secret", "identity_secret"] {
            if let Some(secret) = patch.get(key).and_then(Value::as_str) {
                let secret = secret.trim();
                if !secret.is_empty() && secret != "********" {
                    if key == "shared_secret" {
                        account.shared_secret = Some(secret.to_string());
                    } else {
                        account.identity_secret = Some(secret.to_string());
                    }
                }
            }
        }
        if let Some(steam_id) = patch.get("steam_id").and_then(Value::as_u64) {
            if steam_id > 0 {
                account.steam_id = steam_id;
            }
        }
        if let Some(name) = patch
            .get("persona_name")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
        {
            account.persona_name = Some(name.to_string());
        }
        if let Some(url) = patch
            .get("avatar_url")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
        {
            account.avatar_url = Some(url.to_string());
        }
        if let Some(hours) = patch.get("hours_boosted").and_then(Value::as_f64) {
            account.hours_boosted = hours;
        }
    }
    config.save();

    // Mirror the change into the live worker copy.
    if let Some(arc) = find_arc(id) {
        if let Ok(mut account) = arc.lock() {
            let saved = config.accounts[index].clone();
            account.custom_title = saved.custom_title;
            account.persona_state = saved.persona_state;
            account.games = saved.games;
            account.proxy = saved.proxy;
            account.backup_proxy = saved.backup_proxy;
            account.game_preset_enabled = saved.game_preset_enabled;
            account.preset_games = saved.preset_games;
            account.preset_start_hour = saved.preset_start_hour;
            account.preset_end_hour = saved.preset_end_hour;
            account.afk_reply_custom = saved.afk_reply_custom;
            account.refresh_token = saved.refresh_token;
            account.shared_secret = saved.shared_secret;
            account.identity_secret = saved.identity_secret;
            account.steam_id = saved.steam_id;
            account.persona_name = saved.persona_name;
            account.avatar_url = saved.avatar_url;
            account.hours_boosted = saved.hours_boosted;
        }
    }
    Ok(())
}

pub fn delete_account(id: u64) -> Result<(), String> {
    let config = AppConfig::load();
    let username = config
        .accounts
        .iter()
        .find(|account| account.id == id)
        .map(|account| account.username.clone())
        .ok_or_else(|| "Account not found".to_string())?;
    crate::telegram::delete_account_remote(&username).map(|_| ())
}

// ─────────────────────────────────────────────────────────────────────────────
// Settings & logs
// ─────────────────────────────────────────────────────────────────────────────

pub fn settings() -> AppSettings {
    crate::data::get_global_settings()
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let mut config = AppConfig::load();
    config.settings = settings.clone();
    config.save();
    crate::data::update_global_settings(settings);
    Ok(())
}

pub fn log_lines(limit: usize) -> Vec<(String, String)> {
    let logs = crate::logger::get_logs();
    let start = logs.len().saturating_sub(limit);
    logs[start..]
        .iter()
        .map(|entry| (entry.level.badge().to_string(), entry.message.clone()))
        .collect()
}

// ─────────────────────────────────────────────────────────────────────────────
// Credentials for background web actions
// ─────────────────────────────────────────────────────────────────────────────

#[derive(Clone)]
struct Creds {
    username: String,
    refresh_token: Option<String>,
    steam_id: u64,
    proxy: Option<String>,
    identity_secret: Option<String>,
    shared_secret: Option<String>,
}

fn creds(id: u64) -> Option<Creds> {
    let settings = crate::data::get_global_settings();
    let arc = find_arc(id)?;
    let account = arc.lock().ok()?;
    Some(Creds {
        username: account.username.clone(),
        refresh_token: account.refresh_token.clone(),
        steam_id: account.steam_id,
        proxy: crate::inventory::pick_effective_proxy(
            account.proxy.as_deref(),
            account.backup_proxy.as_deref(),
            &settings,
        ),
        identity_secret: account.identity_secret.clone(),
        shared_secret: account.shared_secret.clone(),
    })
}

fn spawn<F>(future: F)
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    crate::steam::get_runtime().spawn(future);
}

// ─────────────────────────────────────────────────────────────────────────────
// Inventory / drops reads and refresh triggers
// ─────────────────────────────────────────────────────────────────────────────

pub fn drops(steam_id: u64) -> Value {
    let drops = crate::inventory::get_cached_active_drops(steam_id);
    serde_json::to_value(drops).unwrap_or_else(|_| json!([]))
}

pub fn inventory(steam_id: u64) -> Value {
    let items = crate::inventory::get_cached_detailed_inventory(steam_id);
    json!({ "items": serde_json::to_value(items).unwrap_or_else(|_| json!([])) })
}

pub fn scan_active_drops() {
    for arc in crate::telegram::get_runtime_accounts() {
        let (steam_id, proxy) = {
            let Ok(account) = arc.lock() else {
                continue;
            };
            let settings = crate::data::get_global_settings();
            (
                account.steam_id,
                crate::inventory::pick_effective_proxy(
                    account.proxy.as_deref(),
                    account.backup_proxy.as_deref(),
                    &settings,
                ),
            )
        };
        if steam_id == 0 {
            continue;
        }
        spawn(async move {
            let drops = crate::inventory::fetch_active_drops(steam_id, proxy).await;
            if !drops.is_empty() {
                crate::inventory::set_cached_active_drops(steam_id, drops);
            }
        });
    }
}

pub fn refresh_inventories() {
    for arc in crate::telegram::get_runtime_accounts() {
        let (steam_id, proxy) = {
            let Ok(account) = arc.lock() else {
                continue;
            };
            let settings = crate::data::get_global_settings();
            (
                account.steam_id,
                crate::inventory::pick_effective_proxy(
                    account.proxy.as_deref(),
                    account.backup_proxy.as_deref(),
                    &settings,
                ),
            )
        };
        if steam_id == 0 {
            continue;
        }
        spawn(async move {
            let items = crate::inventory::fetch_detailed_inventory(steam_id, proxy).await;
            crate::inventory::set_cached_detailed_inventory(steam_id, items);
        });
    }
}

pub fn refresh_games(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    if creds.steam_id == 0 {
        return Err("Account has no SteamID yet".to_string());
    }
    spawn(async move {
        let games =
            crate::inventory::fetch_account_owned_games_force(creds.steam_id, creds.proxy).await;
        if !games.is_empty() {
            crate::inventory::store_owned_games_cache(creds.steam_id, games);
        }
    });
    Ok(())
}

pub fn refresh_inventory(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    if creds.steam_id == 0 {
        return Err("Account has no SteamID yet".to_string());
    }
    spawn(async move {
        let items = crate::inventory::fetch_detailed_inventory(creds.steam_id, creds.proxy).await;
        crate::inventory::set_cached_detailed_inventory(creds.steam_id, items);
    });
    Ok(())
}

pub fn refresh_health(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    if creds.steam_id == 0 {
        return Err("Account has no SteamID yet".to_string());
    }
    let api_key = crate::data::get_global_settings().steam_web_api_key;
    std::thread::spawn(move || {
        let result = crate::account_health::check_steam_bans(creds.steam_id, &api_key);
        let (vac, trade) = match result {
            Ok(values) => values,
            Err(error) => {
                crate::logger::log_warn(&format!(
                    "[remote] VAC check failed for {}: {error}",
                    creds.username
                ));
                return;
            }
        };
        let mut config = AppConfig::load();
        if let Some(account) = config
            .accounts
            .iter_mut()
            .find(|account| account.steam_id == creds.steam_id)
        {
            account.vac_banned = vac;
            account.trade_banned = trade;
            account.health_last_checked =
                Some(chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string());
            config.save();
        }
        crate::logger::log_info(&format!(
            "[remote] Health for {}: VAC={vac}, trade ban={trade}",
            creds.username
        ));
    });
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Market / trade / free games / discovery
// ─────────────────────────────────────────────────────────────────────────────

static MARKET_LISTINGS: OnceLock<Mutex<Vec<(String, String, f64, Option<f64>)>>> = OnceLock::new();
static MARKET_MESSAGE: OnceLock<Mutex<Option<String>>> = OnceLock::new();
static MARKET_BUSY: AtomicBool = AtomicBool::new(false);
static TRADE_URL_RESULT: OnceLock<Mutex<Option<(bool, String)>>> = OnceLock::new();
static TRADE_BUSY: AtomicBool = AtomicBool::new(false);

fn market_cell() -> &'static Mutex<Vec<(String, String, f64, Option<f64>)>> {
    MARKET_LISTINGS.get_or_init(|| Mutex::new(Vec::new()))
}

fn market_message_cell() -> &'static Mutex<Option<String>> {
    MARKET_MESSAGE.get_or_init(|| Mutex::new(None))
}

fn trade_url_cell() -> &'static Mutex<Option<(bool, String)>> {
    TRADE_URL_RESULT.get_or_init(|| Mutex::new(None))
}

pub fn load_market(id: u64) {
    let Some(creds) = creds(id) else {
        return;
    };
    MARKET_BUSY.store(true, Ordering::SeqCst);
    if let Ok(mut message) = market_message_cell().lock() {
        *message = None;
    }
    spawn(async move {
        let result =
            crate::inventory::fetch_my_market_listings(creds.refresh_token, creds.proxy).await;
        match result {
            Ok(listings) => {
                let mapped: Vec<_> = listings
                    .into_iter()
                    .map(|listing| {
                        (
                            listing.listing_id,
                            listing.name,
                            listing.listed_price_usd,
                            listing.market_lowest_usd,
                        )
                    })
                    .collect();
                if let Ok(mut cell) = market_cell().lock() {
                    *cell = mapped;
                }
            }
            Err(error) => {
                if let Ok(mut message) = market_message_cell().lock() {
                    *message = Some(error);
                }
            }
        }
        MARKET_BUSY.store(false, Ordering::SeqCst);
    });
}

pub fn market_listings() -> Value {
    let listings = market_cell()
        .lock()
        .map(|cell| cell.clone())
        .unwrap_or_default();
    let items: Vec<Value> = listings
        .into_iter()
        .map(|(listing_id, name, price, lowest)| {
            json!({
                "listing_id": listing_id,
                "name": name,
                "price": price,
                "lowest": lowest,
            })
        })
        .collect();
    let message = market_message_cell()
        .lock()
        .ok()
        .and_then(|cell| cell.clone());
    json!({
        "listings": items,
        "message": message,
        "busy": MARKET_BUSY.load(Ordering::SeqCst),
    })
}

pub fn cancel_listing(id: u64, listing_id: String) {
    let Some(creds) = creds(id) else {
        return;
    };
    spawn(async move {
        if let Err(error) =
            crate::inventory::cancel_market_listing(&listing_id, creds.refresh_token, creds.proxy)
                .await
        {
            crate::logger::log_warn(&format!("[remote] cancel listing failed: {error}"));
        }
    });
}

pub fn request_trade_url(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    let token = creds
        .refresh_token
        .clone()
        .ok_or_else(|| "Account has no Steam session token (QR login required).".to_string())?;
    TRADE_BUSY.store(true, Ordering::SeqCst);
    spawn(async move {
        let result = crate::inventory::fetch_account_trade_url(token, creds.proxy).await;
        let payload = match result {
            Ok(url) => (true, url),
            Err(error) => (false, error),
        };
        if let Ok(mut cell) = trade_url_cell().lock() {
            *cell = Some(payload);
        }
        TRADE_BUSY.store(false, Ordering::SeqCst);
    });
    Ok(())
}

pub fn take_trade_url_result() -> Option<(bool, String)> {
    trade_url_cell()
        .lock()
        .ok()
        .and_then(|mut cell| cell.take())
}

pub fn trade_busy() -> bool {
    TRADE_BUSY.load(Ordering::SeqCst)
}

pub fn accept_gifts(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    let api_key = crate::data::get_global_settings().steam_web_api_key;
    let api_key = if api_key.trim().is_empty() {
        None
    } else {
        Some(api_key)
    };
    spawn(async move {
        match crate::inventory::fetch_and_accept_gift_offers(
            &creds.username,
            creds.refresh_token,
            creds.proxy,
            api_key,
        )
        .await
        {
            Ok((received, accepted)) => crate::logger::log_info(&format!(
                "[remote] Gifts for {}: {received} found, {accepted} accepted",
                creds.username
            )),
            Err(error) => crate::logger::log_warn(&format!(
                "[remote] Gift check failed for {}: {error}",
                creds.username
            )),
        }
    });
    Ok(())
}

pub fn claim_free_games() {
    spawn(async {
        let scan = crate::free_games::find_all_claimable_free_games().await;
        let appids = scan.all_appids();
        if appids.is_empty() {
            crate::logger::log_info("[remote] No claimable free games found.");
            return;
        }
        let claimed = crate::steam::claim_free_games_all_active(appids.clone());
        crate::logger::log_info(&format!(
            "[remote] Free games: {} candidate(s), {claimed} claim request(s) sent",
            appids.len()
        ));
    });
}

pub fn complete_discovery(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    spawn(async move {
        match crate::free_games::complete_discovery_queue(
            &creds.username,
            creds.refresh_token.as_deref(),
            creds.proxy.as_deref(),
        )
        .await
        {
            Ok(count) => crate::logger::log_info(&format!(
                "[remote] Discovery queue completed for {} ({count} items)",
                creds.username
            )),
            Err(error) => crate::logger::log_warn(&format!("[remote] Discovery failed: {error}")),
        }
    });
    Ok(())
}

pub fn sell_duplicates(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    let settings = crate::data::get_global_settings();
    spawn(async move {
        let items = crate::inventory::get_cached_detailed_inventory(creds.steam_id);
        let candidates: Vec<_> = items
            .into_iter()
            .filter(|item| item.tradable && item.app_id == 753)
            .collect();
        if candidates.is_empty() {
            crate::logger::log_info("[remote] No duplicate cards to sell.");
            return;
        }
        let result = crate::inventory::execute_bulk_sell(
            &candidates,
            settings.sell_strategy,
            settings.sell_custom_offset,
            creds.refresh_token,
            creds.steam_id,
            creds.proxy,
            creds.identity_secret,
        )
        .await;
        crate::logger::log_info(&format!(
            "[remote] Duplicate sell: {} sold, {} errors",
            result.total_sold, result.error_count
        ));
    });
    Ok(())
}

pub fn smart_auto_sell(id: u64) -> Result<(), String> {
    let creds = creds(id).ok_or_else(|| "Account not found".to_string())?;
    let settings = crate::data::get_global_settings();
    spawn(async move {
        let result = crate::inventory::run_smart_auto_sell_for_account(
            creds.refresh_token,
            creds.steam_id,
            creds.proxy,
            creds.identity_secret,
            &settings,
        )
        .await;
        crate::logger::log_info(&format!(
            "[remote] Smart auto-sell: {} sold, {} errors",
            result.total_sold, result.error_count
        ));
    });
    Ok(())
}

// ─────────────────────────────────────────────────────────────────────────────
// Misc
// ─────────────────────────────────────────────────────────────────────────────

pub fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| value.as_secs())
        .unwrap_or(0)
}
