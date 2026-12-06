# ⚡ SupBooster v1.5.0 (Major Update — SteamHourBooster)

> **Languages / Diller / Языки:** **English (Main)** · [🇹🇷 Türkçe](README.tr.md) · [🇷🇺 Русский](README.ru.md)

A lightweight, feature-rich multi-account Steam hour booster, trading card idle manager, inventory seller, trade consolidator, and GPU HyperGlass desktop app built in **100% Rust** (`eframe` / `egui`, `D3D11` / `DirectComposition`, `steam-vent`).

---

## ✨ Key Features (v1.5.0 — System & UI Major Update)

- **Real GPU HyperGlass Engine (`D3D11` + `DirectComposition` + `glass.hlsl`):** Live behind-window frosted acrylic glass with genuine curved Snell edge refraction, chromatic dispersion, sliding sidebar lens, and adjustable **Frost**, **Tint**, **Refraction**, **Saturation**, **Surface Wash**, and **Freeze when unfocused** controls (plus Dark, Light, and System themes).
- **Dashboard Account Statistics & Claim Free Games:** Track total boost hours, total sold items, gross/net revenue, and top boosted game right on the Dashboard, and scan/claim permanent `+1` and temporary `100%`-off Steam giveaways across active accounts.
- **Inventory Synchronization & AutoSell (`AutoSell`):** Full multi-page inventory synchronization (`7,500+` items), live market valuations with 4 bulk pricing strategies (**Undercut**, **Instant Sell**, **Market/Median**, **Custom Offset**), configurable **Auto-Sell** USD threshold, and price history tracking.
- **Trade Consolidate (Cards-Only / All New Items):** Separate auto-send toggles for trading cards or all newly dropped inventory items, auto-fetched Target Trade URLs, optional `identity_secret` mobile confirmations, and clean balance CSV exports.
- **Accounts, Logs, Import/Export & Prevent Sleep (`Uyku Engelleme`):** Account Health indicators, live **Logs** tab with **CSV/TXT export**, **Accounts CSV export**, Config **Backup / Import / Export / Restore**, **Prevent Sleep During Boost**, Process Priority control, Windows RAM optimizer, and fixed System Tray restore/minimized launch.
- **Telegram Bot & Discord Webhook Alerts:** Remote management (`/status`, `/drops`, `/lang`, `/addaccount`, QR login) and instant card drop/error/status notifications across EN / TR / RU.
- **Mobile Connection (v1.5.2):** A new sidebar tab under **Bot** that connects to the phone over TLS, pins its certificate, and mirrors the phone's 90 settings fields, accounts, logs and account import. Wi-Fi, USB tethering, ADB forward and Tailscale (WAN) are supported. Pairing uses a six-digit code shown on the phone; tokens are encrypted with DPAPI. See `supbooster-android/docs/remote-protocol.md`.
- **PC Connection server (v1.5.3):** The reverse direction. Enable **Settings → PC Connection** to let the phone app drive this PC with the same TLS + certificate-pinning + pairing protocol. The phone can read status, accounts, settings and logs and run start/stop/restart, health, inventory, market, trade and free-game actions. Off by default; the server only listens while enabled. Phones on the same Wi-Fi connect to the PC's LAN address; if they time out, allow SupBoost through Windows Firewall (inbound TCP on the configured port, 8765 by default) or use `adb reverse tcp:18765 tcp:8765` over USB. **v1.5.4 adds `accounts.transfer`:** the phone's **PC → Accounts → Import from PC** copies accounts with their Steam session tokens (never passwords), so QR-only accounts continue boosting on the phone. **v1.5.5 adds `accounts.import`:** the phone's **PC → Accounts → Export to PC** sends its accounts (session tokens, Guard secrets, games) back to the PC, which adopts and starts them — again without passwords.

---

## 🚀 Getting Started

### Download Pre-built Release
Download the latest `SupBoost.exe` from the [Releases](https://github.com/supreaxd/SteamHourBooster/releases) page.

### Building from Source
```powershell
git clone https://github.com/supreaxd/SteamHourBooster.git
cd SteamHourBooster
cargo build --release
```
Executable output: `target/release/SupBoost.exe`

---

## 🔒 Privacy & Disclaimer
All credentials and session tokens are stored locally and encrypted with Windows DPAPI. Network traffic communicates directly with official Steam servers (or your configured per-account SOCKS5/HTTP proxy). Not affiliated with Valve Corporation or Steam.

---

# 🇹🇷 Türkçe Özet (v1.5.0)

**SupBooster v1.5.0**, **Rust** ile geliştirilmiş, **D3D11 + DirectComposition HyperGlass** motoruna sahip kapsamlı bir çoklu hesap Steam saat kasma, kart düşürme, otomatik satış ve takas aracıdır.

- **Sistem ve UI Değişiklikleri:** Gerçek GPU **HyperGlass** cam kırılması + kayan lens, tam EN/TR/RU çeviriler ve tepsi/başlangıç düzeltmeleri.
- **Dashboard & Envanter:** Hesap İstatistikleri kartı, tam envanter senkronizasyonu, **AutoSell**, Sadece Kartlar / Tüm Yeni Öğeler için ayrı otomatik takas gönderimi.
- **Import / Export, Logs, Accounts & Uyku Engelleme:** Yapılandırma İçe/Dışa Aktarma, Logs CSV/TXT ve Accounts CSV dışa aktarma, Boost sırasında **Uyku Engelleme** ve RAM temizleyici.

---

# 🇷🇺 Краткое описание (v1.5.0)

**SupBooster v1.5.0** — десктоп-приложение на **Rust** с движком **D3D11 + DirectComposition HyperGlass** для мультиаккаунт-буста часов Steam, фарма карт, автопродажи и сбора инвентаря.

- **Системные и UI изменения:** Настоящий GPU **HyperGlass** с преломлением краёв и скользящей линзой, полная локализация EN/TR/RU.
- **Dashboard, Инвентарь и AutoSell:** Статистика аккаунтов, синхронизация инвентаря, **AutoSell** по порогу цены и раздельный автообмен.
- **Import / Export, Logs, Accounts и запрет сна:** Импорт/экспорт настроек, экспорт логов (CSV/TXT) и аккаунтов (CSV), запрет сна во время буста и оптимизатор RAM.
