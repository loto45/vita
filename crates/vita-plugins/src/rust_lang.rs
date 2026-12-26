use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const RUST_RELEASES_URL: &str = "https://api.github.com/repos/rust-lang/rust/releases?per_page=100";
const RUST_DIST_BASE: &str = "https://static.rust-lang.org/dist";

#[derive(Debug, Default)]
pub struct RustBackend;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

impl ToolBackend for RustBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "rust".to_string(),
            description: "Rust compiler and Cargo toolchain (native backend)".to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let releases: Vec<GhRelease> = client
            .get(RUST_RELEASES_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let mut versions: Vec<RemoteVersion> = releases
            .into_iter()
            .filter(|entry| !entry.draft)
            .map(|entry| {
                let ver = entry
                    .tag_name
                    .strip_prefix('v')
                    .unwrap_or(&entry.tag_name)
                    .to_string();
                RemoteVersion {
                    prerelease: entry.prerelease || ver.contains('-'),
                    version: ver,
                    lts: None,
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
        let clean = version.trim().strip_prefix('v').unwrap_or(version.trim());
        let target = match (platform.os, platform.arch) {
            (OsKind::Linux, ArchKind::X64) => "x86_64-unknown-linux-gnu",
            (OsKind::Linux, ArchKind::Arm64) => "aarch64-unknown-linux-gnu",
            (OsKind::Macos, ArchKind::X64) => "x86_64-apple-darwin",
            (OsKind::Macos, ArchKind::Arm64) => "aarch64-apple-darwin",
            (OsKind::Windows, ArchKind::X64) => "x86_64-pc-windows-msvc",
            (OsKind::Windows, ArchKind::Arm64) => "aarch64-pc-windows-msvc",
        };

        let manifest_url = format!("{RUST_DIST_BASE}/channel-rust-{clean}.toml");
        let manifest_text = client
            .get(&manifest_url)
            .send()?
            .error_for_status()?
            .text()?;

        let parsed: toml::Value =
            toml::from_str(&manifest_text).map_err(|err| PluginError::InvalidManifest {
                path: std::path::PathBuf::from(&manifest_url),
                message: err.to_string(),
            })?;

        let target_table = parsed
            .get("pkg")
            .and_then(|v| v.get("rust"))
            .and_then(|v| v.get("target"))
            .and_then(|v| v.get(target))
            .ok_or_else(|| PluginError::UnsupportedPlatform {
                tool: "rust".to_string(),
                os: format!("{:?}", platform.os).to_ascii_lowercase(),
                arch: format!("{:?}", platform.arch).to_ascii_lowercase(),
            })?;

        let (url, sha256, format) =
            if let Some(xz_url) = target_table.get("xz_url").and_then(toml::Value::as_str) {
                let hash = target_table
                    .get("xz_hash")
                    .and_then(toml::Value::as_str)
                    .map(str::to_ascii_lowercase);
                (xz_url.to_string(), hash, ArchiveFormat::TarXz)
            } else if let Some(gz_url) = target_table.get("url").and_then(toml::Value::as_str) {
                let hash = target_table
                    .get("hash")
                    .and_then(toml::Value::as_str)
                    .map(str::to_ascii_lowercase);
                (gz_url.to_string(), hash, ArchiveFormat::TarGz)
            } else {
                return Err(PluginError::VersionNotFound {
                    tool: "rust".to_string(),
                    requested: clean.to_string(),
                });
            };

        let filename = url.rsplit('/').next().unwrap_or("rust.tar.xz").to_string();

        Ok(ArtifactSpec {
            url,
            filename,
            sha256,
            format,
            strip_components: 1,
            bin_paths: vec![
                "rustc/bin".to_string(),
                "cargo/bin".to_string(),
                "clippy-preview/bin".to_string(),
                "rustfmt-preview/bin".to_string(),
            ],
            binary_name: None,
        })
    }
}
