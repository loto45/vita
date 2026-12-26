use std::path::PathBuf;

use thiserror::Error;
use vita_config::ConfigError;
use vita_env::EnvError;
use vita_plugins::PluginError;
use vita_store::StoreError;
use vita_tasks::TaskError;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error(transparent)]
    Env(#[from] EnvError),
    #[error(transparent)]
    Config(#[from] ConfigError),
    #[error(transparent)]
    Plugin(#[from] PluginError),
    #[error(transparent)]
    Store(#[from] StoreError),
    #[error(transparent)]
    Task(#[from] TaskError),
    #[error("i/o operation failed at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("shim binary not found at '{0}'; reinstall vita to restore vita-shim")]
    MissingShimBinary(PathBuf),
    #[error("unsupported platform target: {os}/{arch}")]
    UnsupportedPlatform {
        os: &'static str,
        arch: &'static str,
    },
    #[error("http request failed: {0}")]
    Http(#[from] reqwest::Error),
    #[error("release archive '{0}' not found in release assets")]
    MissingReleaseAsset(String),
    #[error("checksum entry for '{0}' not found in SHA256SUMS.txt")]
    MissingChecksumEntry(String),
    #[error("sha256 mismatch: expected '{expected}', computed '{actual}'")]
    ChecksumMismatch { expected: String, actual: String },
    #[error("archive extraction failed: {0}")]
    Archive(String),
    #[error("'{0}' already exists; pass --force to overwrite")]
    AlreadyExists(PathBuf),
    #[error("no tools configured in current project; specify tools or create vita.toml")]
    NoToolsConfigured,
    #[error("executable '{0}' not found in active toolchains or PATH")]
    BinaryNotFound(String),
    #[error(
        "cannot infer runtime for file '{0}'; run explicitly with 'vita exec --file <path> -- <cmd>'"
    )]
    UnsupportedScriptExtension(PathBuf),
}
