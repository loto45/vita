use reqwest::blocking::Client;
use serde::Deserialize;

use crate::backend::{
    ArchiveFormat, ArtifactSpec, BackendSource, ToolBackend, ToolInfo, parse_checksum_line,
};
use crate::error::PluginError;
use crate::platform::{ArchKind, OsKind, Platform};
use crate::version::{RemoteVersion, compare_version_strings};

const BUN_RELEASES_URL: &str = "https://api.github.com/repos/oven-sh/bun/releases?per_page=100";
const BUN_DL_BASE: &str = "https://github.com/oven-sh/bun/releases/download";

#[derive(Debug, Default)]
pub struct BunBackend;

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    draft: bool,
    prerelease: bool,
}

impl ToolBackend for BunBackend {
    fn info(&self) -> ToolInfo {
        ToolInfo {
            name: "bun".to_string(),
            description: "Bun JavaScript and TypeScript runtime (native backend)".to_string(),
            source: BackendSource::Native,
        }
    }

    fn list_remote_versions(&self, client: &Client) -> Result<Vec<RemoteVersion>, PluginError> {
        let releases: Vec<GhRelease> = client
            .get(BUN_RELEASES_URL)
            .send()?
            .error_for_status()?
            .json()?;

        let mut versions: Vec<RemoteVersion> = releases
            .into_iter()
            .filter(|entry| !entry.draft)
            .filter_map(|entry| {
                let ver = entry.tag_name.strip_prefix("bun-v")?.to_string();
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
        client: &Client,
        version: &str,
        platform: Platform,
    ) -> Result<ArtifactSpec, PluginError> {
        let clean = version.trim().strip_prefix('v').unwrap_or(version.trim());
        let target = match (platform.os, platform.arch) {
            (OsKind::Linux, ArchKind::X64) => "bun-linux-x64",
            (OsKind::Linux, ArchKind::Arm64) => "bun-linux-aarch64",
            (OsKind::Macos, ArchKind::X64) => "bun-darwin-x64",
            (OsKind::Macos, ArchKind::Arm64) => "bun-darwin-aarch64",
            (OsKind::Windows, ArchKind::X64) => "bun-windows-x64",
            (OsKind::Windows, ArchKind::Arm64) => {
                return Err(PluginError::UnsupportedPlatform {
                    tool: "bun".to_string(),
                    os: "windows".to_string(),
                    arch: "arm64".to_string(),
                });
            }
        };

        let tag = format!("bun-v{clean}");
        let filename = format!("{target}.zip");
        let url = format!("{BUN_DL_BASE}/{tag}/{filename}");
        let sums_url = format!("{BUN_DL_BASE}/{tag}/SHASUMS256.txt");

        let sha256 = client
            .get(&sums_url)
            .send()
            .ok()
            .and_then(|resp| resp.error_for_status().ok())
            .and_then(|resp| resp.text().ok())
            .and_then(|body| parse_checksum_line(&body, &filename));

        Ok(ArtifactSpec {
            url,
            filename,
            sha256,
            format: ArchiveFormat::Zip,
            strip_components: 1,
            bin_paths: vec![".".to_string()],
            binary_name: None,
        })
    }
}
