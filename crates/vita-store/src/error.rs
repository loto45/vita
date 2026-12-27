use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum StoreError {
    #[error("i/o error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("http download failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("sha256 mismatch for '{asset}': expected '{expected}', computed '{actual}'")]
    ChecksumMismatch {
        asset: String,
        expected: String,
        actual: String,
    },
    #[error("archive error: {0}")]
    Archive(String),
    #[error("offline mode enabled and resource '{0}' is not cached locally")]
    OfflineUnavailable(String),
    #[error("failed to parse lockfile '{path}': {source}")]
    LockfileParse {
        path: PathBuf,
        #[source]
        source: Box<toml::de::Error>,
    },
    #[error("failed to serialize lockfile: {0}")]
    LockfileSerialize(#[from] toml::ser::Error),
    #[error("version '{tool}@{version}' is not installed")]
    NotInstalled { tool: String, version: String },
}
