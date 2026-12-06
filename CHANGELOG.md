# Changelog

## v1.5.5 (2026-12-06)
### Phone to PC transfer and drop scan
- **`accounts.import`:** paired phones can push their accounts to the PC with
  `full` scope. Steam session tokens, Guard secrets and game lists are adopted;
  accounts are matched by username, updated in place, and started immediately.
  Passwords are never transmitted; every import is audited.
- **Android 1.6.2** adds the matching **Export to PC** button beside
  **Import from PC**.
- **Active drop scan fixed:** the badges page is requested with the account's
  `steamLoginSecure` session, so the "card drops remaining" counter is visible
  again instead of silently returning 0 games.
- **Badge title parsing:** match the full `badge_title` class (not
  `badge_title_row`) and collapse `&nbsp;`/tab runs so drop rows show the real
  game name.

## v1.5.4 (2026-12-05)
### PC Connection
- **Account transfer (PC → phone):** new `accounts.transfer` method returns
  each account's Steam session token, Steam Guard secrets, profile fields and
  game list so the Android app's **Import from PC** action can add them.
  Accounts that were added by QR code (no password) work immediately because
  the phone logs in with the same session token.
- Passwords are never exported. The method requires the `full` remote scope,
  the phone asks for confirmation, and each transfer is written to the audit log.

---

## v1.5.3 (2026-12-05)
### PC Connection (phone -> PC)
- **Reverse remote control:** the desktop now runs an optional TLS server so the
  Android app can drive this PC. Enable it in **Settings -> PC Connection**;
  it is off by default and only listens while enabled.
- **Pairing and trust:** six-digit one-time code with 10-minute TTL, single use
  and a five-minute lock after five wrong attempts. Paired phones are stored
  with a 32-byte token encrypted through Windows DPAPI and can be trusted or
  revoked from the settings card.
- **Same protocol as the phone server:** 4-byte big-endian length + UTF-8 JSON
  over TLS 1.2+ with SHA-256 certificate pinning. The PC can read status,
  accounts, settings and logs and run start/stop/restart, health, inventory,
  market, trade and free-game actions.
- **Settings card:** enable toggle, port, destructive-action confirmation,
  live server state, pairing code with countdown and rotation, TLS
  fingerprint, LAN addresses, server id, paired-device list and a Windows
  Firewall hint.
- Settings patches are conflict-checked with `settings_rev`; secret fields are
  masked and account passwords are write-only.
- Settings schema labels, groups and enum options are localized in EN/TR/RU.

### Fixes
- Dynamic status strings in the remote schema follow the selected UI language.

---

## v1.5.2 (2026-12-04)
### Mobile Connection (PC -> phone)
- **New sidebar tab under Bot:** connect the desktop to the SupBoost Android
  app, pin its certificate and mirror the phone's 90 settings fields, accounts,
  logs and account import.
- Works over Wi-Fi, USB tethering, ADB forward and Tailscale (WAN). Pairing
  uses a six-digit code shown on the phone; tokens are encrypted with DPAPI.
- Protocol details: `supbooster-android/docs/remote-protocol.md`.

---

## v1.5.1 (2026-12-02)
### New Features
- **Active Steam Market Listings Manager & Auto-Reprice (`My Listings`):** Inspect all currently listed Steam Market items, see live undercut status against current lowest market prices, cancel individual listings cleanly, or trigger 1-click **Auto-Reprice Undercut** (removes overpriced listings and re-lists them at fresh undercut pricing).
- **Auto-Friend Alts <-> Main:** Send outgoing friend requests from all QR-authenticated alt accounts to your Main account and automatically accept them on the Main account cleanly (`AddFriendAjax`), preventing Steam `Error 15` trade failures.
- **Live Changelogs Sync:** In-app Changelogs dialog now fetches the latest GitHub release notes and `CHANGELOG.md` directly and displays full scrollable history with a manual Refresh button.

### Fixes & Rate-Limit Hardening
- **Steam Inventory HTTP 429 / 401 Protection:** Added global `/inventory/` rate gate (`2,800 ms` minimum spacing between requests), authenticated session cookie resolution when available, automatic HTTP 401 web session refresh, `18s / 36s` 429 exponential backoff, `3,100 ms` `priceoverview` pacing, and `12s` startup stagger default.

---

## v1.5.0
- Added Chunked Trade Offer Consolidation with jitter + 429/401 backoff & Telegram summary.
- Added Persistent Item Locking (Blacklist & Whitelist rules) across Trade, Inventory, Duplicate Catcher, and Smart Auto-Sell.
- Added Duplicate Item Catcher (`keep_min_copies`) and Badge Sets & Steam Gems Advisor.
- Added Sell at Highest Buy Order, Multi-Currency display (`USD/TRY/EUR/RUB/GBP`), Discovery Queue auto-completer, Proxy Pool Failover, Startup Staggered Inventory Sync, Persistent & Filterable Logs, Live API 429 Health Monitor, Telegram `/prices` `/locks` `/consolidate` `/acceptgifts`, and HyperGlass Soft-Shadow UI.
