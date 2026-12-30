//! Pure file validation, extension allowlist, and HTTP byte-range parsing (zero external deps).

use crate::error::{DomainError, DomainResult};

pub const MAX_ATTACHMENTS_PER_MESSAGE: usize = 10;
pub const MAX_FILE_NAME_CHARS: usize = 255;

const ALLOWED_EXTENSIONS: &[(&str, &str)] = &[
    // Images (SVG intentionally excluded because it can execute scripts).
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("webp", "image/webp"),
    ("gif", "image/gif"),
    // Documents
    ("pdf", "application/pdf"),
    ("txt", "text/plain; charset=utf-8"),
    ("csv", "text/csv; charset=utf-8"),
    ("rtf", "application/rtf"),
    ("doc", "application/msword"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("xls", "application/vnd.ms-excel"),
    (
        "xlsx",
        "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    ),
    ("ppt", "application/vnd.ms-powerpoint"),
    (
        "pptx",
        "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
    ("ods", "application/vnd.oasis.opendocument.spreadsheet"),
    ("odp", "application/vnd.oasis.opendocument.presentation"),
    // Archives
    ("zip", "application/zip"),
    ("7z", "application/x-7z-compressed"),
    ("tar", "application/x-tar"),
    ("gz", "application/gzip"),
    // Audio & video
    ("ogg", "audio/ogg"),
    ("opus", "audio/ogg"),
    ("mp3", "audio/mpeg"),
    ("wav", "audio/wav"),
    ("m4a", "audio/mp4"),
    ("flac", "audio/flac"),
    ("mp4", "video/mp4"),
    ("webm", "video/webm"),
    ("mov", "video/quicktime"),
];

const BLOCKED_EXTENSIONS: &[&str] = &[
    "exe", "dll", "chm", "msi", "msp", "com", "bat", "cmd", "ps1", "psm1", "scr", "vbs", "vbe",
    "js", "mjs", "jse", "wsf", "wsh", "hta", "html", "htm", "xhtml", "svg", "svgz", "xml", "xsl",
    "php", "sh", "bash", "jar", "lnk", "reg", "pif",
];

/// Strips directory segments and control characters, bounding length to 255 characters.
pub fn sanitize_file_name(raw: &str) -> DomainResult<String> {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("");
    let cleaned: String = base
        .chars()
        .filter(|ch| !ch.is_control() && !matches!(ch, '"' | '<' | '>' | '|' | ':' | '*' | '?'))
        .collect::<String>()
        .trim()
        .trim_matches('.')
        .chars()
        .take(MAX_FILE_NAME_CHARS)
        .collect();
    if cleaned.is_empty() {
        return Err(DomainError::validation("file name must not be empty"));
    }
    Ok(cleaned)
}

/// Validates extension against an explicit allowlist and rejects active/executable types.
pub fn validate_file_extension(file_name: &str) -> DomainResult<(&'static str, &'static str)> {
    let Some((_, raw_ext)) = file_name.rsplit_once('.') else {
        return Err(DomainError::validation("file must have an extension"));
    };
    let ext = raw_ext.to_ascii_lowercase();
    if BLOCKED_EXTENSIONS.contains(&ext.as_str()) {
        return Err(DomainError::validation(format!(
            "file extension '.{ext}' is forbidden"
        )));
    }
    ALLOWED_EXTENSIONS
        .iter()
        .copied()
        .find(|(allowed, _)| *allowed == ext)
        .ok_or_else(|| DomainError::validation(format!("file extension '.{ext}' is not allowed")))
}

/// Rejects files whose leading bytes look like executables, HTML, SVG, or script payloads.
pub fn looks_like_dangerous_payload(head: &[u8]) -> bool {
    if head.starts_with(b"MZ")
        || head.starts_with(b"\x7fELF")
        || head.starts_with(b"\xfe\xed\xfa\xce")
        || head.starts_with(b"\xfe\xed\xfa\xcf")
        || head.starts_with(b"\xca\xfe\xba\xbe")
        || head.starts_with(b"#!/")
    {
        return true;
    }

    let prefix_len = head.len().min(512);
    let ascii = String::from_utf8_lossy(&head[..prefix_len])
        .trim_start()
        .to_ascii_lowercase();
    ascii.starts_with("<!doctype html")
        || ascii.starts_with("<html")
        || ascii.starts_with("<script")
        || ascii.starts_with("<svg")
        || (ascii.starts_with("<?xml") && ascii.contains("<svg"))
}

/// Ensures sniffed magic-byte MIME matches the claimed extension class (blocking disguised payloads).
pub fn is_sniffed_mime_compatible(ext: &str, sniffed_mime: Option<&str>) -> bool {
    let Some(mime) = sniffed_mime else {
        // Plain-text formats (txt, csv, rtf) have no binary magic signature.
        return matches!(ext, "txt" | "csv" | "rtf");
    };

    if matches!(
        mime,
        "application/vnd.microsoft.portable-executable"
            | "application/x-executable"
            | "application/x-elf"
            | "application/x-mach-binary"
            | "application/x-msdownload"
            | "application/x-sh"
            | "text/html"
            | "image/svg+xml"
    ) {
        return false;
    }

    match ext {
        "png" => mime == "image/png",
        "jpg" | "jpeg" => mime == "image/jpeg",
        "webp" => mime == "image/webp",
        "gif" => mime == "image/gif",
        "pdf" => mime == "application/pdf",
        "zip" | "docx" | "xlsx" | "pptx" | "odt" | "ods" | "odp" => {
            mime == "application/zip"
                || mime.starts_with("application/vnd.openxmlformats-officedocument")
                || mime.starts_with("application/vnd.oasis.opendocument")
        }
        "doc" | "xls" | "ppt" => {
            mime == "application/x-cfb"
                || mime == "application/msword"
                || mime == "application/vnd.ms-excel"
                || mime == "application/vnd.ms-powerpoint"
        }
        "7z" => mime == "application/x-7z-compressed",
        "tar" => mime == "application/x-tar",
        "gz" => mime == "application/gzip",
        "ogg" | "opus" => mime == "audio/ogg" || mime == "application/ogg" || mime == "video/ogg",
        "mp3" => mime == "audio/mpeg",
        "wav" => mime == "audio/wav" || mime == "audio/x-wav",
        "m4a" => mime == "audio/mp4" || mime == "audio/m4a" || mime == "video/mp4",
        "flac" => mime == "audio/flac" || mime == "audio/x-flac",
        "mp4" => mime == "video/mp4",
        "webm" => mime == "video/webm" || mime == "audio/webm",
        "mov" => mime == "video/quicktime" || mime == "video/mp4",
        "txt" | "csv" | "rtf" => mime.starts_with("text/") || mime == "application/rtf",
        _ => false,
    }
}

/// Parses a single HTTP `Range: bytes=...` header into an inclusive `(start, end)` byte range.
pub fn parse_byte_range(header_value: &str, total_len: u64) -> Option<(u64, u64)> {
    if total_len == 0 {
        return None;
    }
    let spec = header_value.trim().strip_prefix("bytes=")?;
    if spec.contains(',') {
        return None;
    }
    let (start_str, end_str) = spec.split_once('-')?;
    let start_str = start_str.trim();
    let end_str = end_str.trim();

    if start_str.is_empty() {
        let suffix: u64 = end_str.parse().ok()?;
        if suffix == 0 {
            return None;
        }
        let start = total_len.saturating_sub(suffix);
        return Some((start, total_len - 1));
    }

    let start: u64 = start_str.parse().ok()?;
    if start >= total_len {
        return None;
    }

    let end = if end_str.is_empty() {
        total_len - 1
    } else {
        let parsed: u64 = end_str.parse().ok()?;
        if parsed < start {
            return None;
        }
        parsed.min(total_len - 1)
    };
    Some((start, end))
}

/// Produces an ASCII-safe quoted filename for `Content-Disposition: attachment`.
pub fn ascii_content_disposition_name(file_name: &str) -> String {
    let safe: String = file_name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '.' | '-' | '_' | ' ') {
                ch
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = safe.trim();
    if trimmed.is_empty() {
        "download".to_owned()
    } else {
        trimmed.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_allowlist_blocks_executables_and_active_web_files() {
        assert!(validate_file_extension("report.pdf").is_ok());
        assert!(validate_file_extension("photo.PNG").is_ok());
        assert!(validate_file_extension("evil.dll").is_err());
        assert!(validate_file_extension("help.chm").is_err());
        assert!(validate_file_extension("xss.svg").is_err());
        assert!(validate_file_extension("page.html").is_err());
        assert!(validate_file_extension("run.exe").is_err());
        assert!(validate_file_extension("noext").is_err());
    }

    #[test]
    fn sanitize_strips_paths_and_control_chars() {
        assert_eq!(
            sanitize_file_name("../../etc/passwd.txt").unwrap_or_default(),
            "passwd.txt"
        );
        assert_eq!(
            sanitize_file_name("C:\\temp\\a\"b\r\n.pdf").unwrap_or_default(),
            "ab.pdf"
        );
    }

    #[test]
    fn detects_disguised_executable_and_svg_payloads() {
        assert!(looks_like_dangerous_payload(b"MZ\x90\x00"));
        assert!(looks_like_dangerous_payload(b"\x7fELF\x02\x01"));
        assert!(looks_like_dangerous_payload(
            b"  <svg xmlns='http://www.w3.org/2000/svg'><script/></svg>"
        ));
        assert!(looks_like_dangerous_payload(b"<!DOCTYPE html><html>"));
        assert!(!looks_like_dangerous_payload(b"%PDF-1.7\n"));
        assert!(!is_sniffed_mime_compatible("pdf", Some("image/png")));
        assert!(is_sniffed_mime_compatible("docx", Some("application/zip")));
        assert!(is_sniffed_mime_compatible("txt", None));
    }

    #[test]
    fn parses_valid_and_rejects_invalid_byte_ranges() {
        assert_eq!(parse_byte_range("bytes=0-9", 100), Some((0, 9)));
        assert_eq!(parse_byte_range("bytes=50-", 100), Some((50, 99)));
        assert_eq!(parse_byte_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_byte_range("bytes=90-500", 100), Some((90, 99)));
        assert_eq!(parse_byte_range("bytes=100-120", 100), None);
        assert_eq!(parse_byte_range("bytes=50-10", 100), None);
        assert_eq!(parse_byte_range("bytes=0-1, 2-3", 100), None);
        assert_eq!(parse_byte_range("bytes=0-0", 0), None);
    }
}
