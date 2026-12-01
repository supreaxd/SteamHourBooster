# 🧠 SupBooster — Proje Hafıza Notu (MEMORY.md)

Bu dosya, **SupBooster** Rust masaüstü uygulamasının tamamının dosya bazlı analizini içerir. Her dosyanın işlevi,rolleri ve modül ilişkileri burada detaylandırılmıştır. Sonraki prompt'larda bu dosyaya referans alınabilir.

---

## 📋 Proje Özeti

| Özellik | Değer |
|---------|-------|
| **Proje Adı** | SupBoost (`Cargo.toml` `[package] name = "SupBoost"`) |
| **Sürüm** | 1.4.1 |
| **Dil** | Rust (Edition 2021) |
| **GUI Framework** | eframe 0.29 + egui 0.29 (+ egui_extras) |
| **Platform** | Windows (primarily), `windows_subsystem = "windows"` |
| **Geliştirici / Repo** | `supreaxd/SteamHourBooster` (GitHub, güncelleme kaynağı) |
| **Yapılan İş** | Steam saat kasma (idle hour booster), çoklu hesap, envanter/pazar yönetimi, Telegram uzaktan kontrol, QR giriş, otomatik güncelleme |

---

## 🗂️ Kök Dosyaları

### `Cargo.toml`
Proje manifesti. Bağımlılıklar:
- **eframe / egui / egui_extras**: Arayüz (immediate mode GUI).
- **image**: PNG/JPEG/WebP ikon ve UI görselleri.
- **window-vibrancy / raw-window-handle**: Windows pencere efektleri (blur/acrylic).
- **serde / serde_json**: Yapılandırma serileştirme (JSON).
- **tokio**: Async çalışma zamanı (full).
- **steam-vent / steam-vent-proto-***: Steam istemci protokolü bağlantısı ve boost saati (patched: `crates/steam-vent`).
- **qrcode**: QR kod üretimi (Steam QR login).
- **reqwest**: HTTP/REST (Steam Web API, mağaza, market, Telegram).
- **hmac / sha1**: Steam Guard/TOTP ve mobil onay imzalama.
- **chrono**: Zaman/tarih işlemleri.
- **winreg**: Windows Kayıt Defteri (autostart).
- **tray-icon**: Sistem tepsisi ikonu.
- **winres** (build-dependency): Windows EXE ikonu ayarı (`build.rs`).

### `build.rs`
Windows'ta `winres` kullanarak EXE'ye `assets/icon.ico` ikonunu ekler.

### `assets/`
- `icon.ico`, `icon.png`, `icon_32.rgba`: Uygulama ve tepse ikonları.

### `README.md`, `README.tr.md`, `README.ru.md`, `release_notes.md`, `GEMINI.md`
Dokümantasyon ve sürüm notları. `release_notes.md` v1.4.1 özelliklerini açıklar (HMAC-SHA1 mobil onay, envanter sayfalandırma, hedef saat, ücretsiz oyun alma, RAM optimizasyonu, Liquid Glass vb.).

### `.gitignore`
Derleme çıktıları (`target/`), ayar dosyası vb. Git'e alınmayan dosyalar.

---

## 📦 `src/main.rs` — Giriş Noktası

`#![windows_subsystem = "windows"]` ile konsol penceresi gizlenir.

Sorumlulukları:
- Tüm modülleri (`app`, `autostart`, `crypto`, `data`, `debug_log`, `free_games`, `i18n`, `inventory`, `logger`, `memory`, `ping`, `qr_auth`, `steam`, `telegram`, `tray`, `ui`, `updater`) ekler.
- `eframe::run_native` ile pencereyi başlatır: başlık "SupBooster", boyut 1250×770, kenarsız (`decorations = false`), şeffaf.
- `assets/icon.png` pencere ikonu olarak yüklenir.
- `--minimized / --tray / --background` argümanı veya `start_minimized` ayarıyla pencerede başlangıçta gizlenebilir.
- Windows sistem fontları (`Segoe UI`, `Segoe UI Emoji`) okunup egui'ye eklenir.
- `app::SteamBoosterApp::new(cc, start_minimized)` ile ana uygulama durumu oluşturulur.
- Çıkışta `updater::cleanup_old_executable()` çağrılır (eski güncelleme dosyalarını temizler).

---

## 🧠 `src/app.rs` — Ana Uygulama Durumu (`SteamBoosterApp`)

Merkezi `eframe::App` implementasyonu. Tüm runtime durumu burada tutulur:

**Alanlar:**
- `config: AppConfig` — kalıcı yapılandırma (`booster_config.json`).
- `runtime_accounts: Vec<Arc<Mutex<Account>>>` — çalışan Steam hesapları.
- `qr_auth: QrAuthManager` — Steam QR oturum yöneticisi.
- `dashboard_view`, `active_drops_view`, `inventory_view`, `trade_balance_view`, `accounts_view`, `telegram_view`, `settings_view` — sekme görünümleri.
- `tray_mgr: Option<TrayManager>` — sistem tepsisi.
- `updater: UpdateManager` — güncelleme denetleyicisi.
- `backdrop: DesktopBackdrop` — Liquid Glass arka planı.
- `global_search` — küresel arama metni.
- Ram temizleme, otomatik geçiş, tema geçişi için `Instant` zamanlayıcılar.

**Önemli metodlar:**
- `new(cc, start_minimized)` — yapılandırmayı yükler, hesapları `Arc<Mutex<Account>>` olarak çalışma listesine alır, Telegram botunu başlatır (`init_telegram_bot`), ping monörünü başlatır (`init_ping_monitor`), tray pencere kaydı yapar, vibrancy uygular, `auto_start_boost_on_launch` varsa tüm hesapları başlatır, güncelleme kontrol eder.
- `update(ctx, frame)` — her karede çağrılır. Tema uygulama, borderless yeniden boyutlandırma kanca, RAM temizleme (300 sn aralığında veya küçültüldüğünde), tray olaylarını işleme, sekme yönlendirmesi, modallar (sell, changelogs, QR), Liquid Glass kenar effect.
- `sync_from_runtime()` — çalışan hesap durumlarını (saat, oyun, token, steam_id, persona) kalıcı `config` ile senkronize eder ve değişiklik varsa kaydeder.
- `check_auto_switch_drops()` — aktif kart hakkı 0 olan oyunu kaldırır ve bir sonraki uygun oyuna otomatik geçer (5 sn aralıklarla).
- `draw_qr_modal(...)` — Steam QR giriş modalını çizer (WaitingForScan / Success / Error durumları).
- `on_exit(...)` — tüm boostları durdurur ve ayarları kaydeder.

---

## 🔐 `src/crypto.rs` — Windows DPAPI Şifreleme

`CryptProtectData` / `CryptUnprotectData` (crypt32.dll) üzerinden Windows DPAPI ile hassas verileri şifreler/çözer:
- `encrypt_string(plaintext) -> String` — `enc:<base64>` önekiyle döner.
- `decrypt_string(ciphertext) -> String` — `enc:` önekini ayıklar ve çözer.
- Şifrelenebilen: şifre, refresh_token, shared_secret, identity_secret. `data.rs` `load()`/`save()` sırasında otomatik olarak şifre/çözülür.

---

## 💾 `src/data.rs` — Veri Modeli ve Yapılandırma

Uygulamanın merkezi veri yapıları ve JSON kalıcılığı:

**Yapılar:**
- `ThemeMode`: `Dark`, `Light`, `System`, `LiquidGlass`. Eski `Blur`/`Transparent` değerleri `Dark` olarak göçürülür.
- `SellStrategy`: `Undercut` (-0.01), `QuickSell` (0.92×), `MarketPrice`, `CustomOffset`. `compute_price()` ile satış fiyatı hesaplanır.
- `CustomThemeColors`: surface, text, accent, glass_alpha, blur_level (0-10).
- `ActiveDropGame`: app_id, name, remaining_cards, cards_dropped.
- `InventoryItem`: asset_id, market_hash_name, market_price, user_receives vb.
- `PersonaState`: `Online(1)`, `Invisible(7)`, `Away(3)`, `Busy(2)`.
- `GameEntry`: app_id, name, target_hours, boosted_hours.
- `AccountStatus`: `Idle`, `Connecting`, `AwaitingSteamGuard`, `Boosting`, `PausedForGame`, `Reconnecting`, `Error`.
- `Account`: id, username, password, custom_title, games, owned_games, refresh_token, shared_secret, identity_secret, persona_state, status, hours_boosted, steam_id, avatar_url, total_cards_earned, total_gross_earned, total_net_earned, total_items_sold vb.
- `AppSettings`: ~50 ayar (dil, autostart, tema, proxy, telegram, scheduler, AFK, kart takibi, envanter, güncelleme, ram temizleme, hedef saat vb.).
- `AppConfig`: `accounts` + `settings`, `config_path()` → `%APPDATA%\SteamBooster\booster_config.json`, `load()`/`save()` DPAPI şifreleme ile.

**Diğer:**
- `POPULAR_GAMES`: 25 popüler Steam oyununun (CS2, Dota 2, TF2, Rust, vb.) `(isim, app_id)` listesi.
- `get_global_settings()` / `update_global_settings()` — `OnceLock<RwLock<AppSettings>>` ile genel ayar erişimi.
- `urlencoding_encode()` — Steam URL encoding yardımı.

---

## 🚀 `src/steam.rs` — Steam Boost Motoru (kalbidir)

En büyük dosya (~1416 satır). Steam hesaplarına saat kasıcı (idle booster) bağlantısını yönetir.

**Ana yapılar:**
- `get_runtime()` — tek `tokio::Runtime` (multi-thread).
- `BoostCommand`: `UpdatePresence`, `ClaimFreeGames`, `Stop` — çalışan işçi iletişimi için komut kanalı.
- `ActiveWorker`: `guard_tx`, `stop_tx`, `cmd_tx` — çalışan hesabın kanalları. `WORKERS: OnceLock<Mutex<HashMap<u64, ActiveWorker>>>` tüm aktif işçileri tutar.

**Önemli fonksiyonlar:**
- `start_boost(account)` — bir Steam hesabını bağlar ve boost döngüsünü başlatır:
  1. `ServerList::discover()` ile Steam sunucularını keşfeder (15sn timeout).
  2. `refresh_token` ile `Connection::access()` veya `password` + `shared_secret` ile `Connection::login()` ile giriş yapar.
  3. `CMsgClientChangeStatus` (persona) ve `CMsgClientGamesPlayed` (oynanan oyunlar) paketlerini gönderir.
  4. `CMsgClientPlayingSessionState` üzerinden gerçek oyun algılama → auto-pause/resume.
  5. Her 60 sn'de bir `boosted_hours` artar, hedef saate ulaştığında oyunu çıkar.
  6. `title_rotation` ile dinamik başlık döngüsü.
  7. `auto_claim_free_games` ile ücretsiz oyun talebi.
  8. `card_drop_tracking` ile `CMsgClientItemAnnouncements` → `process_card_drop()`.
  9. AFK otomatik yanıt (`modern_chat_stream`, `chat_room_stream`, `legacy_friend_stream`).
  10. Üstel geri çekilme (exponential backoff, 10s→60s) ile yeniden bağlanma.
  11. `stop_boost()` → `CMsgClientGamesPlayed::new()` temizler ve `Idle` yapar.
- `stop_boost(id, account)`, `restart_boost(id, account)`, `update_presence(...)` — hot-reload desteği.
- `submit_guard_code(id, code)` — Steam Guard kodunu duplex stream ile gönderir.
- `claim_free_games_all_active(appids)` — tüm aktif işçilere ücretsiz lisans talebi gönderir.
- `is_within_schedule(start, end, current)` — zamanlayıcı penceresi (gece geçişi destekli).
- `format_dynamic_title(template, hours, games)` — `(hours)`, `{games}`, `{time}`, `{date}` gibi etiketleri doldurur.
- `process_card_drop(...)` — düşen kartın ismini ve market fiyatını steamcommunity.com üzerinden bulur, `inventory::record_card_drop` ile kaydeder, `auto_send_drops_to_main` ile ana hesaba gönderir ve Telegram bildirimi yapar.
- Test modülü: `is_within_schedule` için unit testler.

---

## 📬 `src/telegram.rs` — Telegram Bot Uzaktan Kontrol

`reqwest` ile Telegram Bot API (`getUpdates` long-polling, `sendMessage`, `answerCallbackQuery`, `sendPhoto`).

**Fonksiyonlar:**
- `init_telegram_bot()` — ayarlardan token/chat_id ile botu başlatır, `getMe` ile doğrulama, `/start`, `/help`, `/lang`, `/status`, `/start_boost`, `/stop_boost`, `/restart`, `/drops`, `/games`, `/add_game`, `/remove_game`, `/auto_drops`, `/accounts`, `/addaccount`, `/switch`, `/qr` komutlarını işler.
- `start_all_remote`, `stop_all_remote`, `restart_all_remote`, `start_account_remote`, `stop_account_remote`, `restart_account_remote`, `add_account_remote`, `delete_account_remote`, `add_game_remote`, `remove_game_remote`, `submit_guard_remote` — uzaktan hesap/oyun yönetimi.
- `search_steam_games(query)` — `POPULAR_GAMES` + Steam Store Search API ile oyun arama.
- `send_telegram_alert(text)` — kart düşmesi ve sistem uyarıları.
- 3 dili destekler: EN / TR / RU (`parse_lang_arg`, `set_telegram_language`).
- `RUNTIME_ACCOUNTS_REF` — çalışan hesapları runtime'a erişim sağlar.

---

## 📦 `src/inventory.rs` — Envanter, Pazar ve Takas

Steam Community envanteri ve pazar entegrasyonu.

**Önemli yapılar/fonksiyonlar:**
- `CardDropEvent`, `AccountInventoryInfo`, `BulkSellResult`, `ConsolidateTradeResult`, `TradeOfferStatus` (Sent/PendingConfirmation/Error).
- Önbellekler: `INVENTORY_CACHE`, `DETAILED_INVENTORY_CACHE`, `ACTIVE_DROPS_CACHE`, `LIVE_PRICE_CACHE`, `CARD_DROPS`, `OWNED_GAMES_CACHE`.
- `fetch_active_drops(steam_id, proxy)` — steamcommunity badges sayfasından aktif kart düşürme hakkını tarar (HTML parse).
- `fetch_detailed_inventory(steam_id, proxy)` — 753/6 (kart), 730/2 (CS2), 440/2 (TF2) bağlamlarından envanteri çeker, sayfalama (`more_items`/`last_assetid`), market fiyatlarını arka planda günceller.
- `parse_inventory_json` — Steam envanter JSON'ını `InventoryItem` listesine dönüştürür, rarity/type/tag analiz eder, tahmini fiyat atar.
- `fetch_market_price(...)` — steamcommunity market `priceoverview` API'sinden gerçek fiyat (429 rate-limit'te 2.5sn bekler).
- `calculate_seller_receives(gross)` — %15 Steam komisyonu (5% Steam + 10% yayıncı).
- `get_steam_web_session(refresh_token)` — refresh token ile `sessionid` + `steamLoginSecure` çerezlerini alır (`jwt/finalizelogin`).
- `execute_bulk_sell(...)` — Steam Community Market'e toplu satış listeler (sellitem/), stratejiyle fiyatlandırır, 350ms aralıklı istek, `identity_secret` ile otomatik mobil onay.
- `execute_consolidate_trade(...)` — Steam Trade Offer oluşturur (alt hesaptan ana hesaba), `mobileconf` ile otomatik onay.
- `check_inventory_tracker(...)` — her 15 dakikada bir envanter değişimini takip eder, yeni kart düşmesi varsa log/Telegram bildirir.
- `store_owned_games_cache` / `get_cached_owned_games` / `fetch_account_owned_games` — kitaplık oyunlarını badge sayfaları + envanterden derler.

---

## 🎁 `src/free_games.rs` — Ücretsiz Oyun Alma

- `claim_free_licenses(connection, username, appids)` — `CMsgClientRequestFreeLicense` ile Steam lisansı talep eder.
- `find_featured_free_games()` — `store.steampowered.com/api/featuredcategories` üzerinden %100 indirimli/free oyunları bulur.

---

## 🌐 `src/ping.rs` — Steam CM Ping İzleyici

- `init_ping_monitor()` — her 12 sn'de bir Steam CM (EU/US) ve Web API TCP bağlantısını ölçer.
- `ConnectionQuality`: `Good` (≤80ms), `Fair` (≤180ms), `Poor`, `Disconnected`.
- `get_ping_status()`, `trigger_ping_now()` — durum raporu.

---

## 💾 `src/memory.rs` — RAM Optimizasyonu (Windows)

- `get_process_memory_mb()` — `K32GetProcessMemoryInfo` ile Working Set MB cinsinden döner.
- `trim_working_set()` — `SetProcessWorkingSetSizeEx` ile kullanılmayan sayfalara OS'i bırakır.
- `optimize_memory_now()` — `inventory::prune_caches()` + working set trim, (before, after) MB döner.

---

## 🔄 `src/updater.rs` — GitHub Otomatik Güncelleme

- `UpdateState`: `Idle`, `Checking`, `UpToDate`, `UpdateAvailable`, `Downloading`, `ReadyToRestart`, `Error`.
- `cleanup_old_executable()` — `.old` ve `.new.exe` artıklarını siler.
- `fetch_latest_release(repo)` — GitHub Releases API, Atom feed ve redirect fallback ile en son sürümü bulur.
- `check_for_updates(...)` — başlangıçta `is_newer(remote, current)` ile karşılaştırır.
- `start_download_and_update(...)` — `.new.exe` olarak indirir, `apply_update_and_restart` ile çalışan EXE'yi `.old`'a yeniden adlandırır, yeni EXE'yi kopyalar, yeni işlem başlatır ve çıkış yapar.
- `extract_semver()` / `is_newer()` — sürüm karşılaştırması.

---

## 🖥️ `src/tray.rs` — Sistem Tepsisi

- `TrayManager` — `tray-icon` kütüphanesiyle tepse ikonu, menü (Open, Start All, Stop All, Exit).
- `register_window_hwnd(hwnd)`, `restore_and_focus_app_window()`, `hide_app_window_to_tray()`, `minimize_app_window()` — Windows Win32 API (`user32.dll`) ile pencere göster/gizle/koy.
- `TrayAction` — `OpenWindow`, `StartAll`, `StopAll`, `Quit`.

---

## 🔐 `src/qr_auth.rs` — Steam QR Kod Girişi

- `QrAuthManager::start()` — `IAuthenticationService/BeginAuthSessionViaQR` ile oturum başlatır, QR kod üretir (`qrcode` crate), `PollAuthSessionStatus` ile onay bekler.
- `QrAuthStatus`: `Idle`, `Loading`, `WaitingForScan { modules, width }`, `Success { account_name, refresh_token }`, `Error`.
- `set_current_challenge_url` / `get_current_challenge_url` — Telegram `/qr` komutu için mevcut QR URL'sini 글로 olarak saklar.
- `stop()` — polling'i iptal eder.

---

## 📝 `src/logger.rs` — Sistem Kayıtları

- `LogLevel`: `Info`, `Success`, `Warn`, `Error`.
- `LogEntry` — timestamp, level, message.
- `LOG_BUFFER` — `VecDeque` kapasite 600 (eskileri atar).
- `log_info/success/warn/error`, `get_logs()`, `clear_logs()`.

---

## 🐛 `src/debug_log.rs` — Protokol Paket Günlüğü

- `PacketDirection`: `Inbound`, `Outbound`.
- `PacketCategory`: `Chat`, `Presence`, `Session`, `License`, `Economy`, `System`.
- `log_packet(...)` — her Steam paketini (hesap, yön, tür, özet, kategori) kaydeder, kapasite 500.

---

## 🌐 `src/i18n.rs` — Çoklu Dil (EN / TR / RU)

- `Language`: `English`, `Turkish`, `Russian`.
- `Strings` yapısı — tüm UI metinleri (etiketler, butonlar, durumlar, tema, güncelleme, satış, envanter vb.) 3 dilde.
- `get_strings(lang)` — dile özel `Strings` döner.
- `Strings::pick(en, tr, ru)` — mevcut dile göre metin seçer.
- `format_sell_confirm(count, total)` — satış onay metni.

---

## 🪟 `src/autostart.rs` — Windows Otomatik Başlatma

- `set_registry_autostart(enable, start_minimized)` — `HKCU\...\Run` anahtarına `SteamBooster` değeri ekler/siler.
- `register_task_scheduler(...)` / `unregister_task_scheduler()` — `schtasks` ile `ONLOGON` görev Zamanlayıcı kaydı (`SteamBoosterBackground`).
- `is_registry_autostart_enabled()`, `is_task_scheduler_enabled()` — durum sorgulama.

---

## 🎨 `src/ui/` — Arayüz Modülleri

Tümü `eframe::egui` tabanlı, tema duyarlı (`ThemeEngine`), 3 dilde.

| Dosya | İşlev |
|-------|-------|
| `mod.rs` | Tüm UI alt modüllerini ekler. |
| `theme.rs` | `ThemeEngine`: tema uygulama, panel/card/floating frame'leri, Liquid Glass kenar efektleri (`paint_liquid_refraction`, `paint_window_glass_shimmer`), Windows DWM composition (`set_win_composition_accent`, `set_win11_rounded_corners`), borderless 8-yönlü yeniden boyutlandırma (`install_borderless_resize_subclass`). |
| `backdrop.rs` | `DesktopBackdrop`: `PrintWindow` + masaüstü yakalama, arka plan iş parçacığında 3-pass Gaussian blur,Magnification fallback, 7×7 çalımlı optik refraction mesh, monitör straddling desteği. |
| `sidebar.rs` | Sol navigasyon: sekmeler (Dashboard, ActiveDrops, Inventory, TradeBalance, Accounts, Logs, Telegram, Settings), hesap listesi, tema döngüsü, changelogs, aktif boost/kart özeti. `NavTab`, `SidebarAction` enum'ları. |
| `topbar.rs` | Üst araç çubuğu: +Ekle, Start/Stop/Restart All, QR, pencere kontrolü (kaydırma, minimize, maximize, close), sürüm etiketi. `TopBarAction`. |
| `statusbar.rs` | Alt durum çubuğu: aktif hesap/oyun/saat, Telegram durumu, Steam CM ping ve kalite, ping ölçme butonu. |
| `dashboard.rs` | Kontrol paneli: filtre (All/Boosting/Stopped), 4 istatistik kartı, hesap satırları (genişletilebilir oyun listesi), ücretsiz oyun talebi butonu, menü üzerinden start/stop/restart. |
| `active_drops.rs` | Aktif kart düşürme tarayıcı: hesap seçici, otomatik geçiş onay kutusu, tümünü ekle, tarama butonu, oyun kartları (AppID, kalan kart, boosta ekle). |
| `inventory.rs` | Envanter ve toplu pazar satıcısı: hesap seçici, filtreler (All/Cards/Marketable/Selected), oyun gruplayıcı, fiyat/net hesaplama, strateji seçici, swiming bottom bar, satış modalı açma. |
| `trade_balance.rs` | Takas & bilanço: `Consolidate` (alt hesaplardan ana hesaba eşya gönderimi, Trade URL otomatik çekme, seçili eşyalar, teklif durumu) ve `Balance` (hesap bazlı envanter/satış/saat özetleri, CSV dışa aktarma, istatistik sıfırlama). |
| `accounts.rs` | Hesap yönetimi: ekle/düzenle (kullanıcı, şifre, özel başlık, persona, proxy, shared/identity secret, AFK yanıtı), oyun ekle (Steam mağaza arama, manuel AppID, kitaplıktan), otomatik başlat/durdur, Steam Guard kodu girişi, silme onayı. |
| `settings.rs` | Ayarlar: tema/reng/opaklık/bulanıklık, dil, UI ölçeği, autostart (kayıt defteri + görev zamanlayıcı), otomatik boost, otomatik duraklat, zamanlayıcı, AFK, kart takibi, RAM temizleme, güncelleme (GitHub repo, kontrol, indir), dev test butonları. |
| `logs.rs` | Canlı sistem logları: temizle/kopyala, seviyeye göre renkli girişler, en alta bağlı kaydırma. |
| `telegram.rs` | Telegram ayarları: etkinleştirme, bot token, chat ID, kart bildirimi, test mesajı gönderme. |
| `modals.rs` | `ModalManager`: bulk satış onay modalı (g/net/fee, mobil 2FA uyarısı, satış sonucu), changelogs ve kota uyarı modalı (indirme onayı). |
| `components.rs` | Paylaşılan UI bileşenleri: `prism_primary_button`, `prism_filter_pill`, `prism_progress_bar`, `prism_brand_badge`, `muted_text`, `surface_panel_fill`, `glass_stroke`. |

---

## 🏗️ Mimari ve Akış Özeti

```
main.rs
  └── app::SteamBoosterApp (eframe::App, tek gün döngüsü)
        ├── data::AppConfig (booster_config.json, DPAPI şifreli)
        ├── steam::start_boost/stop_boost (tokio tasklar, WORKERS haritası)
        ├── telegram::init_telegram_bot (getUpdates polling)
        ├── ping::init_ping_monitor (12sn CM ping)
        ├── tray::TrayManager (sistem tepsisi)
        ├── updater::UpdateManager (GitHub güncelleme)
        └── ui::* (egui panelleri)
```

**Veri akışı (Boost):**
`main` → `app::new` → `steam::start_boost` → tokio task → `ServerList::discover` → `Connection::login/access` → `CMsgClientGamesPlayed` → 60sn'lik `boosted_hours` artışı → `sync_from_runtime` → `AppConfig::save()`.

**Veri akışı (Satış):**
`inventory::execute_bulk_sell` → `get_steam_web_session` → `steamcommunity.com/market/sellitem/` → `BulkSellResult` → modal sonucu → `Account.total_items_sold / total_net_earned` güncellenir → kaydedilir.

**Veri akışı (Takas):**
`trade_balance` → `inventory::execute_consolidate_trade` → `steamcommunity.com/tradeoffer/new/send` → `TradeOfferStatus` → mobil onay → sonuç listesi.

---

## 🔑 Kritik Tasarım Kararları

- **Tekexe, kenarsız, şeffaf pencere** (`decorations = false`, `transparent = true`), Windows DWM acrylic/blur ile Liquid Glass görünüm.
- **Tüm hassas veriler Windows DPAPI ile şifrelenir** (`enc:` önekli), sadece mevcut Windows kullanıcısı tarafından çözülebilir.
- **Çoklu hesap parallèle çalışır**, her biri kendi tokio task'ında; `Arc<Mutex<Account>>` paylaşılan durum.
- **Hot-reload**: Arayüzden oyun/başlık/persona değişimi `steam::update_presence` ile anında Steam'e gönderilir (yeniden bağlanma gerekmez).
- **Otomatik yedekleme/güncelleme**: GitHub Releases'dan EXE indirilir, çalışan dosya `.old`'a alınır, yeni EXE çalıştırılır.

---

## ⚠️ Notlar / Uyarılar

- `steam.rs` ve `backdrop.rs` contains büyük miktarda `unsafe` Win32 API çağrısı (user32, gdi32, dwmapi, crypt32, Magnification). Sadece Windows'ta derlenir/çalışır.
- `data.rs` `load()`/`save()` her seferinde `booster_config.json`'u okur/yazar; şifreleme `encrypt_credentials` ile zorunlu (`to_save.settings.encrypt_credentials = true`).
- `steam.rs` `start_boost` içinde `boosted_hours` sadece bellekte tutulur; `sync_from_runtime` üzeriden periyodik olarak kalıcı ayara yansıtılır.
- Telegram botu yalnızca `telegram_enabled && !token.empty()` olduğunda çalışır; `default_chat_id` boş değilse sadece o kullanıcıya izin verilir.

---

Bu hafıza notu, projenin mevcut durumunun tam bir özeti olarak kalacaktır. Sonraki prompt'larda neyi değiştirmek/eklemek istediğini söyleyebilirsin.