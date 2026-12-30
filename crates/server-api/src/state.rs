use std::collections::HashMap;
use std::net::IpAddr;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use messenger_domain::ids::UserId;
use tokio::sync::mpsc;
use uuid::Uuid;

use messenger_server_app::admin::AdminUserService;
use messenger_server_app::auth::{AuthConfig, AuthService};
use messenger_server_app::calls::CallService;
use messenger_server_app::features::{
    DepartmentService, PollService, SearchService, UserDirectoryService,
};
use messenger_server_app::files::{FileService, UploadLimits};
use messenger_server_app::kanban::KanbanService;
use messenger_server_app::messaging::MessagingService;
use messenger_server_app::voice::VoiceService;
use messenger_server_infra::audit_repo::PgAuditLogRepo;
use messenger_server_infra::auth_repo::PgAuthRepository;
use messenger_server_infra::call_history_repo::PgCallHistoryRepo;
use messenger_server_infra::call_store::RedisCallStore;
use messenger_server_infra::chat_repo::PgChatRepository;
use messenger_server_infra::department_repo::PgDepartmentRepository;
use messenger_server_infra::file_repo::PgFileRepository;
use messenger_server_infra::image_proc::RustImageProcessor;
use messenger_server_infra::jwt::JwtTokenIssuer;
use messenger_server_infra::kanban_repo::PgKanbanRepository;
use messenger_server_infra::link_preview::LinkPreviewService;
use messenger_server_infra::livekit::{LiveKitConfig, LiveKitProvider};
use messenger_server_infra::message_repo::PgMessageRepository;
use messenger_server_infra::password::Argon2PasswordHasher;
use messenger_server_infra::poll_repo::PgPollRepository;
use messenger_server_infra::redis_store::{RedisPresenceStore, RedisPubSubBus, RedisWsTicketStore};
use messenger_server_infra::scheduled_repo::PgScheduledRepo;
use messenger_server_infra::user_search_repo::{PgSearchRepository, PgUserDirectoryRepository};
use messenger_server_infra::voice_repo::PgVoiceRepository;
use messenger_server_infra::workspace_repo::PgWorkspaceStateRepo;
use sqlx::PgPool;

use crate::rate_limit::{RateLimitConfig, RateLimiter};
use crate::realtime::RedisRealtimePublisher;

pub type DefaultAuthService =
    AuthService<PgAuthRepository, Argon2PasswordHasher, JwtTokenIssuer, RedisWsTicketStore>;
pub type DefaultAdminUserService =
    AdminUserService<PgAuthRepository, PgAuthRepository, Argon2PasswordHasher>;
pub type DefaultMessagingService =
    MessagingService<PgChatRepository, PgMessageRepository, RedisRealtimePublisher>;
pub type DefaultUserDirectoryService =
    UserDirectoryService<PgUserDirectoryRepository, RedisRealtimePublisher>;
pub type DefaultSearchService = SearchService<PgChatRepository, PgSearchRepository>;
pub type DefaultPollService =
    PollService<PgChatRepository, PgPollRepository, RedisRealtimePublisher>;
pub type DefaultDepartmentService = DepartmentService<PgDepartmentRepository>;
pub type DefaultKanbanService =
    KanbanService<PgDepartmentRepository, PgKanbanRepository, RedisRealtimePublisher>;
pub type DefaultFileService = FileService<PgChatRepository, PgFileRepository>;
pub type DefaultVoiceService =
    VoiceService<PgChatRepository, PgVoiceRepository, RedisRealtimePublisher>;
pub type DefaultCallService = CallService<
    PgChatRepository,
    RedisCallStore,
    LiveKitProvider,
    RedisRealtimePublisher,
    PgCallHistoryRepo,
>;

#[derive(Debug, Clone)]
pub struct AppStateOptions {
    pub cookie_secure: bool,
    pub uploads_dir: PathBuf,
    pub upload_limits: UploadLimits,
    pub rate_limits: RateLimitConfig,
    pub trusted_proxies: Vec<IpAddr>,
    pub livekit: LiveKitConfig,
}

impl Default for AppStateOptions {
    fn default() -> Self {
        Self {
            cookie_secure: true,
            uploads_dir: PathBuf::from("uploads"),
            upload_limits: UploadLimits::default(),
            rate_limits: RateLimitConfig::default(),
            trusted_proxies: Vec::new(),
            livekit: LiveKitConfig::disabled_dev(),
        }
    }
}

type AudioRoomPeers = HashMap<UserId, (Uuid, mpsc::Sender<Vec<u8>>)>;

/// In-memory low-latency binary Opus frame relay per active call (bounded queues drop stale frames).
#[derive(Clone, Default)]
pub struct CallAudioHub {
    rooms: Arc<Mutex<HashMap<Uuid, AudioRoomPeers>>>,
}

impl std::fmt::Debug for CallAudioHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallAudioHub").finish_non_exhaustive()
    }
}

impl CallAudioHub {
    pub fn register(
        &self,
        call_id: Uuid,
        user_id: UserId,
        conn_id: Uuid,
        tx: mpsc::Sender<Vec<u8>>,
    ) {
        if let Ok(mut rooms) = self.rooms.lock() {
            rooms
                .entry(call_id)
                .or_default()
                .insert(user_id, (conn_id, tx));
        }
    }

    pub fn unregister(&self, call_id: Uuid, user_id: UserId, conn_id: Uuid) {
        if let Ok(mut rooms) = self.rooms.lock()
            && let Some(room) = rooms.get_mut(&call_id)
        {
            let matches_conn = room
                .get(&user_id)
                .is_some_and(|(existing, _)| *existing == conn_id);
            if matches_conn {
                room.remove(&user_id);
            }
            if room.is_empty() {
                rooms.remove(&call_id);
            }
        }
    }

    pub fn has_peer(&self, call_id: Uuid, user_id: UserId) -> bool {
        self.rooms.lock().is_ok_and(|rooms| {
            rooms
                .get(&call_id)
                .is_some_and(|r| r.contains_key(&user_id))
        })
    }

    pub fn active_rooms_and_peers(&self) -> (usize, usize) {
        self.rooms.lock().map_or((0, 0), |rooms| {
            let room_count = rooms.len();
            let peer_count = rooms.values().map(HashMap::len).sum();
            (room_count, peer_count)
        })
    }

    pub fn broadcast_except(&self, call_id: Uuid, sender_id: UserId, packet: &[u8]) {
        if let Ok(rooms) = self.rooms.lock()
            && let Some(room) = rooms.get(&call_id)
        {
            for (&peer_id, (_, tx)) in room {
                if peer_id != sender_id {
                    let _ = tx.try_send(packet.to_vec());
                }
            }
        }
    }
}

/// In-memory low-latency binary JPEG screen-share relay per active call.
#[derive(Default)]
struct ScreenRoomState {
    peers: AudioRoomPeers,
    last_frame: Option<(UserId, Vec<u8>)>,
    /// Short-lived cache `(presenter_id, expires_at, fetched_at)` avoiding Redis hits per frame.
    cached_presenter: Option<(
        Option<UserId>,
        Option<chrono::DateTime<chrono::Utc>>,
        std::time::Instant,
    )>,
}

#[derive(Clone, Default)]
pub struct CallScreenHub {
    rooms: Arc<Mutex<HashMap<Uuid, ScreenRoomState>>>,
}

impl std::fmt::Debug for CallScreenHub {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CallScreenHub").finish_non_exhaustive()
    }
}

impl CallScreenHub {
    pub fn register(
        &self,
        call_id: Uuid,
        user_id: UserId,
        conn_id: Uuid,
        tx: mpsc::Sender<Vec<u8>>,
    ) {
        if let Ok(mut rooms) = self.rooms.lock() {
            rooms
                .entry(call_id)
                .or_default()
                .peers
                .insert(user_id, (conn_id, tx));
        }
    }

    pub fn unregister(&self, call_id: Uuid, user_id: UserId, conn_id: Uuid) {
        if let Ok(mut rooms) = self.rooms.lock()
            && let Some(room) = rooms.get_mut(&call_id)
        {
            let matches_conn = room
                .peers
                .get(&user_id)
                .is_some_and(|(existing, _)| *existing == conn_id);
            if matches_conn {
                room.peers.remove(&user_id);
            }
            if room.peers.is_empty() {
                rooms.remove(&call_id);
            }
        }
    }

    pub fn clear_frame(&self, call_id: Uuid) {
        if let Ok(mut rooms) = self.rooms.lock()
            && let Some(room) = rooms.get_mut(&call_id)
        {
            room.last_frame = None;
            room.cached_presenter = None;
        }
    }

    pub fn cache_presenter(
        &self,
        call_id: Uuid,
        presenter_id: Option<UserId>,
        expires_at: Option<chrono::DateTime<chrono::Utc>>,
    ) {
        if let Ok(mut rooms) = self.rooms.lock()
            && let Some(room) = rooms.get_mut(&call_id)
        {
            room.cached_presenter = Some((presenter_id, expires_at, std::time::Instant::now()));
        }
    }

    pub fn cached_presenter_if_fresh(
        &self,
        call_id: Uuid,
    ) -> Option<(Option<UserId>, Option<chrono::DateTime<chrono::Utc>>)> {
        self.rooms.lock().ok().and_then(|rooms| {
            let (pres, exp, at) = rooms.get(&call_id)?.cached_presenter?;
            (at.elapsed() < std::time::Duration::from_millis(350)).then_some((pres, exp))
        })
    }

    pub fn get_last_frame(&self, call_id: Uuid) -> Option<(UserId, Vec<u8>)> {
        self.rooms
            .lock()
            .ok()
            .and_then(|rooms| rooms.get(&call_id)?.last_frame.clone())
    }

    pub fn broadcast_and_cache(&self, call_id: Uuid, sender_id: UserId, packet: &[u8]) {
        if let Ok(mut rooms) = self.rooms.lock()
            && let Some(room) = rooms.get_mut(&call_id)
        {
            room.last_frame = Some((sender_id, packet.to_vec()));
            for (&peer_id, (_, tx)) in &room.peers {
                if peer_id != sender_id {
                    let _ = tx.try_send(packet.to_vec());
                }
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct AppState {
    pub auth: Arc<DefaultAuthService>,
    pub admin_users: Arc<DefaultAdminUserService>,
    pub messaging: Arc<DefaultMessagingService>,
    pub users: Arc<DefaultUserDirectoryService>,
    pub search: Arc<DefaultSearchService>,
    pub polls: Arc<DefaultPollService>,
    pub departments: Arc<DefaultDepartmentService>,
    pub kanban: Arc<DefaultKanbanService>,
    pub files: Arc<DefaultFileService>,
    pub voices: Arc<DefaultVoiceService>,
    pub calls: Arc<DefaultCallService>,
    pub call_audio: CallAudioHub,
    pub call_screen: CallScreenHub,
    pub realtime: Arc<RedisRealtimePublisher>,
    pub audit_repo: Arc<PgAuditLogRepo>,
    pub scheduled_repo: Arc<PgScheduledRepo>,
    pub link_preview: Arc<LinkPreviewService>,
    pub workspace_repo: Arc<PgWorkspaceStateRepo>,
    pub file_repo: Arc<PgFileRepository>,
    pub images: Arc<RustImageProcessor>,
    pub uploads_dir: PathBuf,
    pub rate_limiter: Arc<RateLimiter>,
    pub trusted_proxies: Arc<Vec<IpAddr>>,
    pub tokens: Arc<JwtTokenIssuer>,
    pub ws_tickets: Arc<RedisWsTicketStore>,
    pub presence: Arc<RedisPresenceStore>,
    pub redis_client: redis::Client,
    pub pool: PgPool,
    pub metrics: Arc<crate::metrics::ServerMetrics>,
    pub cookie_secure: bool,
}

impl AppState {
    /// Wires all production/test services cleanly with default upload, rate-limit, and call policies.
    pub fn wire(
        pool: PgPool,
        redis_client: redis::Client,
        redis_conn: redis::aio::ConnectionManager,
        hasher: Arc<Argon2PasswordHasher>,
        tokens: Arc<JwtTokenIssuer>,
        cookie_secure: bool,
    ) -> Self {
        Self::wire_with_options(
            pool,
            redis_client,
            redis_conn,
            hasher,
            tokens,
            AppStateOptions {
                cookie_secure,
                ..AppStateOptions::default()
            },
        )
    }

    pub fn wire_with_options(
        pool: PgPool,
        redis_client: redis::Client,
        redis_conn: redis::aio::ConnectionManager,
        hasher: Arc<Argon2PasswordHasher>,
        tokens: Arc<JwtTokenIssuer>,
        opts: AppStateOptions,
    ) -> Self {
        let auth_repo = Arc::new(PgAuthRepository::new(pool.clone()));
        let chat_repo = Arc::new(PgChatRepository::new(pool.clone()));
        let message_repo = Arc::new(PgMessageRepository::new(pool.clone()));
        let user_repo = Arc::new(PgUserDirectoryRepository::new(pool.clone()));
        let search_repo = Arc::new(PgSearchRepository::new(pool.clone()));
        let poll_repo = Arc::new(PgPollRepository::new(pool.clone()));
        let dept_repo = Arc::new(PgDepartmentRepository::new(pool.clone()));
        let kanban_repo = Arc::new(PgKanbanRepository::new(pool.clone()));
        let file_repo = Arc::new(PgFileRepository::new(pool.clone()));
        let audit_repo = Arc::new(PgAuditLogRepo::new(pool.clone()));
        let scheduled_repo = Arc::new(PgScheduledRepo::new(pool.clone()));
        let workspace_repo = Arc::new(PgWorkspaceStateRepo::new(pool.clone()));
        let call_history_repo = Arc::new(PgCallHistoryRepo::new(pool.clone()));
        let voice_repo = Arc::new(PgVoiceRepository::new(pool.clone()));

        let ws_tickets = Arc::new(RedisWsTicketStore::new(redis_conn.clone()));
        let presence = Arc::new(RedisPresenceStore::new(redis_conn.clone()));
        let call_store = Arc::new(RedisCallStore::new(redis_conn.clone()));
        let link_preview = Arc::new(LinkPreviewService::new(redis_conn.clone()));
        let realtime = Arc::new(RedisRealtimePublisher::new(RedisPubSubBus::new(redis_conn)));
        let livekit = Arc::new(
            LiveKitProvider::new(opts.livekit)
                .unwrap_or_else(|_| unreachable!("static reqwest builder config is valid")),
        );

        Self {
            auth: Arc::new(AuthService::new(
                Arc::clone(&auth_repo),
                Arc::clone(&hasher),
                Arc::clone(&tokens),
                Arc::clone(&ws_tickets),
                AuthConfig::default(),
            )),
            admin_users: Arc::new(AdminUserService::new(
                Arc::clone(&auth_repo),
                auth_repo,
                hasher,
            )),
            messaging: Arc::new(MessagingService::new(
                Arc::clone(&chat_repo),
                message_repo,
                Arc::clone(&realtime),
            )),
            users: Arc::new(UserDirectoryService::new(user_repo, Arc::clone(&realtime))),
            search: Arc::new(SearchService::new(Arc::clone(&chat_repo), search_repo)),
            polls: Arc::new(PollService::new(
                Arc::clone(&chat_repo),
                poll_repo,
                Arc::clone(&realtime),
            )),
            departments: Arc::new(DepartmentService::new(Arc::clone(&dept_repo))),
            kanban: Arc::new(KanbanService::new(
                dept_repo,
                kanban_repo,
                Arc::clone(&realtime),
            )),
            files: Arc::new(FileService::new(
                Arc::clone(&chat_repo),
                Arc::clone(&file_repo),
                opts.upload_limits,
            )),
            voices: Arc::new(VoiceService::new(
                Arc::clone(&chat_repo),
                voice_repo,
                Arc::clone(&realtime),
            )),
            calls: Arc::new(CallService::new(
                chat_repo,
                call_store,
                livekit,
                Arc::clone(&realtime),
                call_history_repo,
            )),
            call_audio: CallAudioHub::default(),
            call_screen: CallScreenHub::default(),
            realtime,
            audit_repo,
            scheduled_repo,
            link_preview,
            workspace_repo,
            file_repo,
            images: Arc::new(RustImageProcessor),
            uploads_dir: opts.uploads_dir,
            rate_limiter: Arc::new(RateLimiter::new(opts.rate_limits)),
            trusted_proxies: Arc::new(opts.trusted_proxies),
            tokens,
            ws_tickets,
            presence,
            redis_client,
            pool,
            metrics: Arc::new(crate::metrics::ServerMetrics::new()),
            cookie_secure: opts.cookie_secure,
        }
    }
}
