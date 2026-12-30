//! Streaming Ogg/Opus voice-message upload, Range download, and chat listing routes.

use std::io::SeekFrom;

use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path, Query, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse as _, Response};
use axum::routing::{get, post};
use messenger_domain::error::DomainError;
use messenger_domain::file::parse_byte_range;
use messenger_domain::ids::{ChatId, MessageId};
use messenger_domain::validation::clamp_page_size;
use messenger_domain::voice::{
    MAX_VOICE_BYTES, VOICE_MIME_TYPE, is_ogg_opus_header, validate_voice_metadata,
};
use messenger_protocol::message::MessageDto;
use messenger_server_app::ports::NewVoiceMessage;
use messenger_server_infra::security::resolve_under_root;
use serde::Deserialize;
use tokio::io::{AsyncSeekExt as _, AsyncWriteExt as _};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::mapping::to_message_dto;
use crate::state::AppState;

const VOICE_BODY_LIMIT: usize = 18 * 1024 * 1024;
const HEAD_SNIFF_LEN: usize = 512;

#[derive(Debug, Deserialize)]
pub struct ListVoiceQuery {
    pub before_id: Option<i64>,
    pub limit: Option<u32>,
}

pub fn chat_router() -> Router<AppState> {
    Router::new()
        .route(
            "/{chat_id}/voice",
            post(upload_voice).layer(DefaultBodyLimit::max(VOICE_BODY_LIMIT)),
        )
        .route("/{chat_id}/voices", get(list_voices))
}

pub fn router() -> Router<AppState> {
    Router::new()
        .route("/{message_id}", get(stream_voice))
        .route("/{message_id}/transcribe", post(transcribe_voice))
}

#[derive(Debug, serde::Serialize)]
pub struct VoiceTranscriptDto {
    pub message_id: messenger_protocol::ids::MessageId,
    pub text: String,
}

#[derive(Debug, Deserialize)]
struct SttResponse {
    text: String,
}

struct VoiceFileGuard {
    path: std::path::PathBuf,
    armed: bool,
}

impl VoiceFileGuard {
    const fn new(path: std::path::PathBuf) -> Self {
        Self { path, armed: true }
    }

    const fn defuse(&mut self) {
        self.armed = false;
    }

    async fn cleanup_now(&mut self) {
        if self.armed {
            self.armed = false;
            let _ = tokio::fs::remove_file(&self.path).await;
        }
    }
}

impl Drop for VoiceFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

async fn upload_voice(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    multipart: Multipart,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let chat = ChatId(chat_id);
    state.voices.ensure_can_upload(chat, claims.user_id).await?;

    let (saved, duration_ms, waveform, reply_to) =
        parse_voice_multipart(&state.uploads_dir, multipart).await?;
    let Some((storage_key, mut guard, size_bytes)) = saved else {
        return Err(DomainError::validation("missing 'file' multipart field").into());
    };
    let Some(dur) = duration_ms else {
        guard.cleanup_now().await;
        return Err(DomainError::validation("missing 'duration_ms' field").into());
    };
    if let Err(err) = validate_voice_metadata(dur, &waveform) {
        guard.cleanup_now().await;
        return Err(err.into());
    }

    let msg = match state
        .voices
        .create_voice_message(&NewVoiceMessage {
            chat_id: chat,
            sender_id: claims.user_id,
            storage_key,
            mime_type: VOICE_MIME_TYPE.to_owned(),
            duration_ms: dur,
            size_bytes,
            waveform,
            reply_to_message_id: reply_to,
        })
        .await
    {
        Ok(m) => m,
        Err(err) => {
            guard.cleanup_now().await;
            return Err(err.into());
        }
    };
    guard.defuse();

    Ok((StatusCode::CREATED, Json(to_message_dto(msg))).into_response())
}

type VoiceUploadParsed = (
    Option<(String, VoiceFileGuard, u64)>,
    Option<u32>,
    Vec<u8>,
    Option<MessageId>,
);

async fn parse_voice_multipart(
    uploads_dir: &std::path::Path,
    mut multipart: Multipart,
) -> Result<VoiceUploadParsed, ApiError> {
    let mut duration_ms: Option<u32> = None;
    let mut waveform: Vec<u8> = Vec::new();
    let mut reply_to: Option<MessageId> = None;
    let mut saved: Option<(String, VoiceFileGuard, u64)> = None;

    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| DomainError::validation("invalid multipart voice payload"))?
    {
        match field.name() {
            Some("duration_ms") => {
                let raw = field
                    .text()
                    .await
                    .map_err(|_| DomainError::validation("invalid duration_ms field"))?;
                duration_ms = Some(raw.trim().parse::<u32>().map_err(|_| {
                    DomainError::validation("duration_ms must be a positive integer")
                })?);
            }
            Some("waveform") => {
                let raw = field
                    .text()
                    .await
                    .map_err(|_| DomainError::validation("invalid waveform field"))?;
                waveform = serde_json::from_str::<Vec<u8>>(raw.trim())
                    .map_err(|_| DomainError::validation("waveform must be a JSON array of u8"))?;
            }
            Some("reply_to_message_id") => {
                let raw = field
                    .text()
                    .await
                    .map_err(|_| DomainError::validation("invalid reply_to_message_id field"))?;
                let trimmed = raw.trim();
                if !trimmed.is_empty() {
                    let parsed = trimmed
                        .parse::<i64>()
                        .map_err(|_| DomainError::validation("invalid reply_to_message_id"))?;
                    reply_to = Some(MessageId(parsed));
                }
            }
            Some("file") => {
                let storage_key = format!("voice/{}.ogg", Uuid::new_v4());
                let dest = resolve_under_root(uploads_dir, &storage_key)?;
                if let Some(parent) = dest.parent() {
                    tokio::fs::create_dir_all(parent)
                        .await
                        .map_err(|_| DomainError::internal("failed to prepare voice directory"))?;
                }
                let mut guard = VoiceFileGuard::new(dest.clone());
                let (size_bytes, head) = match stream_voice_file(&mut field, &dest).await {
                    Ok(res) => res,
                    Err(err) => {
                        guard.cleanup_now().await;
                        return Err(err);
                    }
                };
                if !is_ogg_opus_header(&head) {
                    guard.cleanup_now().await;
                    return Err(DomainError::validation(
                        "voice message must be a valid Ogg/Opus stream",
                    )
                    .into());
                }
                saved = Some((storage_key, guard, size_bytes));
            }
            _ => {}
        }
    }

    Ok((saved, duration_ms, waveform, reply_to))
}

async fn stream_voice_file(
    field: &mut axum::extract::multipart::Field<'_>,
    dest: &std::path::Path,
) -> Result<(u64, Vec<u8>), ApiError> {
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|_| DomainError::internal("failed to create voice destination file"))?;
    let mut size_bytes = 0_u64;
    let mut head = Vec::with_capacity(HEAD_SNIFF_LEN);
    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|_| DomainError::validation("failed reading voice stream"))?
    {
        let next = size_bytes.saturating_add(chunk.len() as u64);
        if next > MAX_VOICE_BYTES {
            return Err(DomainError::validation("voice message exceeds size limit").into());
        }
        if head.len() < HEAD_SNIFF_LEN {
            let take = (HEAD_SNIFF_LEN - head.len()).min(chunk.len());
            head.extend_from_slice(&chunk[..take]);
        }
        file.write_all(&chunk)
            .await
            .map_err(|_| DomainError::internal("failed writing voice stream"))?;
        size_bytes = next;
    }
    if size_bytes == 0 {
        return Err(DomainError::validation("voice file is empty").into());
    }
    file.flush()
        .await
        .map_err(|_| DomainError::internal("failed flushing voice file"))?;
    Ok((size_bytes, head))
}

async fn stream_voice(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(message_id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let meta = state
        .voices
        .authorize_download(MessageId(message_id), claims.user_id)
        .await?;
    let path = resolve_under_root(&state.uploads_dir, &meta.storage_key)?;
    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| DomainError::not_found("voice file not found"))?;
    let disk_len = file
        .metadata()
        .await
        .map_err(|_| DomainError::internal("failed to stat voice file"))?
        .len();

    if let Some(range_raw) = headers.get(header::RANGE).and_then(|v| v.to_str().ok()) {
        let Some((start, end)) = parse_byte_range(range_raw, disk_len) else {
            let mut resp = StatusCode::RANGE_NOT_SATISFIABLE.into_response();
            if let Ok(val) = HeaderValue::from_str(&format!("bytes */{disk_len}")) {
                resp.headers_mut().insert(header::CONTENT_RANGE, val);
            }
            return Ok(resp);
        };
        let slice_len = end - start + 1;
        file.seek(SeekFrom::Start(start))
            .await
            .map_err(|_| DomainError::internal("failed seeking voice file"))?;
        let limited = tokio::io::AsyncReadExt::take(file, slice_len);
        return Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_TYPE, &meta.mime_type)
            .header(header::CONTENT_LENGTH, slice_len.to_string())
            .header(header::ACCEPT_RANGES, "bytes")
            .header(
                header::CONTENT_RANGE,
                format!("bytes {start}-{end}/{disk_len}"),
            )
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Body::from_stream(ReaderStream::new(limited)))
            .map_err(|_| DomainError::internal("failed building voice response").into());
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, &meta.mime_type)
        .header(header::CONTENT_LENGTH, disk_len.to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from_stream(ReaderStream::new(file)))
        .map_err(|_| DomainError::internal("failed building voice response").into())
}

async fn list_voices(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    Query(q): Query<ListVoiceQuery>,
) -> Result<Json<Vec<MessageDto>>, ApiError> {
    let limit = clamp_page_size(q.limit, 20);
    let items = state
        .voices
        .list_chat_voices(
            ChatId(chat_id),
            claims.user_id,
            q.before_id.map(MessageId),
            limit,
        )
        .await?;
    Ok(Json(items.into_iter().map(to_message_dto).collect()))
}

async fn transcribe_voice(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(message_id): Path<i64>,
) -> Result<Json<VoiceTranscriptDto>, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Err(ApiError::from(DomainError::validation(format!(
            "rate limit exceeded ({})",
            resp.status()
        ))));
    }
    let meta = state
        .voices
        .authorize_download(MessageId(message_id), claims.user_id)
        .await?;
    let stt_url = std::env::var("STT_API_URL")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            DomainError::validation(
                "STT_NOT_CONFIGURED: задайте STT_API_URL (OpenAI-совместимый /v1/audio/transcriptions, например локальный whisper.cpp server)",
            )
        })?;
    let model = std::env::var("STT_MODEL")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "whisper-1".to_owned());
    let api_key = std::env::var("STT_API_KEY")
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let path = resolve_under_root(&state.uploads_dir, &meta.storage_key)?;
    let bytes = tokio::fs::read(&path)
        .await
        .map_err(|_| DomainError::not_found("voice file not found"))?;
    let part = reqwest::multipart::Part::bytes(bytes)
        .file_name(format!("voice_{message_id}.ogg"))
        .mime_str("audio/ogg")
        .map_err(|_| DomainError::internal("invalid audio mime type"))?;
    let form = reqwest::multipart::Form::new()
        .text("model", model)
        .text("language", "ru")
        .part("file", part);

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|_| DomainError::internal("failed to build STT HTTP client"))?;
    let mut req = client.post(&stt_url).multipart(form);
    if let Some(key) = api_key {
        req = req.bearer_auth(key);
    }
    let resp = req
        .send()
        .await
        .map_err(|e| DomainError::internal(format!("STT request failed: {e}")))?;
    if !resp.status().is_success() {
        let code = resp.status();
        let body = resp.text().await.unwrap_or_default();
        return Err(DomainError::internal(format!("STT server returned {code}: {body}")).into());
    }
    let parsed: SttResponse = resp
        .json()
        .await
        .map_err(|e| DomainError::internal(format!("invalid STT response: {e}")))?;
    Ok(Json(VoiceTranscriptDto {
        message_id: messenger_protocol::ids::MessageId(message_id),
        text: parsed.text.trim().to_owned(),
    }))
}
