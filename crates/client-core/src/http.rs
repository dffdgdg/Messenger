//! Immutable HTTP client pair isolating short API requests from long streaming downloads.

use reqwest::Client;
use url::Url;

use crate::ClientConfig;
use crate::error::{ClientError, ClientResult};

#[derive(Debug, Clone)]
pub struct HttpClients {
    pub base_url: Url,
    pub server_key: String,
    pub api: Client,
    pub downloads: Client,
}

impl HttpClients {
    pub fn build(config: &ClientConfig) -> ClientResult<Self> {
        let base_url = normalize_base_url(&config.api_base_url)?;
        let server_key = base_url.origin().ascii_serialization();

        let api = Client::builder()
            .connect_timeout(config.connect_timeout)
            .timeout(config.api_timeout)
            .build()
            .map_err(|e| ClientError::Network(format!("failed to build API client: {e}")))?;

        // No total `.timeout(...)` so large file transfers never fail after 30s.
        let downloads = Client::builder()
            .connect_timeout(config.connect_timeout)
            .read_timeout(config.download_read_timeout)
            .build()
            .map_err(|e| ClientError::Network(format!("failed to build download client: {e}")))?;

        Ok(Self {
            base_url,
            server_key,
            api,
            downloads,
        })
    }

    pub fn endpoint(&self, path: &str) -> ClientResult<Url> {
        self.base_url
            .join(path.trim_start_matches('/'))
            .map_err(|e| ClientError::InvalidUrl(e.to_string()))
    }

    pub fn ws_url(&self, path: &str, ticket: &str) -> ClientResult<Url> {
        let mut url = self.endpoint(path)?;
        let ws_scheme = match url.scheme() {
            "http" => "ws",
            "https" => "wss",
            other => {
                return Err(ClientError::InvalidUrl(format!(
                    "unsupported URL scheme: {other}"
                )));
            }
        };
        url.set_scheme(ws_scheme).map_err(|()| {
            ClientError::InvalidUrl("failed to switch scheme to ws/wss".to_owned())
        })?;
        url.query_pairs_mut().append_pair("ticket", ticket);
        Ok(url)
    }
}

pub fn normalize_base_url(raw: &str) -> ClientResult<Url> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(ClientError::InvalidUrl("server URL is empty".to_owned()));
    }
    let mut url = Url::parse(trimmed).map_err(|e| ClientError::InvalidUrl(e.to_string()))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(ClientError::InvalidUrl(format!(
            "expected http or https scheme, got '{}'",
            url.scheme()
        )));
    }
    if !url.path().ends_with('/') {
        let path = format!("{}/", url.path());
        url.set_path(&path);
    }
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_base_url_and_builds_ws_url() -> ClientResult<()> {
        let cfg = ClientConfig::new("http://127.0.0.1:8080");
        let clients = HttpClients::build(&cfg)?;
        assert_eq!(clients.base_url.as_str(), "http://127.0.0.1:8080/");
        let ws = clients.ws_url("/ws/v1", "abc_123")?;
        assert_eq!(ws.as_str(), "ws://127.0.0.1:8080/ws/v1?ticket=abc_123");
        Ok(())
    }

    #[test]
    fn rejects_non_http_schemes() {
        assert!(normalize_base_url("ftp://example.com").is_err());
        assert!(normalize_base_url("").is_err());
    }
}
