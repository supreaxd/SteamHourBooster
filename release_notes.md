# SupBoost v1.5.5 - Phone to PC account transfer, working drop scan

> **EN** | [TR](#türkçe) | [RU](#русский)

## English

v1.5.5 completes the account-transfer loop and fixes active card-drop scans.

### Highlights

- **`accounts.import` (phone → PC):** a paired phone can now push its accounts
  to this PC. The phone sends Steam **session tokens**, Guard secrets and game
  lists through the existing TLS + pinning + pairing channel; the PC adds or
  updates each account and starts boosting immediately. **Passwords are never
  transmitted.**
- **Use it from the phone:** open **PC → Accounts → Export to PC** and confirm.
  Requires Android **1.6.2** or newer. Existing accounts are matched by
  username and updated in place.
- **Active drop scan fixed:** the badges page is now requested with the
  account's `steamLoginSecure` session, which is required for Steam to render
  the "card drops remaining" counter. Before this change the scan silently
  found 0 games.
- **Correct game names:** the parser matches the full `badge_title` class
  (not `badge_title_row`) and collapses `&nbsp;`/tab runs, so drop rows show
  the real game name instead of an empty string.
- **Safe by design:** `accounts.import` requires the `full` remote scope and
  every import is written to the audit log.

### Upgrading

Install over 1.5.4. Accounts, tokens, remote pairings and settings are kept.
Phone export needs Android 1.6.2; the existing **Import from PC** flow keeps
working with older phones.

## Türkçe

v1.5.5 hesap aktarım döngüsünü tamamlıyor ve aktif kart düşürme taramasını
düzeltiyor.

### Öne çıkanlar

- **`accounts.import` (telefon → PC):** eşleşmiş bir telefon artık hesaplarını
  bu PC'ye gönderebiliyor. Telefon, Steam **oturum anahtarlarını**, Guard gizli
  anahtarlarını ve oyun listelerini mevcut TLS + pinleme + eşleştirme kanalıyla
  yollar; PC hesabı ekler/günceller ve hemen kasma başlatır. **Şifreler asla
  aktarılmaz.**
- **Telefondan kullanım:** **PC → Accounts → Export to PC** ve onayla.
  Android **1.6.2** veya üzeri gerekir. Mevcut hesaplar kullanıcı adına göre
  eşleşir ve yerinde güncellenir.
- **Aktif drop taraması düzeltildi:** rozet sayfası artık hesabın
  `steamLoginSecure` oturumuyla isteniyor; Steam "kalan kart dropları"
  sayacını yalnızca bu şekilde gösteriyor. Önceki sürümde tarama sessizce
  0 oyun buluyordu.
- **Doğru oyun adları:** ayrıştırıcı `badge_title` sınıfının tamamını
  (`badge_title_row` değil) eşleştiriyor ve `&nbsp;`/sekme boşluklarını
  temizliyor; drop satırları boş ad yerine gerçek oyun adını gösteriyor.
- **Tasarım gereği güvenli:** `accounts.import` için `full` uzak kapsamı
  gerekir ve her içe aktarma denetim kaydına yazılır.

### Güncelleme

1.5.4 üzerine kurun. Hesaplar, anahtarlar, uzak eşleştirmeler ve ayarlar
korunur. Telefon aktarımı için Android 1.6.2 gerekir; mevcut
**Import from PC** akışı eski telefonlarla çalışmaya devam eder.

## Русский

v1.5.5 завершает цикл переноса аккаунтов и исправляет сканирование дропов.

### Главное

- **`accounts.import` (телефон → ПК):** сопряжённый телефон теперь может
  отправлять свои аккаунты на этот ПК. Передаются токены сессии Steam, секреты
  Guard и списки игр по существующему каналу TLS + pinning + сопряжение; ПК
  добавляет или обновляет аккаунт и сразу запускает буст. **Пароли никогда не
  передаются.**
- **Использование с телефона:** **PC → Accounts → Export to PC** и
  подтвердить. Требуется Android **1.6.2** или новее. Существующие аккаунты
  сопоставляются по имени пользователя и обновляются на месте.
- **Исправлено сканирование дропов:** страница бейджей запрашивается с
  сессией `steamLoginSecure` аккаунта — только так Steam показывает счётчик
  «осталось карточек». Раньше сканирование молча находило 0 игр.
- **Правильные названия игр:** парсер сопоставляет полный класс
  `badge_title` (а не `badge_title_row`) и убирает `&nbsp;`/табуляции, поэтому
  строки дропов показывают настоящее название игры.
- **Безопасность:** `accounts.import` требует область `full`, каждый импорт
  пишется в журнал аудита.

### Обновление

Устанавливается поверх 1.5.4. Аккаунты, токены, сопряжения и настройки
сохраняются. Для экспорта с телефона нужен Android 1.6.2; существующий
**Import from PC** продолжает работать со старыми телефонами.
