# Changelog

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
