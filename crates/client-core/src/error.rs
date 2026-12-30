use std::error::Error;
use std::fmt;

use messenger_protocol::error::ProblemDetails;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClientError {
    InvalidUrl(String),
    Unauthorized(String),
    Forbidden(String),
    Api {
        status: u16,
        problem: ProblemDetails,
    },
    Network(String),
    Serialization(String),
    Storage(String),
    WebSocket(String),
}

impl fmt::Display for ClientError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUrl(m) => write!(f, "invalid server URL: {m}"),
            Self::Unauthorized(m) => write!(f, "unauthorized: {m}"),
            Self::Forbidden(m) => write!(f, "forbidden: {m}"),
            Self::Api { status, problem } => write!(f, "API error {status}: {}", problem.message),
            Self::Network(m) => write!(f, "network error: {m}"),
            Self::Serialization(m) => write!(f, "serialization error: {m}"),
            Self::Storage(m) => write!(f, "secure storage error: {m}"),
            Self::WebSocket(m) => write!(f, "websocket error: {m}"),
        }
    }
}

impl Error for ClientError {}

pub type ClientResult<T> = Result<T, ClientError>;
