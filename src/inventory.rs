use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use serde::{Deserialize, Serialize};
use crate::data::{ActiveDropGame, InventoryItem, PriceHistory, SellStrategy};
use crate::discord::notify_card_drop;
use crate::logger;
use crate::notifications::show_toast;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct AccountInventoryInfo {
    pub steam_id: u64,
    pub total_items: usize,
    pub card_count: usize,
    pub cs2_items: usize,
    pub tf2_items: usize,
    pub estimated_value_str: String,
    pub last_checked: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CardDropEvent {
    pub timestamp: String,
    pub username: String,
    pub game_name: String,
    pub card_name: String,
    pub market_price: String,
}

static CARD_DROPS: OnceLock<Mutex<Vec<CardDropEvent>>> = OnceLock::new();

pub fn record_card_drop(event: CardDropEvent) {
    let drops = CARD_DROPS.get_or_init(|| Mutex::new(Vec::new()));
    if let Ok(mut lock) = drops.lock() {
        lock.push(event.clone());
        if lock.len() > 100 {
            lock.remove(0);
        }
    }

    // Windows toast bildirimi
    show_toast(
        &format!("🃏 Kart Düştü! - {}", event.game_name),
        &format!("Kart: {} | Fiyat: {}", event.card_name, event.market_price),
    );

    // Discord webhook bildirimi
    notify_card_drop(
        &event.username,
        &event.game_name,
        &event.card_name,
        &event.market_price,
    );
}

pub fn get_recent_card_drops() -> Vec<CardDropEvent> {
    let drops = CARD_DROPS.get_or_init(|| Mutex::new(Vec::new()));
    drops.lock().map(|l| l.clone()).unwrap_or_default()
}

/// Kart düşüş geçmişini CSV olarak dışa aktarır
pub fn export_card_drops_csv(path: &std::path::Path) -> Result<(), String> {
    let drops = get_recent_card_drops();
    if drops.is_empty() {
        return Err("Dışa aktarılacak kart düşüş kaydı bulunamadı.".to_string());
    }
    let mut csv = String::from("timestamp,username,game_name,card_name,market_price\n");
    for drop in &drops {
        csv.push_str(&format!(
            "{},{},{},{},{}\n",
            drop.timestamp,
            drop.username,
            drop.game_name,
            drop.card_name,
            drop.market_price
        ));
    }
    std::fs::write(path, csv)
        .map(|_| ())
        .map_err(|e| format!("Kart düşüş CSV dışa aktarma hatası: {}", e))
}

static INVENTORY_CACHE: OnceLock<Mutex<HashMap<u64, AccountInventoryInfo>>> = OnceLock::new();
struct CachedInventory {
    items: Vec<InventoryItem>,
    fetched_at: Instant,
}

static DETAILED_INVENTORY_CACHE: OnceLock<Mutex<HashMap<u64, CachedInventory>>> = OnceLock::new();
static ACTIVE_DROPS_CACHE: OnceLock<Mutex<HashMap<u64, Vec<ActiveDropGame>>>> = OnceLock::new();

fn get_cache() -> &'static Mutex<HashMap<u64, AccountInventoryInfo>> {
    INVENTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn get_account_inventory(steam_id: u64) -> Option<AccountInventoryInfo> {
    get_cache().lock().ok().and_then(|c| c.get(&steam_id).cloned())
}

fn get_detailed_cache() -> &'static Mutex<HashMap<u64, CachedInventory>> {
    DETAILED_INVENTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn get_cached_detailed_inventory(steam_id: u64) -> Vec<InventoryItem> {
    let cache = DETAILED_INVENTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(c) = cache.lock() {
        if let Some(ci) = c.get(&steam_id) {
            // Süresi dolmuşsa bile eskisini döndür (boş görünmemesi için),
            // ancak işlemciye sinyal vermek için yeni veri çekilmeli.
            return ci.items.clone();
        }
    }
    Vec::new()
}

pub fn set_cached_detailed_inventory(steam_id: u64, items: Vec<InventoryItem>) {
    let cache = DETAILED_INVENTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut c) = cache.lock() {
        c.insert(steam_id, CachedInventory { items, fetched_at: Instant::now() });
    }
}

/// Maksimum cache'lenen hesap sayısı (bellek koruması için)
const MAX_CACHED_ACCOUNTS: usize = 50;

/// Cache boyutunu sınırlar: en eski hesapları çıkarır.
pub fn prune_inventory_cache() {
    let cache = DETAILED_INVENTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut c) = cache.lock() {
        if c.len() > MAX_CACHED_ACCOUNTS {
            // En eski fetched_at'ye sahip hesapları çıkar
            let mut entries: Vec<(u64, Instant)> = c.iter()
                .map(|(sid, ci)| (*sid, ci.fetched_at))
                .collect();
            entries.sort_by_key(|(_, t)| *t);
            let to_remove = entries.len().saturating_sub(MAX_CACHED_ACCOUNTS);
            for (sid, _) in entries.iter().take(to_remove) {
                c.remove(sid);
            }
        }
    }
}

/// Cache'i zorla geçersiz kılar (yeni bir şey geldiğinde çağrılmalı)
pub fn invalidate_inventory_cache(steam_id: u64) {
    let cache = DETAILED_INVENTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut c) = cache.lock() {
        c.remove(&steam_id);
    }
}

pub fn get_cached_active_drops(steam_id: u64) -> Vec<ActiveDropGame> {
    let cache = ACTIVE_DROPS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    cache.lock().ok().and_then(|c| c.get(&steam_id).cloned()).unwrap_or_default()
}

pub fn set_cached_active_drops(steam_id: u64, drops: Vec<ActiveDropGame>) {
    let cache = ACTIVE_DROPS_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(mut c) = cache.lock() {
        c.insert(steam_id, drops);
    }
}

/// Shrinks internal caches and trims oversized price history to keep RAM low.
pub fn prune_caches() {
    prune_inventory_cache();
    if let Ok(mut c) = get_live_price_cache().lock() {
        if c.len() > 400 {
            c.clear();
        }
        c.shrink_to_fit();
    }
    if let Ok(mut c) = get_detailed_cache().lock() {
        for v in c.values_mut() {
            v.items.shrink_to_fit();
        }
        c.shrink_to_fit();
    }
    if let Ok(mut c) = get_cache().lock() {
        c.shrink_to_fit();
    }
    if let Some(drops) = CARD_DROPS.get() {
        if let Ok(mut l) = drops.lock() {
            if l.len() > 50 {
                let drain_n = l.len() - 50;
                l.drain(0..drain_n);
            }
            l.shrink_to_fit();
        }
    }
}

/// Calculate seller received price from gross market price
/// Steam fee formula: 5% Steam fee + 10% publisher fee = 15% fee
pub fn calculate_seller_receives(gross: f64) -> f64 {
    if gross <= 0.02 {
        0.01
    } else {
        (gross / 1.15 * 100.0).round() / 100.0
    }
}

/// Helper to build HTTP client with optional proxy
fn build_http_client(proxy_url: Option<String>) -> reqwest::Client {
    let mut builder = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36")
        .timeout(Duration::from_secs(8));

    if let Some(proxy_str) = proxy_url.filter(|p| !p.trim().is_empty()) {
        if let Ok(proxy) = reqwest::Proxy::all(&proxy_str) {
            builder = builder.proxy(proxy);
        }
    }

    builder.build().unwrap_or_default()
}

/// Scans the Steam Badges page of the user to find all games with active card drops remaining
pub async fn fetch_active_drops(steam_id: u64, proxy_url: Option<String>) -> Vec<ActiveDropGame> {
    if steam_id == 0 {
        return Vec::new();
    }

    let client = build_http_client(proxy_url.clone());
    let direct_client = build_http_client(None);
    let badges_url = format!("https://steamcommunity.com/profiles/{}/badges/?l=english", steam_id);
    let referer = format!("https://steamcommunity.com/profiles/{}/", steam_id);

    let req1 = client.get(&badges_url).header("Referer", &referer);
    let req2 = direct_client.get(&badges_url).header("Referer", &referer);

    let resp_res = if proxy_url.is_some() {
        match req1.send().await {
            Ok(r) => Ok(r),
            Err(e) => {
                logger::log_warn(&format!("Proxy failed for badges ({}), falling back to direct connection", e));
                req2.send().await
            }
        }
    } else {
        req2.send().await
    };

    let mut result_drops = Vec::new();

    if let Ok(resp) = resp_res {
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                let rows: Vec<&str> = html.split("class=\"badge_row ").collect();
                for r in rows.iter().skip(1) {
                    let app_id = if let Some(idx) = r.find("/gamecards/") {
                        let sub = &r[idx + 11..];
                        if let Some(end_idx) = sub.find('/') {
                            sub[..end_idx].parse::<u32>().unwrap_or(0)
                        } else {
                            0
                        }
                    } else {
                        0
                    };

                    if app_id == 0 {
                        continue;
                    }

                    // Extract game name
                    let name = if let Some(title_idx) = r.find("badge_title") {
                        let sub = &r[title_idx..];
                        if let Some(start) = sub.find('>') {
                            let inner = &sub[start + 1..];
                            if let Some(end) = inner.find('<') {
                                inner[..end].trim().to_string()
                            } else {
                                format!("AppID {}", app_id)
                            }
                        } else {
                            format!("AppID {}", app_id)
                        }
                    } else {
                        format!("AppID {}", app_id)
                    };

                    // Extract remaining cards
                    let mut remaining: u32 = 0;
                    let patterns = [
                        "card drops remaining",
                        "card drop remaining",
                        "drops remaining",
                        "kart düşürme hakkınız kaldı",
                        "kart kaldı",
                    ];
                    for pat in &patterns {
                        if let Some(pos) = r.find(pat) {
                            let before = &r[..pos];
                            if let Some(span_start) = before.rfind('>') {
                                let num_str = before[span_start + 1..].trim();
                                if let Ok(n) = num_str.parse::<u32>() {
                                    remaining = n;
                                    break;
                                }
                            }
                        }
                    }

                    if remaining > 0 {
                        result_drops.push(ActiveDropGame {
                            app_id,
                            name: clean_html_entities(&name),
                            remaining_cards: remaining,
                            cards_dropped: 0,
                        });
                    }
                }
            }
        }
    }

    // Sort by remaining cards descending
    result_drops.sort_by(|a, b| b.remaining_cards.cmp(&a.remaining_cards));
    logger::log_info(&format!("Active drops scan for {}: found {} games with card drops", steam_id, result_drops.len()));
    set_cached_active_drops(steam_id, result_drops.clone());
    result_drops
}

fn clean_html_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Fetch complete inventory items for cards (753), CS2 (730), TF2 (440)
/// Includes proxy failover and rate-limit mitigation
pub async fn fetch_detailed_inventory(steam_id: u64, proxy_url: Option<String>) -> Vec<InventoryItem> {
    if steam_id == 0 {
        return Vec::new();
    }

    let client = build_http_client(proxy_url.clone());
    let direct_client = build_http_client(None);
    let mut items = Vec::new();
    let referer = format!("https://steamcommunity.com/profiles/{}/inventory", steam_id);

    // Contexts to fetch: 753/6 (Cards/Steam items), 730/2 (CS2), 440/2 (TF2)
    let endpoints = [
        (753, 6, "Steam Cards & Community"),
        (730, 2, "Counter-Strike 2"),
        (440, 2, "Team Fortress 2"),
    ];

    for (app_id, context_id, label) in endpoints {
        let mut start_asset_id: Option<String> = None;
        for _page in 0..15 {
            let url = if let Some(ref start_id) = start_asset_id {
                format!(
                    "https://steamcommunity.com/inventory/{}/{}/{}?l=english&count=500&start_assetid={}",
                    steam_id, app_id, context_id, start_id
                )
            } else {
                format!(
                    "https://steamcommunity.com/inventory/{}/{}/{}?l=english&count=500",
                    steam_id, app_id, context_id
                )
            };

            let req1 = client
                .get(&url)
                .header("Referer", &referer)
                .header("Accept", "application/json, text/javascript, */*; q=0.01");
            let req2 = direct_client
                .get(&url)
                .header("Referer", &referer)
                .header("Accept", "application/json, text/javascript, */*; q=0.01");

            let resp_res = if proxy_url.is_some() {
                match req1.send().await {
                    Ok(r) => Ok(r),
                    Err(e) => {
                        logger::log_warn(&format!("Proxy failed for {} inventory: {}, falling back to direct", label, e));
                        req2.send().await
                    }
                }
            } else {
                req2.send().await
            };

            let mut has_more = false;
            if let Ok(resp) = resp_res {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        parse_inventory_json(&json, &mut items, app_id);
                        let more = json.get("more_items").and_then(|m| m.as_i64()).unwrap_or(0) == 1
                            || json.get("more_items").and_then(|m| m.as_bool()).unwrap_or(false);
                        if more {
                            if let Some(last) = json.get("last_assetid").and_then(|v| v.as_str()) {
                                if !last.is_empty() && start_asset_id.as_deref() != Some(last) {
                                    start_asset_id = Some(last.to_string());
                                    has_more = true;
                                }
                            }
                        }
                    }
                } else {
                    logger::log_warn(&format!("Steam inventory API returned HTTP {} for {}", resp.status(), label));
                }
            }

            if !has_more {
                break;
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }

        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    logger::log_success(&format!("Successfully loaded {} inventory items for SteamID {}", items.len(), steam_id));
    set_cached_detailed_inventory(steam_id, items.clone());

    // Spawn background task to fetch live Steam Community Market prices for all unique items
    let needed: Vec<(u32, String)> = items
        .iter()
        .filter(|i| i.marketable && !i.market_hash_name.is_empty())
        .map(|i| (i.app_id, i.market_hash_name.clone()))
        .collect::<std::collections::HashSet<_>>()
        .into_iter()
        .collect();

    if !needed.is_empty() {
        let sid = steam_id;
        let p_url = proxy_url.clone();
        tokio::spawn(async move {
            update_inventory_market_prices(sid, needed, p_url).await;
        });
    }

    items
}

fn parse_inventory_json(json: &serde_json::Value, items: &mut Vec<InventoryItem>, default_app_id: u32) {
    let assets = match json.get("assets").and_then(|a| a.as_array()) {
        Some(a) => a,
        None => return,
    };
    let descriptions = match json.get("descriptions").and_then(|d| d.as_array()) {
        Some(d) => d,
        None => return,
    };

    for asset in assets {
        let classid = asset.get("classid").and_then(|c| c.as_str()).unwrap_or("");
        let assetid = asset.get("assetid").and_then(|a| a.as_str()).unwrap_or("");
        let instanceid = asset.get("instanceid").and_then(|i| i.as_str()).unwrap_or("0");
        let amount = asset.get("amount").and_then(|a| a.as_str()).and_then(|a| a.parse::<u32>().ok()).unwrap_or(1);

        let desc_opt = descriptions
            .iter()
            .find(|d| {
                d.get("classid").and_then(|c| c.as_str()) == Some(classid)
                    && d.get("instanceid").and_then(|i| i.as_str()).unwrap_or("0") == instanceid
            })
            .or_else(|| {
                descriptions
                    .iter()
                    .find(|d| d.get("classid").and_then(|c| c.as_str()) == Some(classid))
            });

        if let Some(desc) = desc_opt {
            let name = desc.get("name").and_then(|n| n.as_str()).unwrap_or("Unknown").to_string();
            let market_hash_name = desc.get("market_hash_name").and_then(|n| n.as_str()).unwrap_or(&name).to_string();
            let icon_url_suffix = desc.get("icon_url").and_then(|u| u.as_str()).unwrap_or("");
            let icon_url = if icon_url_suffix.is_empty() {
                String::new()
            } else {
                format!("https://community.akamai.steamstatic.com/economy/image/{}", icon_url_suffix)
            };

            let marketable = desc.get("marketable").and_then(|m| m.as_i64()).unwrap_or(0) == 1;
            let tradable = desc.get("tradable").and_then(|t| t.as_i64()).unwrap_or(0) == 1;

            // Extract tags for game name, item type, and rarity
            let mut game_name = String::new();
            let mut item_type = "Item".to_string();
            let mut rarity_name = String::new();

            if let Some(tags) = desc.get("tags").and_then(|t| t.as_array()) {
                for tag in tags {
                    let cat = tag.get("category").and_then(|c| c.as_str()).unwrap_or("");
                    let loc_name = tag.get("localized_tag_name").and_then(|l| l.as_str()).unwrap_or("");
                    if cat == "Game" || cat == "game" {
                        game_name = loc_name.to_string();
                    } else if cat == "item_class" || cat == "Type" || cat == "cardborder" {
                        item_type = loc_name.to_string();
                    } else if cat == "Rarity" || cat == "rarity" {
                        rarity_name = loc_name.to_string();
                    }
                }
            }

            if game_name.is_empty() {
                game_name = match default_app_id {
                    730 => "Counter-Strike 2".to_string(),
                    440 => "Team Fortress 2".to_string(),
                    _ => "Steam".to_string(),
                };
            }

            // Check live price cache first, or assign realistic rarity/type estimate
            let (base_price, seller_receives) = if let Some((p, r)) = get_cached_item_price(default_app_id, &market_hash_name) {
                (p, r)
            } else {
                let name_lower = name.to_lowercase();
                let type_lower = item_type.to_lowercase();
                let rarity_lower = rarity_name.to_lowercase();
                let estimated = if name_lower.contains("knife") || name_lower.contains("karambit") || name_lower.contains("bayonet") || name_lower.contains("gloves") {
                    85.00
                } else if type_lower.contains("graffiti") || name_lower.contains("sealed graffiti") {
                    0.04
                } else if name_lower.contains("glitter") || name_lower.contains("holo") || name_lower.contains("foil") || name_lower.contains("gold") {
                    0.45
                } else if type_lower.contains("sticker") || type_lower.contains("çıkartma") {
                    0.10
                } else if type_lower.contains("case") || type_lower.contains("kasa") || type_lower.contains("container") {
                    0.65
                } else if type_lower.contains("parlak") || type_lower.contains("foil") {
                    0.30
                } else if type_lower.contains("kart") || type_lower.contains("card") {
                    0.06
                } else if default_app_id == 730 {
                    if rarity_lower.contains("covert") || name_lower.contains("covert") {
                        10.00
                    } else if rarity_lower.contains("classified") || name_lower.contains("classified") {
                        3.20
                    } else if rarity_lower.contains("restricted") || name_lower.contains("restricted") {
                        0.95
                    } else if rarity_lower.contains("mil-spec") || rarity_lower.contains("high grade") {
                        0.18
                    } else if rarity_lower.contains("industrial") {
                        0.07
                    } else if rarity_lower.contains("consumer") || rarity_lower.contains("base grade") {
                        0.04
                    } else {
                        0.08
                    }
                } else {
                    0.05
                };
                (estimated, calculate_seller_receives(estimated))
            };

            items.push(InventoryItem {
                asset_id: assetid.to_string(),
                class_id: classid.to_string(),
                instance_id: instanceid.to_string(),
                name,
                market_hash_name,
                icon_url,
                item_type,
                game_name,
                app_id: default_app_id,
                amount,
                marketable,
                tradable,
                market_price: Some(base_price),
                user_receives: Some(seller_receives),
            });
        }
    }
}

static LIVE_PRICE_CACHE: OnceLock<Mutex<HashMap<(u32, String), (f64, f64)>>> = OnceLock::new();

/// Fiyat geçmişi önbelleği: market_hash_name -> PriceHistory
static PRICE_HISTORY_CACHE: OnceLock<Mutex<HashMap<String, PriceHistory>>> = OnceLock::new();

fn get_live_price_cache() -> &'static Mutex<HashMap<(u32, String), (f64, f64)>> {
    LIVE_PRICE_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn get_price_history_cache() -> &'static Mutex<HashMap<String, PriceHistory>> {
    PRICE_HISTORY_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

/// Kaydedilmiş fiyat geçmişini döndürür
pub fn get_price_history(market_hash_name: &str) -> Option<PriceHistory> {
    if let Ok(c) = get_price_history_cache().lock() {
        c.get(market_hash_name).cloned()
    } else {
        None
    }
}

/// Yeni fiyatı kaydeder (değiştiyse)
pub fn record_price(market_hash_name: &str, price: f64) {
    let timestamp = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    if let Ok(mut c) = get_price_history_cache().lock() {
        let entry = c.entry(market_hash_name.to_string()).or_insert_with(PriceHistory::new);
        // Son fiyattan farklıysa kaydet
        if let Some(last) = entry.entries.last() {
            if (last.price - price).abs() < 0.001 {
                return;
            }
        }
        entry.add(timestamp, price);
    }
}

pub fn get_cached_item_price(app_id: u32, market_hash_name: &str) -> Option<(f64, f64)> {
    if let Ok(c) = get_live_price_cache().lock() {
        if let Some(price) = c.get(&(app_id, market_hash_name.to_string())) {
            return Some(*price);
        }
    }
    None
}

pub fn set_cached_item_price(app_id: u32, market_hash_name: &str, price: (f64, f64)) {
    if let Ok(mut c) = get_live_price_cache().lock() {
        c.insert((app_id, market_hash_name.to_string()), price);
    }
}

fn parse_usd_price(raw: &str) -> Option<f64> {
    let cleaned: String = raw
        .replace('$', "")
        .replace(',', ".")
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    cleaned.parse::<f64>().ok().filter(|&p| p > 0.0)
}

/// Fetch real-time market price for a single item by market_hash_name
pub async fn fetch_market_price(market_hash_name: &str, app_id: u32, proxy_url: Option<String>) -> Option<(f64, f64)> {
    if let Some(cached) = get_cached_item_price(app_id, market_hash_name) {
        return Some(cached);
    }

    let client = build_http_client(proxy_url);
    let url = format!(
        "https://steamcommunity.com/market/priceoverview/?country=US&currency=1&appid={}&market_hash_name={}",
        app_id,
        crate::data::urlencoding_encode(market_hash_name)
    );

    for attempt in 0..2 {
        let req = client
            .get(&url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
            .header("Accept", "application/json, text/javascript, */*; q=0.01")
            .header("Referer", "https://steamcommunity.com/market/");

        if let Ok(resp) = req.send().await {
            if resp.status().as_u16() == 429 && attempt == 0 {
                tokio::time::sleep(Duration::from_millis(2500)).await;
                continue;
            }
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if json.get("success").and_then(|s| s.as_bool()).unwrap_or(false) {
                        let lowest = json.get("lowest_price").and_then(|p| p.as_str()).and_then(parse_usd_price);
                        let median = json.get("median_price").and_then(|p| p.as_str()).and_then(parse_usd_price);
                        // Protect against outlier lowest_price spikes (e.g. $12.00 on $0.04 graffiti)
                        let price_opt = match (lowest, median) {
                            (Some(l), Some(m)) if l > m * 2.5 => Some(m),
                            (Some(l), _) => Some(l),
                            (None, Some(m)) => Some(m),
                            (None, None) => None,
                        };
                        if let Some(price) = price_opt {
                            let receives = calculate_seller_receives(price);
                            set_cached_item_price(app_id, market_hash_name, (price, receives));
                            record_price(market_hash_name, price);
                            return Some((price, receives));
                        }
                    }
                }
            }
        }
        break;
    }
    None
}

/// Background updater for inventory items market prices
pub async fn update_inventory_market_prices(
    steam_id: u64,
    needed: Vec<(u32, String)>,
    proxy_url: Option<String>,
) {
    let mut updated_any = false;
    for (app_id, market_hash_name) in needed {
        if let Some((price, receives)) = fetch_market_price(&market_hash_name, app_id, proxy_url.clone()).await {
            if let Ok(mut cache) = get_detailed_cache().lock() {
                if let Some(items) = cache.get_mut(&steam_id) {
                    for it in items.items.iter_mut() {
                        if it.app_id == app_id && it.market_hash_name == market_hash_name {
                            it.market_price = Some(price);
                            it.user_receives = Some(receives);
                            updated_any = true;
                        }
                    }
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(450)).await;
    }
    if updated_any {
        logger::log_info(&format!("✓ Updated real-time Steam Community Market prices for SteamID {}", steam_id));
    }
}

/// Bulk sell result
#[derive(Debug, Clone)]
pub struct BulkSellResult {
    pub total_sold: usize,
    pub total_gross: f64,
    pub total_net: f64,
    pub requires_mobile_confirmation: bool,
    pub mobile_confirmation_count: usize,
    pub error_count: usize,
    pub error_message: Option<String>,
    pub sold_asset_ids: Vec<String>,
}

/// Obtain Steam web session cookies (`sessionid` and `steamLoginSecure`) from a refresh token
pub async fn get_steam_web_session(
    refresh_token: &str,
    proxy_url: Option<&str>,
) -> Result<(String, String), String> {
    let client = if let Some(proxy_str) = proxy_url.filter(|p| !p.trim().is_empty()) {
        if let Ok(proxy) = reqwest::Proxy::all(proxy_str) {
            reqwest::Client::builder()
                .proxy(proxy)
                .timeout(Duration::from_secs(12))
                .build()
                .unwrap_or_default()
        } else {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(12))
                .build()
                .unwrap_or_default()
        }
    } else {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(12))
            .build()
            .unwrap_or_default()
    };

    let session_id = format!(
        "{:016x}{:08x}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        std::process::id()
    );

    let finalize_url = "https://login.steampowered.com/jwt/finalizelogin";
    let body_str = format!(
        "nonce={}&sessionid={}&redir={}",
        crate::data::urlencoding_encode(refresh_token),
        crate::data::urlencoding_encode(&session_id),
        crate::data::urlencoding_encode("https://steamcommunity.com/login/home/?goto=")
    );

    let resp = client
        .post(finalize_url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")
        .body(body_str)
        .send()
        .await
        .map_err(|e| format!("Failed to connect to Steam login: {}", e))?;

    let json: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| format!("Invalid JSON from Steam login: {}", e))?;

    let steam_id = json
        .get("steamID")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "Steam login returned no steamID".to_string())?;

    let transfers = json
        .get("transfer_info")
        .and_then(|v| v.as_array())
        .ok_or_else(|| "Steam login returned no transfer_info".to_string())?;

    let mut community_transfer = None;
    for t in transfers {
        if let Some(url) = t.get("url").and_then(|u| u.as_str()) {
            if url.contains("steamcommunity.com") {
                community_transfer = Some(t);
                break;
            }
        }
    }

    let transfer = community_transfer.ok_or_else(|| "No steamcommunity transfer URL found".to_string())?;
    let set_url = transfer.get("url").and_then(|u| u.as_str()).unwrap_or("");
    let params_obj = transfer
        .get("params")
        .and_then(|p| p.as_object())
        .ok_or_else(|| "Missing transfer params".to_string())?;

    let mut set_pairs = Vec::new();
    set_pairs.push(format!("steamID={}", crate::data::urlencoding_encode(steam_id)));
    for (k, v) in params_obj {
        if let Some(s) = v.as_str() {
            set_pairs.push(format!("{}={}", crate::data::urlencoding_encode(k), crate::data::urlencoding_encode(s)));
        }
    }
    let set_body = set_pairs.join("&");

    let set_resp = client
        .post(set_url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")
        .body(set_body)
        .send()
        .await
        .map_err(|e| format!("Failed to set token for steamcommunity: {}", e))?;

    let mut steam_login_secure = None;
    let mut final_session_id = session_id;
    for cookie_header in set_resp.headers().get_all(reqwest::header::SET_COOKIE) {
        if let Ok(cookie_str) = cookie_header.to_str() {
            if let Some(val) = cookie_str.split(';').next() {
                if let Some(token_val) = val.strip_prefix("steamLoginSecure=") {
                    steam_login_secure = Some(token_val.to_string());
                } else if let Some(sid_val) = val.strip_prefix("sessionid=") {
                    if !sid_val.trim().is_empty() {
                        final_session_id = sid_val.trim().to_string();
                    }
                }
            }
        }
    }

    let login_secure = steam_login_secure.ok_or_else(|| "steamLoginSecure cookie not received from Steam".to_string())?;
    Ok((final_session_id, login_secure))
}

/// Execute bulk sell operation with strategy and real Steam Market listing
pub async fn execute_bulk_sell(
    items: &[InventoryItem],
    strategy: SellStrategy,
    custom_offset: f64,
    refresh_token: Option<String>,
    steam_id: u64,
    proxy_url: Option<String>,
    identity_secret: Option<String>,
) -> BulkSellResult {
    let mut total_sold = 0;
    let mut total_gross = 0.0;
    let mut total_net = 0.0;
    let mut mobile_confirmation_count = 0;
    let mut error_count = 0;
    let mut last_error = None;
    let mut sold_asset_ids = Vec::new();

    let token = match refresh_token.filter(|t| !t.trim().is_empty()) {
        Some(t) => t,
        None => {
            return BulkSellResult {
                total_sold: 0,
                total_gross: 0.0,
                total_net: 0.0,
                requires_mobile_confirmation: false,
                mobile_confirmation_count: 0,
                error_count: items.len(),
                error_message: Some("No Steam session token. Please log in with QR code in Accounts tab to enable Market selling.".to_string()),
                sold_asset_ids: Vec::new(),
            };
        }
    };

    // Obtain real session cookies
    let (session_id, steam_login_secure) = match get_steam_web_session(&token, proxy_url.as_deref()).await {
        Ok(s) => s,
        Err(e) => {
            logger::log_error(&format!("Steam Market Web Auth failed: {}", e));
            return BulkSellResult {
                total_sold: 0,
                total_gross: 0.0,
                total_net: 0.0,
                requires_mobile_confirmation: false,
                mobile_confirmation_count: 0,
                error_count: items.len(),
                error_message: Some(format!("Steam Web Login failed: {}. Please re-authenticate via QR code.", e)),
                sold_asset_ids: Vec::new(),
            };
        }
    };

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default();

    for item in items {
        if !item.marketable {
            continue;
        }

        let base_price = item.market_price.unwrap_or(0.05);
        let gross = strategy.compute_price(base_price, custom_offset);
        let net = calculate_seller_receives(gross);
        let seller_cents = ((net * 100.0).round().max(1.0)) as u64;

        let context_id = if item.app_id == 753 { "6" } else { "2" };
        let app_id_str = item.app_id.to_string();
        let seller_cents_str = seller_cents.to_string();

        let form_body = format!(
            "sessionid={}&appid={}&contextid={}&assetid={}&amount=1&price={}",
            crate::data::urlencoding_encode(&session_id),
            crate::data::urlencoding_encode(&app_id_str),
            crate::data::urlencoding_encode(context_id),
            crate::data::urlencoding_encode(&item.asset_id),
            crate::data::urlencoding_encode(&seller_cents_str),
        );

        let sell_url = "https://steamcommunity.com/market/sellitem/";
        let referer_url = format!("https://steamcommunity.com/profiles/{}/inventory/", steam_id);
        let cookie_header = format!("sessionid={}; steamLoginSecure={};", session_id, steam_login_secure);

        let resp_res = client
            .post(sell_url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36")
            .header("Referer", &referer_url)
            .header("Origin", "https://steamcommunity.com")
            .header("Cookie", &cookie_header)
            .header("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")
            .body(form_body)
            .send()
            .await;

        match resp_res {
            Ok(resp) => {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    let is_success = json.get("success").and_then(|v| v.as_bool()).unwrap_or(false);
                    if is_success {
                        let requires_conf = json.get("requires_confirmation").and_then(|v| v.as_i64()).unwrap_or(0) == 1
                            || json.get("needs_mobile_confirmation").and_then(|v| v.as_bool()).unwrap_or(false);

                        if requires_conf {
                            mobile_confirmation_count += 1;
                        }

                        total_sold += 1;
                        total_gross += gross;
                        total_net += net;
                        sold_asset_ids.push(item.asset_id.clone());

                        logger::log_success(&format!(
                            "🛒 [Market Listing] Listed '{}' at ${:.2} (Seller: ${:.2}){}",
                            item.name, gross, net,
                            if requires_conf { " [Mobile Confirmation Required]" } else { "" }
                        ));
                    } else {
                        error_count += 1;
                        let msg = json.get("message").and_then(|m| m.as_str()).unwrap_or("Listing rejected by Steam");
                        last_error = Some(msg.to_string());
                        logger::log_error(&format!("Market Listing Failed for '{}': {}", item.name, msg));
                    }
                } else {
                    error_count += 1;
                    last_error = Some("Invalid response from Steam Community Market".to_string());
                }
            }
            Err(e) => {
                error_count += 1;
                last_error = Some(format!("Network request failed: {}", e));
            }
        }

        // Safe delay between market listings to prevent Steam 429
        tokio::time::sleep(Duration::from_millis(350)).await;
    }

    let mut final_mobile_conf_count: usize = mobile_confirmation_count;
    if mobile_confirmation_count > 0 {
        if let Some(ref id_sec) = identity_secret.as_deref().filter(|s| !s.trim().is_empty()) {
            let sid = if steam_id != 0 {
                steam_id
            } else {
                extract_steam_id_from_cookie(&steam_login_secure).unwrap_or(0)
            };
            if sid != 0 {
                match confirm_mobile_confirmations(
                    &session_id,
                    &steam_login_secure,
                    sid,
                    id_sec,
                    None,
                    proxy_url.as_deref(),
                )
                .await
                {
                    Ok(confirmed) if confirmed > 0 => {
                        final_mobile_conf_count = final_mobile_conf_count.saturating_sub(confirmed);
                        logger::log_success(&format!(
                            "📱 [Market Auto-Confirm] Confirmed {} listing(s) via identity_secret!",
                            confirmed
                        ));
                    }
                    Ok(_) => {}
                    Err(e) => {
                        logger::log_warn(&format!("⚠️ [Market Auto-Confirm] {}", e));
                    }
                }
            }
        }
    }

    BulkSellResult {
        total_sold,
        total_gross,
        total_net,
        requires_mobile_confirmation: final_mobile_conf_count > 0,
        mobile_confirmation_count: final_mobile_conf_count,
        error_count,
        error_message: last_error,
        sold_asset_ids,
    }
}

pub async fn check_inventory_tracker(
    username: String,
    steam_id: u64,
    proxy_url: Option<String>,
) -> Option<AccountInventoryInfo> {
    if steam_id == 0 {
        return None;
    }

    let client = build_http_client(proxy_url);

    // 1. Steam Topluluk Envanteri (753/6 - Kartlar, Rozetler)
    let steam_cards_url = format!("https://steamcommunity.com/inventory/{}/753/6?l=english&count=500", steam_id);
    let mut card_count = 0;
    if let Ok(resp) = client.get(&steam_cards_url).send().await {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
                card_count = assets.len();
            }
        }
    }

    // 2. CS2 Envanteri (730/2)
    let cs2_url = format!("https://steamcommunity.com/inventory/{}/730/2?l=english&count=500", steam_id);
    let mut cs2_count = 0;
    if let Ok(resp) = client.get(&cs2_url).send().await {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
                cs2_count = assets.len();
            }
        }
    }

    // 3. TF2 Envanteri (440/2)
    let tf2_url = format!("https://steamcommunity.com/inventory/{}/440/2?l=english&count=500", steam_id);
    let mut tf2_count = 0;
    if let Ok(resp) = client.get(&tf2_url).send().await {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            if let Some(assets) = json.get("assets").and_then(|a| a.as_array()) {
                tf2_count = assets.len();
            }
        }
    }

    let total = card_count + cs2_count + tf2_count;
    let now_str = chrono::Local::now().format("%H:%M:%S").to_string();

    let old_info = get_account_inventory(steam_id);
    if let Some(ref prev) = old_info {
        let global_settings = crate::data::get_global_settings();
        if prev.card_count > 0 && card_count > prev.card_count {
            let diff = card_count - prev.card_count;
            logger::log_success(&format!(
                "🃏 [CARD DROP] [{}] +{} new trading card(s) dropped! Total: {} cards",
                username, diff, card_count
            ));
            if global_settings.telegram_notify_cards {
                crate::telegram::send_telegram_alert(&format!(
                    "🃏 *[Trading Card Dropped!]* [{}]\n+{} new card(s) added to inventory! Total cards: {}",
                    username, diff, card_count
                ));
            }
        }
        let has_new_items = total > prev.total_items;
        let has_new_cards = card_count > prev.card_count;
        if (global_settings.auto_send_all_items_to_main && has_new_items)
            || (global_settings.auto_send_drops_to_main && has_new_cards)
        {
            let all_items = global_settings.auto_send_all_items_to_main;
            let user_c = username.clone();
            tokio::spawn(async move {
                trigger_auto_send_to_main(steam_id, user_c, all_items).await;
            });
        }
    }

    let info = AccountInventoryInfo {
        steam_id,
        total_items: total,
        card_count,
        cs2_items: cs2_count,
        tf2_items: tf2_count,
        estimated_value_str: format!("{} items", total),
        last_checked: now_str,
    };

    if let Ok(mut c) = get_cache().lock() {
        c.insert(steam_id, info.clone());
    }

    Some(info)
}

static AUTO_SEND_COOLDOWN: OnceLock<Mutex<HashMap<u64, std::time::Instant>>> = OnceLock::new();

/// Sends newly arrived tradable items (cards only or all items) from an alt account
/// to the configured Target Main Account, debounced per account to batch simultaneous drops.
pub async fn trigger_auto_send_to_main(my_steam_id: u64, username: String, all_items: bool) {
    let global_settings = crate::data::get_global_settings();
    if my_steam_id == 0
        || global_settings.auto_send_main_steam_id == 0
        || my_steam_id == global_settings.auto_send_main_steam_id
    {
        return;
    }

    {
        let map = AUTO_SEND_COOLDOWN.get_or_init(|| Mutex::new(HashMap::new()));
        if let Ok(mut guard) = map.lock() {
            let now = std::time::Instant::now();
            if let Some(last) = guard.get(&my_steam_id) {
                if now.duration_since(*last) < Duration::from_secs(45) {
                    return;
                }
            }
            guard.insert(my_steam_id, now);
        }
    }

    let mut source_tok: Option<String> = None;
    let mut source_proxy: Option<String> = None;
    let mut source_id_secret: Option<String> = None;
    for arc in crate::telegram::get_runtime_accounts() {
        if let Ok(a) = arc.lock() {
            if a.steam_id == my_steam_id || a.username == username {
                source_tok = a.refresh_token.clone();
                source_proxy = a.proxy.clone();
                source_id_secret = a.identity_secret.clone();
                break;
            }
        }
    }

    if source_tok.as_deref().map(|t| t.trim().is_empty()).unwrap_or(true) {
        return;
    }

    let target_sid = global_settings.auto_send_main_steam_id;
    let trade_url = if global_settings.auto_send_main_trade_url.trim().is_empty() {
        None
    } else {
        Some(global_settings.auto_send_main_trade_url.trim().to_string())
    };

    let inv = fetch_detailed_inventory(my_steam_id, source_proxy.clone()).await;
    let items_to_send: Vec<_> = inv
        .into_iter()
        .filter(|it| it.tradable && (all_items || it.app_id == 753))
        .collect();

    if items_to_send.is_empty() {
        return;
    }

    let label = if all_items { "Auto-Send Items" } else { "Auto-Send Cards" };
    let res = execute_consolidate_trade(
        username,
        format!("Main ({})", target_sid),
        target_sid,
        trade_url,
        items_to_send,
        source_tok,
        source_proxy,
        source_id_secret,
    )
    .await;
    if matches!(res.status, TradeOfferStatus::Error) {
        logger::log_warn(&format!("📦 [{}] {}", label, res.message));
    } else {
        invalidate_inventory_cache(my_steam_id);
    }
}

/// Asynchronously fetch Steam profile avatar URL (supporting static and animated avatars / GIF)
pub async fn fetch_account_avatar(steam_id: u64, proxy_url: Option<String>) -> Option<String> {
    if steam_id == 0 {
        return None;
    }
    let account_id = (steam_id & 0xFFFFFFFF) as u32;
    let url = format!("https://steamcommunity.com/miniprofile/{}/json", account_id);

    let client = if let Some(proxy_str) = proxy_url.filter(|p| !p.trim().is_empty()) {
        if let Ok(proxy) = reqwest::Proxy::all(proxy_str) {
            reqwest::Client::builder()
                .proxy(proxy)
                .timeout(Duration::from_secs(8))
                .build()
                .unwrap_or_default()
        } else {
            reqwest::Client::builder()
                .timeout(Duration::from_secs(8))
                .build()
                .unwrap_or_default()
        }
    } else {
        reqwest::Client::builder()
            .timeout(Duration::from_secs(8))
            .build()
            .unwrap_or_default()
    };

    if let Ok(resp) = client
        .get(&url)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36",
        )
        .header("Referer", "https://steamcommunity.com/")
        .send()
        .await
    {
        if let Ok(json) = resp.json::<serde_json::Value>().await {
            // Check animated avatar first if available
            if let Some(anim) = json.get("animated_avatar").and_then(|v| v.as_str()) {
                if !anim.is_empty() {
                    return Some(anim.to_string());
                }
            }
            if let Some(av) = json.get("avatar_url").and_then(|v| v.as_str()) {
                if !av.is_empty() {
                    return Some(av.to_string());
                }
            }
        }
    }
    None
}

static OWNED_GAMES_CACHE: OnceLock<Mutex<HashMap<u64, Vec<crate::data::GameEntry>>>> = OnceLock::new();

fn get_owned_games_cache() -> &'static Mutex<HashMap<u64, Vec<crate::data::GameEntry>>> {
    OWNED_GAMES_CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

pub fn store_owned_games_cache(steam_id: u64, games: Vec<crate::data::GameEntry>) {
    if let Ok(mut c) = get_owned_games_cache().lock() {
        c.insert(steam_id, games);
    }
}

pub fn get_cached_owned_games(steam_id: u64) -> Vec<crate::data::GameEntry> {
    if let Ok(c) = get_owned_games_cache().lock() {
        if let Some(games) = c.get(&steam_id) {
            return games.clone();
        }
    }
    Vec::new()
}

/// Asynchronously fetch games owned by the account
pub async fn fetch_account_owned_games_force(
    steam_id: u64,
    proxy_url: Option<String>,
) -> Vec<crate::data::GameEntry> {
    fetch_account_owned_games_internal(steam_id, proxy_url, true).await
}

pub async fn fetch_account_owned_games(
    steam_id: u64,
    proxy_url: Option<String>,
) -> Vec<crate::data::GameEntry> {
    fetch_account_owned_games_internal(steam_id, proxy_url, false).await
}

async fn fetch_account_owned_games_internal(
    steam_id: u64,
    proxy_url: Option<String>,
    force: bool,
) -> Vec<crate::data::GameEntry> {
    if steam_id == 0 {
        return Vec::new();
    }

    if !force {
        let cached = get_cached_owned_games(steam_id);
        if !cached.is_empty() {
            return cached;
        }
    }

    let mut games_map: HashMap<u32, String> = HashMap::new();

    // 1. Check runtime accounts
    let container = crate::telegram::get_runtime_accounts();
    for arc in container {
        if let Ok(a) = arc.lock() {
            if (a.steam_id == steam_id || a.steam_id == 0) && !a.owned_games.is_empty() {
                for g in &a.owned_games {
                    games_map.insert(g.app_id, g.name.clone());
                }
            }
        }
    }

    // 2. Fetch badges pages (p=1 to 4)
    let client = build_http_client(proxy_url.clone());
    for page in 1..=4 {
        let url = format!("https://steamcommunity.com/profiles/{}/badges/?p={}", steam_id, page);
        if let Ok(resp) = client.get(&url)
            .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/122.0.0.0 Safari/537.36")
            .send()
            .await 
        {
            if let Ok(html) = resp.text().await {
                let rows: Vec<&str> = html.split("badge_row ").collect();
                if rows.len() <= 1 {
                    break;
                }
                let mut found_page = false;
                for r in &rows[1..] {
                    if let Some(pos) = r.find("/gamecards/") {
                        let sub = &r[pos + 11..];
                        if let Some(slash_pos) = sub.find('/') {
                            if let Ok(appid) = sub[..slash_pos].parse::<u32>() {
                                if let Some(t_idx) = r.find("badge_title\">") {
                                    let sub_title = &r[t_idx + 13..];
                                    if let Some(end_idx) = sub_title.find("</div>") {
                                        let raw_name = sub_title[..end_idx]
                                            .split("&nbsp;")
                                            .next()
                                            .unwrap_or("")
                                            .replace("&amp;", "&")
                                            .replace("&quot;", "\"")
                                            .replace("&#39;", "'")
                                            .trim()
                                            .to_string();
                                        if !raw_name.is_empty() && !raw_name.contains("badge_view_details") {
                                            games_map.entry(appid).or_insert(raw_name);
                                            found_page = true;
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if !found_page {
                    break;
                }
            }
        }
    }

    // 3. Include games from inventory items
    let inv_items = get_cached_detailed_inventory(steam_id);
    for item in inv_items {
        if item.app_id > 0 && !item.game_name.is_empty() && item.game_name != "Steam" {
            games_map.entry(item.app_id).or_insert(item.game_name);
        }
    }

    // 4. Fallback essentials
    games_map.entry(730).or_insert_with(|| "Counter-Strike 2".to_string());
    games_map.entry(440).or_insert_with(|| "Team Fortress 2".to_string());
    games_map.entry(570).or_insert_with(|| "Dota 2".to_string());

    let mut result: Vec<crate::data::GameEntry> = games_map
        .into_iter()
        .map(|(app_id, name)| crate::data::GameEntry::new(app_id, name))
        .collect();

    result.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    store_owned_games_cache(steam_id, result.clone());
    result
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TradeOfferStatus {
    Sent,
    PendingConfirmation,
    Error,
}

#[derive(Debug, Clone)]
pub struct ConsolidateTradeResult {
    pub source_username: String,
    pub target_username: String,
    pub item_count: usize,
    pub trade_offer_id: Option<String>,
    pub status: TradeOfferStatus,
    pub message: String,
}

/// Sends a Steam Trade Offer from a source alt account to a target main account.
/// When `source_identity_secret` is provided and Steam requires mobile confirmation, automatically approves via `mobileconf`.
pub async fn execute_consolidate_trade(
    source_username: String,
    target_username: String,
    target_steam_id: u64,
    trade_url: Option<String>,
    items: Vec<InventoryItem>,
    source_refresh_token: Option<String>,
    proxy_url: Option<String>,
    source_identity_secret: Option<String>,
) -> ConsolidateTradeResult {
    let item_count = items.len();
    if item_count == 0 {
        return ConsolidateTradeResult {
            source_username,
            target_username,
            item_count: 0,
            trade_offer_id: None,
            status: TradeOfferStatus::Error,
            message: "No tradable items selected.".to_string(),
        };
    }

    let token = match source_refresh_token.filter(|t| !t.trim().is_empty()) {
        Some(t) => t,
        None => {
            return ConsolidateTradeResult {
                source_username,
                target_username,
                item_count,
                trade_offer_id: None,
                status: TradeOfferStatus::Error,
                message: "Source account has no saved Steam session token (QR login required).".to_string(),
            };
        }
    };

    let (session_id, steam_login_secure) = match get_steam_web_session(&token, proxy_url.as_deref()).await {
        Ok(s) => s,
        Err(e) => {
            return ConsolidateTradeResult {
                source_username,
                target_username,
                item_count,
                trade_offer_id: None,
                status: TradeOfferStatus::Error,
                message: format!("Steam Web Auth failed: {}", e),
            };
        }
    };

    // Parse partner & token from trade_url if provided, else use target_steam_id
    let mut trade_token = String::new();
    let mut partner_account_id: u64 = if target_steam_id > 76561197960265728 {
        target_steam_id - 76561197960265728
    } else {
        target_steam_id
    };

    if let Some(ref url) = trade_url {
        let clean_url = url.trim().split('#').next().unwrap_or("");
        if let Some(q_pos) = clean_url.find('?') {
            for pair in clean_url[q_pos + 1..].split('&') {
                if let Some((k, v)) = pair.split_once('=') {
                    let val = v.trim();
                    if k == "partner" {
                        if let Ok(p) = val.parse::<u64>() {
                            partner_account_id = p;
                        }
                    } else if k == "token" {
                        trade_token = val.to_string();
                    }
                }
            }
        }
    }

    if partner_account_id == 0 {
        return ConsolidateTradeResult {
            source_username,
            target_username,
            item_count,
            trade_offer_id: None,
            status: TradeOfferStatus::Error,
            message: "Target SteamID or Trade URL is invalid.".to_string(),
        };
    }

    let assets_json: Vec<serde_json::Value> = items
        .iter()
        .map(|it| {
            let ctx_id = if it.app_id == 753 { "6" } else { "2" };
            serde_json::json!({
                "appid": it.app_id,
                "contextid": ctx_id,
                "amount": it.amount.max(1),
                "assetid": it.asset_id,
            })
        })
        .collect();

    let json_tradeoffer = serde_json::json!({
        "newversion": true,
        "version": 4,
        "me": {
            "assets": assets_json,
            "currency": [],
            "ready": false
        },
        "them": {
            "assets": [],
            "currency": [],
            "ready": false
        }
    })
    .to_string();

    let mut params = serde_json::json!({});
    if !trade_token.is_empty() {
        params["trade_offer_access_token"] = serde_json::json!(trade_token);
    }

    let partner_steamid64 = partner_account_id + 76561197960265728;
    let referer = if let Some(ref url) = trade_url {
        if !url.trim().is_empty() {
            url.clone()
        } else {
            format!("https://steamcommunity.com/tradeoffer/new/?partner={}", partner_account_id)
        }
    } else {
        format!("https://steamcommunity.com/tradeoffer/new/?partner={}", partner_account_id)
    };

    let mut active_session_id = session_id;
    let mut cookies: std::collections::BTreeMap<String, String> = std::collections::BTreeMap::new();
    cookies.insert("steamLoginSecure".to_string(), steam_login_secure.clone());

    let build_cookie_header = |map: &std::collections::BTreeMap<String, String>| -> String {
        map.iter()
            .map(|(k, v)| format!("{}={}", k, v))
            .collect::<Vec<_>>()
            .join("; ")
    };

    let absorb_set_cookies = |headers: &reqwest::header::HeaderMap,
                              map: &mut std::collections::BTreeMap<String, String>,
                              sid: &mut String| {
        for ch in headers.get_all(reqwest::header::SET_COOKIE) {
            if let Ok(cs) = ch.to_str() {
                if let Some(kv) = cs.split(';').next() {
                    if let Some((k, v)) = kv.split_once('=') {
                        let key = k.trim();
                        let val = v.trim();
                        if val.is_empty() || val == "deleted" {
                            map.remove(key);
                        } else {
                            map.insert(key.to_string(), val.to_string());
                            if key == "sessionid" {
                                *sid = val.to_string();
                            }
                        }
                    }
                }
            }
        }
    };

    // Keep cookie_store(false) so manual Cookie header never duplicates/conflicts with reqwest's internal jar
    let mut client_builder = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .cookie_store(false)
        .timeout(Duration::from_secs(15));
    if let Some(ref p) = proxy_url.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(prx) = reqwest::Proxy::all(*p) {
            client_builder = client_builder.proxy(prx);
        }
    }
    let client = client_builder.build().unwrap_or_default();

    // Step 1: Hit steamcommunity.com home WITHOUT sessionid first so Steam issues a canonical sessionid matching steamLoginSecure
    if let Ok(home_resp) = client
        .get("https://steamcommunity.com/")
        .header("Cookie", build_cookie_header(&cookies))
        .send()
        .await
    {
        absorb_set_cookies(home_resp.headers(), &mut cookies, &mut active_session_id);
    }
    cookies
        .entry("sessionid".to_string())
        .or_insert_with(|| active_session_id.clone());

    // Step 2: Preflight GET on tradeoffer page so Steam validates friendship / trade token / cooldown
    if let Ok(pre_resp) = client
        .get(&referer)
        .header("Cookie", build_cookie_header(&cookies))
        .send()
        .await
    {
        absorb_set_cookies(pre_resp.headers(), &mut cookies, &mut active_session_id);
        if let Ok(html) = pre_resp.text().await {
            if html.contains("g_steamID = false") || html.contains("steamcommunity.com/login/home") {
                return ConsolidateTradeResult {
                    source_username,
                    target_username,
                    item_count,
                    trade_offer_id: None,
                    status: TradeOfferStatus::Error,
                    message: "Steam web session is not logged in. Please re-login via QR code for this account.".to_string(),
                };
            }
            if let Some(err_idx) = html.find("id=\"error_msg\"") {
                let slice = &html[err_idx..];
                if let Some(gt) = slice.find('>') {
                    if let Some(end) = slice[gt + 1..].find("</div>") {
                        let raw = &slice[gt + 1..gt + 1 + end];
                        let cleaned = strip_html_tags(raw);
                        if !cleaned.is_empty() {
                            return ConsolidateTradeResult {
                                source_username,
                                target_username,
                                item_count,
                                trade_offer_id: None,
                                status: TradeOfferStatus::Error,
                                message: format!("Steam Trade Error: {}", cleaned),
                            };
                        }
                    }
                }
            }
        }
    }
    cookies.insert("sessionid".to_string(), active_session_id.clone());
    let cookie_header = build_cookie_header(&cookies);

    let form_body = format!(
        "sessionid={}&serverid=1&partner={}&tradeoffermessage={}&json_tradeoffer={}&captcha=&trade_offer_create_params={}",
        crate::data::urlencoding_encode(&active_session_id),
        partner_steamid64,
        crate::data::urlencoding_encode("SupBooster Consolidate Trade"),
        crate::data::urlencoding_encode(&json_tradeoffer),
        crate::data::urlencoding_encode(&params.to_string()),
    );

    let resp = client
        .post("https://steamcommunity.com/tradeoffer/new/send")
        .header("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .header("Accept", "application/json, text/javascript, */*; q=0.01")
        .header("X-Requested-With", "XMLHttpRequest")
        .header("Referer", &referer)
        .header("Origin", "https://steamcommunity.com")
        .header("Cookie", &cookie_header)
        .header("Content-Type", "application/x-www-form-urlencoded; charset=UTF-8")
        .body(form_body)
        .send()
        .await;

    match resp {
        Ok(r) => {
            let status_code = r.status().as_u16();
            let body_text = r.text().await.unwrap_or_default();
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body_text) {
                if let Some(offer_id) = json.get("tradeofferid").and_then(|v| v.as_str()) {
                    let needs_conf = json.get("needs_mobile_confirmation").and_then(|v| v.as_bool()).unwrap_or(false)
                        || json.get("needs_email_confirmation").and_then(|v| v.as_bool()).unwrap_or(false);
                    let mut final_status = if needs_conf {
                        TradeOfferStatus::PendingConfirmation
                    } else {
                        TradeOfferStatus::Sent
                    };
                    let mut final_msg = if needs_conf {
                        format!("Offer #{} created — Mobile/Email confirmation required.", offer_id)
                    } else {
                        format!("Offer #{} sent successfully!", offer_id)
                    };

                    if needs_conf {
                        if let Some(ref id_sec) = source_identity_secret.as_deref().filter(|s| !s.trim().is_empty()) {
                            if let Some(src_sid) = extract_steam_id_from_cookie(&steam_login_secure) {
                                tokio::time::sleep(Duration::from_millis(650)).await;
                                match confirm_mobile_confirmations(
                                    &active_session_id,
                                    &steam_login_secure,
                                    src_sid,
                                    id_sec,
                                    Some(offer_id),
                                    proxy_url.as_deref(),
                                )
                                .await
                                {
                                    Ok(confirmed) if confirmed > 0 => {
                                        final_status = TradeOfferStatus::Sent;
                                        final_msg = format!(
                                            "Offer #{} sent & auto-confirmed via identity_secret!",
                                            offer_id
                                        );
                                        logger::log_success(&format!(
                                            "📱 [Consolidate Auto-Confirm] Offer #{} approved via identity_secret ({})",
                                            offer_id, source_username
                                        ));
                                    }
                                    Ok(_) => {
                                        final_msg = format!(
                                            "Offer #{} created — no matching mobile confirmation found yet; confirm on phone.",
                                            offer_id
                                        );
                                    }
                                    Err(e) => {
                                        logger::log_warn(&format!(
                                            "⚠️ [Consolidate Auto-Confirm] {} ({})",
                                            e, source_username
                                        ));
                                        final_msg = format!(
                                            "Offer #{} created — auto-confirm failed ({}); confirm on phone.",
                                            offer_id, e
                                        );
                                    }
                                }
                            }
                        }
                    }

                    // Remove offered assets from cached inventories so they cannot be re-sent as stale assets
                    let sent_ids: std::collections::HashSet<&str> = items.iter().map(|it| it.asset_id.as_str()).collect();
                    if let Ok(mut cache) = get_detailed_cache().lock() {
                        for inv in cache.values_mut() {
                            inv.items.retain(|it| !sent_ids.contains(it.asset_id.as_str()));
                        }
                    }
                    logger::log_success(&format!(
                        "📦 [Consolidate] Trade Offer #{} created ({} -> {}, {} items)",
                        offer_id, source_username, target_username, item_count
                    ));
                    ConsolidateTradeResult {
                        source_username,
                        target_username,
                        item_count,
                        trade_offer_id: Some(offer_id.to_string()),
                        status: final_status,
                        message: final_msg,
                    }
                } else {
                    let raw_err = json
                        .get("strError")
                        .and_then(|v| v.as_str())
                        .unwrap_or("Trade offer rejected by Steam")
                        .to_string();
                    let err_msg = if raw_err.contains("(15)") {
                        if trade_token.is_empty() {
                            format!("{} — Steam AccessDenied: accounts may not be friends (paste Target Trade URL with token), trade-restricted, or too many pending offers.", raw_err)
                        } else {
                            format!("{} — Steam AccessDenied: invalid/expired Trade URL token, trade restriction/hold, or pending offer limit.", raw_err)
                        }
                    } else if raw_err.contains("(11)") {
                        format!("{} — Steam InvalidState: item may be trade-locked/unavailable or already in a pending offer (refresh inventories & check Steam Trades).", raw_err)
                    } else {
                        raw_err
                    };
                    logger::log_error(&format!("📦 [Consolidate] Failed ({} -> {}): {}", source_username, target_username, err_msg));
                    ConsolidateTradeResult {
                        source_username,
                        target_username,
                        item_count,
                        trade_offer_id: None,
                        status: TradeOfferStatus::Error,
                        message: err_msg,
                    }
                }
            } else {
                let cleaned = strip_html_tags(&body_text);
                let snippet: String = cleaned.chars().take(160).collect();
                let detail = if snippet.is_empty() {
                    format!("HTTP {} (empty response — check if accounts are Steam friends or paste target Trade URL)", status_code)
                } else {
                    format!("HTTP {}: {}", status_code, snippet)
                };
                logger::log_error(&format!("📦 [Consolidate] Non-JSON ({} -> {}): {}", source_username, target_username, detail));
                ConsolidateTradeResult {
                    source_username,
                    target_username,
                    item_count,
                    trade_offer_id: None,
                    status: TradeOfferStatus::Error,
                    message: detail,
                }
            }
        }
        Err(e) => ConsolidateTradeResult {
            source_username,
            target_username,
            item_count,
            trade_offer_id: None,
            status: TradeOfferStatus::Error,
            message: format!("Network error: {}", e),
        },
    }
}

fn strip_html_tags(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut in_tag = false;
    for ch in input.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => {
                in_tag = false;
                out.push(' ');
            }
            _ if !in_tag => out.push(ch),
            _ => {}
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn extract_steam_id_from_cookie(steam_login_secure: &str) -> Option<u64> {
    let raw = steam_login_secure
        .split("%7C")
        .next()
        .and_then(|s| s.split('|').next())
        .unwrap_or("")
        .trim();
    raw.parse::<u64>().ok().filter(|&id| id > 76561197960265728)
}

fn generate_confirmation_key(secret_bytes: &[u8], time_secs: u64, tag: &str) -> Result<String, String> {
    use base64::Engine as _;
    use hmac::{Hmac, Mac};
    use sha1::Sha1;

    type HmacSha1 = Hmac<Sha1>;
    let mut mac = HmacSha1::new_from_slice(secret_bytes).map_err(|e| format!("Invalid identity_secret: {}", e))?;
    mac.update(&time_secs.to_be_bytes());
    mac.update(tag.as_bytes());
    let digest = mac.finalize().into_bytes();
    Ok(base64::engine::general_purpose::STANDARD.encode(digest))
}

fn derive_device_id(steam_id: u64) -> String {
    use sha1::{Digest, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(steam_id.to_string().as_bytes());
    let hash = hasher.finalize();
    let hex: String = hash.iter().map(|b| format!("{:02x}", b)).collect();
    format!(
        "android:{}-{}-{}-{}-{}",
        &hex[0..8],
        &hex[8..12],
        &hex[12..16],
        &hex[16..20],
        &hex[20..32]
    )
}

/// Fetches the Trade URL for an account using its active Steam Web session (`refresh_token`).
pub async fn fetch_account_trade_url(
    refresh_token: String,
    proxy_url: Option<String>,
) -> Result<String, String> {
    if refresh_token.trim().is_empty() {
        return Err("Account has no Steam session token (QR login required).".to_string());
    }
    let (session_id, steam_login_secure) = get_steam_web_session(&refresh_token, proxy_url.as_deref()).await?;
    let cookie_header = format!("sessionid={}; steamLoginSecure={};", session_id, steam_login_secure);

    let mut client_builder = reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36")
        .cookie_store(false)
        .timeout(Duration::from_secs(12));
    if let Some(ref p) = proxy_url.as_deref().filter(|s| !s.trim().is_empty()) {
        if let Ok(prx) = reqwest::Proxy::all(*p) {
            client_builder = client_builder.proxy(prx);
        }
    }
    let client = client_builder.build().unwrap_or_default();

    let resp = client
        .get("https://steamcommunity.com/my/tradeoffers/privacy")
        .header("Cookie", &cookie_header)
        .send()
        .await
        .map_err(|e| format!("Network error fetching Trade URL: {}", e))?;

    let html = resp
        .text()
        .await
        .map_err(|e| format!("Failed reading Trade URL page: {}", e))?;

    let needle = "https://steamcommunity.com/tradeoffer/new/?partner=";
    if let Some(start) = html.find(needle) {
        let rest = &html[start..];
        let end = rest
            .find(|c: char| c == '"' || c == '\'' || c == '<' || c.is_whitespace())
            .unwrap_or(rest.len());
        let found = rest[..end].replace("&amp;", "&").trim().to_string();
        if found.contains("token=") {
            return Ok(found);
        }
    }

    Err("Could not locate Trade URL on Steam privacy page (session may need QR re-login).".to_string())
}

/// Automatically approves pending Steam Mobile Confirmations using a Base64 `identity_secret`.
/// If `target_creator_id` is Some(offer_id), confirms only confirmations matching that trade offer ID (if present).
pub async fn confirm_mobile_confirmations(
    session_id: &str,
    steam_login_secure: &str,
    steam_id: u64,
    identity_secret_b64: &str,
    target_creator_id: Option<&str>,
    proxy_url: Option<&str>,
) -> Result<usize, String> {
    use base64::Engine as _;

    let secret_bytes = base64::engine::general_purpose::STANDARD
        .decode(identity_secret_b64.trim())
        .map_err(|e| format!("Invalid Base64 identity_secret: {}", e))?;

    let time_secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();

    let conf_key = generate_confirmation_key(&secret_bytes, time_secs, "conf")?;
    let device_id = derive_device_id(steam_id);

    let mut client_builder = reqwest::Client::builder()
        .user_agent("Dalvik/2.1.0 (Linux; U; Android 13; Steam App / 3.6.0)")
        .cookie_store(false)
        .timeout(Duration::from_secs(12));
    if let Some(p) = proxy_url.filter(|s| !s.trim().is_empty()) {
        if let Ok(prx) = reqwest::Proxy::all(p) {
            client_builder = client_builder.proxy(prx);
        }
    }
    let client = client_builder.build().unwrap_or_default();

    let cookie_header = format!(
        "sessionid={}; steamLoginSecure={}; mobileClient=android; mobileClientVersion=777777 3.6.0;",
        session_id, steam_login_secure
    );

    let list_url = format!(
        "https://steamcommunity.com/mobileconf/getlist?p={}&a={}&k={}&t={}&m=react&tag=conf",
        crate::data::urlencoding_encode(&device_id),
        steam_id,
        crate::data::urlencoding_encode(&conf_key),
        time_secs
    );

    let list_resp = client
        .get(&list_url)
        .header("Cookie", &cookie_header)
        .send()
        .await
        .map_err(|e| format!("MobileConf list request failed: {}", e))?;

    let body = list_resp
        .text()
        .await
        .map_err(|e| format!("MobileConf read failed: {}", e))?;

    let json: serde_json::Value = serde_json::from_str(&body)
        .map_err(|_| "Unexpected response from Steam mobileconf/getlist (check identity_secret or session)".to_string())?;

    if !json.get("success").and_then(|v| v.as_bool()).unwrap_or(false) {
        let msg = json
            .get("message")
            .and_then(|v| v.as_str())
            .unwrap_or("Steam rejected mobileconf/getlist (verify identity_secret)");
        return Err(msg.to_string());
    }

    let confs = match json.get("conf").and_then(|v| v.as_array()) {
        Some(arr) => arr,
        None => return Ok(0),
    };

    let mut confirmed_count = 0usize;
    for entry in confs {
        let cid = entry
            .get("id")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        let ck = entry
            .get("nonce")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        let creator_id = entry
            .get("creator_id")
            .and_then(|v| v.as_str().map(|s| s.to_string()).or_else(|| v.as_u64().map(|n| n.to_string())))
            .unwrap_or_default();
        let conf_type = entry.get("type").and_then(|v| v.as_u64()).unwrap_or(0);

        if cid.is_empty() || ck.is_empty() {
            continue;
        }
        if let Some(target_id) = target_creator_id {
            if !creator_id.is_empty() && creator_id != target_id {
                continue;
            }
        } else if conf_type != 3 && conf_type != 0 {
            // For bulk market sell auto-confirm, focus on market listing confirmations (type 3)
            continue;
        }

        let op_time = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let allow_key = generate_confirmation_key(&secret_bytes, op_time, "allow")?;
        let op_url = format!(
            "https://steamcommunity.com/mobileconf/ajaxop?op=allow&p={}&a={}&k={}&t={}&m=react&tag=allow&cid={}&ck={}",
            crate::data::urlencoding_encode(&device_id),
            steam_id,
            crate::data::urlencoding_encode(&allow_key),
            op_time,
            crate::data::urlencoding_encode(&cid),
            crate::data::urlencoding_encode(&ck)
        );

        if let Ok(op_resp) = client.get(&op_url).header("Cookie", &cookie_header).send().await {
            if let Ok(op_json) = op_resp.json::<serde_json::Value>().await {
                if op_json.get("success").and_then(|v| v.as_bool()).unwrap_or(false) {
                    confirmed_count += 1;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }

    Ok(confirmed_count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_extract_steam_id_from_cookie() {
        assert_eq!(
            extract_steam_id_from_cookie("76561198012345678%7C%7CeyJhbGci"),
            Some(76561198012345678)
        );
        assert_eq!(
            extract_steam_id_from_cookie("76561198012345678||eyJhbGci"),
            Some(76561198012345678)
        );
        assert_eq!(extract_steam_id_from_cookie("invalid"), None);
    }

    #[test]
    fn test_device_id_and_conf_key() {
        let did = derive_device_id(76561198012345678);
        assert!(did.starts_with("android:"));
        assert_eq!(did.len(), 8 + 36);
        let key = generate_confirmation_key(b"test_secret_bytes", 1_700_000_000, "conf").unwrap();
        assert!(!key.is_empty());
    }
}
