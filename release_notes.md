# SupBoost v1.5.4 — PC → phone account transfer

> **EN** · [TR](#türkçe) · [RU](#русский)

## English

v1.5.4 adds **account transfer to the phone**. Accounts that live on the PC —
including ones added by QR code that have no password — can now be copied to
the Android app together with their Steam session tokens.

### Highlights

- **`accounts.transfer`:** a new PC Connection method that returns each
  account's Steam session token, Steam Guard secrets, profile fields and game
  list. **Passwords are never exported.**
- **Works with QR-only accounts:** the phone logs in with the session token, so
  no password is needed. In the phone's **PC → Accounts → Import from PC**, tap
  Import and confirm; existing accounts are updated, new ones are added.
- **Safe by design:** the method requires the `full` remote scope, the phone
  asks for confirmation first, and every transfer is written to the audit log.
- **Requires Android 1.6.0** for the import button and the localized
  drop/error notifications that go with it.

### Also in this line

- **PC Connection server (1.5.3):** the PC can be driven from the phone over
  TLS 1.2+ with SHA-256 certificate pinning; six-digit one-time pairing code,
  DPAPI-encrypted tokens, conflict-safe settings (`settings_rev`), localized
  EN/TR/RU schema.
- **Mobile Connection (1.5.2):** the desktop can still drive the phone app in
  the opposite direction.

### Upgrading

Install over 1.5.3. Existing accounts, tokens and config are kept. Remote
control stays disabled until you enable it in **Settings → PC Connection**. If
the phone cannot reach the PC over Wi-Fi, allow SupBoost in Windows Firewall
(inbound TCP on the chosen port) or use `adb reverse tcp:18765 tcp:8765` over
USB.

### Downloads

- `SupBoost_v1.5.4.exe` (Windows x64)
- `SupBoost-Android-1.6.0.apk` (Android 8+, arm64-v8a)
- Source archives for the Windows, Linux and Android repositories.

---

## Türkçe

v1.5.4, **telefona hesap aktarmayı** ekler. PC'deki hesaplar — QR kod ile
eklenmiş ve şifresi olmayanlar dahil — Steam oturum anahtarlarıyla birlikte
Android uygulamasına kopyalanabilir.

### Öne çıkanlar

- **`accounts.transfer`:** her hesabın Steam oturum anahtarını, Steam Guard
  secret'larını, profil alanlarını ve oyun listesini döndüren yeni PC Bağlantısı
  metodu. **Şifreler asla dışa aktarılmaz.**
- **QR ile eklenen hesaplar çalışır:** telefon oturum anahtarıyla giriş yapar,
  şifre gerekmez. Telefonda **PC → Hesaplar → PC'den içe aktar** ile onaylayın;
  mevcut hesaplar güncellenir, yenileri eklenir.
- **Tasarım gereği güvenli:** metot `full` uzaktan izni ister, telefon önce onay
  sorar ve her aktarım denetim kaydına yazılır.
- **Android 1.6.0 gerekir:** içe aktarma düğmesi ve dile duyarlı düşüş/hata
  bildirimleri bu sürümde.

### Bu seride ayrıca

- **PC Bağlantısı sunucusu (1.5.3):** PC telefona TLS 1.2+ ve SHA-256 sertifika
  pinleme ile açılır; altı haneli tek kullanımlık eşleştirme kodu, DPAPI ile
  şifrelenmiş token'lar, çakışmasız ayarlar (`settings_rev`), EN/TR/RU şema.
- **Mobil Bağlantı (1.5.2):** masaüstü telefon uygulamasını ters yönde yönetmeye
  devam eder.

### Yükseltme

1.5.3 üzerine kurun. Mevcut hesaplar, token'lar ve yapılandırma korunur. Uzaktan
yönetim, **Ayarlar → PC Bağlantısı** bölümünden açana kadar kapalı kalır.
Telefon Wi-Fi üzerinden PC'ye ulaşamıyorsa Windows Güvenlik Duvarı'nda
SupBoost'a izin verin (seçilen portta gelen TCP) veya USB için
`adb reverse tcp:18765 tcp:8765` kullanın.

### İndirmeler

- `SupBoost_v1.5.4.exe` (Windows x64)
- `SupBoost-Android-1.6.0.apk` (Android 8+, arm64-v8a)
- Windows, Linux ve Android depolarının kaynak arşivleri.

---

## Русский

v1.5.4 добавляет **перенос аккаунтов на телефон**. Аккаунты с ПК — включая
добавленные по QR-коду без пароля — теперь копируются в приложение Android
вместе с ключами сессий Steam.

### Главное

- **`accounts.transfer`:** новый метод «Подключения к ПК», возвращающий ключ
  сессии Steam, секреты Steam Guard, данные профиля и список игр каждого
  аккаунта. **Пароли никогда не экспортируются.**
- **Аккаунты из QR работают:** телефон входит по ключу сессии, пароль не нужен.
  В приложении: **ПК → Аккаунты → Импортировать с ПК**, затем подтвердите.
  Существующие аккаунты обновляются, новые добавляются.
- **Безопасно по замыслу:** метод требует область `full`, телефон сначала
  спрашивает подтверждение, а каждый перенос попадает в журнал аудита.
- **Нужен Android 1.6.0:** кнопка импорта и локализованные уведомления о
  дропах/ошибках появились в этой версии.

### Также в этой линейке

- **Сервер «Подключение к ПК» (1.5.3):** ПК управляется с телефона по TLS 1.2+
  с закреплением SHA-256 сертификата; одноразовый код из шести цифр, токены
  под DPAPI, настройки без конфликтов (`settings_rev`), схема EN/TR/RU.
- **Мобильное подключение (1.5.2):** компьютер по-прежнему управляет
  приложением телефона в обратном направлении.

### Обновление

Установите поверх 1.5.3. Аккаунты, токены и конфигурация сохраняются.
Удалённое управление остаётся выключенным, пока вы не включите его в
**Настройки → Подключение к ПК**. Если телефон не подключается по Wi-Fi,
разрешите SupBoost в брандмауэре Windows (входящий TCP на выбранном порту) или
используйте `adb reverse tcp:18765 tcp:8765` по USB.

### Загрузки

- `SupBoost_v1.5.4.exe` (Windows x64)
- `SupBoost-Android-1.6.0.apk` (Android 8+, arm64-v8a)
- Архивы исходников репозиториев Windows, Linux и Android.
