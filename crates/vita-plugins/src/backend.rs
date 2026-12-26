use std::path::PathBuf;

use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

use crate::error::PluginError;
use crate::platform::Platform;
use crate::version::RemoteVersion;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchiveFormat {
    TarGz,
    TarXz,
    Zip,
    RawBinary,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArtifactSpec {
    pub url: String,
    pub filename: String,
    pub sha256: Option<String>,
    pub format: ArchiveFormat,
    pub strip_components: usize,
    pub bin_paths: Vec<String>,
    pub binary_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", content = "path", rename_all = "snake_case")]
pub enum BackendSource {
    Native,
    BuiltinCatalog,
    DeclarativeToml(PathBuf),
    LuaVfox(PathBuf),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ToolInfo {
    pub name: String,
    pub description: String,
    pub source: BackendSource,
}

pub trait ToolBackend: Send + Sync {
    fn info(&self) -> ToolInfo;

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError>;

    fn resolve_artifact(
        &self,
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError>;
}

pub fn parse_checksum_line(contents: &str, filename: &str) -> Option<String> {
    for line in contents.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(hash) = parts.next() else {
            continue;
        };
        let Some(raw_name) = parts.next() else {
            continue;
        };
        let normalized = raw_name.trim_start_matches('*').trim_start_matches("./");
        if normalized == filename {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn infer_archive_format(url_or_name: &str) -> ArchiveFormat {
    let base = url_or_name.split('?').next().unwrap_or(url_or_name);
    let lower = base.to_ascii_lowercase();
    let path = std::path::Path::new(base);
    let ext_is = |target: &str| {
        path.extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(target))
    };

    if lower.ends_with(".tar.xz") || ext_is("txz") {
        ArchiveFormat::TarXz
    } else if lower.ends_with(".tar.gz") || ext_is("tgz") {
        ArchiveFormat::TarGz
    } else if ext_is("zip") {
        ArchiveFormat::Zip
    } else {
        ArchiveFormat::RawBinary
    }
}
