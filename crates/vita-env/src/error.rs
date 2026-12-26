use std::path::PathBuf;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EnvError {
    #[error("unable to determine user home directory from environment")]
    MissingHomeDirectory,
    #[error("unsupported shell '{0}', expected one of: bash, zsh, fish, pwsh")]
    UnsupportedShell(String),
    #[error("unable to detect active shell from environment")]
    ShellDetectionFailed,
    #[error("failed to create directory '{path}': {source}")]
    CreateDirectory {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("i/o error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to parse JSON at '{path}': {source}")]
    Json {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}
