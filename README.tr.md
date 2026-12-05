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
- **Mobil Bağlantı (v1.5.2):** **Bot** altındaki yeni bir kenar çubuğu sekmesi telefonla TLS üzerinden bağlanır, sertifikasını pinler ve telefonun 90 ayar alanını, hesaplarını, loglarını ve hesap içe aktarmayı yansıtır. Wi-Fi, USB tethering, ADB forward ve Tailscale (WAN) desteklenir. Eşleştirme telefonun gösterdiği altı haneli kodla yapılır; token'lar DPAPI ile şifrelenir.
- **PC Bağlantısı sunucusu (v1.5.3):** Ters yön. Telefon uygulamasının bu PC'yi aynı TLS + sertifika pinleme + eşleştirme protokolüyle yönetmesi için **Ayarlar -> PC Bağlantısı** bölümünden açın. Telefon durumu, hesapları, ayarları ve logları okuyabilir; başlat/durdur/yeniden başlat, sağlık, envanter, market, takas ve ücretsiz oyun aksiyonlarını çalıştırabilir. Varsayılan olarak kapalıdır; sunucu yalnızca açıkken dinler. Aynı Wi-Fi'daki telefonlar PC'nin LAN adresine bağlanır; zaman aşımı olursa Windows Güvenlik Duvarı'nda SupBoost'a izin verin (yapılandırılan portta gelen TCP, varsayılan 8765) veya USB için `adb reverse tcp:18765 tcp:8765` kullanın.
