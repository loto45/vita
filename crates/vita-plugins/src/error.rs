use std::path::PathBuf;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum PluginError {
    #[error("unknown tool '{0}'; search available plugins with 'vita plugin search {0}'")]
    UnknownTool(String),
    #[error("no matching version of '{tool}' found for requirement '{requested}'")]
    VersionNotFound { tool: String, requested: String },
    #[error("unsupported platform '{os}/{arch}' for tool '{tool}'")]
    UnsupportedPlatform {
        tool: String,
        os: String,
        arch: String,
    },
    #[error("http error: {0}")]
    Http(#[from] reqwest::Error),
    #[error("i/o error at '{path}': {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid plugin manifest '{path}': {message}")]
    InvalidManifest { path: PathBuf, message: String },
    #[error("lua plugin '{plugin}' failed: {message}")]
    LuaRuntime { plugin: String, message: String },
    #[error("cannot remove built-in backend '{0}'")]
    CannotRemoveBuiltin(String),
    #[error("checksum not found for asset '{0}'")]
    MissingChecksum(String),
    #[error("community plugin '{0}' not found in vfox registry")]
    CommunityPluginNotFound(String),
}
