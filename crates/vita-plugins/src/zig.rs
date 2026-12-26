use std::collections::BTreeMap;

use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const ZIG_INDEX_URL: &str = "https://ziglang.org/download/index.json";

#[derive(Debug, Default)]
pub struct ZigBackend;

#[derive(Debug, Deserialize)]
struct ZigArtifactEntry {
    tarball: String,
    shasum: String,
}

impl ToolBackend for ZigBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "zig".to_string(),
            description: "Zig programming language toolchain (native backend)".to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let index: BTreeMap<String, serde_json::Value> = client
            .get(ZIG_INDEX_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let mut versions: Vec<RemoteVersion> = index
            .into_keys()
            .filter(|key| key != "master")
            .map(|ver| RemoteVersion {
                prerelease: ver.contains('-'),
                version: ver,
                lts: None,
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
        let clean = version.trim().strip_prefix('v').unwrap_or(version.trim());
        let (target_key, format) = match (platform.os, platform.arch) {
            (OsKind::Linux, ArchKind::X64) => ("x86_64-linux", ArchiveFormat::TarXz),
            (OsKind::Linux, ArchKind::Arm64) => ("aarch64-linux", ArchiveFormat::TarXz),
            (OsKind::Macos, ArchKind::X64) => ("x86_64-macos", ArchiveFormat::TarXz),
            (OsKind::Macos, ArchKind::Arm64) => ("aarch64-macos", ArchiveFormat::TarXz),
            (OsKind::Windows, ArchKind::X64) => ("x86_64-windows", ArchiveFormat::Zip),
            (OsKind::Windows, ArchKind::Arm64) => ("aarch64-windows", ArchiveFormat::Zip),
        };

        let index: BTreeMap<String, serde_json::Value> = client
            .get(ZIG_INDEX_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let release_obj = index
            .get(clean)
            .ok_or_else(|| PluginError::VersionNotFound {
                tool: "zig".to_string(),
                requested: clean.to_string(),
            })?;

        let platform_val =
            release_obj
                .get(target_key)
                .ok_or_else(|| PluginError::UnsupportedPlatform {
                    tool: "zig".to_string(),
                    os: format!("{:?}", platform.os).to_ascii_lowercase(),
                    arch: format!("{:?}", platform.arch).to_ascii_lowercase(),
                })?;

        let entry: ZigArtifactEntry =
            serde_json::from_value(platform_val.clone()).map_err(|err| {
                PluginError::InvalidManifest {
                    path: std::path::PathBuf::from(ZIG_INDEX_URL),
                    message: err.to_string(),
                }
            })?;

        let filename = entry
            .tarball
            .rsplit('/')
            .next()
            .unwrap_or("zig.tar.xz")
            .to_string();

        Ok(ArtifactSpec {
            url: entry.tarball,
            filename,
            sha256: Some(entry.shasum.to_ascii_lowercase()),
            format,
            strip_components: 1,
            bin_paths: vec![".".to_string()],
            binary_name: None,
        })
    }
}
