# SupBoost v1.5.3 — PC Connection, full phone control

> **EN** · [TR](#türkçe) · [RU](#русский)

## English

v1.5.3 completes two-way remote control. The phone could already drive the PC;
now the PC can also be driven **from** the phone.

### Highlights

- **PC Connection server:** enable it in **Settings → PC Connection**. The PC
  listens on TCP 8765 by default (changeable) and stays off until you enable it.
- **Pair once, then trust:** a six-digit one-time code with a 10-minute TTL,
  a five-minute lock after five wrong attempts, and a 32-byte token encrypted
  with Windows DPAPI. Trusted phones can be revoked from the same card.
- **Full control:** the Android app can read status, accounts, settings and
  logs and run start/stop/restart, health, inventory, market, trade and
  free-game actions. Destructive actions ask for confirmation.
- **Same secure transport:** 4-byte big-endian length + UTF-8 JSON over
  TLS 1.2+ with SHA-256 certificate pinning (rustls, aws-lc-rs).
- **Conflict-safe settings:** patches carry `settings_rev`; secrets are masked
  and passwords are write-only.
- **Localized schema:** settings labels, groups and enum options in EN/TR/RU.

### Upgrading

Install over 1.5.2. Existing accounts, tokens and config are kept. Remote
control stays disabled until you turn it on. If the phone cannot reach the PC
over Wi-Fi, allow SupBoost in Windows Firewall (inbound TCP on the chosen port)
or use `adb reverse tcp:18765 tcp:8765` over USB.

### Downloads

- `SupBoost_v1.5.3.exe` (Windows x64)
- `SupBoost-Android-1.5.9.apk` (Android 8+, arm64-v8a)
- Source archives for the Windows, Linux and Android repositories.

---

## Türkçe

v1.5.3 iki yönlü uzaktan yönetimi tamamlar. Telefon zaten PC'yi yönetebiliyordu;
artık PC de telefondan yönetilebiliyor.

### Öne çıkanlar

- **PC Bağlantısı sunucusu:** **Ayarlar → PC Bağlantısı** bölümünden açın. PC
  varsayılan olarak TCP 8765 portunu dinler (değiştirilebilir) ve siz açana
  kadar kapalıdır.
- **Bir kez eşleştir, güven:** 10 dakika geçerli altı haneli tek kullanımlık
  kod, beş hatalı denemeden sonra beş dakika kilit ve Windows DPAPI ile
  şifrelenmiş 32 baytlık token. Güvenilen telefonlar aynı karttan kaldırılır.
- **Tam kontrol:** Android uygulaması durumu, hesapları, ayarları ve logları
  okuyabilir; başlat/durdur/yeniden başlat, sağlık, envanter, market, takas ve
  ücretsiz oyun aksiyonlarını çalıştırabilir. Yıkıcı işlemler onay ister.
- **Aynı güvenli taşıma:** TLS 1.2+ üzerinden 4 bayt big-endian uzunluk +
  UTF-8 JSON ve SHA-256 sertifika pinleme (rustls, aws-lc-rs).
- **Çakışmasız ayarlar:** yamalar `settings_rev` taşır; gizli alanlar maskelenir,
  şifreler yalnızca yazılabilir.
- **Çok dilli şema:** ayar etiketleri, grupları ve enum seçenekleri EN/TR/RU.

### Yükseltme

1.5.2 üzerine kurun. Mevcut hesaplar, token'lar ve yapılandırma korunur.
Uzaktan yönetim siz açana kadar kapalı kalır. Telefon Wi-Fi üzerinden PC'ye
ulaşamıyorsa Windows Güvenlik Duvarı'nda SupBoost'a izin verin (seçilen portta
gelen TCP) veya USB için `adb reverse tcp:18765 tcp:8765` kullanın.

### İndirmeler

- `SupBoost_v1.5.3.exe` (Windows x64)
- `SupBoost-Android-1.5.9.apk` (Android 8+, arm64-v8a)
- Windows, Linux ve Android depolarının kaynak arşivleri.

---

## Русский

v1.5.3 завершает двустороннее удалённое управление. Телефон уже мог управлять
ПК; теперь и ПК можно управлять **с телефона**.

### Главное

- **Сервер «Подключение к ПК»:** включите в **Настройки → Подключение к ПК**.
  ПК слушает TCP 8765 по умолчанию (порт можно изменить) и выключен, пока вы
  его не включите.
- **Сопряжение один раз:** шестизначный одноразовый код на 10 минут, блокировка
  на пять минут после пяти ошибок и 32-байтный токен, зашифрованный через
  Windows DPAPI. Доверенные телефоны можно отозвать на той же карточке.
- **Полный контроль:** приложение Android читает состояние, аккаунты,
  настройки и логи и выполняет запуск/остановку/перезапуск, проверку здоровья,
  действия с инвентарём, рынком, обменами и бесплатными играми. Опасные
  действия требуют подтверждения.
- **Тот же защищённый транспорт:** 4-байтная длина big-endian + UTF-8 JSON
  поверх TLS 1.2+ с закреплением SHA-256 сертификата (rustls, aws-lc-rs).
- **Без конфликтов настроек:** патчи содержат `settings_rev`; секреты
  маскируются, пароли только для записи.
- **Локализованная схема:** подписи, группы и варианты настроек на EN/TR/RU.

### Обновление

Установите поверх 1.5.2. Аккаунты, токены и конфигурация сохраняются. Удалённое
управление остаётся выключенным, пока вы его не включите. Если телефон не
подключается по Wi-Fi, разрешите SupBoost в брандмауэре Windows (входящий TCP
на выбранном порту) или используйте `adb reverse tcp:18765 tcp:8765` по USB.

### Загрузки

- `SupBoost_v1.5.3.exe` (Windows x64)
- `SupBoost-Android-1.5.9.apk` (Android 8+, arm64-v8a)
- Архивы исходников репозиториев Windows, Linux и Android.
