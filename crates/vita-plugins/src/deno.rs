use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const DENO_RELEASES_URL: &str = "https://api.github.com/repos/denoland/deno/releases?per_page=100";
const DENO_DL_BASE: &str = "https://github.com/denoland/deno/releases/download";

#[derive(Debug, Default)]
pub struct DenoBackend;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

impl ToolBackend for DenoBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "deno".to_string(),
            description: "Deno JavaScript and TypeScript runtime (native backend)".to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let releases: Vec<GhRelease> = client
            .get(DENO_RELEASES_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let mut versions: Vec<RemoteVersion> = releases
            .into_iter()
            .filter(|entry| !entry.draft)
            .filter_map(|entry| {
                let ver = entry.tag_name.strip_prefix('v')?.to_string();
                Some(RemoteVersion {
                    prerelease: entry.prerelease || ver.contains('-'),
                    version: ver,
                    lts: None,
                })
            })
            .collect();

        versions.sort_by(|a, b| compare_version_strings(&a.version, &b.version));
        Ok(versions)
    }

    fn resolve_artifact(
        &self,
        _client: &Client,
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
            (OsKind::Windows, ArchKind::Arm64) => {
                return Err(PluginError::UnsupportedPlatform {
                    tool: "deno".to_string(),
                    os: "windows".to_string(),
                    arch: "arm64".to_string(),
                });
            }
        };

        let filename = format!("deno-{target}.zip");
        let url = format!("{DENO_DL_BASE}/v{clean}/{filename}");

        Ok(ArtifactSpec {
            url,
            filename,
            sha256: None,
            format: ArchiveFormat::Zip,
            strip_components: 0,
            bin_paths: vec![".".to_string()],
            binary_name: None,
        })
    }
}
