//! Mojang 1.8.9 asset downloader and Microsoft/Offline authentication.

pub mod assets_downloader;
pub mod microsoft;
pub mod paths;

use std::fmt;

#[derive(Debug)]
pub enum AuthError {
    Io(std::io::Error),
    Http(String),
    Json(serde_json::Error),
    Sha1Mismatch { expected: String, actual: String },
    ClientIdRestricted,
    OAuthPending,
    OAuthExpired,
    OAuthDenied(String),
    InvalidState(String),
}

impl fmt::Display for AuthError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "I/O error: {e}"),
            Self::Http(e) => write!(f, "HTTP error: {e}"),
            Self::Json(e) => write!(f, "JSON error: {e}"),
            Self::Sha1Mismatch { expected, actual } => {
                write!(f, "SHA-1 mismatch: expected {expected}, got {actual}")
            }
            Self::ClientIdRestricted => {
                write!(f, "Microsoft client ID is not allowlisted for login_with_xbox (403)")
            }
            Self::OAuthPending => write!(f, "Authorization still pending"),
            Self::OAuthExpired => write!(f, "Device code expired"),
            Self::OAuthDenied(msg) => write!(f, "OAuth denied: {msg}"),
            Self::InvalidState(msg) => write!(f, "{msg}"),
        }
    }
}

impl std::error::Error for AuthError {}

impl From<std::io::Error> for AuthError {
    fn from(value: std::io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for AuthError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}

impl From<ureq::Error> for AuthError {
    fn from(value: ureq::Error) -> Self {
        Self::Http(value.to_string())
    }
}
