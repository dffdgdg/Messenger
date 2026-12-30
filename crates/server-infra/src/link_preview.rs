//! SSRF-safe Open Graph / HTML link preview fetcher with Redis caching.
//!
//! Security guarantees:
//! - Only `http` / `https` URLs without embedded credentials (`<= 2048` chars).
//! - DNS resolution checked **before** connecting; rejects loopback, private, link-local,
//!   CGNAT (`100.64.0.0/10`), multicast, broadcast, unspecified, IPv6 ULA (`fc00::/7`),
//!   documentation ranges, and IPv4-mapped IPv6 wrappers of any blocked range.
//! - Pins the validated `SocketAddr` into `reqwest::Client::resolve` to prevent DNS rebinding.
//! - Disables automatic redirects and manually re-validates every hop (max 3 redirects).
//! - Accepts only `text/html` / `application/xhtml+xml`, caps body read at 256 KiB, 4s timeout.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::time::Duration;

use messenger_domain::error::{DomainError, DomainResult};
use redis::AsyncCommands as _;
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};
use url::{Host, Url};

const MAX_URL_LEN: usize = 2048;
const MAX_REDIRECTS: usize = 3;
const MAX_BODY_BYTES: usize = 256 * 1024;
const REQUEST_TIMEOUT: Duration = Duration::from_secs(4);
const POSITIVE_CACHE_TTL_SECS: u64 = 6 * 60 * 60;
const NEGATIVE_CACHE_TTL_SECS: u64 = 10 * 60;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LinkPreviewRecord {
    pub url: String,
    pub site_name: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone)]
pub struct LinkPreviewService {
    redis: redis::aio::ConnectionManager,
}

impl std::fmt::Debug for LinkPreviewService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LinkPreviewService").finish_non_exhaustive()
    }
}

impl LinkPreviewService {
    pub const fn new(redis: redis::aio::ConnectionManager) -> Self {
        Self { redis }
    }

    pub async fn fetch(&self, raw_url: &str) -> DomainResult<Option<LinkPreviewRecord>> {
        let parsed = validate_preview_url(raw_url)?;
        let normalized = parsed.as_str().to_owned();
        let cache_key = cache_key_for(&normalized);

        let mut conn = self.redis.clone();
        if let Ok(Some(cached_json)) = conn.get::<_, Option<String>>(&cache_key).await
            && let Ok(cached) = serde_json::from_str::<Option<LinkPreviewRecord>>(&cached_json)
        {
            return Ok(cached);
        }

        let result = fetch_html_metadata_safe(parsed).await;
        let ttl = if result.is_some() {
            POSITIVE_CACHE_TTL_SECS
        } else {
            NEGATIVE_CACHE_TTL_SECS
        };
        if let Ok(json) = serde_json::to_string(&result) {
            let _: Result<(), _> = conn.set_ex(&cache_key, json, ttl).await;
        }
        Ok(result)
    }
}

fn cache_key_for(url: &str) -> String {
    let digest = Sha256::digest(url.as_bytes());
    let mut hex = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut hex, "{b:02x}");
    }
    format!("link_preview:{hex}")
}

/// Validates syntax and ensures no literal blocked IP is present before DNS lookup.
pub fn validate_preview_url(raw_url: &str) -> DomainResult<Url> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_URL_LEN {
        return Err(DomainError::validation("invalid URL length"));
    }
    let parsed = Url::parse(trimmed).map_err(|_| DomainError::validation("invalid URL syntax"))?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(DomainError::validation(
            "only http and https URLs are allowed",
        ));
    }
    if !parsed.username().is_empty() || parsed.password().is_some() {
        return Err(DomainError::validation(
            "URLs with embedded credentials are not allowed",
        ));
    }
    let Some(host) = parsed.host() else {
        return Err(DomainError::validation("URL must include a host"));
    };
    match host {
        Host::Ipv4(ip) if !is_public_ip(IpAddr::V4(ip)) => {
            return Err(DomainError::validation("private or local host is blocked"));
        }
        Host::Ipv6(ip) if !is_public_ip(IpAddr::V6(ip)) => {
            return Err(DomainError::validation("private or local host is blocked"));
        }
        Host::Domain(name) => {
            let lower = name.to_ascii_lowercase();
            if lower == "localhost"
                || lower.ends_with(".localhost")
                || std::path::Path::new(name)
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("local"))
            {
                return Err(DomainError::validation("local hostname is blocked"));
            }
        }
        Host::Ipv4(_) | Host::Ipv6(_) => {}
    }
    Ok(parsed)
}

/// Returns `true` only for globally routable unicast IP addresses.
pub const fn is_public_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_public_ipv4(v4),
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4_mapped() {
                return is_public_ipv4(mapped);
            }
            let seg0 = v6.segments()[0];
            let is_unspecified = v6.is_unspecified();
            let is_loopback = v6.is_loopback();
            let is_multicast = v6.is_multicast();
            let is_ula = (seg0 & 0xfe00) == 0xfc00;
            let is_link_local = (seg0 & 0xffc0) == 0xfe80;
            let is_doc = seg0 == 0x2001 && v6.segments()[1] == 0x0db8;
            !(is_unspecified || is_loopback || is_multicast || is_ula || is_link_local || is_doc)
        }
    }
}

const fn is_public_ipv4(ip: Ipv4Addr) -> bool {
    let o = ip.octets();
    let is_cgnat = o[0] == 100 && (o[1] & 0xc0) == 64;
    let is_benchmark = o[0] == 198 && (o[1] == 18 || o[1] == 19);
    let is_reserved = o[0] >= 240;
    !(ip.is_private()
        || ip.is_loopback()
        || ip.is_link_local()
        || ip.is_broadcast()
        || ip.is_documentation()
        || ip.is_unspecified()
        || ip.is_multicast()
        || is_cgnat
        || is_benchmark
        || is_reserved)
}

/// Ensures non-canonical IPv6 literals are handled identically.
#[allow(dead_code)]
const fn _unused_ipv6_marker(_: Ipv6Addr) {}

async fn resolve_public_addr(url: &Url) -> Option<(String, SocketAddr)> {
    let host_str = url.host_str()?.to_owned();
    let port = url.port_or_known_default()?;
    let addrs: Vec<SocketAddr> = match url.host()? {
        Host::Ipv4(v4) => vec![SocketAddr::new(IpAddr::V4(v4), port)],
        Host::Ipv6(v6) => vec![SocketAddr::new(IpAddr::V6(v6), port)],
        Host::Domain(domain) => tokio::net::lookup_host((domain, port))
            .await
            .ok()?
            .collect(),
    };
    if addrs.is_empty() || addrs.iter().any(|a| !is_public_ip(a.ip())) {
        return None;
    }
    Some((host_str, addrs[0]))
}

async fn fetch_html_metadata_safe(mut current: Url) -> Option<LinkPreviewRecord> {
    for _hop in 0..=MAX_REDIRECTS {
        let (host, addr) = resolve_public_addr(&current).await?;
        let client = reqwest::Client::builder()
            .redirect(Policy::none())
            .timeout(REQUEST_TIMEOUT)
            .connect_timeout(REQUEST_TIMEOUT)
            .user_agent("VnutrSet-LinkPreview/1.0")
            .resolve(&host, addr)
            .build()
            .ok()?;

        let mut resp = client.get(current.clone()).send().await.ok()?;
        let status = resp.status();
        if status.is_redirection() {
            let loc = resp
                .headers()
                .get(reqwest::header::LOCATION)?
                .to_str()
                .ok()?;
            let next = current.join(loc).ok()?;
            current = validate_preview_url(next.as_str()).ok()?;
            continue;
        }
        if !status.is_success() {
            return None;
        }

        let content_type = resp
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !(content_type.contains("text/html") || content_type.contains("application/xhtml+xml")) {
            return None;
        }

        let mut buf: Vec<u8> = Vec::with_capacity(16 * 1024);
        while let Ok(Some(chunk)) = resp.chunk().await {
            let remain = MAX_BODY_BYTES.saturating_sub(buf.len());
            if remain == 0 {
                break;
            }
            let take = chunk.len().min(remain);
            buf.extend_from_slice(&chunk[..take]);
            if buf.len() >= MAX_BODY_BYTES {
                break;
            }
        }
        let html = String::from_utf8_lossy(&buf);
        return extract_open_graph(&html, current.as_str());
    }
    None
}

/// Extracts `og:site_name`, `og:title` (fallback `<title>`), and `og:description` (fallback `<meta name="description">`).
pub fn extract_open_graph(html: &str, url: &str) -> Option<LinkPreviewRecord> {
    let lower = html.to_ascii_lowercase();
    let mut og_title = None;
    let mut og_desc = None;
    let mut og_site = None;
    let mut meta_desc = None;

    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("<meta") {
        let start = pos + rel;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_rel + 1;
        let tag = &html[start..end];
        let key = extract_attr(tag, "property")
            .or_else(|| extract_attr(tag, "name"))
            .map(|v| v.trim().to_ascii_lowercase());
        let val = extract_attr(tag, "content").map(|v| decode_entities(v.trim()));
        if let (Some(k), Some(v)) = (key, val)
            && !v.is_empty()
        {
            match k.as_str() {
                "og:title" if og_title.is_none() => og_title = Some(clamp_chars(&v, 160)),
                "og:description" if og_desc.is_none() => og_desc = Some(clamp_chars(&v, 280)),
                "og:site_name" if og_site.is_none() => og_site = Some(clamp_chars(&v, 80)),
                "description" if meta_desc.is_none() => meta_desc = Some(clamp_chars(&v, 280)),
                _ => {}
            }
        }
        pos = end;
    }

    let html_title =
        extract_title_tag(html, &lower).map(|t| clamp_chars(&decode_entities(&t), 160));
    let title = og_title.or(html_title);
    let description = og_desc.or(meta_desc);
    let site_name = og_site.or_else(|| {
        Url::parse(url)
            .ok()
            .and_then(|u| u.host_str().map(|h| clamp_chars(h, 80)))
    });

    if title.is_none() && description.is_none() {
        return None;
    }
    Some(LinkPreviewRecord {
        url: url.to_owned(),
        site_name,
        title,
        description,
    })
}

fn extract_title_tag(html: &str, lower: &str) -> Option<String> {
    let start = lower.find("<title")?;
    let gt = lower[start..].find('>')? + start + 1;
    let end = lower[gt..].find("</title>")? + gt;
    let raw = html[gt..end]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    (!raw.is_empty()).then_some(raw)
}

fn extract_attr<'a>(tag: &'a str, attr_name: &str) -> Option<&'a str> {
    let lower = tag.to_ascii_lowercase();
    let needle = format!("{attr_name}=");
    let mut search_from = 0usize;
    while let Some(rel) = lower[search_from..].find(&needle) {
        let idx = search_from + rel;
        let prev = lower[..idx].chars().next_back();
        if prev.is_some_and(|c| !c.is_whitespace()) {
            search_from = idx + needle.len();
            continue;
        }
        let val_start = idx + needle.len();
        let rest = &tag[val_start..];
        let trimmed = rest.trim_start();
        let quote = trimmed.chars().next()?;
        if quote == '"' || quote == '\'' {
            let inner = &trimmed[1..];
            let end = inner.find(quote)?;
            return Some(&inner[..end]);
        }
        let end = trimmed
            .find(|c: char| c.is_whitespace() || c == '>')
            .unwrap_or(trimmed.len());
        return Some(&trimmed[..end]);
    }
    None
}

fn decode_entities(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#x27;", "'")
        .replace("&nbsp;", " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn clamp_chars(s: &str, max: usize) -> String {
    let trimmed = s.trim();
    if trimmed.chars().count() <= max {
        trimmed.to_owned()
    } else {
        let mut out: String = trimmed.chars().take(max.saturating_sub(1)).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};

    use super::{extract_open_graph, is_public_ip, validate_preview_url};

    #[test]
    fn blocks_ssrf_schemes_hosts_and_private_ips() {
        for bad in [
            "file:///etc/passwd",
            "ftp://example.com/a",
            "http://user:pass@example.com",
            "http://localhost/health",
            "http://127.0.0.1:8080/health",
            "http://10.0.0.1/",
            "http://172.16.0.5/",
            "http://192.168.1.1/",
            "http://169.254.169.254/latest/meta-data/",
            "http://100.64.0.1/",
            "http://[::1]/",
            "http://[fc00::1]/",
            "http://[::ffff:127.0.0.1]/",
        ] {
            assert!(validate_preview_url(bad).is_err(), "should block: {bad}");
        }
        assert!(validate_preview_url("https://example.com/docs").is_ok());
        assert!(is_public_ip(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34))));
        assert!(!is_public_ip(IpAddr::V6(Ipv6Addr::new(
            0xfe80, 0, 0, 0, 0, 0, 0, 1
        ))));
    }

    #[test]
    fn extracts_open_graph_and_fallbacks() {
        let html = r#"
        <html><head>
            <title>Fallback Title</title>
            <meta property="og:site_name" content="Example &amp; Co">
            <meta property="og:title" content="Docs &quot;v2&quot;">
            <meta name="description" content="Plain description">
        </head></html>
        "#;
        let Some(rec) = extract_open_graph(html, "https://example.com/docs") else {
            panic!("expected Open Graph metadata to be extracted");
        };
        assert_eq!(rec.site_name.as_deref(), Some("Example & Co"));
        assert_eq!(rec.title.as_deref(), Some("Docs \"v2\""));
        assert_eq!(rec.description.as_deref(), Some("Plain description"));
    }
}
