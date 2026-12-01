# 🚀 SupBooster v1.5.0 (Major Update — System & UI Overhaul: HyperGlass, Dashboard Stats, Inventory Sync, AutoSell, Import/Export & Sleep Guard)

> **Languages / Diller / Языки:** **English (Main)** · [🇹🇷 Türkçe](#-türkçe-sürüm-notları-v150) · [🇷🇺 Русский](#-примечания-к-выпуску-v150)

Welcome to **SupBooster v1.5.0**, a **Major Update** featuring deep **system & UI architecture upgrades**: a genuine **GPU HyperGlass (D3D11 + DirectComposition + HLSL)** compositor directly behind a transparent UI, new **Dashboard Account Statistics**, full **Inventory Synchronization**, **AutoSell**, **Config Import / Export**, **Logs & Accounts CSV/TXT Export**, **Prevent Sleep** during boosting, and complete **EN / TR / RU** localization across all screens.

---

### 🎨 1. UI & System Architecture: Real HyperGlass Engine
- **True GPU HyperGlass (`D3D11` + `DirectComposition` + `glass.hlsl`):** Replaced the old `LiquidGlass` and `Blur` modes with a real DirectComposition + D3D11 optical glass engine (`SupBoostGlass` host synchronized 1:1 with `SupBooster` while excluding the UI from screen capture so menus are never smeared).
- **Real Edge Refraction & Sliding Sidebar Lens:** Curved Snell refraction, RGB chromatic dispersion, specular rim highlights, and a GPU sliding glass lens pill (`set_lens`) under the active sidebar item.
- **HyperGlass Optical Controls:** Clean `0–100` sliders for **Frost**, **Tint**, **Refraction**, **Saturation**, and **Surface Wash**, plus **Reset to defaults** and **Freeze glass when unfocused** (`hg_freeze_behind`).
- **Full EN / TR / RU Localization & Tray/Window Fixes:** Fixed `Open SupBooster` tray restore, minimized startup visibility, removed negative `$-0.00` balance formatting glitches, updated language label to `EN English`, and translated all remaining UI strings into English, Turkish, and Russian.

### 📊 2. Dashboard Account Statistics & Claim Free Games
- **Account Statistics Card:** Added live cross-account metrics directly on the Dashboard: **Total Boost Hours**, **Total Items Sold**, **Gross Earned**, **Net Earned**, and **Top Boosted Game**.
- **Automated Free Games (+1 & Temporary 100%-Off):** Dashboard **Claim Free Games** and background auto-claimer now scan and claim both permanent `+1` Steam licenses and temporary `100%`-off promotions.

### 🎒 3. Inventory Synchronization, AutoSell & Flexible Auto-Send
- **Inventory Synchronization:** Full multi-page Steam inventory pagination (`more_items` / `last_assetid` up to 7,500+ items), game filtering, live market valuations, and instant refresh/sync.
- **AutoSell & Price History:** Added **Auto-Sell** with configurable USD price threshold (`auto_sell_enabled`, `auto_sell_threshold`) and historical item price tracking (`price_history_enabled`).
- **Separate Trade Auto-Send Modes:** Trade consolidator now offers separate checkboxes to automatically send **Trading Cards Only** (`auto_send_cards_to_main`) or **All New Inventory Items** (`auto_send_all_items_to_main`).

### 🖥️ 4. System Features: Prevent Sleep, Import / Export, Logs & Accounts
- **Prevent Sleep (`Uyku Engelleme`) & Process Priority:** Keep Windows awake (`prevent_sleep`) while boosting is active and configure process priority (`Normal`, `Below Normal`, `Idle`), plus Compact Mode, Always On Top, and RAM working-set optimization.
- **Config Backup, Import / Export & Data Exports:** One-click Config Backup (`.bak`), **Import / Export** (`steambooster_backup.json`), **Restore Backup**, **Export Accounts CSV**, **Export Card Drops CSV**, and **Export Logs CSV / TXT** alongside Account Health status badges (`Healthy` / `Warning` / `Critical`) in Accounts.

---

# 🇹🇷 Türkçe Sürüm Notları (v1.5.0 — Major Update)

**SupBooster v1.5.0**, kapsamlı **sistem ve arayüz (UI) değişiklikleri** içeren büyük bir güncellemedir:

- **Gerçek GPU HyperGlass (D3D11 + DirectComposition + `glass.hlsl`):** Eski `LiquidGlass` ve `Blur` temaları kaldırılıp yerine doğrudan GPU üzerinde kenar kırılması, renk dispersiyonu, yüzey örtüsü ve kayan kenar çubuğu lensi sunan gerçek **HyperGlass** motoru eklendi. Pencere kendi menüsünü yakalamadan tam arkasındaki masaüstünü kırar. Ayarlardaki fazladan `%` etiketleri kaldırılıp tüm metinler EN/TR/RU olarak hizalandı.
- **Dashboard Hesap İstatistikleri & Ücretsiz Oyunlar:** Dashboard'a **Hesap İstatistikleri** kartı (Toplam Boost Saati, Toplam Satılan Eşya, Brüt/Net Kazanç, En Çok Boostlenen Oyun) ve kalıcı `+1` / geçici `%100` ücretsiz oyun alma desteği eklendi. `-0.00` bakiye görünüm hatası düzeltildi.
- **Envanter Senkronizasyonu, AutoSell & Takas Seçenekleri:** Çok sayfalı tam envanter senkronizasyonu (`7.500+` öğe), eşik fiyatlı **AutoSell (Otomatik Satış)** + fiyat geçmişi kaydı, ve Takas bölümünde **Sadece Kartlar** / **Tüm Yeni Envanter Öğeleri** için ayrı otomatik gönderim seçenekleri eklendi.
- **Import / Export, Logs, Accounts & Uyku Engelleme:** Ayarlar için **Yedekle / İçe Aktar (Import) / Dışa Aktar (Export) / Geri Yükle**, **Hesaplar (Accounts) CSV**, **Kart Düşüşleri CSV**, **Loglar (Logs) CSV & TXT** dışa aktarma, Hesap Sağlık durumu göstergesi, **Boost sırasında Uyku Engelleme**, İşlem Önceliği, Sistem Tepsisi (Tray) açılma ve başlangıçta küçültme düzeltmeleri eklendi.

---

# 🇷🇺 Примечания к выпуску (v1.5.0 — Major Update)

**SupBooster v1.5.0** — крупное системное обновление с переработанным интерфейсом и новыми функциями:

- **Настоящий GPU HyperGlass (D3D11 + DirectComposition + `glass.hlsl`):** Преломление краёв, хроматическая дисперсия, скользящая стеклянная линза на боковой панели, чистые ползунки (без лишних `%`) и заморозка фона без фокуса. Собственное меню окна полностью исключено из захвата экрана.
- **Статистика аккаунтов на Dashboard и бесплатные игры:** Карточка статистики (часы буста, проданные предметы, валовый/чистый доход, топ-игра), исправление `$-0.00` и автоматический сбор игр `+1` / временных `100%` раздач.
- **Синхронизация инвентаря, AutoSell и автоотправка обменов:** Полная пагинация инвентаря, **AutoSell** по порогу цены и история цен, раздельные опции автоотправки (только карточки или все новые предметы).
- **Import / Export, Logs, Accounts и запрет сна:** Резервное копирование, импорт и экспорт настроек, экспорт аккаунтов (CSV), дропов карт (CSV) и логов (CSV/TXT), индикаторы состояния аккаунтов, **Запрет сна во время буста**, приоритет процесса и полная локализация EN / TR / RU.
