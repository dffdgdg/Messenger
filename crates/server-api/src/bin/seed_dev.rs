//! Idempotent rich dev seed populating departments, 10 employees, direct/group chats,
//! replies, pinned messages, system events, polls, file attachments, and voice waveforms.
//!
//! Usage:
//! ```powershell
//! $env:DATABASE_URL = "postgres://..."
//! cargo run -p messenger-server-api --bin seed_dev
//! ```

use std::collections::HashMap;
use std::path::Path;

use chrono::{DateTime, Duration, Utc};
use messenger_server_app::ports::PasswordHasher as _;
use messenger_server_infra::password::Argon2PasswordHasher;
use sha2::{Digest as _, Sha256};
use sqlx::PgPool;
use sqlx::postgres::PgPoolOptions;

struct UserSeed {
    username: &'static str,
    surname: &'static str,
    name: &'static str,
    midname: &'static str,
    is_admin: bool,
    status: &'static str,
    dept: &'static str,
}

const DEPARTMENTS: &[(&str, &str)] = &[
    ("Дирекция", "alice"),
    ("Разработка", "alice"),
    ("HR (Отдел кадров)", "yana"),
    ("Дизайн", "sofia"),
    ("Продажи", "alex"),
    ("Бухгалтерия", "ekaterina"),
];

const USERS: &[UserSeed] = &[
    UserSeed {
        username: "alice",
        surname: "Иванова",
        name: "Алиса",
        midname: "Сергеевна",
        is_admin: true,
        status: "do_not_disturb",
        dept: "Дирекция",
    },
    UserSeed {
        username: "bob",
        surname: "Петров",
        name: "Борис",
        midname: "Олегович",
        is_admin: false,
        status: "online",
        dept: "Разработка",
    },
    UserSeed {
        username: "charlie",
        surname: "Сидоров",
        name: "Кирилл",
        midname: "Павлович",
        is_admin: false,
        status: "away",
        dept: "Разработка",
    },
    UserSeed {
        username: "yana",
        surname: "Васильева",
        name: "Яна",
        midname: "Романовна",
        is_admin: false,
        status: "online",
        dept: "HR (Отдел кадров)",
    },
    UserSeed {
        username: "dmitry",
        surname: "Смирнов",
        name: "Дмитрий",
        midname: "Андреевич",
        is_admin: false,
        status: "busy",
        dept: "Разработка",
    },
    UserSeed {
        username: "sofia",
        surname: "Морозова",
        name: "София",
        midname: "Викторовна",
        is_admin: false,
        status: "online",
        dept: "Дизайн",
    },
    UserSeed {
        username: "olga",
        surname: "Павлова",
        name: "Ольга",
        midname: "Ивановна",
        is_admin: false,
        status: "online",
        dept: "Дирекция",
    },
    UserSeed {
        username: "nikita",
        surname: "Волков",
        name: "Никита",
        midname: "Петрович",
        is_admin: false,
        status: "away",
        dept: "Продажи",
    },
    UserSeed {
        username: "ekaterina",
        surname: "Кузнецова",
        name: "Екатерина",
        midname: "Олеговна",
        is_admin: false,
        status: "online",
        dept: "Бухгалтерия",
    },
    UserSeed {
        username: "alex",
        surname: "Шихов",
        name: "Александр",
        midname: "Михайлович",
        is_admin: false,
        status: "online",
        dept: "Продажи",
    },
];

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_url = std::env::var("DATABASE_URL")
        .map_err(|_| "DATABASE_URL env var is required to run seed_dev")?;
    let dev_password = std::env::var("SEED_PASSWORD").unwrap_or_else(|_| "DevPass!123".to_owned());
    let uploads_dir = std::env::var("UPLOADS_DIR").unwrap_or_else(|_| "uploads".to_owned());

    let pool = PgPoolOptions::new()
        .max_connections(4)
        .connect(&db_url)
        .await?;
    let hasher = Argon2PasswordHasher::new()?;
    let password_hash = hasher.hash_password(dev_password.clone()).await?;

    let users = seed_users(&pool, &password_hash).await?;
    let depts = seed_departments(&pool, &users).await?;
    assign_user_departments(&pool, &users, &depts).await?;
    seed_group_chats(&pool, &users, Path::new(&uploads_dir)).await?;
    seed_direct_chats(&pool, &users, Path::new(&uploads_dir)).await?;

    println!(
        "Seed complete: {} users, {} departments (password={dev_password})",
        users.len(),
        depts.len()
    );
    Ok(())
}

async fn seed_users(
    pool: &PgPool,
    password_hash: &str,
) -> Result<HashMap<&'static str, i64>, sqlx::Error> {
    let mut map = HashMap::new();
    let now = Utc::now();
    for (idx, u) in USERS.iter().enumerate() {
        let last_seen = now - Duration::minutes(i64::try_from(idx * 47 + 5).unwrap_or(10));
        let id: i64 = sqlx::query_scalar(
            r"
            INSERT INTO users (username, surname, name, midname, password_hash, is_admin, status_type, last_online_at)
            VALUES ($1, $2, $3, $4, $5, $6, $7::user_status_type, $8)
            ON CONFLICT ((lower(username))) DO UPDATE SET
                surname = EXCLUDED.surname,
                name = EXCLUDED.name,
                midname = EXCLUDED.midname,
                is_admin = EXCLUDED.is_admin,
                status_type = EXCLUDED.status_type
            RETURNING id
            ",
        )
        .bind(u.username)
        .bind(u.surname)
        .bind(u.name)
        .bind(u.midname)
        .bind(password_hash)
        .bind(u.is_admin)
        .bind(u.status)
        .bind(last_seen)
        .fetch_one(pool)
        .await?;

        sqlx::query(
            "INSERT INTO user_settings (user_id, theme, notifications_enabled) \
             VALUES ($1, 'light', true) ON CONFLICT (user_id) DO NOTHING",
        )
        .bind(id)
        .execute(pool)
        .await?;

        map.insert(u.username, id);
    }
    Ok(map)
}

async fn seed_departments(
    pool: &PgPool,
    users: &HashMap<&'static str, i64>,
) -> Result<HashMap<&'static str, i64>, sqlx::Error> {
    let mut map = HashMap::new();
    for &(name, head_user) in DEPARTMENTS {
        let head_id = users.get(head_user).copied();
        let existing: Option<(i64, Option<i64>)> =
            sqlx::query_as("SELECT id, chat_id FROM departments WHERE name = $1 LIMIT 1")
                .bind(name)
                .fetch_optional(pool)
                .await?;

        let is_admin_dept = name == "Дирекция";
        let (dept_id, chat_id) = if let Some((did, cid)) = existing {
            sqlx::query(
                "UPDATE departments SET head_id = $2, is_admin_department = $3 WHERE id = $1",
            )
            .bind(did)
            .bind(head_id)
            .bind(is_admin_dept)
            .execute(pool)
            .await?;
            (did, cid)
        } else {
            let did: i64 = sqlx::query_scalar(
                "INSERT INTO departments (name, head_id, is_admin_department) VALUES ($1, $2, $3) RETURNING id",
            )
            .bind(name)
            .bind(head_id)
            .bind(is_admin_dept)
            .fetch_one(pool)
            .await?;
            (did, None)
        };

        let dept_chat_id = if let Some(cid) = chat_id {
            cid
        } else {
            let cid: i64 = sqlx::query_scalar(
                "INSERT INTO chats (type, name, created_by_id, show_history_for_new_members) \
                 VALUES ('department', $1, $2, true) RETURNING id",
            )
            .bind(format!("Отдел {name}"))
            .bind(head_id)
            .fetch_one(pool)
            .await?;
            sqlx::query("UPDATE departments SET chat_id = $2 WHERE id = $1")
                .bind(dept_id)
                .bind(cid)
                .execute(pool)
                .await?;
            let msg_id = insert_system_msg(
                pool,
                cid,
                head_id,
                None,
                "chat_created",
                Utc::now() - Duration::days(14),
            )
            .await?;
            update_chat_last(pool, cid, msg_id, Utc::now() - Duration::days(14)).await?;
            cid
        };

        for u in USERS.iter().filter(|u| u.dept == name) {
            if let Some(&uid) = users.get(u.username) {
                let role = if u.username == head_user {
                    "owner"
                } else {
                    "member"
                };
                sqlx::query(
                    "INSERT INTO chat_members (chat_id, user_id, role) \
                     VALUES ($1, $2, $3::chat_role) ON CONFLICT (chat_id, user_id) DO NOTHING",
                )
                .bind(dept_chat_id)
                .bind(uid)
                .bind(role)
                .execute(pool)
                .await?;
            }
        }
        map.insert(name, dept_id);
    }
    Ok(map)
}

async fn assign_user_departments(
    pool: &PgPool,
    users: &HashMap<&'static str, i64>,
    depts: &HashMap<&'static str, i64>,
) -> Result<(), sqlx::Error> {
    for u in USERS {
        if let (Some(&uid), Some(&did)) = (users.get(u.username), depts.get(u.dept)) {
            sqlx::query("UPDATE users SET department_id = $2 WHERE id = $1")
                .bind(uid)
                .bind(did)
                .execute(pool)
                .await?;
        }
    }
    Ok(())
}

async fn ensure_group_chat(
    pool: &PgPool,
    name: &str,
    owner_id: i64,
    member_ids: &[i64],
) -> Result<(i64, bool), sqlx::Error> {
    if let Some(id) = sqlx::query_scalar::<_, i64>(
        "SELECT id FROM chats WHERE type = 'group' AND name = $1 LIMIT 1",
    )
    .bind(name)
    .fetch_optional(pool)
    .await?
    {
        for &uid in member_ids {
            let role = if uid == owner_id { "owner" } else { "member" };
            sqlx::query(
                "INSERT INTO chat_members (chat_id, user_id, role) \
                 VALUES ($1, $2, $3::chat_role) ON CONFLICT (chat_id, user_id) DO NOTHING",
            )
            .bind(id)
            .bind(uid)
            .bind(role)
            .execute(pool)
            .await?;
        }
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM messages WHERE chat_id = $1")
            .bind(id)
            .fetch_one(pool)
            .await?;
        return Ok((id, count <= 2));
    }

    let id: i64 = sqlx::query_scalar(
        "INSERT INTO chats (type, name, created_by_id, show_history_for_new_members) \
         VALUES ('group', $1, $2, true) RETURNING id",
    )
    .bind(name)
    .bind(owner_id)
    .fetch_one(pool)
    .await?;

    for &uid in member_ids {
        let role = if uid == owner_id { "owner" } else { "member" };
        sqlx::query(
            "INSERT INTO chat_members (chat_id, user_id, role) \
             VALUES ($1, $2, $3::chat_role) ON CONFLICT (chat_id, user_id) DO NOTHING",
        )
        .bind(id)
        .bind(uid)
        .bind(role)
        .execute(pool)
        .await?;
    }
    Ok((id, true))
}

async fn ensure_direct_chat(pool: &PgPool, a: i64, b: i64) -> Result<(i64, bool), sqlx::Error> {
    let (low, high) = if a < b { (a, b) } else { (b, a) };
    if let Some(cid) = sqlx::query_scalar::<_, i64>(
        "SELECT chat_id FROM contact_pairs WHERE user_low = $1 AND user_high = $2",
    )
    .bind(low)
    .bind(high)
    .fetch_optional(pool)
    .await?
    {
        let count: i64 = sqlx::query_scalar("SELECT count(*) FROM messages WHERE chat_id = $1")
            .bind(cid)
            .fetch_one(pool)
            .await?;
        return Ok((cid, count == 0));
    }

    let cid: i64 = sqlx::query_scalar(
        "INSERT INTO chats (type, created_by_id, show_history_for_new_members) \
         VALUES ('direct', $1, true) RETURNING id",
    )
    .bind(a)
    .fetch_one(pool)
    .await?;
    sqlx::query("INSERT INTO contact_pairs (user_low, user_high, chat_id) VALUES ($1, $2, $3)")
        .bind(low)
        .bind(high)
        .bind(cid)
        .execute(pool)
        .await?;
    for uid in [a, b] {
        sqlx::query(
            "INSERT INTO chat_members (chat_id, user_id, role) \
             VALUES ($1, $2, 'member') ON CONFLICT (chat_id, user_id) DO NOTHING",
        )
        .bind(cid)
        .bind(uid)
        .execute(pool)
        .await?;
    }
    Ok((cid, true))
}

#[expect(
    clippy::too_many_arguments,
    reason = "dev seed helper specifying all message fields inline"
)]
async fn insert_msg(
    pool: &PgPool,
    chat_id: i64,
    sender_id: i64,
    content: Option<&str>,
    reply_to: Option<i64>,
    ts: DateTime<Utc>,
    pinned_by: Option<i64>,
    edited: bool,
) -> Result<i64, sqlx::Error> {
    let edited_at = edited.then(|| ts + Duration::minutes(2));
    let pinned_at = pinned_by.map(|_| ts + Duration::minutes(5));
    sqlx::query_scalar(
        r"
        INSERT INTO messages (chat_id, kind, sender_id, content, reply_to_message_id, created_at, edited_at, pinned_at, pinned_by_user_id)
        VALUES ($1, 'user', $2, $3, $4, $5, $6, $7, $8)
        RETURNING id
        ",
    )
    .bind(chat_id)
    .bind(sender_id)
    .bind(content)
    .bind(reply_to)
    .bind(ts)
    .bind(edited_at)
    .bind(pinned_at)
    .bind(pinned_by)
    .fetch_one(pool)
    .await
}

async fn insert_system_msg(
    pool: &PgPool,
    chat_id: i64,
    sender_id: Option<i64>,
    target_user_id: Option<i64>,
    event: &str,
    ts: DateTime<Utc>,
) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        r"
        INSERT INTO messages (chat_id, kind, sender_id, target_user_id, system_event_type, created_at)
        VALUES ($1, 'system', $2, $3, $4::system_event_type, $5)
        RETURNING id
        ",
    )
    .bind(chat_id)
    .bind(sender_id)
    .bind(target_user_id)
    .bind(event)
    .bind(ts)
    .fetch_one(pool)
    .await
}

async fn update_chat_last(
    pool: &PgPool,
    chat_id: i64,
    msg_id: i64,
    ts: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE chats SET last_message_id = $2, last_message_at = $3 WHERE id = $1")
        .bind(chat_id)
        .bind(msg_id)
        .bind(ts)
        .execute(pool)
        .await?;
    Ok(())
}

async fn mark_member_read(
    pool: &PgPool,
    chat_id: i64,
    user_id: i64,
    msg_id: i64,
    ts: DateTime<Utc>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE chat_members SET last_read_message_id = $3, last_read_at = $4 \
         WHERE chat_id = $1 AND user_id = $2",
    )
    .bind(chat_id)
    .bind(user_id)
    .bind(msg_id)
    .bind(ts)
    .execute(pool)
    .await?;
    Ok(())
}

fn write_seed_file(
    uploads_dir: &Path,
    key: &str,
    body: &[u8],
) -> Result<(i64, Vec<u8>), Box<dyn std::error::Error>> {
    let dest = uploads_dir.join(key);
    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&dest, body)?;
    let hash = Sha256::digest(body).to_vec();
    let size = i64::try_from(body.len()).unwrap_or(0);
    Ok((size, hash))
}

async fn attach_file(
    pool: &PgPool,
    uploads_dir: &Path,
    msg_id: i64,
    key: &str,
    file_name: &str,
    content_type: &str,
    body: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let (size, sha256) = write_seed_file(uploads_dir, key, body)?;
    sqlx::query(
        "INSERT INTO message_files (message_id, storage_key, file_name, content_type, size_bytes, sha256) \
         VALUES ($1, $2, $3, $4, $5, $6)",
    )
    .bind(msg_id)
    .bind(key)
    .bind(file_name)
    .bind(content_type)
    .bind(size)
    .bind(sha256)
    .execute(pool)
    .await?;
    Ok(())
}

async fn attach_voice(
    pool: &PgPool,
    uploads_dir: &Path,
    msg_id: i64,
    key: &str,
    duration_ms: i32,
    waveform: &[u8],
) -> Result<(), Box<dyn std::error::Error>> {
    let stub = b"OggS\x00\x02seed-voice-placeholder";
    let (size, _) = write_seed_file(uploads_dir, key, stub)?;
    sqlx::query(
        "INSERT INTO voice_messages (message_id, storage_key, mime_type, duration_ms, size_bytes, waveform) \
         VALUES ($1, $2, 'audio/ogg; codecs=opus', $3, $4, $5)",
    )
    .bind(msg_id)
    .bind(key)
    .bind(duration_ms)
    .bind(size)
    .bind(waveform)
    .execute(pool)
    .await?;
    Ok(())
}

async fn create_poll(
    pool: &PgPool,
    msg_id: i64,
    is_anonymous: bool,
    allows_multiple: bool,
    options: &[&str],
    votes: &[(usize, &[i64])],
) -> Result<(), sqlx::Error> {
    let poll_id: i64 = sqlx::query_scalar(
        "INSERT INTO polls (message_id, is_anonymous, allows_multiple_answers) \
         VALUES ($1, $2, $3) RETURNING id",
    )
    .bind(msg_id)
    .bind(is_anonymous)
    .bind(allows_multiple)
    .fetch_one(pool)
    .await?;

    let mut opt_ids = Vec::new();
    for (pos, text) in options.iter().enumerate() {
        let oid: i64 = sqlx::query_scalar(
            "INSERT INTO poll_options (poll_id, option_text, position) \
             VALUES ($1, $2, $3) RETURNING id",
        )
        .bind(poll_id)
        .bind(*text)
        .bind(i32::try_from(pos).unwrap_or(0))
        .fetch_one(pool)
        .await?;
        opt_ids.push(oid);
    }

    for &(opt_idx, voters) in votes {
        if let Some(&oid) = opt_ids.get(opt_idx) {
            for &uid in voters {
                sqlx::query(
                    "INSERT INTO poll_votes (poll_id, option_id, user_id) \
                     VALUES ($1, $2, $3) ON CONFLICT DO NOTHING",
                )
                .bind(poll_id)
                .bind(oid)
                .bind(uid)
                .execute(pool)
                .await?;
            }
        }
    }
    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "declarative Russian demo conversations across multiple group chats"
)]
async fn seed_group_chats(
    pool: &PgPool,
    users: &HashMap<&'static str, i64>,
    uploads_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let u = |name: &str| users[name];
    let all_ids: Vec<i64> = USERS.iter().map(|s| users[s.username]).collect();
    let now = Utc::now();

    // 1. Общий чат (rich showcase: pins, system events, poll, file, voice)
    let (general, _) = ensure_group_chat(pool, "Общий чат", u("alice"), &all_ids).await?;
    let general_has_poll: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM polls p JOIN messages m ON m.id = p.message_id WHERE m.chat_id = $1",
    )
    .bind(general)
    .fetch_one(pool)
    .await?;
    if general_has_poll == 0 {
        let d3 = now - Duration::days(3);
        let d1 = now - Duration::days(1);
        let t0 = now - Duration::minutes(95);

        let p1 = insert_msg(
            pool,
            general,
            u("alice"),
            Some("Добро пожаловать в новый корпоративный мессенджер ВнутрьСеть!"),
            None,
            d3,
            Some(u("alice")),
            false,
        )
        .await?;
        insert_system_msg(
            pool,
            general,
            Some(u("alice")),
            Some(u("yana")),
            "member_added",
            d3 + Duration::minutes(2),
        )
        .await?;
        let p2 = insert_msg(
            pool,
            general,
            u("bob"),
            Some("Отлично работает поиск по истории и закреплённые сообщения."),
            Some(p1),
            d3 + Duration::minutes(15),
            Some(u("alice")),
            true,
        )
        .await?;
        let _ = insert_msg(
            pool,
            general,
            u("sofia"),
            Some("Залила обновлённый гайд по стилю, посмотрите пожалуйста."),
            None,
            d1,
            None,
            false,
        )
        .await?;
        let file_msg = insert_msg(
            pool,
            general,
            u("sofia"),
            Some("Регламент оформления интерфейсов v2.4"),
            None,
            d1 + Duration::minutes(1),
            Some(u("alice")),
            false,
        )
        .await?;
        attach_file(
            pool,
            uploads_dir,
            file_msg,
            "seed/design_guide_v2.txt",
            "Гайд_дизайна_v2.4.txt",
            "text/plain",
            "ВнутрьСеть — гайд по стилю\nОсновной акцент: #2563EB\nСкругление карточек: 14px\n"
                .as_bytes(),
        )
        .await?;

        insert_system_msg(pool, general, Some(u("alex")), None, "call_started", t0).await?;
        insert_system_msg(
            pool,
            general,
            Some(u("alex")),
            None,
            "call_ended",
            t0 + Duration::minutes(18),
        )
        .await?;

        let poll_msg = insert_msg(
            pool,
            general,
            u("yana"),
            Some("Когда проводим общий демо-день?"),
            None,
            t0 + Duration::minutes(25),
            None,
            false,
        )
        .await?;
        create_poll(
            pool,
            poll_msg,
            false,
            false,
            &["Четверг 15:00", "Пятница 11:00", "Понедельник 16:00"],
            &[
                (0, &[u("alice"), u("bob"), u("sofia"), u("dmitry")]),
                (1, &[u("yana"), u("alex"), u("charlie")]),
                (2, &[u("nikita")]),
            ],
        )
        .await?;

        let voice_msg = insert_msg(
            pool,
            general,
            u("bob"),
            None,
            None,
            t0 + Duration::minutes(40),
            None,
            false,
        )
        .await?;
        let wf = [
            32, 80, 145, 210, 190, 95, 60, 175, 240, 220, 130, 88, 160, 195, 110, 50, 140, 200,
            180, 90, 65, 120, 170, 95, 45, 80, 60, 30,
        ];
        attach_voice(
            pool,
            uploads_dir,
            voice_msg,
            "seed/bob_general.ogg",
            24_000,
            &wf,
        )
        .await?;

        let last_read = insert_msg(
            pool,
            general,
            u("charlie"),
            Some("Проверил сборку на Windows — шрифты и кнопки стали заметно чётче."),
            Some(p2),
            t0 + Duration::minutes(55),
            None,
            false,
        )
        .await?;
        let m_un1 = insert_msg(
            pool,
            general,
            u("alex"),
            Some("Принял! Вечером скину чек-лист перед релизом."),
            None,
            t0 + Duration::minutes(70),
            None,
            false,
        )
        .await?;
        let m_un2 = insert_msg(
            pool,
            general,
            u("olga"),
            Some("Не забудьте обновить заметки по релизу для заказчика."),
            None,
            t0 + Duration::minutes(78),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, general, m_un2, t0 + Duration::minutes(78)).await?;
        mark_member_read(
            pool,
            general,
            u("alice"),
            last_read,
            t0 + Duration::minutes(56),
        )
        .await?;
        mark_member_read(pool, general, u("bob"), m_un1, t0 + Duration::minutes(72)).await?;
    }

    // 2. Релиз v2.0
    let dev_team = [
        u("alice"),
        u("bob"),
        u("charlie"),
        u("dmitry"),
        u("sofia"),
        u("alex"),
    ];
    let (release, fill_release) =
        ensure_group_chat(pool, "Релиз v2.0", u("alice"), &dev_team).await?;
    if fill_release {
        let d2 = now - Duration::days(2);
        let t = now - Duration::minutes(50);
        let r1 = insert_msg(
            pool,
            release,
            u("dmitry"),
            Some("Чек-лист релиза: миграции PG17, Redis healthcheck, загрузка файлов, rate limit."),
            None,
            d2,
            Some(u("alice")),
            false,
        )
        .await?;
        let _ = insert_msg(
            pool,
            release,
            u("bob"),
            Some("Все 47 интеграционных и unit-тестов зелёные."),
            Some(r1),
            d2 + Duration::minutes(12),
            Some(u("bob")),
            false,
        )
        .await?;
        let changelog = insert_msg(
            pool,
            release,
            u("alice"),
            Some("Собрала changelog и план отката."),
            None,
            t,
            Some(u("alice")),
            false,
        )
        .await?;
        attach_file(
            pool,
            uploads_dir,
            changelog,
            "seed/release_notes_v2.txt",
            "RELEASE_NOTES_v2.0.txt",
            "text/plain",
            "Релиз v2.0:\n- Новый клиент ВнутрьСеть на Rust/Iced\n- Потоковая загрузка файлов\n- Голосовые сообщения Ogg/Opus\n- Сигналинг SFU LiveKit\n".as_bytes(),
        )
        .await?;
        let poll_id = insert_msg(
            pool,
            release,
            u("alice"),
            Some("Какие модули проверяем в первую очередь? (можно несколько)"),
            None,
            t + Duration::minutes(10),
            None,
            false,
        )
        .await?;
        create_poll(
            pool,
            poll_id,
            true,
            true,
            &[
                "Авторизация и refresh",
                "Файлы и Range",
                "Опросы",
                "Поиск FTS5",
            ],
            &[
                (0, &[u("alice"), u("bob"), u("dmitry")]),
                (1, &[u("bob"), u("charlie")]),
                (2, &[u("sofia"), u("alex")]),
                (3, &[u("alice"), u("charlie"), u("dmitry")]),
            ],
        )
        .await?;
        let end_m = insert_msg(
            pool,
            release,
            u("alex"),
            Some("Готовы к демо в 16:00!"),
            None,
            t + Duration::minutes(24),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, release, end_m, t + Duration::minutes(24)).await?;
        mark_member_read(pool, release, u("alice"), r1, d2).await?;
    }

    // 3. Дизайн-ревью
    let design_team = [u("alice"), u("sofia"), u("bob"), u("yana")];
    let (design, fill_design) =
        ensure_group_chat(pool, "Дизайн-ревью", u("sofia"), &design_team).await?;
    if fill_design {
        let t = now - Duration::hours(5);
        insert_msg(
            pool,
            design,
            u("sofia"),
            Some("Скинула новые скрины без системной шапки окна — намного чище смотрится!"),
            None,
            t,
            Some(u("sofia")),
            false,
        )
        .await?;
        insert_msg(
            pool,
            design,
            u("sofia"),
            Some("Проверьте отступы в карточках Настроек и Профиля."),
            None,
            t + Duration::minutes(1),
            None,
            false,
        )
        .await?;
        let last = insert_msg(
            pool,
            design,
            u("bob"),
            Some("Hover на кнопках и синяя рамка фокуса супер работают."),
            None,
            t + Duration::minutes(19),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, design, last, t + Duration::minutes(19)).await?;
        mark_member_read(pool, design, u("alice"), last, t + Duration::minutes(20)).await?;
    }

    // 4. Планирование Q4
    let mgmt = [
        u("alice"),
        u("olga"),
        u("yana"),
        u("ekaterina"),
        u("alex"),
        u("nikita"),
    ];
    let (plan, fill_plan) = ensure_group_chat(pool, "Планирование Q4", u("olga"), &mgmt).await?;
    if fill_plan {
        let d4 = now - Duration::days(4);
        insert_system_msg(pool, plan, Some(u("olga")), None, "call_started", d4).await?;
        insert_system_msg(
            pool,
            plan,
            Some(u("olga")),
            None,
            "call_ended",
            d4 + Duration::minutes(42),
        )
        .await?;
        let csv_msg = insert_msg(
            pool,
            plan,
            u("ekaterina"),
            Some("Сводка бюджета на Q4 в приложении."),
            None,
            d4 + Duration::minutes(50),
            Some(u("olga")),
            false,
        )
        .await?;
        attach_file(
            pool,
            uploads_dir,
            csv_msg,
            "seed/budget_q4.csv",
            "Бюджет_Q4.csv",
            "text/csv",
            "Отдел,План\nРазработка,420000\nДизайн,180000\nHR,120000\nПродажи,260000\n".as_bytes(),
        )
        .await?;
        let last = insert_msg(
            pool,
            plan,
            u("nikita"),
            Some("План по продажам подтверждён, можно начинать."),
            None,
            d4 + Duration::hours(2),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, plan, last, d4 + Duration::hours(2)).await?;
    }

    Ok(())
}

#[expect(
    clippy::too_many_lines,
    reason = "declarative Russian demo direct conversations"
)]
async fn seed_direct_chats(
    pool: &PgPool,
    users: &HashMap<&'static str, i64>,
    uploads_dir: &Path,
) -> Result<(), Box<dyn std::error::Error>> {
    let u = |name: &str| users[name];
    let now = Utc::now();

    // alice <-> bob (long realistic dialogue with replies, edits, file, voice)
    let (alice_bob, seed_bob) = ensure_direct_chat(pool, u("alice"), u("bob")).await?;
    if seed_bob {
        let d2 = now - Duration::days(2);
        let d1 = now - Duration::days(1);
        let t = now - Duration::minutes(35);

        let m1 = insert_msg(
            pool,
            alice_bob,
            u("bob"),
            Some("Привет! Посмотрел новый UI ВнутрьСеть."),
            None,
            d2,
            None,
            false,
        )
        .await?;
        insert_msg(
            pool,
            alice_bob,
            u("bob"),
            Some("Без системной рамки окна стало прямо как на скринах."),
            None,
            d2 + Duration::minutes(1),
            None,
            false,
        )
        .await?;
        insert_msg(
            pool,
            alice_bob,
            u("alice"),
            Some("Отлично! Протестируй ещё сворачивание списка контактов."),
            Some(m1),
            d2 + Duration::minutes(6),
            None,
            false,
        )
        .await?;

        let f1 = insert_msg(
            pool,
            alice_bob,
            u("bob"),
            Some("Скинул пример конфига окружения для теста:"),
            None,
            d1,
            None,
            false,
        )
        .await?;
        attach_file(
            pool,
            uploads_dir,
            f1,
            "seed/notes_demo.txt",
            "Заметки_по_тесту.txt",
            "text/plain",
            "Проверить:\n1. Перетаскивание окна\n2. Поиск по чатам\n3. Смену темы Light/Dark\n4. Опросы\n".as_bytes(),
        )
        .await?;
        insert_msg(
            pool,
            alice_bob,
            u("alice"),
            Some("Спасибо, завтра на созвоне пройдёмся по всем пунктам."),
            None,
            d1 + Duration::minutes(14),
            None,
            true,
        )
        .await?;

        let vm = insert_msg(pool, alice_bob, u("bob"), None, None, t, None, false).await?;
        let wf = [
            20, 65, 110, 175, 220, 190, 140, 80, 120, 210, 240, 160, 90, 70, 150, 195, 130, 85,
            110, 160, 125, 70, 55, 90, 65, 40, 30, 18,
        ];
        attach_voice(pool, uploads_dir, vm, "seed/bob_direct.ogg", 12_000, &wf).await?;

        let last = insert_msg(
            pool,
            alice_bob,
            u("alice"),
            Some("Принято, уже открываю!"),
            None,
            t + Duration::minutes(4),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, alice_bob, last, t + Duration::minutes(4)).await?;
        mark_member_read(pool, alice_bob, u("alice"), last, t + Duration::minutes(4)).await?;
        mark_member_read(pool, alice_bob, u("bob"), vm, t + Duration::minutes(1)).await?;
    }

    // alice <-> yana (HR)
    let (alice_yana, seed_yana) = ensure_direct_chat(pool, u("alice"), u("yana")).await?;
    if seed_yana {
        let t = now - Duration::hours(3);
        insert_msg(
            pool,
            alice_yana,
            u("yana"),
            Some("Алиса, добрый день! Жду даты отпуска команды."),
            None,
            t,
            None,
            false,
        )
        .await?;
        let vm = insert_msg(
            pool,
            alice_yana,
            u("yana"),
            None,
            None,
            t + Duration::minutes(2),
            None,
            false,
        )
        .await?;
        let wf = [
            40, 95, 130, 180, 145, 70, 115, 200, 165, 90, 55, 140, 190, 155, 100, 65, 125, 175,
            120, 75, 45, 90, 110, 60, 40, 30, 25, 20,
        ];
        attach_voice(pool, uploads_dir, vm, "seed/yana_hr.ogg", 19_000, &wf).await?;
        let last = insert_msg(
            pool,
            alice_yana,
            u("alice"),
            Some("Отправлю таблицу сегодня до 18:00."),
            None,
            t + Duration::minutes(11),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, alice_yana, last, t + Duration::minutes(11)).await?;
        mark_member_read(pool, alice_yana, u("alice"), vm, t + Duration::minutes(5)).await?;
    }

    // alice <-> sofia (unread badge example!)
    let (alice_sofia, seed_sofia) = ensure_direct_chat(pool, u("alice"), u("sofia")).await?;
    if seed_sofia {
        let t = now - Duration::minutes(14);
        let first = insert_msg(
            pool,
            alice_sofia,
            u("alice"),
            Some("София, глянешь тёмную тему в настройках?"),
            None,
            t - Duration::minutes(30),
            None,
            false,
        )
        .await?;
        insert_msg(
            pool,
            alice_sofia,
            u("sofia"),
            Some("Да, посмотрела — контраст читается отлично!"),
            None,
            t - Duration::minutes(2),
            None,
            false,
        )
        .await?;
        let last = insert_msg(
            pool,
            alice_sofia,
            u("sofia"),
            Some("Осталось только чуть смягчить обводку в модалках."),
            None,
            t,
            None,
            false,
        )
        .await?;
        update_chat_last(pool, alice_sofia, last, t).await?;
        mark_member_read(
            pool,
            alice_sofia,
            u("alice"),
            first,
            t - Duration::minutes(29),
        )
        .await?;
    }

    // alice <-> dmitry
    let (alice_dmitry, seed_dmitry) = ensure_direct_chat(pool, u("alice"), u("dmitry")).await?;
    if seed_dmitry {
        let d1 = now - Duration::days(1) - Duration::hours(4);
        let last = insert_msg(
            pool,
            alice_dmitry,
            u("dmitry"),
            Some("Логи сервера чистые, Redis и Postgres оба healthy."),
            None,
            d1,
            None,
            false,
        )
        .await?;
        update_chat_last(pool, alice_dmitry, last, d1).await?;
        mark_member_read(pool, alice_dmitry, u("alice"), last, d1).await?;
    }

    // bob <-> charlie
    let (bob_charlie, seed_charlie) = ensure_direct_chat(pool, u("bob"), u("charlie")).await?;
    if seed_charlie {
        let t = now - Duration::hours(2);
        let m1 = insert_msg(
            pool,
            bob_charlie,
            u("charlie"),
            Some("Привет, скинь ссылку на стенд тестирования."),
            None,
            t,
            None,
            false,
        )
        .await?;
        let last = insert_msg(
            pool,
            bob_charlie,
            u("bob"),
            Some("http://127.0.0.1:8080 — сервер локально крутится."),
            Some(m1),
            t + Duration::minutes(5),
            None,
            false,
        )
        .await?;
        update_chat_last(pool, bob_charlie, last, t + Duration::minutes(5)).await?;
        mark_member_read(pool, bob_charlie, u("bob"), last, t + Duration::minutes(6)).await?;
    }

    Ok(())
}
