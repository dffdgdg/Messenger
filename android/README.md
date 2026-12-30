# ВнутрьСеть Android (Wi-Fi / LAN MVP)

Нативный клиент **Kotlin + Jetpack Compose** без админки и тяжёлых инструментов — **сообщения, голосовые звонки (Opus + аппаратные AEC/NS) и просмотр демонстрации экрана с зумом**.

Использует чистый Java-кодек **Concentus** (`io.github.jaredmdobson:concentus`), поэтому **NDK / `cargo-ndk` для сборки APK не требуются**.

## Что умеет текущая версия (v0.2)
- Подключение к серверу по адресу в локальной Wi-Fi сети (`http://<IP-ПК>:8080`, настраивается прямо на экране входа).
- Авторизация с сохранением refresh-токена в Android Keystore (`EncryptedSharedPreferences`) и single-flight обновлением access-токена.
- Вкладки **Чаты** и **Контакты** (открытие/создание личного чата в 1 тап), поиск, счётчики непрочитанных, индикатор онлайн.
- Лента сообщений: ответы, реакции, **прикрепление фото и файлов** (`OpenDocument` → multipart upload), скачивание и открытие файлов через `FileProvider`, **полноэкранный просмотр фото с щипковым зумом (`1×..4×`)**.
- **Голосовые сообщения (`Ogg/Opus`):** запись на Android 10+ (`MediaRecorder`), воспроизведение с прогресс-баром и скоростью **`1× / 1.5× / 2×`**.
- **Звонки и активности:** входящий звонок с рингтоном, удержание экрана включённым во время звонка, аудио через `/ws/v1/calls/{call_id}/audio` (`48 kHz` mono `20 ms` Opus, системные `AcousticEchoCanceler` + `NoiseSuppressor`, громкая связь/мут), полноэкранный просмотр демонстрации экрана с зумом и FPS, **живой общий таймер** (Старт/Пауза), **Planning Poker** (голосование и раскрытие карт с телефона) и **read-only просмотр доски (`Canvas`)**.
- `MessengerService` (Foreground Service) для удержания `/ws/v1` и звонка в локальной Wi-Fi сети без Google FCM + переход в нужный чат по нажатию на уведомление.
- Автообновление APK из GitHub Releases (`android-latest/version.json`).

## Запуск для теста в одной Wi-Fi сети

1. **На ПК с сервером:**
   - Запустите `start_server.bat` — сервер уже слушает `0.0.0.0:8080` и выведет строку вида `Wi-Fi/LAN URL for Android: http://<IP-ПК>:8080`.
   - Если телефон не достучится до порта `8080`, откройте входящий TCP-порт в Брандмауэре Windows (от администратора):
     ```powershell
     New-NetFirewallRule -DisplayName "VnutrSet API 8080" -Direction Inbound -Protocol TCP -LocalPort 8080 -Action Allow -Profile Private
     ```
2. **Сборка APK:**
   - Установите **Android Studio** (в комплекте идут JDK 17+, Android SDK и Gradle).
   - Откройте папку `android/` (`File → Open → messenger-rs\android`), дождитесь синхронизации Gradle.
   - Подключите Android-смартфон по USB (включив «Отладку по USB») или Wi-Fi Debugging и нажмите **Run** (либо `Build → Build Bundle(s) / APK(s) → Build APK(s)`).
3. **На телефоне:**
   - Убедитесь, что телефон в той же Wi-Fi сети, что и ПК.
   - Введите адрес сервера (например `http://<IP-ПК>:8080`), логин и пароль (например тестовых пользователей `alice` / `bob` на вашем локальном сервере).

## Автосборка и обновления через GitHub Releases (ветка `RUST`)
- При push изменений в `android/**` (или ручном запуске workflow `Android APK Build & Release`) GitHub Actions автоматически собирает APK и публикует его в rolling-релиз `android-latest` вместе с `version.json`.
- Приложение проверяет `version.json` при запуске и по кнопке загрузки в шапке «Чаты».
- Для постоянной подписи релизов (чтобы обновления всегда ставились поверх без переустановки даже после истечения кэша Actions) можно добавить секреты репозитория: `ANDROID_KEYSTORE_BASE64`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`.

> **Примечание:** для production-сети без доверенной LAN рекомендуется перевести сервер на HTTPS/WSS и ограничить `cleartextTrafficPermitted="false"` в `res/xml/network_security_config.xml`.

## Дальнейшие улучшения для Android
- Запись и прослушивание голосовых сообщений (`Ogg/Opus`).
- Прикрепление фото/файлов из галереи и камеры.
- Read-only просмотр доски (Canvas), интерактивные кнопки таймера и покера в звонке.
- Полноэкранный интент / рингтон входящего звонка при заблокированном экране.
- Опциональный `crates/mobile-ffi` (`UniFFI` поверх `messenger-client-core`, где `KeyringTokenStorage` уже закрыт `cfg`), если потребуется общий SQLite/FTS5-кэш и `MultiPeerAudioMixer`.
