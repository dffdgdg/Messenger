# messenger-rs

Чистая переработка корпоративного мессенджера **«ВнутрьСеть»** на Rust: единый Cargo workspace (`edition = "2024"`, `#![forbid(unsafe_code)]`, `clippy::pedantic`, `unwrap_used = "deny"`), типизированный протокол v1 (REST + WebSocket), PostgreSQL 17 с автомиграциями `sqlx::migrate!`, Redis 7.4, LiveKit SFU для звонков, headless `client-core` и десктопный клиент на `Iced 0.14`.

## Структура workspace

- `crates/protocol` — общие HTTP/WS контракты v1 (без I/O и UI-логики)
- `crates/domain` — чистая доменная модель, ACL, инварианты прав, валидация файлов и Ogg/Opus (0 внешних зависимостей)
- `crates/server-app` — use-cases и порты (`Auth`, `Admin`, `Messaging`, `Users`, `Search`, `Polls`, `Departments`, `Kanban`, `Files`, `Voice`, `Calls`)
- `crates/server-infra` — адаптеры (`sqlx`, `redis`, `argon2`, `jsonwebtoken`, `image` WebP-аватарки и миниатюры с кэшем, `audit_repo`, `kanban_repo`, `LiveKit` Twirp + HMAC-SHA1 `coturn`)
- `crates/server-api` — `axum` HTTP/WS сервер, встроенные автомиграции (`src/migrations.rs`), `/health`, **`/readyz` (PG + Redis)**, **Prometheus `/metrics`**, post-auth rate limiter, `TRUSTED_PROXIES`, фоновые воркеры (`file_deletion_outbox`, reaper `pending_uploads`, сброс истёкших статусов, планировщик отложенных сообщений), CLI `create_admin` и `seed_dev`
- `crates/media-engine` — pure-Rust аудио-основа (`ogg` RFC 7845, RMS `waveform`, `nnnoiseless` RNNoise + VAD, lock-free `rtrb`, `MultiPeerAudioMixer` с PLC)
- `crates/client-core` — headless-клиент (раздельные HTTP-клиенты `api`/`downloads`, single-flight refresh, WS с тикетами и backoff, SQLite WAL + FTS5 + offline outbox, `keyring`)
- `crates/desktop` — клиент на `Iced 0.14` поверх `client-core`, декомпозированный на модули:
  - `main.rs`, `types.rs`, `actions.rs`, `app_ws.rs`, `app_update.rs`, `app_tasks.rs`, `helpers.rs`
  - `view_chat/` (`mod`, `list_panel`, `feed`, `cards`, `composer`, `drawer`, `avatars`)
  - `view_pages/` (`mod`, `settings`, `profile`, `departments`, `kanban`, `admin`, `call`, `call_history`, `modals`, `picker`)
  - `view_shell.rs`, `style.rs`, `icons.rs`, `emoji_picker.rs`, `rich_text.rs`, `format.rs`, `audio.rs`, `call_audio.rs`, `gif_anim.rs`, `whiteboard.rs`, `whiteboard_export.rs`, `tray.rs`, `ui_state.rs`
  - `assets/fonts/` — встроенные шрифты **Microsoft Fluent UI System Icons** (`Regular` + `Filled`, MIT)
- `migrations/` — встроенные SQL-миграции PostgreSQL 17 (`0001`–`0014`, накатываются автоматически при старте сервера)
- `AGENTS.md` и [`docs/INDEX.md`](docs/INDEX.md) — полная модульная документация проекта (архитектура, безопасность/RBAC, API/WS, схема БД, `client-core`/`media-engine`, состояние UI, конфиги/операции, тесты, руководство пользователя и roadmap)
- `deploy/` — `docker-compose.yml` (профили `calls`, `app`), `Dockerfile.server`, `livekit.yaml`, `turnserver.conf`, `.env.example`
- `.github/workflows/ci.yml` — CI с реальными PostgreSQL 17 и Redis 7.4, `fmt`, `clippy -D warnings` и полным прогоном тестов

## Миграции БД (`migrations/`)

Сервер при старте вызывает `messenger_server_api::migrations::run_startup_migrations(&pool)` — на свежей БД накатываются все миграции автоматически; существующие БД без `_sqlx_migrations` безопасно подхватываются по маркерам схемы:

1. `0001_initial_schema.sql` — 16 базовых таблиц (`departments`, `users`, `chats`, `contact_pairs`, `messages`, `message_files`, `voice_messages`, `polls`, `refresh_tokens`, `pending_uploads`, `file_deletion_outbox` и др., `pg_trgm`, `TIMESTAMPTZ`).
2. `0002_admin_department.sql` — признак отдела администраторов (`is_admin_department`).
3. `0003_message_reactions.sql` — таблица реакций на сообщения.
4. `0004_audit_log.sql` — журнал действий администраторов (`admin_audit_logs`).
5. `0005_chat_permissions.sql` — гранулярные права участников чата (`allow_members_send`, `poll`, `pin`, `add`).
6. `0006_saved_messages.sql` — личный чат «Избранное» (`is_saved_messages` + уникальный частичный индекс на владельца).
7. `0007_user_chat_org.sql` — серверная синхронизация папок (`user_chat_folders`, `user_chat_folder_items`), архива, пометок «непрочитано» и черновиков (`user_chat_state`).
8. `0008_scheduled_messages.sql` — признак «тихих» сообщений (`messages.is_silent`) и приватная очередь отложенной отправки (`scheduled_messages`).
9. `0009_thread_index.sql` — частичный индекс `idx_messages_thread_root` (`chat_id, reply_to_message_id, id`) для тредов и подсчёта ответов.
10. `0010_call_history.sql` — постоянная история звонков (`call_history`, `call_history_participants`) для входящих/исходящих/пропущенных звонков и длительности.
11. `0011_department_kanban.sql` — канбан-доски отделов (`kanban_cards`).
12. `0012_kanban_v2.sql` — архив, ссылка на сообщение-источник, настройки и WIP-лимиты доски (`kanban_board_settings`), чек-листы (`kanban_checklist_items`) и комментарии (`kanban_comments`).
13. `0013_audit_log_department.sql` — колонка `department_id` и индексы на `admin_audit_logs` для многофакторной фильтрации аудита.
14. `0014_audit_log_historical_department.sql` — снятие FK на `admin_audit_logs.department_id`, чтобы исторические записи и `department.delete` сохраняли ID отдела после его удаления.

## Реализованные возможности

- **Переписка:** личные чаты, группы, чаты отделов, **«Избранное» (Saved Messages)**, многострочный композер (`text_editor`, `Shift+Enter` перенос строки или режим `Ctrl+Enter` в Настройках), ответы, **треды (ответы ветками в правой панели)** (`«N ответов ›»`, пункт меню «Обсудить в ветке», встроенный композер и live-обновление счётчика по WS), пересылка, редактирование (`↑` для последнего своего сообщения), удаление, закреплённые сообщения, **множественное выделение** (массовое копирование / пересылка / удаление), **реакции** (+ модалка «Кто отреагировал»), **кто прочитал** сообщение в группе (live по WS), черновики в «Чатах» и «Контактах», кликабельные ссылки, `@упоминания` с автодополнением и бейджами `@`, **форматирование Markdown** (`**жирный**`, `*курсив*`, `~~зачёркнутый~~`, `` `код` ``, блоки кода с кнопкой «Копировать», `> цитаты`), честные статусы прочтения **`✓ / ✓✓`**, **live-синхронизация папок / архива / черновиков / отметок «непрочитано»** по WS (`WorkspaceStateUpdated`), **превью ссылок (Open Graph)** с SSRF-защитой и кэшированием в Redis (`GET /api/v1/link-preview`), **тихие и отложенные сообщения** (ПКМ на кнопке отправки, пресеты, список в шапке чата с «Отправить сейчас» / «Отменить»), **виртуализация ленты и двустороннее скользящее окно** (`before` / `after` / `around`, окно до `240` сообщений, автовозврат к последним при отправке и кнопке `↓`), кликабельные разделители дат + **плавающая верхняя дата** и **календарь перехода к дате**, индикатор выключенного звука, **пометка «Непрочитанным»**, **пользовательские папки чатов** и **архив**, автоподгрузка истории вверх, фильтры списка (`Все` / `Непроч.` / `@` / `Группы` / `Отделы` / свои папки / `Архив`) и закрепление чатов.
- **Поиск:** мгновенная активация по клику, **выпадающее меню сверху в стиле Teams** (`Ctrl+K`) и встроенный поиск слева (`Ctrl+F`) с независимыми фильтрами (область, автор, чат, период, тип контента, отдел, статус «в сети»), сортировкой и клавиатурной навигацией `↑`/`↓`/`Enter`.
- **Медиа и файлы:** серверные WebP-миниатюры с кэшем и ACL (`GET /api/v1/files/{id}/thumbnail`), превью картинок в ленте и сетка альбомов, лайтбокс, системный выбор файлов, drag-and-drop, **миниатюры прикреплённых картинок и карточки файлов до отправки**, вставка картинок из буфера (`Ctrl+V`), запоминание скачанных файлов, встроенный предпросмотр текстовых файлов и кода.
- **Эмодзи:** полный сгруппированный пикер (`Недавние`, `Смайлы`, `Жесты`, `Сердца и эмоции`, `Работа`, `Разное`) с поиском и быстрым переходом по категориям + **автоподстановка `:shortcode` при наборе**.
- **Голосовые и звонки (Сцена показа + демонстрация экрана + активности + PiP):** `audio/ogg; codecs=opus` с waveform, перемоткой, скоростью `1× / 1.5× / 2×`, автопереходом к следующему голосовому, распознаванием текста; звонки на LiveKit SFU + `/ws/v1/calls/{call_id}/audio` с временным чатом, списком участников, **горячим переключением аудиоустройств и живым индикатором уровня микрофона**, **сохраняемой индивидуальной громкостью участников**, **автопереподключением** (ping/watchdog `25с`), RNNoise и **историей звонков** (`Ctrl+7`). В нижней панели звонка — **единое меню «Показать ▾» в стиле Discord** (строго один активный показ в Redis, подтверждение перехвата, автоочистка при выходе ведущего, нижняя полоска говорящих участников, **плавающий мини-плеер PiP поверх всех вкладок** с перетаскиванием и изменением размера `240×150..720×480`): **совместная доска в стиле Excalidraw** (хоткеи `H/V/R/D/O/A/L/P/T/E`, свойства, живые курсоры, `Undo/Redo`, SVG/PNG и «В чат»), **живая канбан-доска отдела** (`KanbanUpdated`), **демонстрация экрана/окна** (`xcap` с **Windows Graphics Capture (`wgc`)** и сериализованным `capture_image()` ~40–47 FPS, однопроходным bilinear-даунскейлом с `alpha = 255`, отдельным потоком JPEG-кодирования, предзагрузкой GPU-текстуры через `image::allocate()` без вспышек при >2 МБ, **захватом звука системы через WASAPI loopback (`cpal`)** с живым переключателем и смешиванием после RNNoise, пресетами `720p · 15/24 FPS` и `1080p · 15 FPS`, лимитом `15/30/60 мин` или без лимита с автоостановкой, живым индикатором FPS по `/ws/v1/calls/{call_id}/screen`) и **активности** (**Общий таймер** и **Покер планирования** со скрытыми до вскрытия оценками).
- **Десктоп и UX:** frameless-окно, официальные иконки **Microsoft Fluent UI System Icons** (`Regular` + `Filled`), 4 темы + палитра акцентов, **адаптивный/компактный режим** (до 360×480, нижняя навигация, выдвижная правая панель в среднем двухпанельном режиме), сохранение состояния интерфейса на каждый аккаунт (`ui_state_*.json`), **системный трей Windows** с бейджем непрочитанных и сворачиванием при закрытии, **встроенные системные звуки** (`sounds.rs` поверх `rodio`: сообщение, упоминание/ответ, звук отправки, рингтон звонка, вход/выход, мут/размут, старт/стоп показа экрана с настройками категорий, громкостью и предпрослушиванием), **всплывающие карточки уведомлений внутри окна** (стек с аватаром, группировкой по чатам, бейджами `@Упоминание` / `Ответ` и переходом в 1 клик) + **улучшенные Windows Toast** (группа/тег, атрибуция, троттлинг и `<audio silent='true'/>` без двойного сигнала), **тихие часы** («Не беспокоить» по расписанию), горячие клавиши (`Ctrl+1..6`, `Ctrl+Tab`/`Ctrl+Shift+Tab`, `Ctrl+F`, `Ctrl+K`, `Esc`).
- **Отделы и канбан-доски:** переключатель `Состав` | `Канбан-доска` в разделе «Отдел» (4 колонки, перетаскивание карточки целиком, WIP-лимиты `1..=100` и политики руководителя, чек-листы, комментарии, архив, создание задачи из сообщения в чате отдела, live WS-синхронизация `KanbanUpdated`, экспорт CSV/JSON).
- **Безопасность и админка:** `Argon2id`, `JWT` + ротация refresh-токенов (reuse detection), **управление активными сессиями** («Выйти на других устройствах»), **гранулярные права участников чата** с live WS-обновлением (`ChatPermissionsUpdated`), дерево отделов, управление сотрудниками, **журнал аудита администратора** (`/api/v1/admin/audit-logs`) с **многофакторными связанными фильтрами** (категория ↔ действие, отдел ↔ сотрудник, ID объекта, период с пресетами, текстовый поиск, быстрый фильтр по клику на метку) и **экспортом в CSV (UTF-8 BOM + защита от formula-injection) и JSON** (`/api/v1/admin/audit-logs/export`), **проверка готовности `/readyz`** (PG + Redis), **Prometheus-метрики `/metrics`** (активные WS, звонки, запросы/ошибки/латентность), post-auth и IP rate limiter.

## Быстрый старт (Windows, в 2 клика)

1. Скопируйте `deploy\.env.example` → `deploy\.env` и заполните секреты.
2. Запустите **[start_server.bat](start_server.bat)** — скрипт сам поднимет PostgreSQL и Redis в Docker (если они не запущены), подхватит переменные из `deploy\.env`, определит LiveKit (если запущен), применит миграции и запустит `target\release\messenger-server-api.exe` (или `debug`, если release-бинарник ещё не собран).
   - Принудительный debug-режим: `start_server.bat debug`
3. Запустите **[start_clients.bat](start_clients.bat)** — запустит рядом два профиля `alice` и `bob` (`target\release\messenger-desktop.exe` с fallback на `debug`).
   - Один профиль: `start_clients.bat alice`
   - Принудительный debug-режим: `start_clients.bat debug alice`

> Для первого заполнения локальной тестовой БД:
> - Администратор: `cargo run --release -p messenger-server-api --bin create_admin`
> - Демо-данные (`alice`/`bob`/`charlie`, пароль `DevPass!123`): `cargo run -p messenger-server-api --bin seed_dev`

### Ручной запуск / сборка release

```powershell
# Инфраструктура (PostgreSQL 17 + Redis 7.4)
cd deploy
docker compose up -d

# Сборка оптимизированных бинарников (со встроенными иконками, манифестом PerMonitorV2 и VS_VERSION_INFO)
cargo build --release -p messenger-server-api -p messenger-desktop

# Сборка Windows-установщика Inno Setup 6 (требуется ISCC.exe: winget install JRSoftware.InnoSetup)
powershell -ExecutionPolicy Bypass -File packaging\build_installer.ps1

# Полный стек в Docker (опциональные профили)
docker compose --profile app up -d --build
docker compose --profile app --profile calls up -d --build
```

> Примечание: в продакшене передайте пароль Redis в `livekit.yaml` (или закройте порт Redis), настройте `TRUSTED_PROXIES` на IP вашего reverse proxy и включите `COOKIE_SECURE=true` за HTTPS.

## Проверка

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
# с TEST_DATABASE_URL и TEST_REDIS_URL для интеграционных тестов:
cargo test --workspace -- --test-threads=1
```

Текущий статус тестов: `64` unit + `32` реальных PostgreSQL 17 / Redis 7.4 интеграционных тестов (`96 passed; 0 failed`).
