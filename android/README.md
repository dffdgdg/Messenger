# ВнутрьСеть Android (Wi-Fi / LAN MVP)

Нативный клиент **Kotlin + Jetpack Compose** без админки и тяжёлых инструментов — **сообщения, голосовые звонки (Opus + аппаратные AEC/NS) и просмотр демонстрации экрана с зумом**.

Использует чистый Java-кодек **Concentus** (`io.github.jaredmdobson:concentus`), поэтому **NDK / `cargo-ndk` для сборки APK не требуются**.

## Что умеет текущая версия
- Подключение к серверу по адресу в локальной Wi-Fi сети (`http://<IP-ПК>:8080`, настраивается прямо на экране входа).
- Авторизация с сохранением refresh-токена в Android Keystore (`EncryptedSharedPreferences`) и single-flight обновлением access-токена.
- Список чатов, поиск по чатам, счётчики непрочитанных, индикатор онлайн.
- Лента сообщений с ответами, реакциями, просмотром картинок (авторизованная загрузка с Bearer-токеном) и пагинацией.
- Входящие и исходящие голосовые звонки через `/ws/v1/calls/{call_id}/audio` (`48 kHz` mono, `20 ms` Opus, системные `AcousticEchoCanceler` + `NoiseSuppressor`, громкая связь/мут).
- Полноэкранный просмотр демонстрации экрана `/ws/v1/calls/{call_id}/screen` с щипковым зумом (pinch-to-zoom) и счётчиком FPS.
- `MessengerService` (Foreground Service) для удержания `/ws/v1` и звонка в локальной Wi-Fi сети без Google FCM.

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
