//! Bounded, MIT/Apache-2.0 `image` processing inside `spawn_blocking` (anti-decompression-bomb).

use std::io::Cursor;
use std::path::PathBuf;

use image::imageops::FilterType;
use image::{ImageFormat, ImageReader, Limits};
use messenger_domain::error::{DomainError, DomainResult};
use messenger_server_app::ports::ImageProcessor;

const MAX_SOURCE_DIMENSION: u32 = 4096;
const MAX_DECODE_ALLOC_BYTES: u64 = 64 * 1024 * 1024;
const AVATAR_SIZE_PX: u32 = 256;

#[derive(Debug, Clone, Copy, Default)]
pub struct RustImageProcessor;

impl RustImageProcessor {
    fn strict_limits() -> Limits {
        let mut limits = Limits::default();
        limits.max_image_width = Some(MAX_SOURCE_DIMENSION);
        limits.max_image_height = Some(MAX_SOURCE_DIMENSION);
        limits.max_alloc = Some(MAX_DECODE_ALLOC_BYTES);
        limits
    }
}

impl ImageProcessor for RustImageProcessor {
    async fn process_avatar_to_webp(&self, bytes: Vec<u8>) -> DomainResult<Vec<u8>> {
        tokio::task::spawn_blocking(move || {
            let mut reader = ImageReader::new(Cursor::new(bytes))
                .with_guessed_format()
                .map_err(|_| DomainError::validation("unsupported image format"))?;

            let Some(fmt) = reader.format() else {
                return Err(DomainError::validation("unrecognized image format"));
            };
            if !matches!(
                fmt,
                ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif
            ) {
                return Err(DomainError::validation(
                    "avatar must be PNG, JPEG, WebP, or GIF",
                ));
            }

            reader.limits(Self::strict_limits());
            let decoded = reader
                .decode()
                .map_err(|_| DomainError::validation("invalid or oversized image payload"))?;

            let resized = if decoded.width() > AVATAR_SIZE_PX || decoded.height() > AVATAR_SIZE_PX {
                decoded.resize(AVATAR_SIZE_PX, AVATAR_SIZE_PX, FilterType::Lanczos3)
            } else {
                decoded
            };

            let mut out = Cursor::new(Vec::new());
            resized
                .write_to(&mut out, ImageFormat::WebP)
                .map_err(|_| DomainError::internal("failed to encode avatar as WebP"))?;
            Ok(out.into_inner())
        })
        .await
        .map_err(|_| DomainError::internal("image processing task failed"))?
    }

    async fn read_image_dimensions(&self, path: PathBuf) -> Option<(u32, u32)> {
        tokio::task::spawn_blocking(move || {
            let mut reader = ImageReader::open(path).ok()?.with_guessed_format().ok()?;
            reader.limits(Self::strict_limits());
            reader.into_dimensions().ok()
        })
        .await
        .ok()
        .flatten()
    }

    async fn make_thumbnail_webp(&self, path: PathBuf, max_px: u32) -> DomainResult<Vec<u8>> {
        let clamped_max = max_px.clamp(64, 1024);
        tokio::task::spawn_blocking(move || {
            let mut reader = ImageReader::open(path)
                .map_err(|_| DomainError::not_found("stored image not found"))?
                .with_guessed_format()
                .map_err(|_| DomainError::validation("unsupported image format"))?;
            reader.limits(Self::strict_limits());
            let decoded = reader
                .decode()
                .map_err(|_| DomainError::validation("invalid or oversized image payload"))?;
            let resized = if decoded.width() > clamped_max || decoded.height() > clamped_max {
                decoded.resize(clamped_max, clamped_max, FilterType::Triangle)
            } else {
                decoded
            };
            let mut out = Cursor::new(Vec::new());
            resized
                .write_to(&mut out, ImageFormat::WebP)
                .map_err(|_| DomainError::internal("failed to encode thumbnail as WebP"))?;
            Ok(out.into_inner())
        })
        .await
        .map_err(|_| DomainError::internal("thumbnail processing task failed"))?
    }
}
