# ⚡ SupBooster v1.5.0 (Major Update — Türkçe)

> **Diller:** [🇬🇧 English (Main)](README.md) · **🇹🇷 Türkçe** · [🇷🇺 Русский](README.ru.md)

**SupBooster v1.5.0**, **Rust** (`eframe` / `egui`, `D3D11` / `DirectComposition`, `steam-vent`) ile geliştirilmiş, gerçek **GPU HyperGlass** arayüzüne sahip hafif ve çoklu hesaplı bir Steam saat kasma, kart düşürme, otomatik satış ve takas birleştirme uygulamasıdır.

## ✨ Yenilikler ve Özellikler (v1.5.0 — Sistem & UI Güncellemesi)
- **Gerçek GPU HyperGlass Motoru (`D3D11` + `DirectComposition` + `glass.hlsl`):** Eski `LiquidGlass` ve `Blur` temalarının yerini alan gerçek cam kırılması, RGB dispersiyonu, kayan kenar çubuğu lensi ve temiz `Bulanıklık / Ton / Kenar Kırılması / Renk Doygunluğu / Yüzey Örtüsü` kontrolleri.
- **Dashboard Hesap İstatistikleri & Ücretsiz Oyunlar:** Toplam boost saati, satılan eşya sayısı, brüt/net kazanç ve en çok kasılan oyun özetleri; tek tıkla `+1` ve geçici `%100` ücretsiz Steam oyunlarını alma.
- **Envanter Senkronizasyonu & AutoSell:** Çok sayfalı envanter senkronizasyonu (`7.500+` öğe), 4 fiyat stratejili toplu satış ve eşik fiyatlı **AutoSell (Otomatik Satış)** + fiyat geçmişi.
- **Takas (Topla) & Bilanço:** Sadece kartlar veya envantere yeni düşen tüm öğeler için ayrı otomatik gönderim seçenekleri, otomatik Trade URL, opsiyonel `identity_secret` mobil onay ve hatasız `$0.00` bakiye CSV dışa aktarımı.
- **Import / Export, Logs, Accounts & Uyku Engelleme:** Yapılandırma **Yedekle / İçe Aktar / Dışa Aktar / Geri Yükle**, **Accounts CSV**, **Card Drops CSV**, **Logs CSV / TXT**, Hesap Sağlığı durumu, Boost sırasında **Uyku Engelleme**, İşlem Önceliği, Sistem Tepsisi ve Windows RAM temizleyicisi.
- **Tam Çoklu Dil (EN / TR / RU) & Telegram / Discord:** Tüm arayüz ve bildirim sekmeleri İngilizce, Türkçe ve Rusça olarak eksiksiz yerelleştirildi.
