use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{
    ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo, parse_checksum_line,
};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const NODE_INDEX_URL: &str = "https://nodejs.org/dist/index.json";
const NODE_DIST_BASE: &str = "https://nodejs.org/dist";

#[derive(Debug, Default)]
pub struct NodeBackend;

#[derive(Debug, Deserialize)]
struct NodeIndexEntry {
    version: String,
    #[serde(default)]
    lts: NodeLtsField,
}

#[derive(Debug, Default, Deserialize)]
#[serde(untagged)]
enum NodeLtsField {
    #[default]
    None,
    Flag(bool),
    Codename(String),
}

impl NodeLtsField {
    fn into_option(self) -> Option<String> {
        match self {
            Self::Codename(name) if !name.trim().is_empty() => Some(name),
            Self::Flag(true) => Some("lts".to_string()),
            Self::None | Self::Flag(false) | Self::Codename(_) => None,
        }
    }
}

impl ToolBackend for NodeBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "node".to_string(),
            description: "Node.js JavaScript runtime (native backend)".to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let entries: Vec<NodeIndexEntry> = client
            .get(NODE_INDEX_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let mut versions: Vec<RemoteVersion> = entries
            .into_iter()
            .map(|entry| {
                let version = entry
                    .version
                    .strip_prefix('v')
                    .unwrap_or(&entry.version)
                    .to_string();
                let prerelease = version.contains('-');
                RemoteVersion {
                    version,
                    lts: entry.lts.into_option(),
                    prerelease,
                }
            })
            .collect();

        versions.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
        Ok(versions)
    }

    fn resolve_artifact(
        &self,
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError> {
        let clean_version = version.trim().strip_prefix('v').unwrap_or(version.trim());
        let (target, format, ext, bin_paths) = match (platform.os, platform.arch) {
            (OsKind::Linux, ArchKind::X64) => (
                "linux-x64",
                ArchiveFormat::TarXz,
                "tar.xz",
                vec!["bin".to_string()],
            ),
            (OsKind::Linux, ArchKind::Arm64) => (
                "linux-arm64",
                ArchiveFormat::TarXz,
                "tar.xz",
                vec!["bin".to_string()],
            ),
            (OsKind::Macos, ArchKind::X64) => (
                "darwin-x64",
                ArchiveFormat::TarGz,
                "tar.gz",
                vec!["bin".to_string()],
            ),
            (OsKind::Macos, ArchKind::Arm64) => (
                "darwin-arm64",
                ArchiveFormat::TarGz,
                "tar.gz",
                vec!["bin".to_string()],
            ),
            (OsKind::Windows, ArchKind::X64) => {
                ("win-x64", ArchiveFormat::Zip, "zip", vec![".".to_string()])
            }
            (OsKind::Windows, ArchKind::Arm64) => (
                "win-arm64",
                ArchiveFormat::Zip,
                "zip",
                vec![".".to_string()],
            ),
        };

        let filename = format!("node-v{clean_version}-{target}.{ext}");
        let url = format!("{NODE_DIST_BASE}/v{clean_version}/{filename}");
        let shasums_url = format!("{NODE_DIST_BASE}/v{clean_version}/SHASUMS256.txt");

        let shasums_body = client
            .get(&shasums_url)
            .send()?
            .error_for_status()?
            .text()?;

        let sha256 = parse_checksum_line(&shasums_body, &filename)
            .ok_or_else(|| PluginError::MissingChecksum(filename.clone()))?;

        Ok(ArtifactSpec {
            url,
            filename,
            sha256: Some(sha256),
            format,
            strip_components: 1,
            bin_paths,
            binary_name: None,
        })
    }
}
