//! Streaming single-pass multipart uploads, authenticated Range downloads, and WebP avatars.

use std::io::SeekFrom;
use std::path::PathBuf;

use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, Multipart, Path, State};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::{TimeDelta, Utc};
use messenger_domain::error::DomainError;
use messenger_domain::file::{
    ascii_content_disposition_name, is_sniffed_mime_compatible, looks_like_dangerous_payload,
    parse_byte_range, sanitize_file_name, validate_file_extension,
};
use messenger_domain::ids::{ChatId, FileId, UserId};
use messenger_protocol::file::{AvatarUpdatedResponse, PendingUploadDto};
use messenger_server_app::ports::{ImageProcessor as _, PendingUploadRecord};
use messenger_server_infra::security::resolve_under_root;
use sha2::{Digest as _, Sha256};
use tokio::io::{AsyncSeekExt as _, AsyncWriteExt as _};
use tokio_util::io::ReaderStream;
use uuid::Uuid;

use crate::auth_extractor::CurrentUser;
use crate::error::ApiError;
use crate::state::AppState;

const SNIFF_HEAD_BYTES: usize = 8192;
const DEFAULT_UPLOAD_BODY_LIMIT: usize = 105 * 1024 * 1024;
const DEFAULT_AVATAR_BODY_LIMIT: usize = 12 * 1024 * 1024;

/// Deletes a newly streamed file if validation, quota, or DB insertion fails before commit.
struct TempFileGuard {
    path: PathBuf,
    armed: bool,
}

impl TempFileGuard {
    const fn new(path: PathBuf) -> Self {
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

impl Drop for TempFileGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_file(&self.path);
        }
    }
}

pub fn chat_upload_router() -> Router<AppState> {
    Router::new().route(
        "/{chat_id}/uploads",
        post(upload_file).layer(DefaultBodyLimit::max(DEFAULT_UPLOAD_BODY_LIMIT)),
    )
}

pub fn download_router() -> Router<AppState> {
    Router::new()
        .route("/{file_id}", get(download_file))
        .route("/{file_id}/thumbnail", get(download_thumbnail))
}

pub fn user_avatar_router() -> Router<AppState> {
    Router::new()
        .route(
            "/me/avatar",
            put(upload_avatar)
                .delete(delete_avatar)
                .layer(DefaultBodyLimit::max(DEFAULT_AVATAR_BODY_LIMIT)),
        )
        .route("/{user_id}/avatar", get(get_avatar))
}

fn generate_upload_token() -> (String, [u8; 32]) {
    let mut raw = [0_u8; 32];
    raw[..16].copy_from_slice(Uuid::new_v4().as_bytes());
    raw[16..].copy_from_slice(Uuid::new_v4().as_bytes());
    let token = URL_SAFE_NO_PAD.encode(raw);
    let hash: [u8; 32] = Sha256::digest(raw).into();
    (token, hash)
}

pub fn hash_upload_token(token: &str) -> Result<[u8; 32], ApiError> {
    let decoded = URL_SAFE_NO_PAD
        .decode(token.trim())
        .map_err(|_| ApiError::from(DomainError::validation("invalid upload token format")))?;
    if decoded.len() != 32 {
        return Err(ApiError::from(DomainError::validation(
            "invalid upload token length",
        )));
    }
    Ok(Sha256::digest(&decoded).into())
}

async fn upload_file(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(chat_id): Path<i64>,
    mut multipart: Multipart,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let chat = ChatId(chat_id);
    state
        .files
        .ensure_upload_allowed(chat, claims.user_id)
        .await?;

    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| DomainError::validation("invalid multipart upload payload"))?
    {
        if field.name() == Some("file") {
            return handle_upload_field(&state, chat, claims.user_id, field).await;
        }
    }
    Err(DomainError::validation("missing 'file' multipart field").into())
}

async fn stream_field_to_disk(
    field: &mut axum::extract::multipart::Field<'_>,
    dest_path: &std::path::Path,
    max_bytes: u64,
) -> Result<(u64, [u8; 32], Vec<u8>), ApiError> {
    let mut file = tokio::fs::File::create(dest_path)
        .await
        .map_err(|_| DomainError::internal("failed to create upload destination file"))?;
    let mut size_bytes = 0_u64;
    let mut hasher = Sha256::new();
    let mut head = Vec::with_capacity(SNIFF_HEAD_BYTES);

    while let Some(chunk) = field
        .chunk()
        .await
        .map_err(|_| DomainError::validation("failed while reading upload stream"))?
    {
        let next_size = size_bytes.saturating_add(chunk.len() as u64);
        if next_size > max_bytes {
            return Err(DomainError::validation(format!(
                "file exceeds max allowed size of {max_bytes} bytes"
            ))
            .into());
        }
        if head.len() < SNIFF_HEAD_BYTES {
            let take = (SNIFF_HEAD_BYTES - head.len()).min(chunk.len());
            head.extend_from_slice(&chunk[..take]);
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|_| DomainError::internal("failed while writing upload to disk"))?;
        size_bytes = next_size;
    }

    if size_bytes == 0 {
        return Err(DomainError::validation("uploaded file is empty").into());
    }
    file.flush()
        .await
        .map_err(|_| DomainError::internal("failed to flush uploaded file"))?;
    Ok((size_bytes, hasher.finalize().into(), head))
}

async fn handle_upload_field(
    state: &AppState,
    chat: ChatId,
    user_id: UserId,
    mut field: axum::extract::multipart::Field<'_>,
) -> Result<Response, ApiError> {
    let raw_name = field.file_name().unwrap_or("file").to_owned();
    let file_name = sanitize_file_name(&raw_name)?;
    let (ext, canonical_mime) = validate_file_extension(&file_name)?;

    let storage_key = format!("files/{}.{ext}", Uuid::new_v4());
    let dest_path = resolve_under_root(&state.uploads_dir, &storage_key)?;
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|_| DomainError::internal("failed to prepare uploads directory"))?;
    }

    let mut guard = TempFileGuard::new(dest_path.clone());
    let (size_bytes, sha256, head) =
        match stream_field_to_disk(&mut field, &dest_path, state.files.limits().max_file_bytes)
            .await
        {
            Ok(res) => res,
            Err(err) => {
                guard.cleanup_now().await;
                return Err(err);
            }
        };

    // Magic-byte & active-payload verification (never trust client Content-Type).
    if looks_like_dangerous_payload(&head) {
        guard.cleanup_now().await;
        return Err(DomainError::validation("dangerous file payload rejected").into());
    }
    let sniffed = infer::get(&head).map(|t| t.mime_type());
    if !is_sniffed_mime_compatible(ext, sniffed) {
        guard.cleanup_now().await;
        return Err(
            DomainError::validation("file content does not match declared extension").into(),
        );
    }

    let (width, height) = if matches!(ext, "png" | "jpg" | "jpeg" | "webp" | "gif") {
        match state.images.read_image_dimensions(dest_path).await {
            Some((w, h)) => (Some(w), Some(h)),
            None => (None, None),
        }
    } else {
        (None, None)
    };

    let (upload_token, token_hash) = generate_upload_token();
    let expires_at = Utc::now() + TimeDelta::seconds(state.files.limits().pending_ttl_seconds);
    let record = PendingUploadRecord {
        token_hash,
        user_id,
        chat_id: chat,
        storage_key,
        file_name: file_name.clone(),
        content_type: canonical_mime.to_owned(),
        size_bytes,
        sha256,
        width,
        height,
        expires_at,
    };

    if let Err(err) = state.files.register_pending_upload(&record).await {
        guard.cleanup_now().await;
        return Err(err.into());
    }
    guard.defuse();

    Ok((
        StatusCode::CREATED,
        Json(PendingUploadDto {
            upload_token,
            file_name,
            content_type: canonical_mime.to_owned(),
            size_bytes,
            width,
            height,
            expires_at,
        }),
    )
        .into_response())
}

async fn download_file(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(file_id): Path<i64>,
    headers: HeaderMap,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }

    let meta = state
        .files
        .authorize_download(FileId(file_id), claims.user_id)
        .await?;
    let path = resolve_under_root(&state.uploads_dir, &meta.storage_key)?;
    let mut file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| DomainError::not_found("stored file not found"))?;
    let disk_len = file
        .metadata()
        .await
        .map_err(|_| DomainError::internal("failed to stat stored file"))?
        .len();

    let safe_name = ascii_content_disposition_name(&meta.file_name);
    let disposition = format!("attachment; filename=\"{safe_name}\"");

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
            .map_err(|_| DomainError::internal("failed to seek stored file"))?;
        let limited = tokio::io::AsyncReadExt::take(file, slice_len);
        let stream = ReaderStream::new(limited);

        let mut resp = Response::builder()
            .status(StatusCode::PARTIAL_CONTENT)
            .header(header::CONTENT_TYPE, &meta.content_type)
            .header(header::CONTENT_LENGTH, slice_len.to_string())
            .header(header::ACCEPT_RANGES, "bytes")
            .header(
                header::CONTENT_RANGE,
                format!("bytes {start}-{end}/{disk_len}"),
            )
            .header(header::CONTENT_DISPOSITION, disposition)
            .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
            .body(Body::from_stream(stream))
            .map_err(|_| DomainError::internal("failed to build download response"))?;
        let _ = resp.headers_mut();
        return Ok(resp);
    }

    let stream = ReaderStream::new(file);
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, &meta.content_type)
        .header(header::CONTENT_LENGTH, disk_len.to_string())
        .header(header::ACCEPT_RANGES, "bytes")
        .header(header::CONTENT_DISPOSITION, disposition)
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from_stream(stream))
        .map_err(|_| DomainError::internal("failed to build download response").into())
}

async fn download_thumbnail(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(file_id): Path<i64>,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    if file_id <= 0 {
        return Err(DomainError::validation("invalid file id").into());
    }
    let meta = state
        .files
        .authorize_download(FileId(file_id), claims.user_id)
        .await?;
    if !meta.content_type.starts_with("image/") {
        return Err(DomainError::validation("thumbnails are only available for images").into());
    }

    let thumbs_dir = state.uploads_dir.join("thumbs");
    let thumb_path = thumbs_dir.join(format!("{file_id}.webp"));
    let bytes = if let Ok(cached) = tokio::fs::read(&thumb_path).await {
        cached
    } else {
        let orig_path = resolve_under_root(&state.uploads_dir, &meta.storage_key)?;
        let generated = state.images.make_thumbnail_webp(orig_path, 480).await?;
        if tokio::fs::create_dir_all(&thumbs_dir).await.is_ok() {
            let tmp_path = thumbs_dir.join(format!("{file_id}.webp.tmp"));
            if tokio::fs::write(&tmp_path, &generated).await.is_ok()
                && tokio::fs::rename(&tmp_path, &thumb_path).await.is_err()
            {
                let _ = tokio::fs::remove_file(&tmp_path).await;
            }
        }
        generated
    };

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/webp")
        .header(header::CONTENT_LENGTH, bytes.len().to_string())
        .header(header::CACHE_CONTROL, "private, max-age=86400")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from(bytes))
        .map_err(|_| DomainError::internal("failed to build thumbnail response").into())
}

async fn upload_avatar(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    mut multipart: Multipart,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }

    let mut raw_bytes = None;
    let max_bytes =
        usize::try_from(state.files.limits().max_avatar_bytes).unwrap_or(10 * 1024 * 1024);
    while let Some(mut field) = multipart
        .next_field()
        .await
        .map_err(|_| DomainError::validation("invalid multipart avatar payload"))?
    {
        if field.name() == Some("file") {
            let mut buf = Vec::new();
            while let Some(chunk) = field
                .chunk()
                .await
                .map_err(|_| DomainError::validation("failed reading avatar stream"))?
            {
                if buf.len().saturating_add(chunk.len()) > max_bytes {
                    return Err(DomainError::validation("avatar exceeds size limit").into());
                }
                buf.extend_from_slice(&chunk);
            }
            raw_bytes = Some(buf);
            break;
        }
    }

    let bytes =
        raw_bytes.ok_or_else(|| DomainError::validation("missing 'file' multipart field"))?;
    if bytes.is_empty() {
        return Err(DomainError::validation("avatar file is empty").into());
    }

    let webp = state.images.process_avatar_to_webp(bytes).await?;
    let storage_key = format!("avatars/{}.webp", Uuid::new_v4());
    let dest_path = resolve_under_root(&state.uploads_dir, &storage_key)?;
    if let Some(parent) = dest_path.parent() {
        tokio::fs::create_dir_all(parent)
            .await
            .map_err(|_| DomainError::internal("failed to prepare avatars directory"))?;
    }
    tokio::fs::write(&dest_path, &webp)
        .await
        .map_err(|_| DomainError::internal("failed to write avatar file"))?;
    let mut guard = TempFileGuard::new(dest_path);

    if let Err(err) = state
        .files
        .swap_user_avatar(claims.user_id, Some(&storage_key))
        .await
    {
        guard.cleanup_now().await;
        return Err(err.into());
    }
    guard.defuse();

    Ok((
        StatusCode::OK,
        Json(AvatarUpdatedResponse {
            avatar_url: Some(format!("/api/v1/users/{}/avatar", claims.user_id)),
        }),
    )
        .into_response())
}

async fn delete_avatar(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    state.files.swap_user_avatar(claims.user_id, None).await?;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn get_avatar(
    State(state): State<AppState>,
    CurrentUser(claims): CurrentUser,
    Path(user_id): Path<i64>,
) -> Result<Response, ApiError> {
    if let Err(resp) = state.rate_limiter.check_user(claims.user_id) {
        return Ok(resp);
    }
    let key = state
        .files
        .get_user_avatar_key(UserId(user_id))
        .await?
        .ok_or_else(|| DomainError::not_found("avatar not found"))?;
    let path = resolve_under_root(&state.uploads_dir, &key)?;
    let file = tokio::fs::File::open(&path)
        .await
        .map_err(|_| DomainError::not_found("avatar file not found"))?;
    let len = file
        .metadata()
        .await
        .map_err(|_| DomainError::internal("failed to stat avatar file"))?
        .len();
    let stream = ReaderStream::new(file);

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/webp")
        .header(header::CONTENT_LENGTH, len.to_string())
        .header(header::CACHE_CONTROL, "private, max-age=3600")
        .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
        .body(Body::from_stream(stream))
        .map_err(|_| DomainError::internal("failed to build avatar response").into())
}
